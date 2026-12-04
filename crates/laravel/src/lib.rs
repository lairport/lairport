//! Laravel Rust's side of laravel-rust-mobile.
//!
//! Add the provider in `src/app.rs`, which `laravel-mobile init` does for you:
//!
//! ```ignore
//! Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(laravel_mobile::MobileServiceProvider);
//!     })
//! ```
//!
//! It registers the `mobile:*` commands and, from `mobile.toml`, serves the files the app and
//! the phone's operating system fetch from your server. Pages tell the app from a browser with
//! [`Mobile`] and [`MobileRequest`], and [`mobile`] keeps a route to the app.

mod commands;
mod idempotency;
pub mod push;
mod request;

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{Json, Next, Request, Response, middleware};
use laravel_mobile_config::MobileConfig;
use serde_json::Value;

pub use idempotency::idempotent;
pub use request::{Mobile, MobileRequest, Platform};

/// Registers the `mobile:*` commands and the routes below, which come from `mobile.toml` at the
/// application's base path:
///
/// - `/.well-known/laravel-mobile/path-configuration.json`: the app's tabs and navigation rules,
///   so they can change without an app release.
/// - `/.well-known/assetlinks.json`: lets `deep_links.hosts` links open the Android app, once
///   `deep_links.android_fingerprints` is set.
/// - `/.well-known/apple-app-site-association`: lets `deep_links.hosts` links open the iOS app,
///   once `ios.team_id` is set.
pub struct MobileServiceProvider;

/// The application's `mobile.toml`, or the error that kept it from loading.
struct Manifest(Result<Arc<MobileConfig>, String>);

impl ServiceProvider for MobileServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let path = config.app.base_path.join("mobile.toml");
        let manifest =
            std::fs::read_to_string(path).ok().and_then(|source| MobileConfig::parse(&source, "mobile.toml").ok());
        push::configure(config, env, manifest.as_ref());
    }

    fn register(&self, app: &mut Registrar) {
        commands::register(app.commands());

        let path = app.config().app.base_path.join("mobile.toml");
        // Without mobile.toml there is no app yet; `laravel-mobile init` makes one.
        let Ok(source) = std::fs::read_to_string(&path) else { return };
        let config = MobileConfig::parse(&source, "mobile.toml").map(Arc::new).map_err(|error| {
            format!("mobile.toml is invalid; run `laravel-mobile config validate` to see why: {error}")
        });
        let routes = config.clone().ok();
        app.instance(Manifest(config));

        let Some(config) = routes else { return };
        app.routing().routes(move |route| {
            route.get("/.well-known/laravel-mobile/path-configuration.json", path_configuration);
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

fn config(manifest: &Manifest) -> laravel::Result<&MobileConfig> {
    manifest.0.as_deref().map_err(|error| laravel::Error::msg(error.clone()))
}

/// Route middleware that serves a route only to the app. A browser gets a 404, as if the route
/// did not exist.
///
/// ```ignore
/// route.get("/scan", receipts::scan).middleware(laravel_mobile::mobile);
/// ```
#[middleware]
pub async fn mobile(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.is_mobile_app() {
        return Err(laravel::abort(404));
    }
    Ok(next.run(request).await)
}
