use std::path::{Path, PathBuf};

use laravel::Application;
use laravel::axum::response::Html;
use laravel::http::{Next, Request, Response, middleware};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::view;

const HEADER: &str = "content-security-policy";
const APP_POLICY: &str = "script-src 'self' https://js.stripe.com";

/// A policy of the app's own, with a nonce it made.
#[middleware]
async fn own_nonce(request: Request, next: Next) -> Response {
    view::use_csp_nonce("from-the-app");
    next.run(request).await
}

/// An application folder with built assets.
fn root(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("csp-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("public/build")).unwrap();
    let manifest = r#"{ "resources/js/app.tsx": { "file": "assets/app-1a2b.js" } }"#;
    std::fs::write(root.join("public/build/manifest.json"), manifest).unwrap();
    root
}

/// The tags of `vite(...)`, and an inline script with `csp_nonce()`, as in `app.html`.
async fn page() -> Html<String> {
    let nonce = view::csp_nonce().unwrap_or_default();
    Html(format!(r#"{}<script nonce="{nonce}">theme()</script>"#, view::vite(["resources/js/app.tsx"])))
}

fn app(root: &Path) -> Application {
    Application::configure()
        .for_testing(root)
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(lairport::content_security_policy);
            });
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", page);
                route.get("/missing", async || Err::<(), _>(laravel::abort(404)));
                route.get("/checkout", async || Response::new("Pay").with_header(HEADER, APP_POLICY));
            });
            routing.routes(|route| {
                route.get("/own-nonce", page).middleware(own_nonce).middleware(lairport::content_security_policy);
            });
        })
        .create()
}

fn policy(response: &TestResponse) -> String {
    response.headers()[HEADER].to_str().unwrap().to_owned()
}

/// The nonce in the header, after a check of the whole policy.
fn nonce(response: &TestResponse) -> String {
    let policy = policy(response);
    let nonce = policy
        .strip_prefix("script-src 'self' 'nonce-")
        .and_then(|rest| rest.strip_suffix("'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"));
    nonce.unwrap_or_else(|| panic!("unexpected policy: {policy}")).to_owned()
}

#[tokio::test]
async fn the_header_has_the_nonce_of_the_pages_scripts() {
    let app = app(&root("nonce"));
    let first = app.get("/").await;
    let page = first.assert_ok().text();
    let first = nonce(&first);
    assert_eq!(first.len(), 32);
    assert!(page.contains(&format!(r#"<script nonce="{first}">theme()</script>"#)), "{page}");
    assert!(
        page.contains(&format!(r#"<script type="module" src="/build/assets/app-1a2b.js" nonce="{first}"></script>"#)),
        "{page}"
    );

    let second = app.get("/").await;
    assert_ne!(nonce(&second), first, "each request has its own nonce");
}

#[tokio::test]
async fn an_error_page_has_the_header_too() {
    let response = app(&root("error")).get("/missing").await;
    response.assert_not_found();
    nonce(&response);
}

#[tokio::test]
async fn a_header_the_app_set_stays() {
    let response = app(&root("header")).get("/checkout").await;
    assert_eq!(policy(&response), APP_POLICY);
    assert_eq!(response.headers().get_all(HEADER).iter().count(), 1);
}

#[tokio::test]
async fn a_nonce_the_app_set_stays() {
    let response = app(&root("own-nonce")).get("/own-nonce").await;
    assert_eq!(nonce(&response), "from-the-app");
    assert!(response.text().contains(r#"<script nonce="from-the-app">theme()</script>"#));
}

#[tokio::test]
async fn there_is_no_header_while_vites_dev_server_runs() {
    let root = root("hot");
    std::fs::write(root.join("public/hot"), "http://localhost:5173").unwrap();
    let response = app(&root).get("/").await;
    response.assert_ok().assert_header_missing(HEADER);
    let page = response.text();
    assert!(page.contains("http://localhost:5173/resources/js/app.tsx"), "{page}");
    assert!(page.contains(r#"<script nonce="">theme()</script>"#), "{page}");
}
