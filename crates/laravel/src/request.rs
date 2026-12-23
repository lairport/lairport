use std::str::FromStr;

use laravel::http::Request;
use serde::{Deserialize, Serialize};

/// The platform an app request came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Platform {
    Ios,
    Android,
    Macos,
    Windows,
    Linux,
}

impl Platform {
    /// Whether this is the desktop app, on macOS, Windows, or Linux.
    pub fn is_desktop(self) -> bool {
        matches!(self, Self::Macos | Self::Windows | Self::Linux)
    }
}

/// Reads the name the app and `native.push.register()` use, such as `"android"`.
impl FromStr for Platform {
    type Err = laravel::Error;

    fn from_str(name: &str) -> laravel::Result<Self> {
        match name {
            "ios" => Ok(Self::Ios),
            "android" => Ok(Self::Android),
            "macos" => Ok(Self::Macos),
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            _ => Err(laravel::Error::msg(format!(
                "`{name}` is not a platform; use `ios`, `android`, `macos`, `windows` or `linux`"
            ))),
        }
    }
}

/// What a request says about the app that sent it, read from the `Lairport/<version>
/// (<platform>)` marker the app adds to its user agent. Share it with every page as a prop:
///
/// ```no_run
/// # use laravel::http::Request;
/// # use laravel::inertia::{Props, props};
/// # fn share(request: &Request) -> Props {
/// props! {
///     native => lairport::Native::from(request),
/// }
/// # }
/// ```
///
/// The app says which version it is, but not which plugins it has. A page asks for a plugin with
/// `native.supports('camera')` from `@lairport/core` before it uses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Native {
    /// Whether the request came from the app rather than a browser.
    pub is_app: bool,
    /// The app's platform, such as `"android"` or `"macos"`.
    pub platform: Option<Platform>,
    /// The app's `app.version` from `lairport.toml`, such as `"1.2.0"`.
    pub version: Option<String>,
    /// What the installed app draws natively, so layouts hide their own header or navigation
    /// only when the app draws one. `None` for apps built before they reported it.
    pub chrome: Option<Chrome>,
    /// The Lairport version that made the app, such as `"0.14.0"`. `None` for apps built before
    /// 0.14, which did not report it.
    pub lairport_version: Option<String>,
}

/// The chrome the installed app draws natively, from `[header]` and `[[tabs]]` in the
/// `lairport.toml` it was built with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Chrome {
    /// A native header with the page's title and a back button.
    pub header: bool,
    /// A native tab bar.
    pub tabs: bool,
}

impl Native {
    /// Reads the app's marker from a user agent, such as
    /// `Mozilla/5.0 (Linux; Android 15) … Lairport/1.2.0 (android; tabs; lairport/0.14.0)`.
    pub fn from_user_agent(user_agent: &str) -> Self {
        let Some((_, marker)) = user_agent.rsplit_once("Lairport/") else {
            return Self::default();
        };
        let (version, rest) = marker.split_once(' ').unwrap_or((marker, ""));
        let inside = rest.trim().trim_start_matches('(').split(')').next().unwrap_or_default();
        let parts: Vec<&str> = inside.split(';').map(str::trim).collect();
        let platform = parts.first().and_then(|name| name.parse().ok());
        let (header, tabs) = (parts.contains(&"header"), parts.contains(&"tabs"));
        let chrome = (header || tabs || parts.contains(&"none")).then_some(Chrome { header, tabs });
        let lairport_version = parts.iter().find_map(|part| part.strip_prefix("lairport/")).map(str::to_owned);
        let version = (!version.is_empty()).then(|| version.to_owned());
        Self { is_app: true, platform, version, chrome, lairport_version }
    }

    /// Whether the installed app is `version` or newer, such as `native.at_least("1.4.0")`. It
    /// compares the three numbers, so `1.10.0` is newer than `1.9.0`, and ignores a suffix such as
    /// `-beta.1`. `false` for a browser and for a version it can't read.
    pub fn at_least(&self, version: &str) -> bool {
        let installed = self.version.as_deref().and_then(version_numbers);
        installed.zip(version_numbers(version)).is_some_and(|(installed, wanted)| installed >= wanted)
    }
}

/// The three numbers of a version such as `1.2.0-beta.1`.
fn version_numbers(version: &str) -> Option<[u64; 3]> {
    let numbers = version.split(['-', '+']).next()?;
    let numbers: Vec<u64> = numbers.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    numbers.try_into().ok()
}

impl From<&Request> for Native {
    fn from(request: &Request) -> Self {
        Self::from_user_agent(request.header("user-agent").unwrap_or_default())
    }
}

/// Tells the app's requests from a browser's.
///
/// ```no_run
/// use lairport::NativeRequest as _;
/// # use laravel::http::Request;
/// # use laravel::inertia::{self, Page};
///
/// # async fn create(request: Request) -> Page {
/// // The camera page needs a phone, and the plugin that came with version 1.4.0 of this app.
/// if request.is_phone_app() && request.native_app_at_least("1.4.0") {
///     return inertia::render("Receipts/Camera", ());
/// }
/// # inertia::render("Receipts/Create", ())
/// # }
/// ```
pub trait NativeRequest {
    /// Whether the request came from the app, on a phone or a desktop.
    fn is_native_app(&self) -> bool;

    /// Whether the request came from the app on iOS or Android. `false` for the desktop app.
    fn is_phone_app(&self) -> bool;

    /// The app's platform, or `None` for a browser.
    fn native_platform(&self) -> Option<Platform>;

    /// The app's version, such as `"1.2.0"`, or `None` for a browser.
    fn native_app_version(&self) -> Option<String>;

    /// Whether the installed app is `version` or newer. `false` for a browser. See
    /// [`Native::at_least`].
    fn native_app_at_least(&self, version: &str) -> bool;
}

impl NativeRequest for Request {
    fn is_native_app(&self) -> bool {
        Native::from(self).is_app
    }

    fn is_phone_app(&self) -> bool {
        matches!(self.native_platform(), Some(Platform::Ios | Platform::Android))
    }

    fn native_platform(&self) -> Option<Platform> {
        Native::from(self).platform
    }

    fn native_app_version(&self) -> Option<String> {
        Native::from(self).version
    }

    fn native_app_at_least(&self, version: &str) -> bool {
        Native::from(self).at_least(version)
    }
}
