use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lairport::NativeServiceProvider;
use laravel::Application;
use laravel::config::session::Driver;
use laravel::http::Redirect;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::json;

const UPDATE: &str = "/.well-known/lairport/update";
const BROWSER: &str = "Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 Chrome/131.0 Mobile Safari/537.36";
const GOOGLE_PLAY: &str = r#"href="https://play.google.com/store/apps/details?id=com.acme.app""#;
const APP_STORE: &str = r#"href="https://apps.apple.com/app/id123456789""#;
const CONTINUE: &str = r#"<a href="/home?from=update&amp;tab=1">Continue</a>"#;

const MANIFEST: &str = r#"
[app]
name = "Acme"
id = "com.acme.app"
version = "2.0.0"
minimum_version = "1.10.0"

[server]
url = "https://acme.com"
start_path = "/home?from=update&tab=1"

[ios]
app_store_id = "123456789"
"#;

/// The user agent of a version of the app.
fn version(version: &str, platform: &str) -> String {
    format!("Mozilla/5.0 AppleWebKit/537.36 Lairport/{version} ({platform}; none; lairport/0.14.0)")
}

fn folder(name: &str, manifest: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("update").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("lairport.toml"), manifest).unwrap();
    folder
}

fn app(name: &str, manifest: &str) -> Application {
    Application::configure()
        .for_testing(folder(name, manifest))
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.middleware(lairport::minimum_version).group(|route| {
                    route.get("/receipts", async || "Receipts");
                    route.post("/receipts", async || "Saved");
                });
            });
        })
        .create()
}

fn from(request: TestRequest, user_agent: &str) -> TestRequest {
    request.header("user-agent", user_agent)
}

fn assert_uncached(response: &TestResponse) {
    response.assert_header("cache-control", "no-store").assert_header("vary", "User-Agent");
}

#[tokio::test]
async fn versions_below_the_minimum_are_refused() {
    let app = app("minimum", MANIFEST);
    for (user_agent, status) in [
        (version("1.9.0", "android"), 426),
        (version("1.9.0", "ios"), 426),
        (version("1.9.0", "macos"), 426),
        (version("abc", "android"), 426),
        (version("", "android"), 426),
        (version("1.10.0", "android"), 200),
        (version("2.0.0", "windows"), 200),
        (BROWSER.to_owned(), 200),
    ] {
        let response = from(app.get("/receipts"), &user_agent).await;
        assert_eq!(response.status().as_u16(), status, "{user_agent}");
    }
}

#[tokio::test]
async fn every_version_passes_without_a_minimum() {
    let app = app("no-minimum", &MANIFEST.replace("minimum_version = \"1.10.0\"\n", ""));
    from(app.get("/receipts"), &version("0.1.0", "android")).await.assert_ok().assert_see("Receipts");
    from(app.get(UPDATE), &version("0.1.0", "android")).await.assert_ok().assert_see_html(CONTINUE);
}

#[tokio::test]
async fn every_version_passes_when_production_cannot_read_the_file() {
    let app = Application::configure()
        .for_testing(folder("broken", "[app"))
        .with_envs([("APP_ENV", "production")])
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/receipts", async || "Receipts").middleware(lairport::minimum_version);
            });
        })
        .create();
    from(app.get("/receipts"), &version("0.1.0", "android")).await.assert_ok().assert_see("Receipts");
}

#[tokio::test]
async fn everyone_passes_without_the_provider() {
    let app = Application::configure()
        .for_testing(folder("no-provider", MANIFEST))
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/receipts", async || "Receipts").middleware(lairport::minimum_version);
            });
        })
        .create();
    for user_agent in [&version("1.9.0", "android"), BROWSER] {
        from(app.get("/receipts"), user_agent).await.assert_ok().assert_see("Receipts");
    }
}

#[tokio::test]
async fn a_profile_can_turn_the_minimum_off() {
    let profile = "\n[profiles.development]\napp.minimum_version = \"0.0.0\"\n";
    let folder = folder("profile", &[MANIFEST, profile].concat());
    for (envs, status) in [(vec![], 426), (vec![("LAIRPORT_PROFILE", "development")], 200)] {
        let app = Application::configure()
            .for_testing(folder.clone())
            .with_envs(envs)
            .with_providers(|providers| {
                providers.add(NativeServiceProvider);
            })
            .with_routing(|routing, _| {
                routing.routes(|route| {
                    route.get("/receipts", async || "Receipts").middleware(lairport::minimum_version);
                });
            })
            .create();
        from(app.get("/receipts"), &version("1.0.0", "android")).await.assert_status(status);
    }
}

/// The marker comes from `lairport-config`, which writes it into the app.
#[tokio::test]
async fn an_app_that_opens_any_server_passes_with_its_own_version() {
    let app = app("preview", MANIFEST);
    let manifest = MANIFEST.replace("version = \"2.0.0\"\nminimum_version = \"1.10.0\"", "version = \"1.0.1\"");
    let picks_server = manifest.replace("[server]", "[server]\npreview = true");
    for (manifest, status) in [(picks_server, 200), (manifest, 426)] {
        let config = lairport_config::Config::parse(&manifest, "lairport.toml").unwrap();
        for platform in ["android", "ios", "macos"] {
            let user_agent = format!("Mozilla/5.0 AppleWebKit/537.36 {}", config.user_agent_marker(platform));
            from(app.get("/receipts"), &user_agent).await.assert_status(status);
            let page = from(app.get(UPDATE), &user_agent).await.assert_ok().text();
            assert_eq!(page.contains(CONTINUE), status == 200, "{user_agent}");
        }
    }
}

#[tokio::test]
async fn an_old_app_gets_the_update_page_in_place_of_a_page() {
    let app = app("page", MANIFEST);
    for request in [app.get("/receipts"), app.post("/receipts")] {
        let response = from(request, &version("1.9.0", "android")).header("accept", "text/html,*/*;q=0.8").await;
        response
            .assert_status(426)
            .assert_header_contains("content-type", "text/html")
            .assert_see_html("<h1>Update Acme</h1>")
            .assert_see_html(GOOGLE_PLAY);
        assert_uncached(&response);
    }
}

#[tokio::test]
async fn an_inertia_visit_from_an_old_app_opens_the_update_page() {
    let app = app("inertia", MANIFEST);
    for request in [app.get("/receipts"), app.post("/receipts")] {
        let response = from(request, &version("1.9.0", "android"))
            .header("x-inertia", "true")
            .header("x-requested-with", "XMLHttpRequest")
            .header("accept", "text/html, application/xhtml+xml")
            .await;
        response.assert_status(409).assert_header("x-inertia-location", UPDATE);
        assert_uncached(&response);
    }
}

#[tokio::test]
async fn other_json_from_an_old_app_gets_a_code() {
    let app = app("json", MANIFEST);
    for request in [app.get("/receipts"), app.post("/receipts")] {
        let response = from(request, &version("1.9.0", "ios")).header("accept", "application/json").await;
        response
            .assert_status(426)
            .assert_exact_json(json!({ "message": "Update the app to keep using it.", "code": "app_too_old" }));
        assert_uncached(&response);
    }
}

#[tokio::test]
async fn the_update_page_links_to_the_store_of_each_platform() {
    let app = app("stores", MANIFEST);
    for (user_agent, google_play, app_store) in [
        (version("1.9.0", "android"), true, false),
        (version("1.9.0", "ios"), false, true),
        (version("1.9.0", "linux"), false, false),
        (BROWSER.to_owned(), true, true),
    ] {
        let response = from(app.get(UPDATE), &user_agent).await;
        response.assert_ok();
        assert_uncached(&response);
        let page = response.text();
        assert_eq!(page.contains(GOOGLE_PLAY), google_play, "{user_agent}");
        assert_eq!(page.contains(APP_STORE), app_store, "{user_agent}");
        assert_eq!(page.contains("where you downloaded Acme"), !google_play && !app_store, "{user_agent}");
        assert!(!page.contains("<script"), "{page}");
    }
}

#[tokio::test]
async fn without_an_app_store_id_the_page_says_where_to_update() {
    let app = app("no-app-store-id", &MANIFEST.replace("app_store_id = \"123456789\"\n", ""));
    let search = "open the App Store and search for Acme.";
    from(app.get(UPDATE), &version("1.9.0", "ios"))
        .await
        .assert_ok()
        .assert_see_html(search)
        .assert_dont_see_html("class=\"button\"");
    from(app.get(UPDATE), BROWSER).await.assert_ok().assert_see_html(search).assert_see_html(GOOGLE_PLAY);
}

#[tokio::test]
async fn the_name_of_the_app_is_escaped() {
    let app = app("escaped", &MANIFEST.replace("\"Acme\"", "'A<b> & \"C\"'"));
    from(app.get(UPDATE), BROWSER)
        .await
        .assert_ok()
        .assert_see_html("<h1>Update A&lt;b&gt; &amp; &quot;C&quot;</h1>")
        .assert_dont_see_html("<b>");
}

#[tokio::test]
async fn only_an_app_that_is_new_enough_can_continue() {
    let app = app("continue", MANIFEST);
    from(app.get(UPDATE), &version("1.10.0", "android")).await.assert_ok().assert_see_html(CONTINUE);
    for user_agent in [&version("1.9.0", "android"), BROWSER] {
        from(app.get(UPDATE), user_agent).await.assert_ok().assert_dont_see_html("Continue");
    }
}

#[tokio::test]
async fn the_well_known_routes_pass_a_global_middleware() {
    let app = Application::configure()
        .for_testing(folder("global", MANIFEST))
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_middleware(|middleware, _| {
            middleware.append(lairport::minimum_version);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/receipts", async || "Receipts");
            });
        })
        .create();
    let old = version("1.9.0", "android");
    from(app.get("/receipts"), &old).await.assert_status(426);
    from(app.get(UPDATE), &old).await.assert_ok();
    from(app.get("/.well-known/lairport/path-configuration.json"), &old).await.assert_ok();
}

#[tokio::test]
async fn a_form_that_an_old_app_sent_runs_after_the_update() {
    let runs = Arc::new(AtomicUsize::new(0));
    let handled = runs.clone();
    let folder = folder("idempotent", MANIFEST);
    let sessions = folder.join("sessions");
    let app = Application::configure()
        .for_testing(folder)
        .with_config(move |config, _| {
            config.session.driver = Driver::File;
            config.session.files = sessions.clone();
        })
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .with_routing(move |routing, _| {
            routing.web(move |route| {
                route.get("/", async || "Home");
                // The first middleware is the outer one, so it sees the refusal.
                route.middleware(lairport::idempotent).middleware(lairport::minimum_version).group(move |route| {
                    route.post("/receipts", move || {
                        handled.fetch_add(1, Ordering::SeqCst);
                        async { Redirect::to("/") }
                    });
                });
            });
        })
        .create();
    let phone = app.get("/").await;
    let send = |user_agent: String| {
        from(app.post("/receipts"), &user_agent)
            .with_cookies_from(&phone)
            .header("x-inertia", "true")
            .header("idempotency-key", "5f0c3b7e-1d2a-4c55-9a61-000000000001")
    };
    send(version("1.9.0", "android")).await.assert_status(409).assert_header("x-inertia-location", UPDATE);
    send(version("2.0.0", "android")).await.assert_redirect_to("/").assert_header_missing("idempotent-replayed");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
