use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lairport::{Native, NativeRequest, NativeServiceProvider, Platform};
use laravel::Application;
use laravel::http::{Json, Request};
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
fn the_marker_says_whether_the_header_takes_a_pages_buttons() {
    let actions = |parts: &str| {
        let native = Native::from_user_agent(&format!("Mozilla/5.0 Lairport/1.2.0 (ios; {parts})"));
        native.chrome.map(|chrome| chrome.actions)
    };
    assert_eq!(actions("header; tabs; actions; lairport/0.14.0"), Some(true));
    assert_eq!(actions("header; tabs; lairport/0.14.0"), Some(false));
    assert_eq!(actions("none; lairport/0.14.0"), Some(false));
}

/// An application's own type, written against 0.13, when the trait had these three methods.
struct Visit(Native);

impl NativeRequest for Visit {
    fn is_native_app(&self) -> bool {
        self.0.is_app
    }

    fn native_platform(&self) -> Option<Platform> {
        self.0.platform
    }

    fn native_app_version(&self) -> Option<String> {
        self.0.version.clone()
    }
}

#[test]
fn a_type_with_the_three_methods_of_0_13_answers_the_newer_ones() {
    for (user_agent, phone, at_least) in [(ANDROID, true, true), (DESKTOP, false, true), (BROWSER, false, false)] {
        let visit = Visit(Native::from_user_agent(user_agent));
        assert_eq!(visit.is_phone_app(), phone, "{user_agent}");
        assert_eq!(visit.native_app_at_least("1.2.0"), at_least, "{user_agent}");
        assert!(!visit.native_app_at_least("1.10.0"), "{user_agent}");
    }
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
async fn a_rule_for_a_newer_app_reaches_only_that_app() {
    let rule = "\n[[rules]]\npatterns = [\"^/receipts\"]\npresentation = \"modal\"\nminimum_version = \"2.0.0\"\n";
    let every_app = "\n[[rules]]\npatterns = [\"^/settings\"]\npull_to_refresh = false\n";
    let manifest = [&ACME.replace("[app]", "[app]\nversion = \"2.0.0\""), every_app, rule].concat();
    let (app, booted, _) = boot(folder("newer-rule", &manifest), &[]).await;
    booted.unwrap();

    let marker = |marker: &str| format!("Mozilla/5.0 (Linux; Android 15) Chrome/131.0 {marker}");
    for (user_agent, gets_rule) in [
        (marker("Lairport/2.0.0 (android; tabs; lairport/0.14.0)"), true),
        (marker("Lairport/2.10.0 (android; tabs; lairport/0.14.0)"), true),
        (marker("Lairport/1.0.0 (android; tabs; lairport/0.14.0)"), false),
        (marker("Lairport/ (android)"), false),
        (BROWSER.to_owned(), false),
    ] {
        let response = app.get(PATH_CONFIGURATION).header("user-agent", &user_agent).await;
        response.assert_ok();
        let json = response.json();
        let has = |pattern: &str| json["rules"].as_array().unwrap().iter().any(|rule| rule["patterns"][0] == pattern);
        assert_eq!(has("^/receipts"), gets_rule, "{user_agent}");
        assert!(has("^/settings"), "a rule without the key is for every app: {user_agent}");
    }
}

#[tokio::test]
async fn the_path_configuration_can_be_read_by_the_offline_page_and_is_not_shared_by_caches() {
    let response = acme().get(PATH_CONFIGURATION).header("user-agent", ANDROID).await;
    response.assert_ok();
    assert_eq!(response.header("vary"), Some("User-Agent"));
    assert_eq!(response.header("cache-control"), Some("private, no-cache"));
    assert_eq!(response.header("access-control-allow-origin"), Some("*"));
}

#[tokio::test]
async fn asset_links_can_leave_out_passkeys() {
    let links = "delegate_permission/common.handle_all_urls";
    let relations =
        async |app: Application| app.get("/.well-known/assetlinks.json").await.json()[0]["relation"].clone();
    assert_eq!(relations(acme()).await, json!([links, "delegate_permission/common.get_login_creds"]));

    let manifest = ACME.replace("[deep_links]", "[deep_links]\ncredentials = false");
    let (app, booted, _) = boot(folder("no-passkeys", &manifest), &[]).await;
    booted.unwrap();
    assert_eq!(relations(app).await, json!([links]));
}

#[tokio::test]
async fn the_oauth_return_page_opens_the_app_with_the_same_query() {
    let app = app(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oauth-app"));
    let response = app.get("/lairport/oauth?code=a%2Fb%20c&state=x-1").header("user-agent", BROWSER).await;
    response
        .assert_ok()
        .assert_header_contains("content-type", "text/html")
        .assert_header("cache-control", "no-store")
        .assert_header("referrer-policy", "no-referrer")
        .assert_header_missing("location")
        .assert_see_html("<h1>Return to Acme</h1>")
        .assert_see_html(r#"href="acme://lairport/oauth?code=a%2Fb%20c&amp;state=x-1">Open the app</a>"#);
    let page = response.text();
    assert!(!page.contains("<script") && !page.contains("http-equiv"), "it never opens the app by itself: {page}");

    // A logout may send people back with no query.
    app.get("/lairport/oauth").await.assert_ok().assert_see_html(r#"href="acme://lairport/oauth">Open the app</a>"#);
}

#[tokio::test]
async fn the_oauth_return_page_escapes_the_query_and_takes_no_target_from_it() {
    let app = app(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oauth-app"));
    // The server refuses an address with a raw `"`, `<` or `>`, so these arrive encoded and must stay so.
    for (query, escaped) in [
        ("code=%22%3E%3Cscript%3E&state='x'", "code=%22%3E%3Cscript%3E&amp;state=&#039;x&#039;"),
        ("redirect=https://evil.com&scheme=evil", "redirect=https://evil.com&amp;scheme=evil"),
    ] {
        let response = app.get(format!("/lairport/oauth?{query}")).await;
        response.assert_ok().assert_see_html(&format!(r#"href="acme://lairport/oauth?{escaped}""#));
        assert_eq!(response.text().matches("href=").count(), 1, "{query}");
    }
}

#[tokio::test]
async fn without_the_oauth_plugin_there_is_no_return_page() {
    acme().get("/lairport/oauth?code=abc&state=xyz").await.assert_status(404);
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

const CHROME: &str = r#"
[header]

[[tabs]]
title = "Home"
path = "/dashboard"
icon = "home"

[[tabs]]
title = "Chat"
path = "/chat"
icon = "chat"

[[tabs]]
title = "Notes"
path = "/my notes"
icon = "edit"

[[rules]]
patterns = ["^/chat", "^/my notes/old$"]
header = false

[[rules]]
patterns = ["^/teams/new$"]
presentation = "modal"

[[rules]]
patterns = ["^/dashboard$"]
header = false
minimum_version = "2.0.0"
"#;
const FULL: &str = "Mozilla/5.0 (iPhone) Lairport/1.2.0 (ios; header; tabs; actions; lairport/0.14.0)";

/// The `chrome` that every page gets, as JSON, from an app with this base path.
async fn page_chrome(app: &Application, path: &str, user_agent: &str) -> serde_json::Value {
    let response = app.get(path).header("user-agent", user_agent).await;
    response.assert_ok();
    response.json()["chrome"].clone()
}

fn pages(folder: PathBuf) -> Application {
    Application::configure()
        .for_testing(folder)
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                let native = async |request: Request| Json(Native::from(&request));
                for path in ["/dashboard", "/chat", "/chat/{id}", "/login", "/teams/new", "/{notes}/old"] {
                    route.get(path, native);
                }
            });
        })
        .create()
}

#[tokio::test]
async fn the_chrome_is_that_of_the_current_page() {
    let app = pages(folder("page-chrome", &[ACME, CHROME].concat()));
    let all = json!({ "header": true, "tabs": true, "actions": true });
    let only_tabs = json!({ "header": false, "tabs": true, "actions": false });
    let no_tabs = json!({ "header": true, "tabs": false, "actions": true });
    for (path, expected) in [
        ("/dashboard", &all),
        ("/chat", &only_tabs),
        ("/chat?room=1", &only_tabs),
        ("/chat/7", &only_tabs),
        ("/%63hat/old", &only_tabs),
        ("/my%20notes/old", &only_tabs),
        // The page is /login, whatever its query names.
        ("/login?next=/chat", &no_tabs),
        // The sheet has its own bar.
        ("/teams/new", &all),
    ] {
        assert_eq!(&page_chrome(&app, path, FULL).await, expected, "{path}");
    }

    // The page adds nothing that the installed app does not have.
    let tabs = "Mozilla/5.0 (iPhone) Lairport/1.2.0 (ios; tabs)";
    assert_eq!(page_chrome(&app, "/teams/new", tabs).await, only_tabs);
    assert_eq!(
        page_chrome(&app, "/dashboard", DESKTOP).await,
        json!({ "header": false, "tabs": false, "actions": false })
    );
    for unreported in [ANDROID, BROWSER] {
        assert_eq!(page_chrome(&app, "/dashboard", unreported).await, json!(null), "{unreported}");
    }
}

#[tokio::test]
async fn a_rule_for_a_newer_app_leaves_an_older_apps_chrome() {
    let app = pages(folder("newer-page-chrome", &[ACME, CHROME].concat()));
    assert_eq!(page_chrome(&app, "/dashboard", FULL).await["header"], true);
    let newer = FULL.replace("1.2.0", "2.0.0");
    let chrome = page_chrome(&app, "/dashboard", &newer).await;
    assert_eq!(chrome, json!({ "header": false, "tabs": true, "actions": false }));
}

#[tokio::test]
async fn an_app_from_before_0_14_never_has_a_rule_with_a_minimum_version() {
    let app = pages(folder("rule-before-0-14", &[ACME, CHROME].concat()));
    let old = "Mozilla/5.0 (Linux; Android 15) Lairport/2.0.0 (android; header; tabs)";
    let chrome = page_chrome(&app, "/dashboard", old).await;
    assert_eq!(chrome, json!({ "header": true, "tabs": true, "actions": false }));
    assert_eq!(page_chrome(&app, "/chat", old).await["header"], false, "it gets the other rules");
}

#[tokio::test]
async fn the_installed_app_keeps_its_header_when_the_file_has_none() {
    let app = pages(folder("no-header", &[ACME, &CHROME.replace("[header]\n", "")].concat()));
    let all = json!({ "header": true, "tabs": true, "actions": true });
    assert_eq!(page_chrome(&app, "/dashboard", FULL).await, all);
    let only_tabs = json!({ "header": false, "tabs": true, "actions": false });
    assert_eq!(page_chrome(&app, "/chat", FULL).await, only_tabs, "a rule still hides it");
    let tabs = "Mozilla/5.0 (iPhone) Lairport/1.2.0 (ios; tabs; lairport/0.14.0)";
    assert_eq!(page_chrome(&app, "/dashboard", tabs).await, only_tabs);
}

#[tokio::test]
async fn without_a_file_the_marker_decides_the_chrome() {
    let app = pages(empty_folder("no-file-chrome"));
    let all = json!({ "header": true, "tabs": true, "actions": true });
    assert_eq!(page_chrome(&app, "/login", FULL).await, all);

    // An application may read the marker without the provider.
    let app = Application::configure()
        .for_testing(empty_folder("no-provider-chrome"))
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/login", async |request: Request| Json(Native::from(&request)));
            });
        })
        .create();
    assert_eq!(page_chrome(&app, "/login", FULL).await, all);
}

/// A folder with this `lairport.toml`, for an app's base path.
fn folder(name: &str, manifest: &str) -> PathBuf {
    let folder = empty_folder(name);
    std::fs::write(folder.join("lairport.toml"), manifest).unwrap();
    folder
}

fn empty_folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("provider").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Keeps what the application logs, for a test to read.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// An app in `folder`, whether it booted, and what it logged at boot.
async fn boot(folder: PathBuf, envs: &[(&str, &str)]) -> (Application, Result<(), String>, String) {
    let log = Log::default();
    let writer = log.clone();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish(),
    );
    let app = Application::configure()
        .for_testing(folder)
        .with_envs(envs.iter().copied())
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/", async || "Home");
            });
        })
        .create();
    let booted = app.boot().await.map_err(|error| format!("{error:#}"));
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    (app, booted, log)
}

const PRODUCTION: (&str, &str) = ("APP_ENV", "production");
const PATH_CONFIGURATION: &str = "/.well-known/lairport/path-configuration.json";
const ACME: &str = include_str!("app/lairport.toml");

/// The website works, and the app's routes are not there.
async fn assert_serves_only_the_website(app: &Application) {
    app.get("/").await.assert_ok().assert_see("Home");
    for path in [PATH_CONFIGURATION, "/.well-known/assetlinks.json", "/.well-known/apple-app-site-association"] {
        app.get(path).await.assert_status(404);
    }
}

#[tokio::test]
async fn an_unknown_key_does_not_stop_the_server() {
    let manifest = ACME.replace("[ios]", "[ios]\nnew_key = true");
    let (app, booted, log) = boot(folder("unknown-key", &manifest), &[]).await;

    booted.unwrap();
    app.get(PATH_CONFIGURATION).await.assert_ok();
    app.get("/.well-known/apple-app-site-association").await.assert_ok();
    let warning = "lairport.toml has a key this lairport-laravel does not know: `ios.new_key`. Run `lairport upgrade` \
                   to use the version that does.";
    assert_eq!(log.matches(warning).count(), 1, "{log}");
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("WARN") && log.contains("line=9"), "{log}");
}

#[tokio::test]
async fn a_new_icon_name_does_not_stop_the_server() {
    let tab =
        |title: &str, icon: &str| format!("\n[[tabs]]\ntitle = \"{title}\"\npath = \"/{title}\"\nicon = \"{icon}\"\n");
    let manifest = [ACME, &tab("a", "home"), &tab("b", "hologram"), &tab("c", "settings")].concat();
    let (app, booted, log) = boot(folder("new-icon", &manifest), &[PRODUCTION]).await;

    booted.unwrap();
    app.get(PATH_CONFIGURATION).await.assert_ok();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("WARN") && log.contains("so it is left out: `tabs[1].icon`."), "{log}");
    assert!(log.contains("hologram"), "{log}");
}

#[tokio::test]
async fn a_broken_file_does_not_stop_production() {
    let manifest = ACME.replace("https://acme.com", "acme");
    let (app, booted, log) = boot(folder("broken-in-production", &manifest), &[PRODUCTION]).await;

    booted.unwrap();
    assert_serves_only_the_website(&app).await;
    assert_eq!(log.lines().count(), 1, "{log}");
    let error = "lairport.toml is invalid, so the app's links and rules are not served, and minimum_version is off. \
                 Run `lairport config check` to see why: line 6: ";
    assert!(log.contains("ERROR") && log.contains(error), "{log}");
}

#[tokio::test]
async fn a_broken_file_stops_a_local_server() {
    for (name, manifest) in [("bad-value", ACME.replace("https://acme.com", "acme")), ("bad-syntax", "[app".into())] {
        let (_, booted, _) = boot(folder(name, &manifest), &[("APP_ENV", "local")]).await;
        let error = booted.unwrap_err();
        assert!(error.contains("lairport.toml is invalid. Run `lairport config check` to see why: line "), "{error}");
    }
}

#[tokio::test]
async fn an_unreadable_file_is_an_error() {
    let folder = empty_folder("unreadable");
    let path = folder.join("lairport.toml");
    std::fs::create_dir(&path).unwrap();
    let problem = format!("{} could not be read", path.display());

    let (_, booted, _) = boot(folder.clone(), &[]).await;
    let error = booted.unwrap_err();
    assert!(error.contains(&problem), "{error}");

    let (app, booted, log) = boot(folder, &[PRODUCTION]).await;
    booted.unwrap();
    assert_serves_only_the_website(&app).await;
    assert!(log.contains("ERROR") && log.contains(&problem), "{log}");
}

#[tokio::test]
async fn a_missing_file_in_production_is_logged() {
    let folder = empty_folder("missing");
    let (app, booted, log) = boot(folder.clone(), &[PRODUCTION]).await;
    booted.unwrap();
    assert_serves_only_the_website(&app).await;
    let warning = format!("There is no lairport.toml in {}, so the app's links", folder.display());
    assert!(log.contains("WARN") && log.contains(&warning), "{log}");

    // A deployed server's base path is `.`, which doesn't say where to put the file.
    let (_, booted, log) = boot(".".into(), &[PRODUCTION]).await;
    booted.unwrap();
    let warning = concat!("There is no lairport.toml in ", env!("CARGO_MANIFEST_DIR"), ", so the app's links");
    assert!(log.contains(warning), "{log}");

    // Elsewhere `lairport init` may not have run yet.
    let (_, booted, log) = boot(folder, &[]).await;
    booted.unwrap();
    assert_eq!(log, "");
}

#[tokio::test]
async fn lairport_profile_serves_the_staging_app_id() {
    let manifest = format!("{ACME}\n[profiles.staging]\napp.id = \"com.acme.staging\"\n");
    let folder = folder("profiles", &manifest);
    // A built-in profile without a table is the file as it is.
    for (profile, id) in [
        ("staging", "com.acme.staging"),
        ("", "com.acme.app"),
        ("production", "com.acme.app"),
        ("development", "com.acme.app"),
    ] {
        let (app, booted, log) = boot(folder.clone(), &[("LAIRPORT_PROFILE", profile)]).await;
        booted.unwrap();
        assert_eq!(log, "", "{profile}");
        let android = app.get("/.well-known/assetlinks.json").await;
        assert_eq!(android.json()[0]["target"]["package_name"], id, "{profile}");
        let apple = app.get("/.well-known/apple-app-site-association").await;
        assert_eq!(apple.json()["applinks"]["details"][0]["appIDs"][0], format!("ABCDE12345.{id}"), "{profile}");
    }

    let unknown = "`LAIRPORT_PROFILE` is `qa`, which is not a profile in lairport.toml";
    let (_, booted, _) = boot(folder.clone(), &[("LAIRPORT_PROFILE", "qa")]).await;
    let error = booted.unwrap_err();
    assert!(error.contains(unknown) && error.contains("this file defines staging"), "{error}");

    let (app, booted, log) = boot(folder, &[PRODUCTION, ("LAIRPORT_PROFILE", "qa")]).await;
    booted.unwrap();
    assert_serves_only_the_website(&app).await;
    assert!(log.contains("ERROR") && log.contains(unknown), "{log}");
}

#[tokio::test]
async fn a_production_table_changes_the_app_only_when_named() {
    let manifest = format!("{ACME}\n[profiles.production]\napp.id = \"com.acme.live\"\n");
    let folder = folder("production-table", &manifest);
    for (profile, id) in [("", "com.acme.app"), ("production", "com.acme.live")] {
        let (app, booted, _) = boot(folder.clone(), &[("LAIRPORT_PROFILE", profile)]).await;
        booted.unwrap();
        let android = app.get("/.well-known/assetlinks.json").await;
        assert_eq!(android.json()[0]["target"]["package_name"], id);
    }
}

#[tokio::test]
async fn only_mobile_toml_in_production_names_the_upgrade_in_the_log() {
    let legacy = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/legacy").into();
    let (app, booted, log) = boot(legacy, &[PRODUCTION]).await;
    booted.unwrap();
    assert_serves_only_the_website(&app).await;
    assert!(log.contains("ERROR") && log.contains("mobile.toml is now lairport.toml, so the app's links"), "{log}");
    assert!(log.contains("Run `lairport upgrade` to rename it."), "{log}");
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
