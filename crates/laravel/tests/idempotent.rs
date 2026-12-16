use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::Application;
use laravel::http::{Json, Redirect, Request};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

static SAVED: AtomicUsize = AtomicUsize::new(0);
static FAILED: AtomicUsize = AtomicUsize::new(0);
static REDIRECTED: AtomicUsize = AtomicUsize::new(0);

fn saved(request: Request) -> laravel::http::Response {
    let number = SAVED.fetch_add(1, Ordering::SeqCst) + 1;
    laravel::http::Response::new(Json(json!({ "number": number, "query": request.uri().query() }))).with_status(201)
}

#[laravel::input]
#[validate(anyone)]
struct Note {
    #[validate(required)]
    title: String,
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Home");
                route.post("/drafts", async |request: Request| saved(request)).middleware(lairport::idempotent);
                route
                    .post("/notes", async |_: ValidRequest<Note>| {
                        laravel::http::Response::new(Json(json!({ "saved": true }))).with_status(201)
                    })
                    .middleware(lairport::idempotent)
                    .precognitive();
                route
                    .post("/flaky", async || {
                        FAILED.fetch_add(1, Ordering::SeqCst);
                        laravel::http::Response::new(Json(json!({ "message": "Try later." }))).with_status(503)
                    })
                    .middleware(lairport::idempotent);
                route
                    .post("/expired", async || {
                        REDIRECTED.fetch_add(1, Ordering::SeqCst);
                        Redirect::to("/login")
                    })
                    .middleware(lairport::idempotent);
            });
            routing.routes(|route| {
                route.post("/api/drafts", async |request: Request| saved(request)).middleware(lairport::idempotent);
            });
        })
        .create()
}

const KEY: &str = "3f2b8c1e-7d4a-4f6b-9e21-0c5d8a7b6e14";

/// A session of its own, as one phone's cookies.
async fn session(app: &Application) -> TestResponse {
    let home = app.get("/").await;
    home.assert_ok();
    home
}

#[tokio::test]
async fn a_retried_request_runs_once_and_gets_the_first_response() {
    let app = app();
    let phone = session(&app).await;
    let first = app
        .post("/drafts")
        .with_cookies_from(&phone)
        .header("idempotency-key", KEY)
        .json(json!({ "title": "Lunch" }))
        .await;
    first.assert_status(201).assert_header_missing("idempotent-replayed");
    let number: Value = first.json()["number"].clone();

    let retry = app
        .post("/drafts")
        .with_cookies_from(&phone)
        .header("idempotency-key", KEY)
        .json(json!({ "title": "Lunch" }))
        .await;
    retry.assert_status(201).assert_header("idempotent-replayed", "true");
    assert_eq!(retry.json()["number"], number);

    // Another key runs the handler again.
    let other = app
        .post("/drafts")
        .with_cookies_from(&phone)
        .header("idempotency-key", "a91c4e0f-2b7d-4c8a-8f3e-6d5b1a9c7e20")
        .json(json!({ "title": "Lunch" }))
        .await;
    assert_ne!(other.json()["number"], number);
}

#[tokio::test]
async fn another_session_with_the_same_key_never_gets_the_first_response() {
    let app = app();
    let key = "c0ffee00-1111-4222-8333-444455556666";
    let alice = session(&app).await;
    let bob = session(&app).await;
    let first = app
        .post("/drafts")
        .with_cookies_from(&alice)
        .header("idempotency-key", key)
        .json(json!({ "title": "A" }))
        .await;
    let second =
        app.post("/drafts").with_cookies_from(&bob).header("idempotency-key", key).json(json!({ "title": "A" })).await;
    second.assert_status(201).assert_header_missing("idempotent-replayed");
    assert_ne!(second.json()["number"], first.json()["number"]);
}

#[tokio::test]
async fn the_same_key_with_another_body_is_refused() {
    let app = app();
    let key = "9d8e7f60-5a4b-4c3d-8e2f-1a0b9c8d7e6f";
    let phone = session(&app).await;
    app.post("/drafts")
        .with_cookies_from(&phone)
        .header("idempotency-key", key)
        .json(json!({ "title": "Lunch" }))
        .await
        .assert_status(201);
    app.post("/drafts")
        .with_cookies_from(&phone)
        .header("idempotency-key", key)
        .json(json!({ "title": "Taxi" }))
        .await
        .assert_status(422)
        .assert_header_missing("idempotent-replayed");
}

#[tokio::test]
async fn the_query_string_is_part_of_the_request() {
    let app = app();
    let key = "5e4d3c2b-1a09-4f8e-a7d6-c5b4a3928170";
    let phone = session(&app).await;
    let first = app.post("/drafts?team=1").with_cookies_from(&phone).header("idempotency-key", key).await;
    let other = app.post("/drafts?team=2").with_cookies_from(&phone).header("idempotency-key", key).await;
    other.assert_status(201).assert_header_missing("idempotent-replayed");
    assert_eq!(other.json()["query"], "team=2");
    assert_ne!(other.json()["number"], first.json()["number"]);
}

#[tokio::test]
async fn a_redirect_is_not_kept_so_a_retry_runs_again() {
    let app = app();
    let key = "7a6b5c4d-3e2f-4a1b-9c8d-7e6f5a4b3c2d";
    let phone = session(&app).await;
    app.post("/expired").with_cookies_from(&phone).header("idempotency-key", key).await.assert_redirect_to("/login");
    app.post("/expired")
        .with_cookies_from(&phone)
        .header("idempotency-key", key)
        .await
        .assert_redirect_to("/login")
        .assert_header_missing("idempotent-replayed");
    assert_eq!(REDIRECTED.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_precognition_check_does_not_stand_in_for_the_submission() {
    let app = app();
    let key = "0d9c8b7a-6f5e-4d3c-8b2a-1f0e9d8c7b6a";
    let phone = session(&app).await;
    let check = app
        .post("/notes")
        .with_cookies_from(&phone)
        .header("precognition", "true")
        .header("idempotency-key", key)
        .json(json!({ "title": "Lunch" }))
        .await;
    check.assert_status(204);
    app.post("/notes")
        .with_cookies_from(&phone)
        .header("idempotency-key", key)
        .json(json!({ "title": "Lunch" }))
        .await
        .assert_status(201)
        .assert_header_missing("idempotent-replayed");
}

#[tokio::test]
async fn without_a_session_the_authorization_header_owns_the_key() {
    let app = app();
    let key = "2b3c4d5e-6f70-4812-9a3b-4c5d6e7f8091";
    let first = app.post("/api/drafts").header("authorization", "Bearer alice").header("idempotency-key", key).await;
    app.post("/api/drafts")
        .header("authorization", "Bearer alice")
        .header("idempotency-key", key)
        .await
        .assert_header("idempotent-replayed", "true");
    let bob = app.post("/api/drafts").header("authorization", "Bearer bob").header("idempotency-key", key).await;
    bob.assert_header_missing("idempotent-replayed");
    assert_ne!(bob.json()["number"], first.json()["number"]);

    // With no session and no credentials, nothing is kept.
    let anonymous = app.post("/api/drafts").header("idempotency-key", key).await;
    app.post("/api/drafts").header("idempotency-key", key).await.assert_header_missing("idempotent-replayed");
    anonymous.assert_header_missing("idempotent-replayed");
}

#[tokio::test]
async fn an_error_is_not_kept_so_a_retry_runs_again() {
    let app = app();
    let key = "6b0e9d2a-4c1f-4a7e-b3d8-2f9c5e1a8b07";
    let phone = session(&app).await;
    app.post("/flaky").with_cookies_from(&phone).header("idempotency-key", key).await.assert_status(503);
    app.post("/flaky")
        .with_cookies_from(&phone)
        .header("idempotency-key", key)
        .await
        .assert_status(503)
        .assert_header_missing("idempotent-replayed");
    assert_eq!(FAILED.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_short_or_unusual_key_is_refused() {
    let app = app();
    app.post("/drafts").header("idempotency-key", "1").await.assert_status(400);
    app.post("/drafts").header("idempotency-key", "drafts/../../etc/passwd").await.assert_status(400);
}
