use laravel::http::Request;
use serde::{Deserialize, Serialize};

/// The platform an app request came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

/// What a request says about the app that sent it, read from the `Lairport/<version>
/// (<platform>)` marker the app adds to its user agent. Share it with every page as a prop:
///
/// ```ignore
/// props! {
///     native => lairport::Native::from(request),
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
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
}

/// The chrome the installed app draws natively, from `[header]` and `[[tabs]]` in the
/// `lairport.toml` it was built with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Chrome {
    /// A native header with the page's title and a back button.
    pub header: bool,
    /// A native tab bar.
    pub tabs: bool,
}

impl Native {
    /// Reads the app's marker from a user agent, such as
    /// `Mozilla/5.0 (Linux; Android 15) … Lairport/1.2.0 (android; tabs)`.
    pub fn from_user_agent(user_agent: &str) -> Self {
        let Some((_, marker)) = user_agent.rsplit_once("Lairport/") else {
            return Self::default();
        };
        let (version, rest) = marker.split_once(' ').unwrap_or((marker, ""));
        let inside = rest.trim().trim_start_matches('(').split(')').next().unwrap_or_default();
        let parts: Vec<&str> = inside.split(';').map(str::trim).collect();
        let platform = match parts.first() {
            Some(&"ios") => Some(Platform::Ios),
            Some(&"android") => Some(Platform::Android),
            Some(&"macos") => Some(Platform::Macos),
            Some(&"windows") => Some(Platform::Windows),
            Some(&"linux") => Some(Platform::Linux),
            _ => None,
        };
        let chrome =
            (parts.len() > 1).then(|| Chrome { header: parts.contains(&"header"), tabs: parts.contains(&"tabs") });
        Self { is_app: true, platform, version: (!version.is_empty()).then(|| version.to_owned()), chrome }
    }
}

impl From<&Request> for Native {
    fn from(request: &Request) -> Self {
        Self::from_user_agent(request.header("user-agent").unwrap_or_default())
    }
}

/// Tells the app's requests from a browser's.
///
/// ```ignore
/// use lairport::NativeRequest as _;
///
/// if request.is_native_app() {
///     return Ok(inertia::render("Receipts/Camera", ()));
/// }
/// ```
pub trait NativeRequest {
    /// Whether the request came from the app.
    fn is_native_app(&self) -> bool;

    /// The app's platform, or `None` for a browser.
    fn native_platform(&self) -> Option<Platform>;

    /// The app's version, such as `"1.2.0"`, or `None` for a browser.
    fn native_app_version(&self) -> Option<String>;
}

impl NativeRequest for Request {
    fn is_native_app(&self) -> bool {
        Native::from(self).is_app
    }

    fn native_platform(&self) -> Option<Platform> {
        Native::from(self).platform
    }

    fn native_app_version(&self) -> Option<String> {
        Native::from(self).version
    }
}

#[deprecated(since = "0.3.0", note = "renamed to `lairport::Native`; run `lairport upgrade`")]
pub type Mobile = Native;

#[deprecated(
    since = "0.3.0",
    note = "renamed to `lairport::NativeRequest`, with `is_native_app`, `native_platform`, and `native_app_version`"
)]
pub trait MobileRequest {
    fn is_mobile_app(&self) -> bool;
    fn mobile_platform(&self) -> Option<Platform>;
    fn mobile_app_version(&self) -> Option<String>;
}

#[allow(deprecated)]
impl MobileRequest for Request {
    fn is_mobile_app(&self) -> bool {
        self.is_native_app()
    }

    fn mobile_platform(&self) -> Option<Platform> {
        self.native_platform()
    }

    fn mobile_app_version(&self) -> Option<String> {
        self.native_app_version()
    }
}
