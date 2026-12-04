use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::Application;
use laravel::http::Json;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

static SAVED: AtomicUsize = AtomicUsize::new(0);
static FAILED: AtomicUsize = AtomicUsize::new(0);

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route
                    .post("/drafts", async || {
                        let number = SAVED.fetch_add(1, Ordering::SeqCst) + 1;
                        laravel::http::Response::new(Json(json!({ "number": number }))).with_status(201)
                    })
                    .middleware(laravel_mobile::idempotent);
                route
                    .post("/flaky", async || {
                        FAILED.fetch_add(1, Ordering::SeqCst);
                        laravel::http::Response::new(Json(json!({ "message": "Try later." }))).with_status(503)
                    })
                    .middleware(laravel_mobile::idempotent);
            });
        })
        .create()
}

const KEY: &str = "3f2b8c1e-7d4a-4f6b-9e21-0c5d8a7b6e14";

#[tokio::test]
async fn a_retried_request_runs_once_and_gets_the_first_response() {
    let app = app();
    let first = app.post("/drafts").header("idempotency-key", KEY).json(json!({ "title": "Lunch" })).await;
    first.assert_status(201).assert_header_missing("idempotent-replayed");
    let number: Value = first.json()["number"].clone();

    let retry = app.post("/drafts").header("idempotency-key", KEY).json(json!({ "title": "Lunch" })).await;
    retry.assert_status(201).assert_header("idempotent-replayed", "true");
    assert_eq!(retry.json()["number"], number);

    // Another key, and a request without one, run the handler again.
    let other = app.post("/drafts").header("idempotency-key", "a91c4e0f-2b7d-4c8a-8f3e-6d5b1a9c7e20").await;
    assert_ne!(other.json()["number"], number);
    let plain = app.post("/drafts").await;
    assert_ne!(plain.json()["number"], other.json()["number"]);
}

#[tokio::test]
async fn an_error_is_not_kept_so_a_retry_runs_again() {
    let app = app();
    let key = "6b0e9d2a-4c1f-4a7e-b3d8-2f9c5e1a8b07";
    app.post("/flaky").header("idempotency-key", key).await.assert_status(503);
    app.post("/flaky")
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
