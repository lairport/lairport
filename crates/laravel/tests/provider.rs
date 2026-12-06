use lairport::{Chrome, Native, NativeServiceProvider, Platform};
use laravel::Application;
use laravel::testing::prelude::*;
use serde_json::json;

const ANDROID: &str = "Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0 Mobile Safari/537.36 Lairport/1.2.0 (android)";
const BROWSER: &str =
    "Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36";

fn app(base_path: &str) -> Application {
    Application::configure()
        .for_testing(base_path)
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/scan", async || "Scanner").middleware(lairport::native);
            });
        })
        .create()
}

fn acme() -> Application {
    app(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app"))
}

#[test]
fn the_user_agent_marker_names_the_app() {
    assert_eq!(
        Native::from_user_agent(ANDROID),
        Native { is_app: true, platform: Some(Platform::Android), version: Some("1.2.0".into()), chrome: None },
        "apps from before the chrome was reported leave it to the page"
    );
    let ios = Native::from_user_agent("Mozilla/5.0 (iPhone) AppleWebKit/605.1.15 Lairport/2.0.1 (ios; tabs)");
    assert_eq!(ios.platform, Some(Platform::Ios));
    assert_eq!(ios.version.as_deref(), Some("2.0.1"));
    assert_eq!(ios.chrome, Some(Chrome { header: false, tabs: true }));
    let both = Native::from_user_agent("Mozilla/5.0 Chrome/131.0 Lairport/1.0.0 (android; header; tabs)");
    assert_eq!(both.chrome, Some(Chrome { header: true, tabs: true }));
    let plain = Native::from_user_agent("Mozilla/5.0 Chrome/131.0 Lairport/1.0.0 (android; none)");
    assert_eq!(plain.platform, Some(Platform::Android));
    assert_eq!(plain.chrome, Some(Chrome::default()));
    let desktop = Native::from_user_agent(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Lairport/1.0.0 (macos; none)",
    );
    assert!(desktop.is_app, "the desktop app is the app too");
    assert_eq!(desktop.platform, Some(Platform::Macos));
    assert!(desktop.platform.unwrap().is_desktop() && !Platform::Ios.is_desktop());
    assert_eq!(desktop.chrome, Some(Chrome::default()), "the desktop app draws no tabs, so pages keep their own");
    assert_eq!(Native::from_user_agent(BROWSER), Native::default());
    assert_eq!(serde_json::to_value(Native::from_user_agent(ANDROID)).unwrap()["platform"], "android");
}

#[tokio::test]
async fn serves_the_path_configuration_and_well_known_files() {
    let app = acme();
    app.get("/.well-known/lairport/path-configuration.json")
        .await
        .assert_ok()
        .assert_json(json!({ "settings": { "start_path": "/", "allowed_hosts": ["acme.com"] } }));
    let links = app.get("/.well-known/assetlinks.json").await;
    links.assert_ok();
    assert_eq!(links.json()[0]["target"]["package_name"], "com.acme.app");
    app.get("/.well-known/apple-app-site-association")
        .await
        .assert_ok()
        .assert_json(json!({ "applinks": { "details": [{ "appIDs": ["ABCDE12345.com.acme.app"] }] } }));
}

#[tokio::test]
async fn the_native_middleware_serves_only_the_app() {
    let app = acme();
    app.get("/scan").header("user-agent", ANDROID).await.assert_ok().assert_see("Scanner");
    app.get("/scan").header("user-agent", BROWSER).await.assert_status(404);
}

#[tokio::test]
async fn an_application_without_an_app_serves_no_native_routes() {
    let app = app(env!("CARGO_MANIFEST_DIR"));
    app.get("/.well-known/lairport/path-configuration.json").await.assert_status(404);
}

#[tokio::test]
#[allow(deprecated)]
async fn apps_from_before_the_rename_keep_working() {
    let app = Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/legacy"))
        .with_providers(|providers| {
            providers.add(lairport::MobileServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/scan", async || "Scanner").middleware(lairport::mobile);
            });
        })
        .create();
    app.get("/.well-known/assetlinks.json").await.assert_ok();
    app.get("/scan").header("user-agent", ANDROID).await.assert_ok();
    app.get("/scan").header("user-agent", BROWSER).await.assert_status(404);
}
