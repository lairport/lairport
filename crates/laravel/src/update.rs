//! Turns away versions of the app that are older than `app.minimum_version`, and serves the page
//! that asks their users to update.

use laravel::container::Inject;
use laravel::http::header::{CACHE_CONTROL, VARY};
use laravel::http::{IntoResponse as _, Json, Next, Request, Response, middleware};
use laravel::view::Html;
use serde_json::json;

use crate::manifest::Manifest;
use crate::{App, Native, Platform};

/// Where the update page is. Released apps may link to it, so it never moves.
pub(crate) const PATH: &str = "/.well-known/lairport/update";

const STYLE: &str = "\
:root { color-scheme: light dark; --background: #fff; --text: #111; }
@media (prefers-color-scheme: dark) { :root { --background: #111; --text: #f5f5f5; } }
/* The text size that the user picked in the iPhone's settings. Android scales every page itself. */
@supports (-webkit-touch-callout: none) { :root { font: -apple-system-body; } }
body {
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 1rem;
    min-height: 100vh; margin: 0; padding: 1.5rem; box-sizing: border-box; text-align: center;
    background: var(--background); color: var(--text); overflow-wrap: anywhere;
    font-family: -apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, sans-serif; line-height: 1.5;
}
h1 { margin: 0; font-size: 1.5rem; line-height: 1.25; }
p { margin: 0; max-width: 22rem; }
a { color: inherit; padding: 0.75rem 1.5rem; }
a.button {
    border-radius: 0.75rem; background: var(--text); color: var(--background);
    font-weight: 600; text-decoration: none;
}";

/// Route middleware that turns away versions of the app older than `app.minimum_version` in
/// `lairport.toml`, and asks their users to update. Use it when your pages can no longer work in an
/// old version, and raise the key only when every store offers the new version to everyone.
///
/// ```toml
/// [app]
/// minimum_version = "1.2.0"
/// ```
///
/// Add it to the routes of your pages:
///
/// ```no_run
/// # use laravel::routing::Router;
/// # mod receipts { pub async fn index() -> &'static str { "" } }
/// # mod sync { pub async fn store() -> &'static str { "" } }
/// # fn routes(route: &mut Router) {
/// route.middleware(lairport::minimum_version).group(|route| {
///     route.get("/receipts", receipts::index);
/// });
///
/// // Outside the group, so requests that an old app saved offline still arrive.
/// route.post("/sync/receipts", sync::store).middleware(lairport::idempotent);
/// # }
/// ```
///
/// A browser passes. So does every version of the app when the key is not set, or when the server
/// can't use `lairport.toml` or [`NativeServiceProvider`](crate::NativeServiceProvider) is not
/// registered. An app whose version can't be read counts as old. An old app gets:
///
/// | Request | Response |
/// | --- | --- |
/// | A page | `426` with the update page |
/// | An Inertia visit | `409` that opens `/.well-known/lairport/update` |
/// | Other JSON | `426` with `{"message":"Update the app to keep using it.","code":"app_too_old"}` |
///
/// Keep these routes outside the middleware:
///
/// - Routes for offline requests. An old app may still hold what its user saved without a
///   connection. A request that does get a `426` waits in the app until the user updates.
/// - Scripts, styles and images that your login page loads, when a route serves them.
///
/// The routes under `/.well-known/` always pass, even when the middleware is global.
///
/// # Asking without turning anyone away
///
/// `/.well-known/lairport/update` answers everyone, so a banner on your pages can link to it. It
/// links to Google Play with `app.id`, and to the App Store with `ios.app_store_id`. An app that is
/// new enough also gets a link back to `server.start_path`.
///
/// # Lairport Preview
///
/// An app with `server.preview`, such as Lairport Preview, sends its own version, not your app's. It
/// passes whatever that version is, when it was built with Lairport 0.14 or later. An earlier one,
/// such as Lairport Preview 1.0.0, doesn't say that it is such an app. Your server refuses it when
/// its version is below your `minimum_version`. To open your pages in it while you develop, turn the
/// check off in a profile, and set `LAIRPORT_PROFILE=development` in your local `.env`:
///
/// ```toml
/// [profiles.development]
/// app.minimum_version = "0.0.0"
/// ```
///
/// # The desktop app
///
/// The page has no download link for the desktop app, because Lairport doesn't know where you offer
/// it. To show your own download page, check
/// [`native_platform`](crate::NativeRequest::native_platform) and
/// [`native_app_at_least`](crate::NativeRequest::native_app_at_least) in a middleware of your own.
///
/// It reads the user agent, which anyone can send, so it is not authorization.
#[middleware]
pub async fn minimum_version(request: Request, next: Next) -> Response {
    let native = Native::from(&request);
    let settings = laravel::config();
    let config = settings.get::<Manifest>().and_then(Manifest::config);
    let Some(config) = config.filter(|config| too_old(&native, config)) else {
        return next.run(request).await;
    };
    if request.path().starts_with("/.well-known/") {
        return next.run(request).await;
    }

    if request.header("x-inertia").is_some() {
        // Inertia's client answers this with a full page load, whatever the visit's method was.
        return uncached(Response::new("").with_status(409).with_header("x-inertia-location", PATH));
    }
    if request.expects_json() {
        let body = json!({ "message": "Update the app to keep using it.", "code": "app_too_old" });
        return uncached(Json(body).into_response().with_status(426));
    }
    uncached(Html::raw(page(config, &native)).into_response().with_status(426))
}

/// The update page, for every app and browser.
pub(crate) async fn show(app: Inject<App>, request: Request) -> Response {
    uncached(Html::raw(page(&app.0, &Native::from(&request))).into_response())
}

/// The answer depends on the version that asks, and changes once the user has updated.
fn uncached(response: Response) -> Response {
    response.with_headers([(CACHE_CONTROL, "no-store"), (VARY, "User-Agent")])
}

fn too_old(native: &Native, config: &lairport_config::Config) -> bool {
    native.is_app
        && !native.preview
        && config.app.minimum_version.as_deref().is_some_and(|minimum| !native.at_least(minimum))
}

/// Has no script and loads nothing, so that every old version can show it.
fn page(config: &lairport_config::Config, native: &Native) -> String {
    let name = escape(&config.app.name);
    let google_play = format!(
        r#"<a class="button" href="https://play.google.com/store/apps/details?id={}">Open Google Play</a>"#,
        escape(&config.app.id)
    );
    let app_store = match &config.ios.app_store_id {
        Some(id) => {
            format!(r#"<a class="button" href="https://apps.apple.com/app/id{}">Open the App Store</a>"#, escape(id))
        }
        None => format!("<p>On an iPhone or iPad, open the App Store and search for {name}.</p>"),
    };
    let update = match native.platform {
        Some(Platform::Android) => google_play,
        Some(Platform::Ios) => app_store,
        _ if native.is_app => format!("<p>Get the new version where you downloaded {name}.</p>"),
        _ => format!("{google_play}\n{app_store}"),
    };
    let too_old = too_old(native, config);
    let message = if too_old {
        "This version no longer works. Update the app to keep using it."
    } else {
        "Get the newest version of the app."
    };
    let go_on = if native.is_app && !too_old {
        format!("\n<a href=\"{}\">Continue</a>", escape(&config.server.start_path))
    } else {
        String::new()
    };
    document(&format!("Update {}", config.app.name), &format!("<p>{message}</p>\n{update}{go_on}"))
}

/// A page of the provider's own, with this title and this HTML below it.
pub(crate) fn document(title: &str, content: &str) -> String {
    let title = escape(title);
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
{STYLE}
</style>
</head>
<body>
<h1>{title}</h1>
{content}
</body>
</html>
"#
    )
}

/// Escapes text for HTML and for a quoted attribute.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#039;")
}
