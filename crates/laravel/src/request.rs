use std::str::FromStr;

use laravel::context::Context;
use laravel::http::Request;
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

use crate::manifest::Manifest;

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
    /// What the installed app draws natively around the current page, so layouts hide their own
    /// header or navigation only when the app draws one. `None` for a browser, and for apps built
    /// before they reported it.
    pub chrome: Option<Chrome>,
    /// The Lairport version that made the app, such as `"0.14.0"`. `None` for apps built before
    /// 0.14, which did not report it.
    pub lairport_version: Option<String>,
    /// Whether the app opens any server, such as Lairport Preview. Then `version` is that app's own,
    /// not a version of the developer's app. Pages don't get it.
    #[serde(skip)]
    pub(crate) preview: bool,
}

/// The chrome the installed app draws natively. `Native::from(request)` answers for the page at the
/// request's path: the app reports what it was built with, and the `[[rules]]` and `[[tabs]]` in your
/// server's `lairport.toml` say what that page shows. Whether there is a header at all comes from the
/// app alone, but an app whose tabs differ from that file can draw something else. A page that opens
/// in a sheet counts as having all that the app has, because the sheet has its own bar and covers the
/// page's.
///
/// [`Native::from_user_agent`] knows no page, so there it is what the app has on any page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Chrome {
    /// A native header with the page's title and a back button.
    pub header: bool,
    /// A native tab bar.
    pub tabs: bool,
    /// The native header shows the buttons that a page puts in `<NativeHeader>`. `false` for apps
    /// built before 0.14, and on a page whose header is hidden.
    pub actions: bool,
}

impl Native {
    /// Reads the app's marker from a user agent, such as
    /// `Mozilla/5.0 (Linux; Android 15) … Lairport/1.2.0 (android; tabs; lairport/0.14.0)`.
    ///
    /// It reads the marker only, so `chrome` is what the app has on any page. Use
    /// `Native::from(request)` for the current page.
    pub fn from_user_agent(user_agent: &str) -> Self {
        let Some((_, marker)) = user_agent.rsplit_once("Lairport/") else {
            return Self::default();
        };
        let (version, rest) = marker.split_once(' ').unwrap_or((marker, ""));
        let inside = rest.trim().trim_start_matches('(').split(')').next().unwrap_or_default();
        let parts: Vec<&str> = inside.split(';').map(str::trim).collect();
        let platform = parts.first().and_then(|name| name.parse().ok());
        let (header, tabs) = (parts.contains(&"header"), parts.contains(&"tabs"));
        let actions = header && parts.contains(&"actions");
        let chrome = (header || tabs || parts.contains(&"none")).then_some(Chrome { header, tabs, actions });
        let lairport_version = parts.iter().find_map(|part| part.strip_prefix("lairport/")).map(str::to_owned);
        let preview = parts.contains(&"preview");
        let version = (!version.is_empty()).then(|| version.to_owned());
        Self { is_app: true, platform, version, chrome, lairport_version, preview }
    }

    /// Whether the installed app is `version` or newer, such as `native.at_least("1.4.0")`. It
    /// compares the three numbers, so `1.10.0` is newer than `1.9.0`, and ignores a suffix such as
    /// `-beta.1`. `false` for a browser and for a version it can't read.
    pub fn at_least(&self, version: &str) -> bool {
        reaches(self.version.as_deref(), version)
    }
}

/// Whether the `installed` version is `wanted` or newer.
fn reaches(installed: Option<&str>, wanted: &str) -> bool {
    let installed = installed.and_then(version_numbers);
    installed.zip(version_numbers(wanted)).is_some_and(|(installed, wanted)| installed >= wanted)
}

/// The three numbers of a version such as `1.2.0-beta.1`.
fn version_numbers(version: &str) -> Option<[u64; 3]> {
    let numbers = version.split(['-', '+']).next()?;
    let numbers: Vec<u64> = numbers.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    numbers.try_into().ok()
}

/// Reads the app's marker, and answers `chrome` for the page at the request's path. Without a
/// `lairport.toml` that the server can use, the marker alone decides.
impl From<&Request> for Native {
    fn from(request: &Request) -> Self {
        let mut native = marker(request);
        if let Some(chrome) = &mut native.chrome {
            // Apps from before 0.14 ask for the rules without their version, so they never get a rule
            // that has a `minimum_version`.
            let rules_version = native.lairport_version.as_ref().and(native.version.as_deref());
            chrome.keep_what_the_page_has(request.path(), rules_version);
        }
        native
    }
}

/// What the request's user agent says, whatever the page.
fn marker(request: &Request) -> Native {
    Native::from_user_agent(request.header("user-agent").unwrap_or_default())
}

impl Chrome {
    fn keep_what_the_page_has(&mut self, path: &str, app_version: Option<&str>) {
        // `laravel::config()` panics outside the application, such as in a `tokio::spawn` task.
        if Context::current().is_none() {
            return;
        }
        let settings = laravel::config();
        let Some(config) = settings.get::<Manifest>().and_then(Manifest::pages) else { return };
        // The phones match a page by its decoded path.
        let page = config.page_chrome(&percent_decode_str(path).decode_utf8_lossy(), app_version);
        self.header &= page.header;
        self.tabs &= page.tabs;
        self.actions &= page.header;
    }
}

/// Tells the app's requests from a browser's. It reads the app's marker only, so the answers are the
/// same for every page. `Native::from(request)` also says what the app draws around the current page.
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
    fn is_phone_app(&self) -> bool {
        matches!(self.native_platform(), Some(Platform::Ios | Platform::Android))
    }

    /// The app's platform, or `None` for a browser.
    fn native_platform(&self) -> Option<Platform>;

    /// The app's version, such as `"1.2.0"`, or `None` for a browser.
    fn native_app_version(&self) -> Option<String>;

    /// Whether the installed app is `version` or newer. `false` for a browser. See
    /// [`Native::at_least`].
    fn native_app_at_least(&self, version: &str) -> bool {
        reaches(self.native_app_version().as_deref(), version)
    }
}

impl NativeRequest for Request {
    fn is_native_app(&self) -> bool {
        marker(self).is_app
    }

    fn native_platform(&self) -> Option<Platform> {
        marker(self).platform
    }

    fn native_app_version(&self) -> Option<String> {
        marker(self).version
    }
}
