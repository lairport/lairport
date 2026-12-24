//! Laravel Rust's side of lairport.
//!
//! Add the provider in `src/app.rs`, which `lairport init` does for you:
//!
//! ```no_run
//! # use laravel::Application;
//! # fn configure() -> laravel::foundation::ApplicationBuilder {
//! Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(lairport::NativeServiceProvider);
//!     })
//! # }
//! ```
//!
//! It registers the `lairport:*` commands and, from `lairport.toml`, serves the files the app and
//! the operating system fetch from your server. Pages tell the app from a browser with
//! [`Native`] and [`NativeRequest`]. [`native`] keeps a route to the app, and [`phone`] to the app
//! on a phone. [`minimum_version`] turns away versions of the app that are too old.

mod commands;
mod csp;
mod idempotency;
mod manifest;
#[cfg(feature = "oauth")]
pub mod oauth;
#[cfg(feature = "push")]
pub mod push;
mod request;
mod update;

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, CACHE_CONTROL, REFERRER_POLICY, VARY};
use laravel::http::{IntoResponse as _, Json, Next, Request, Response, middleware};
use laravel::view::Html;
use serde_json::Value;

use manifest::Manifest;

pub use csp::content_security_policy;
pub use idempotency::idempotent;
pub use request::{Chrome, Native, NativeRequest, Platform};
pub use update::minimum_version;

/// Registers the `lairport:*` commands and the routes below, which come from `lairport.toml` at
/// the application's base path:
///
/// - `/.well-known/lairport/path-configuration.json`: the app's navigation rules. The app asks for
///   them when it opens, so deploying a change to `[[rules]]` changes installed apps too. A rule
///   with a `minimum_version` reaches only the apps that have that version.
/// - `/.well-known/lairport/update`: a page that asks the user to update the app, with a link to its
///   store. [`minimum_version`] sends old versions there, and your own pages may link to it.
/// - `/.well-known/assetlinks.json`: lets `deep_links.hosts` links open the Android app, once
///   `deep_links.android_fingerprints` is set.
/// - `/.well-known/apple-app-site-association`: lets `deep_links.hosts` links open the iOS app,
///   once `ios.team_id` is set.
/// - `/lairport/oauth`: where an OAuth provider sends people back to with
///   `native.oauth.redirectUri({ https: true })`, once the `oauth` plugin is on. The app takes this
///   address itself. A browser that keeps it shows a page with a link that opens the app.
///
/// `[[tabs]]`, `[[menu]]` and `[header]` are part of the app, so a change to them needs a new build.
/// Installed apps keep their old tabs until then. When you move or remove a tab, keep its old
/// path showing the page. A redirect to the new path hides the tab bar in those apps.
///
/// Set `LAIRPORT_PROFILE` in a staging server's `.env` to answer for the app that a
/// `[profiles]` table makes, such as `LAIRPORT_PROFILE=staging`. Without it, the server reads
/// `lairport.toml` as it is.
///
/// A key or value that this version doesn't know is left out, with a warning in the log. A file the
/// server can't use stops the application from booting, except in production: there the log says
/// why, the routes are not served, and the rest of your application runs.
pub struct NativeServiceProvider;

/// The `lairport.toml` that the routes answer from.
struct App(Arc<lairport_config::Config>);

impl ServiceProvider for NativeServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let manifest = Manifest::read(&config.app.base_path, env);
        #[cfg(feature = "push")]
        push::configure(config, env, manifest.config().map(Arc::as_ref));
        config.set(manifest);
    }

    fn register(&self, app: &mut Registrar) {
        commands::register(app.commands());

        let Some(config) = app.config().section::<Manifest>().config().cloned() else { return };
        app.instance(App(Arc::clone(&config)));
        app.routing().routes(move |route| {
            route.get("/.well-known/lairport/path-configuration.json", path_configuration);
            route.get(update::PATH, update::show);
            if config.asset_links().is_some() {
                route.get("/.well-known/assetlinks.json", asset_links);
            }
            if config.apple_app_site_association().is_some() {
                route.get("/.well-known/apple-app-site-association", apple_app_site_association);
            }
            if config.plugins.oauth {
                route.get("/lairport/oauth", oauth_return);
            }
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        config.section::<Manifest>().check(config.app.env.is_production())
    }
}

/// The rules for the version of the app that asks. A page the app shows from another origin, such as
/// its offline page, may read them too, to see that the server is back.
async fn path_configuration(app: Inject<App>, request: Request) -> Response {
    let version = Native::from(&request).version;
    Json(app.0.path_configuration_for(version.as_deref())).with_headers([
        (VARY, "User-Agent"),
        // Many CDNs ignore `Vary`, and would give one version's rules to another.
        (CACHE_CONTROL, "private, no-cache"),
        (ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
    ])
}

async fn asset_links(app: Inject<App>) -> Json<Value> {
    Json(app.0.asset_links().unwrap_or_default())
}

async fn apple_app_site_association(app: Inject<App>) -> Json<Value> {
    Json(app.0.apple_app_site_association().unwrap_or_default())
}

/// The end of a sign-in or a sign-out in a browser that didn't give the address to the app. The
/// user opens the app, because browsers block a redirect to an app that nobody tapped.
async fn oauth_return(app: Inject<App>, request: Request) -> laravel::Result<Response> {
    // `lairport.toml` can't turn the plugin on without a scheme.
    let scheme = app.0.deep_links.schemes.first().ok_or_else(|| laravel::abort(404))?;
    let query = request.uri().query().map(|query| format!("?{query}")).unwrap_or_default();
    let link = update::escape(&format!("{scheme}://lairport/oauth{query}"));
    let page = update::document(
        &format!("Return to {}", app.0.app.name),
        &format!("<p>Open the app to finish.</p>\n<a class=\"button\" href=\"{link}\">Open the app</a>"),
    );
    // The address holds the sign-in code.
    Ok(Html::raw(page).into_response().with_headers([(CACHE_CONTROL, "no-store"), (REFERRER_POLICY, "no-referrer")]))
}

/// Route middleware that serves a route only to the app, on a phone or a desktop. A browser gets a
/// 404, as if the route did not exist. Use [`phone`] for a route that needs a phone.
///
/// It reads the user agent, which anyone can send. It shapes the interface and is not authorization,
/// so protect a page's data with `Authenticate` and your policies too:
///
/// ```no_run
/// use laravel::auth::Authenticate;
/// # use laravel::routing::Router;
/// # mod downloads { pub async fn index() -> &'static str { "" } }
///
/// # fn routes(route: &mut Router) {
/// route.get("/downloads", downloads::index).middleware(Authenticate).middleware(lairport::native);
/// # }
/// ```
#[middleware]
pub async fn native(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.is_native_app() {
        return Err(laravel::abort(404));
    }
    Ok(next.run(request).await)
}

/// Route middleware that serves a route only to the app on iOS and Android, such as a page that
/// scans with the camera. A browser and the desktop app get a 404, as if the route did not exist.
///
/// Like [`native`], it reads the user agent, which anyone can send. It shapes the interface and is
/// not authorization:
///
/// ```no_run
/// use laravel::auth::Authenticate;
/// # use laravel::routing::Router;
/// # mod receipts { pub async fn scan() -> &'static str { "" } }
///
/// # fn routes(route: &mut Router) {
/// route.get("/scan", receipts::scan).middleware(Authenticate).middleware(lairport::phone);
/// # }
/// ```
#[middleware]
pub async fn phone(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.is_phone_app() {
        return Err(laravel::abort(404));
    }
    Ok(next.run(request).await)
}
