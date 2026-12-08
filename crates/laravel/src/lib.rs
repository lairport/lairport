//! Laravel Rust's side of lairport.
//!
//! Add the provider in `src/app.rs`, which `lairport init` does for you:
//!
//! ```ignore
//! Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(lairport::NativeServiceProvider);
//!     })
//! ```
//!
//! It registers the `lairport:*` commands and, from `lairport.toml`, serves the files the app and
//! the operating system fetch from your server. Pages tell the app from a browser with
//! [`Native`] and [`NativeRequest`], and [`native`] keeps a route to the app.

mod commands;
mod idempotency;
pub mod push;
mod request;

use std::path::Path;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{Json, Next, Request, Response, middleware};
use serde_json::Value;

pub use idempotency::idempotent;
#[allow(deprecated)]
pub use request::{Chrome, Mobile, MobileRequest, Native, NativeRequest, Platform};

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

#[deprecated(since = "0.3.0", note = "renamed to `lairport::NativeServiceProvider`; run `lairport upgrade`")]
#[allow(non_upper_case_globals)]
pub const MobileServiceProvider: NativeServiceProvider = NativeServiceProvider;

/// The application's `lairport.toml`, or the error that kept it from loading.
struct Manifest(Result<Arc<lairport_config::Config>, String>);

/// The application's config file and its name: `lairport.toml`, or `mobile.toml` from before
/// Lairport 0.5. `None` before `lairport init`.
fn manifest_source(base_path: &Path) -> Option<(String, &'static str)> {
    [lairport_config::FILE_NAME, lairport_config::LEGACY_FILE_NAME]
        .into_iter()
        .find_map(|name| std::fs::read_to_string(base_path.join(name)).ok().map(|source| (source, name)))
}

impl ServiceProvider for NativeServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let manifest = manifest_source(&config.app.base_path)
            .and_then(|(source, name)| lairport_config::Config::parse(&source, name).ok());
        push::configure(config, env, manifest.as_ref());
    }

    fn register(&self, app: &mut Registrar) {
        commands::register(app.commands());

        // Without a config file there is no app yet; `lairport init` makes one.
        let Some((source, name)) = manifest_source(&app.config().app.base_path) else { return };
        if name == lairport_config::LEGACY_FILE_NAME {
            eprintln!(
                "mobile.toml is now lairport.toml. Run `lairport upgrade` to rename it; a later release stops reading mobile.toml."
            );
        }
        let config = lairport_config::Config::parse(&source, name)
            .map(Arc::new)
            .map_err(|error| format!("{name} is invalid; run `lairport config check` to see why: {error}"));
        let routes = config.clone().ok();
        app.instance(Manifest(config));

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

/// Route middleware that serves a route only to the app. A browser gets a 404, as if the route
/// did not exist.
///
/// ```ignore
/// route.get("/scan", receipts::scan).middleware(lairport::native);
/// ```
#[middleware]
pub async fn native(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.is_native_app() {
        return Err(laravel::abort(404));
    }
    Ok(next.run(request).await)
}

#[deprecated(since = "0.3.0", note = "renamed to `lairport::native`; run `lairport upgrade`")]
#[allow(non_upper_case_globals)]
pub const mobile: native = native;
