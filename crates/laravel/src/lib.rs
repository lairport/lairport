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
//! on a phone.

mod commands;
mod csp;
mod idempotency;
#[cfg(feature = "oauth")]
pub mod oauth;
#[cfg(feature = "push")]
pub mod push;
mod request;

use std::path::Path;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{Json, Next, Request, Response, middleware};
use serde_json::Value;

pub use csp::content_security_policy;
pub use idempotency::idempotent;
pub use request::{Chrome, Native, NativeRequest, Platform};

/// Registers the `lairport:*` commands and the routes below, which come from `lairport.toml` at
/// the application's base path:
///
/// - `/.well-known/lairport/path-configuration.json`: the app's tabs and navigation rules,
///   so they can change without an app release.
/// - `/.well-known/assetlinks.json`: lets `deep_links.hosts` links open the Android app, once
///   `deep_links.android_fingerprints` is set.
/// - `/.well-known/apple-app-site-association`: lets `deep_links.hosts` links open the iOS app,
///   once `ios.team_id` is set.
pub struct NativeServiceProvider;

/// The application's `lairport.toml`, or the error that kept it from loading.
#[derive(Clone)]
struct Manifest(Result<Arc<lairport_config::Config>, String>);

#[derive(Clone)]
struct ConfigState(Option<Manifest>);

/// The application's `lairport.toml`. `None` before `lairport init`.
fn manifest_source(base_path: &Path) -> Option<String> {
    std::fs::read_to_string(base_path.join(lairport_config::FILE_NAME)).ok()
}

impl ServiceProvider for NativeServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let base_path = &config.app.base_path;
        let name = lairport_config::FILE_NAME;
        let parsed = match manifest_source(base_path) {
            Some(source) => Some(
                lairport_config::Config::parse(&source, name)
                    .map(Arc::new)
                    .map_err(|error| format!("{name} is invalid; run `lairport config check` to see why: {error}")),
            ),
            // An app from before Lairport 0.5 has only mobile.toml, which the server no longer reads.
            None if base_path.join("mobile.toml").exists() => {
                Some(Err("mobile.toml is now lairport.toml. Run `lairport upgrade` to rename it.".to_owned()))
            }
            None => None,
        };
        #[cfg(feature = "push")]
        {
            let ok = parsed.as_ref().and_then(|res| res.as_ref().ok()).map(Arc::as_ref);
            push::configure(config, env, ok);
        }
        #[cfg(not(feature = "push"))]
        let _ = env;
        config.set(ConfigState(parsed.map(Manifest)));
    }

    fn register(&self, app: &mut Registrar) {
        commands::register(app.commands());

        let Some(manifest) = app.config().section::<ConfigState>().0.clone() else {
            return;
        };
        let routes = manifest.0.clone().ok();
        app.instance(manifest);

        let Some(config) = routes else { return };
        app.routing().routes(move |route| {
            route.get("/.well-known/lairport/path-configuration.json", path_configuration);
            if config.asset_links().is_some() {
                route.get("/.well-known/assetlinks.json", asset_links);
            }
            if config.apple_app_site_association().is_some() {
                route.get("/.well-known/apple-app-site-association", apple_app_site_association);
            }
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        match app.resolve::<Manifest>().await {
            Ok(manifest) => manifest.0.as_ref().map(|_| ()).map_err(|error| laravel::Error::msg(error.clone())),
            Err(_) => Ok(()),
        }
    }
}

async fn path_configuration(manifest: Inject<Manifest>) -> laravel::Result<Json<Value>> {
    Ok(Json(config(&manifest)?.path_configuration()))
}

async fn asset_links(manifest: Inject<Manifest>) -> laravel::Result<Json<Value>> {
    Ok(Json(config(&manifest)?.asset_links().unwrap_or_default()))
}

async fn apple_app_site_association(manifest: Inject<Manifest>) -> laravel::Result<Json<Value>> {
    Ok(Json(config(&manifest)?.apple_app_site_association().unwrap_or_default()))
}

fn config(manifest: &Manifest) -> laravel::Result<&lairport_config::Config> {
    manifest.0.as_deref().map_err(|error| laravel::Error::msg(error.clone()))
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
