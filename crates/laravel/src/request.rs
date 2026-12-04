use laravel::http::Request;
use serde::{Deserialize, Serialize};

/// The phone platform an app request came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Android,
}

/// What a request says about the app that sent it, read from the `LaravelMobile/<version>
/// (<platform>)` marker the app adds to its user agent. Share it with every page as a prop:
///
/// ```ignore
/// props! {
///     mobile => laravel_mobile::Mobile::from(request),
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Mobile {
    /// Whether the request came from the app rather than a browser.
    pub is_app: bool,
    /// The app's platform, such as `"android"`.
    pub platform: Option<Platform>,
    /// The app's `app.version` from `mobile.toml`, such as `"1.2.0"`.
    pub version: Option<String>,
}

impl Mobile {
    /// Reads the app's marker from a user agent, such as
    /// `Mozilla/5.0 (Linux; Android 15) … LaravelMobile/1.2.0 (android)`.
    pub fn from_user_agent(user_agent: &str) -> Self {
        let Some((_, marker)) = user_agent.rsplit_once("LaravelMobile/") else {
            return Self::default();
        };
        let (version, rest) = marker.split_once(' ').unwrap_or((marker, ""));
        let platform = match rest.trim().trim_start_matches('(').split(')').next() {
            Some("ios") => Some(Platform::Ios),
            Some("android") => Some(Platform::Android),
            _ => None,
        };
        Self { is_app: true, platform, version: (!version.is_empty()).then(|| version.to_owned()) }
    }
}

impl From<&Request> for Mobile {
    fn from(request: &Request) -> Self {
        Self::from_user_agent(request.header("user-agent").unwrap_or_default())
    }
}

/// Tells the app's requests from a browser's.
///
/// ```ignore
/// use laravel_mobile::MobileRequest as _;
///
/// if request.is_mobile_app() {
///     return Ok(inertia::render("Receipts/Camera", ()));
/// }
/// ```
pub trait MobileRequest {
    /// Whether the request came from the app.
    fn is_mobile_app(&self) -> bool;

    /// The app's platform, or `None` for a browser.
    fn mobile_platform(&self) -> Option<Platform>;

    /// The app's version, such as `"1.2.0"`, or `None` for a browser.
    fn mobile_app_version(&self) -> Option<String>;
}

impl MobileRequest for Request {
    fn is_mobile_app(&self) -> bool {
        Mobile::from(self).is_app
    }

    fn mobile_platform(&self) -> Option<Platform> {
        Mobile::from(self).platform
    }

    fn mobile_app_version(&self) -> Option<String> {
        Mobile::from(self).version
    }
}
