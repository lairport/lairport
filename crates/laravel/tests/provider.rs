use lairport::{Native, NativeRequest as _, NativeServiceProvider, Platform};
use laravel::Application;
use laravel::http::Request;
use laravel::testing::prelude::*;
use serde_json::json;

const ANDROID: &str = "Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0 Mobile Safari/537.36 Lairport/1.2.0 (android)";
const DESKTOP: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Lairport/1.2.0 (macos; none; lairport/0.14.0)";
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
                route.get("/camera", async || "Camera").middleware(lairport::phone);
                route.get("/phone-app", async |request: Request| request.is_phone_app().to_string());
                route.get("/at-least", async |request: Request| request.native_app_at_least("1.2.0").to_string());
            });
        })
        .create()
}

fn acme() -> Application {
    app(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app"))
}

/// Whether the app draws a header, and tabs.
fn chrome(native: &Native) -> Option<(bool, bool)> {
    native.chrome.map(|chrome| (chrome.header, chrome.tabs))
}

#[test]
fn platforms_parse_from_the_names_the_app_uses() {
    for (name, platform) in [
        ("ios", Platform::Ios),
        ("android", Platform::Android),
        ("macos", Platform::Macos),
        ("windows", Platform::Windows),
        ("linux", Platform::Linux),
    ] {
        assert_eq!(name.parse::<Platform>().unwrap(), platform);
        assert_eq!(serde_json::to_value(platform).unwrap(), name, "it is the name in JSON too");
    }
    let error = "Android".parse::<Platform>().unwrap_err().to_string();
    assert_eq!(error, "`Android` is not a platform; use `ios`, `android`, `macos`, `windows` or `linux`");
}

#[test]
fn the_user_agent_marker_names_the_app() {
    let android = Native::from_user_agent(ANDROID);
    assert!(android.is_app);
    assert_eq!(android.platform, Some(Platform::Android));
    assert_eq!(android.version.as_deref(), Some("1.2.0"));
    assert_eq!(chrome(&android), None, "apps from before the chrome was reported leave it to the page");
    let ios = Native::from_user_agent("Mozilla/5.0 (iPhone) AppleWebKit/605.1.15 Lairport/2.0.1 (ios; tabs)");
    assert_eq!(ios.platform, Some(Platform::Ios));
    assert_eq!(ios.version.as_deref(), Some("2.0.1"));
    assert_eq!(chrome(&ios), Some((false, true)));
    let both = Native::from_user_agent("Mozilla/5.0 Chrome/131.0 Lairport/1.0.0 (android; header; tabs)");
    assert_eq!(chrome(&both), Some((true, true)));
    let plain = Native::from_user_agent("Mozilla/5.0 Chrome/131.0 Lairport/1.0.0 (android; none)");
    assert_eq!(plain.platform, Some(Platform::Android));
    assert_eq!(chrome(&plain), Some((false, false)));
    let desktop = Native::from_user_agent(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Lairport/1.0.0 (macos; none)",
    );
    assert!(desktop.is_app, "the desktop app is the app too");
    assert_eq!(desktop.platform, Some(Platform::Macos));
    assert!(desktop.platform.unwrap().is_desktop() && !Platform::Ios.is_desktop());
    assert_eq!(chrome(&desktop), Some((false, false)), "the desktop app draws no tabs, so pages keep their own");
    assert_eq!(Native::from_user_agent(BROWSER), Native::default());
    assert_eq!(serde_json::to_value(Native::from_user_agent(ANDROID)).unwrap()["platform"], "android");
}

#[test]
fn the_marker_names_the_lairport_version() {
    let native = Native::from_user_agent("Mozilla/5.0 Lairport/1.2.0 (android; header; tabs; lairport/0.14.0)");
    assert_eq!(native.platform, Some(Platform::Android));
    assert_eq!(native.version.as_deref(), Some("1.2.0"), "the lower-case part is not the marker");
    assert_eq!(native.lairport_version.as_deref(), Some("0.14.0"));
    assert_eq!(chrome(&native), Some((true, true)));

    let plain = Native::from_user_agent("Mozilla/5.0 Lairport/1.2.0 (ios; none; lairport/0.14.0; later/1)");
    assert_eq!(plain.lairport_version.as_deref(), Some("0.14.0"));
    assert_eq!(chrome(&plain), Some((false, false)), "unknown parts are ignored");

    let unreported = Native::from_user_agent("Mozilla/5.0 Lairport/1.2.0 (ios; lairport/0.14.0)");
    assert_eq!(chrome(&unreported), None, "the Lairport version says nothing about the chrome");

    assert_eq!(Native::from_user_agent(ANDROID).lairport_version, None);
    assert_eq!(Native::from_user_agent("Mozilla/5.0 Lairport/1.2.0 (ios; tabs)").lairport_version, None);
}

#[test]
fn versions_compare_by_number() {
    let app = |version: &str| Native::from_user_agent(&format!("Mozilla/5.0 Lairport/{version} (android; none)"));
    assert!(app("1.10.0").at_least("1.9.0"));
    assert!(!app("1.9.0").at_least("1.10.0"));
    assert!(app("1.2.0").at_least("1.2.0"));
    assert!(app("2.0.0").at_least("1.9.9"));
    assert!(app("1.2.0-beta.1").at_least("1.2.0"));
    assert!(app("1.2.0").at_least("1.2.0+45"));
    assert!(!app("abc").at_least("1.0.0"));
    assert!(!app("1.2").at_least("1.0.0"));
    assert!(!app("1.2.0").at_least("abc"));
    assert!(!Native::from_user_agent(BROWSER).at_least("0.0.0"));
}

#[tokio::test]
async fn requests_answer_for_phones_and_versions() {
    let app = acme();
    let ios = "Mozilla/5.0 (iPhone) Lairport/1.1.9 (ios; tabs)";
    for (user_agent, phone, at_least) in
        [(ANDROID, "true", "true"), (ios, "true", "false"), (DESKTOP, "false", "true"), (BROWSER, "false", "false")]
    {
        app.get("/phone-app").header("user-agent", user_agent).await.assert_ok().assert_see(phone);
        app.get("/at-least").header("user-agent", user_agent).await.assert_ok().assert_see(at_least);
    }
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
    app.get("/scan").header("user-agent", DESKTOP).await.assert_ok();
    app.get("/scan").header("user-agent", BROWSER).await.assert_status(404);
}

#[tokio::test]
async fn the_phone_middleware_refuses_the_desktop_app_and_a_browser() {
    let app = acme();
    app.get("/camera").header("user-agent", ANDROID).await.assert_ok().assert_see("Camera");
    app.get("/camera").header("user-agent", DESKTOP).await.assert_status(404);
    app.get("/camera").header("user-agent", BROWSER).await.assert_status(404);
}

#[tokio::test]
async fn an_application_without_an_app_serves_no_native_routes() {
    let app = app(env!("CARGO_MANIFEST_DIR"));
    app.get("/.well-known/lairport/path-configuration.json").await.assert_status(404);
}

#[tokio::test]
#[should_panic(expected = "mobile.toml is now lairport.toml. Run `lairport upgrade` to rename it.")]
async fn an_app_with_only_mobile_toml_names_the_upgrade() {
    let app = Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/legacy"))
        .with_providers(|providers| {
            providers.add(lairport::NativeServiceProvider);
        })
        .create();
    app.get("/.well-known/assetlinks.json").await;
}
