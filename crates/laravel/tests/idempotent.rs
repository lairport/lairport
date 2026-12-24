use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use laravel::Application;
use laravel::auth::{Auth, Authenticatable, UserProvider};
use laravel::axum::extract::Path;
use laravel::cache::Store;
use laravel::config::cache::StoreConfig;
use laravel::config::session::Driver;
use laravel::hash::PasswordHash;
use laravel::http::middleware::Timeout;
use laravel::http::{Json, Redirect, Request};
use laravel::inertia::{self, Inertia, ValidationErrors};
use laravel::session::Session;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::{InvalidInput, ValidRequest};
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
                route.post("/expired-offline", async || Redirect::to("/login")).middleware(lairport::idempotent);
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

#[derive(Clone)]
struct User {
    id: u64,
}

impl Authenticatable for User {
    type Id = u64;

    fn auth_id(&self) -> u64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        Some("a-token-that-stays-the-same")
    }
}

/// Every ID is a user.
struct Users;

impl UserProvider for Users {
    type User = User;

    async fn find(&self, id: &u64) -> laravel::Result<Option<User>> {
        Ok(Some(User { id: *id }))
    }

    async fn find_for_login(&self, _: &str) -> laravel::Result<Option<User>> {
        Ok(None)
    }

    async fn update_password(&self, _: &User, _: &PasswordHash) -> laravel::Result<()> {
        Ok(())
    }

    async fn update_remember_token(&self, _: &User, _: &str) -> laravel::Result<()> {
        Ok(())
    }
}

async fn log_in(Path(id): Path<u64>, auth: Auth<User>) -> laravel::Result<&'static str> {
    auth.login(&User { id }).remember(true).await?;
    Ok("Hello.")
}

async fn log_out(auth: Auth<User>) -> laravel::Result<&'static str> {
    auth.logout().await?;
    Ok("Goodbye.")
}

/// An app with real logins. Each app counts the runs of its own handlers.
fn app_with_logins() -> (Application, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let (orders, notes) = (runs.clone(), runs.clone());
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_services(|app| {
            app.singleton(|_| async { Ok(Users) });
        })
        .with_auth(|auth, _| {
            auth.session::<Users>();
        })
        .with_routing(move |routing, _| {
            routing.web(move |route| {
                route.get("/", async || "Home");
                route.post("/login/{id}", log_in);
                route.post("/logout", log_out);
                route
                    .post("/orders", move || {
                        orders.fetch_add(1, Ordering::SeqCst);
                        async { Redirect::to("/orders/1") }
                    })
                    .middleware(lairport::idempotent);
                route
                    .post("/notes", move || {
                        let number = notes.fetch_add(1, Ordering::SeqCst) + 1;
                        async move { Json(json!({ "number": number })) }
                    })
                    .middleware(lairport::idempotent);
            });
        })
        .create();
    (app, runs)
}

async fn login(app: &Application, id: u64) -> TestResponse {
    let response = app.post(format!("/login/{id}")).await;
    response.assert_ok();
    response
}

#[tokio::test]
async fn a_signed_in_redirect_runs_once_for_offline_requests() {
    let (app, runs) = app_with_logins();
    let phone = login(&app, 1).await;
    let send = || {
        app.post("/orders").with_cookies_from(&phone).header("idempotency-key", KEY).header("x-lairport-offline", "1")
    };
    let first = send().await;
    first.assert_status(204).assert_header_missing("location").assert_header_missing("idempotent-replayed");
    let target = first.header("x-lairport-redirect").expect("the redirect's target").to_owned();
    assert!(target.ends_with("/orders/1"), "{target}");

    send()
        .await
        .assert_status(204)
        .assert_header("x-lairport-redirect", &target)
        .assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_signed_in_redirect_without_the_offline_header_is_unchanged() {
    let (app, runs) = app_with_logins();
    let phone = login(&app, 1).await;
    for _ in 0..2 {
        app.post("/orders")
            .with_cookies_from(&phone)
            .header("idempotency-key", KEY)
            .await
            .assert_redirect_to("/orders/1")
            .assert_header_missing("x-lairport-redirect");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_retry_after_a_new_login_gets_the_first_response() {
    let (app, runs) = app_with_logins();
    let phone = login(&app, 1).await;
    app.post("/notes").with_cookies_from(&phone).header("idempotency-key", KEY).await.assert_ok();
    app.post("/logout").with_cookies_from(&phone).await.assert_ok();

    let phone = login(&app, 1).await;
    app.post("/notes")
        .with_cookies_from(&phone)
        .header("idempotency-key", KEY)
        .await
        .assert_ok()
        .assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_remember_cookie_owns_the_same_keys_as_the_login() {
    let (app, runs) = app_with_logins();
    let phone = login(&app, 1).await;
    app.post("/notes").with_cookies_from(&phone).header("idempotency-key", KEY).await.assert_ok();

    // The session is gone, and only the remember cookie is left.
    let session = app.config().session.cookie.clone();
    app.post("/notes")
        .with_cookies_from(&phone)
        .cookie(&session, "expired")
        .header("idempotency-key", KEY)
        .await
        .assert_ok()
        .assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn another_user_with_the_same_key_runs_the_handler() {
    let (app, runs) = app_with_logins();
    for id in [1, 2] {
        let phone = login(&app, id).await;
        app.post("/notes")
            .with_cookies_from(&phone)
            .header("idempotency-key", KEY)
            .await
            .assert_ok()
            .assert_header_missing("idempotent-replayed");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_guests_redirect_is_not_kept() {
    let (app, runs) = app_with_logins();
    let phone = session(&app).await;
    for _ in 0..2 {
        app.post("/orders")
            .with_cookies_from(&phone)
            .header("idempotency-key", KEY)
            .header("x-lairport-offline", "1")
            .await
            .assert_redirect_to("/orders/1")
            .assert_header_missing("x-lairport-redirect")
            .assert_header_missing("idempotent-replayed");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_app_without_auth_still_works() {
    let app = app();
    let phone = session(&app).await;
    let send = |path: &str| {
        app.post(path).with_cookies_from(&phone).header("idempotency-key", KEY).header("x-lairport-offline", "1")
    };
    send("/drafts").await.assert_status(201);
    send("/drafts").await.assert_status(201).assert_header("idempotent-replayed", "true");
    send("/expired-offline").await.assert_redirect_to("/login").assert_header_missing("x-lairport-redirect");
}

/// A cache whose values expire by Tokio's clock, which a test can pause. It keeps each value's
/// lifetime, and refuses finished responses while `broken` is set.
#[derive(Clone, Default)]
struct PausedStore {
    values: Arc<Mutex<HashMap<String, (String, tokio::time::Instant)>>>,
    lifetimes: Arc<Mutex<Vec<Duration>>>,
    broken: Arc<AtomicBool>,
    refused: Arc<AtomicUsize>,
}

impl Store for PausedStore {
    async fn get(&self, key: &str) -> laravel::Result<Option<String>> {
        let values = self.values.lock().unwrap();
        Ok(values.get(key).filter(|(_, end)| *end > tokio::time::Instant::now()).map(|(value, _)| value.clone()))
    }

    async fn put(&self, key: &str, value: String, ttl: Duration) -> laravel::Result<()> {
        if value.contains("Done") {
            if self.broken.load(Ordering::SeqCst) {
                self.refused.fetch_add(1, Ordering::SeqCst);
                return Err(std::io::Error::other("The cache is down.").into());
            }
            self.lifetimes.lock().unwrap().push(ttl);
        }
        self.values.lock().unwrap().insert(key.to_owned(), (value, tokio::time::Instant::now() + ttl));
        Ok(())
    }

    async fn add(&self, key: &str, value: String, ttl: Duration) -> laravel::Result<bool> {
        if self.get(key).await?.is_some() {
            return Ok(false);
        }
        self.put(key, value, ttl).await?;
        Ok(true)
    }

    async fn increment(&self, _: &str, _: i64) -> laravel::Result<Option<i64>> {
        Ok(None)
    }

    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        if self.broken.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            return Err(std::io::Error::other("The cache is down.").into());
        }
        Ok(self.values.lock().unwrap().remove(key).is_some())
    }

    async fn flush(&self) -> laravel::Result<()> {
        self.values.lock().unwrap().clear();
        Ok(())
    }
}

/// An app on `store`, with a handler that saves and then works for 90 seconds, one that fails,
/// and one that panics.
fn app_on(store: PausedStore) -> (Application, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let (slow, panics) = (runs.clone(), runs.clone());
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            config.cache.add_store("paused", StoreConfig::custom("paused"));
            config.cache.default = "paused".into();
        })
        .with_services(move |app| {
            app.cache().extend("paused", move |_, _| {
                let store = store.clone();
                async move { Ok(store) }
            });
        })
        .with_routing(move |routing, _| {
            routing.routes(move |route| {
                route
                    .post("/slow", move || {
                        let number = slow.fetch_add(1, Ordering::SeqCst) + 1;
                        async move {
                            tokio::time::sleep(Duration::from_secs(90)).await;
                            Json(json!({ "number": number }))
                        }
                    })
                    .middleware(lairport::idempotent)
                    .middleware(Timeout::after(2.minutes()));
                route
                    .post("/fails", async || laravel::http::Response::new("Try later.").with_status(503))
                    .middleware(lairport::idempotent);
                route
                    .post("/panics", move || {
                        panics.fetch_add(1, Ordering::SeqCst);
                        async { if true { panic!("The handler panicked.") } else { "Never." } }
                    })
                    .middleware(lairport::idempotent);
            });
        })
        .create();
    (app, runs)
}

fn send(app: &Application, path: &str) -> laravel::testing::TestRequest {
    app.post(path).header("authorization", "Bearer alice").header("idempotency-key", KEY)
}

#[tokio::test(start_paused = true)]
async fn a_dropped_request_still_saves_its_response() {
    let (app, runs) = app_on(PausedStore::default());
    let request = send(&app, "/slow").into_future();
    assert!(tokio::time::timeout(Duration::from_secs(1), request).await.is_err());
    tokio::time::sleep(Duration::from_secs(100)).await;

    send(&app, "/slow").await.assert_ok().assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_slow_handler_keeps_its_marker() {
    let (app, runs) = app_on(PausedStore::default());
    let first = tokio::spawn(send(&app, "/slow").into_future());
    tokio::time::sleep(Duration::from_secs(80)).await;
    send(&app, "/slow").await.assert_status(409);

    first.await.unwrap().assert_ok().assert_header_missing("idempotent-replayed");
    send(&app, "/slow").await.assert_ok().assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_failed_cache_write_still_returns_the_response() {
    let store = PausedStore::default();
    store.broken.store(true, Ordering::SeqCst);
    let (app, _) = app_on(store.clone());
    send(&app, "/slow").await.assert_ok().assert_header_missing("idempotent-replayed");
    assert_eq!(store.refused.load(Ordering::SeqCst), 2, "the save is tried twice");

    send(&app, "/fails").await.assert_status(503).assert_see("Try later.");
    assert_eq!(store.refused.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_panic_frees_the_key() {
    let (app, runs) = app_on(PausedStore::default());
    send(&app, "/panics").await.assert_status(500);
    send(&app, "/panics").await.assert_status(500);
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn an_offline_response_is_kept_for_7_days_and_others_for_24_hours() {
    let store = PausedStore::default();
    let (app, _) = app_on(store.clone());
    send(&app, "/slow").await.assert_ok();
    send(&app, "/slow?offline").header("x-lairport-offline", "1").await.assert_ok();
    let hours: Vec<_> =
        store.lifetimes.lock().unwrap().iter().map(|ttl| (ttl.as_secs_f64() / 3600.0).round()).collect();
    assert_eq!(hours, [24.0, 168.0]);
}

struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {}

/// An app with forms that answer with a redirect, on a session driver. The file driver keeps its
/// sessions in a folder of the test's own, which goes away with the returned guard.
fn app_with_forms(driver: Driver) -> (Application, Arc<AtomicUsize>, SessionFolder) {
    static FOLDERS: AtomicUsize = AtomicUsize::new(0);
    let number = FOLDERS.fetch_add(1, Ordering::SeqCst);
    let folder = std::env::temp_dir().join(format!("lairport-sessions-{}-{number}", std::process::id()));
    let files = folder.clone();
    let runs = Arc::new(AtomicUsize::new(0));
    let (notes, refused, uploads) = (runs.clone(), runs.clone(), runs.clone());
    let (slow, orders, short) = (runs.clone(), runs.clone(), runs.clone());
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.session.driver = driver.clone();
            config.session.files = files.clone();
        })
        .with_routing(move |routing, _| {
            routing.web(move |route| {
                route.get("/", async |session: Session| {
                    let errors = ["errors", "inertia.errors"].map(|key| session.get::<Value>(key));
                    Json(json!({ "status": session.get::<String>("status"), "errors": errors }))
                });
                route
                    .post("/notes", move || {
                        notes.fetch_add(1, Ordering::SeqCst);
                        async { Redirect::to("/").with("status", "Note saved.") }
                    })
                    .middleware(lairport::idempotent);
                route
                    .post("/refused/{key}", move |Path(key): Path<String>| {
                        refused.fetch_add(1, Ordering::SeqCst);
                        async move {
                            let errors = InvalidInput::new().with("title", "Too short.");
                            if key == "errors" {
                                return Redirect::to("/").with_errors(errors);
                            }
                            // As `Inertia::with_errors` stores them.
                            Redirect::to("/").with(&key, json!({ "default": { "title": ["Too short."] } }))
                        }
                    })
                    .middleware(lairport::idempotent);
                route
                    .post("/uploads", move || {
                        uploads.fetch_add(1, Ordering::SeqCst);
                        async { Redirect::to("/") }
                    })
                    .middleware(lairport::idempotent);
                route
                    .post("/slow-refused", move || {
                        slow.fetch_add(1, Ordering::SeqCst);
                        async {
                            tokio::time::sleep(Duration::from_millis(500)).await;
                            Redirect::to("/").with_errors(InvalidInput::new().with("title", "Too short."))
                        }
                    })
                    .middleware(lairport::idempotent);
                route.middleware(inertia::middleware(HandleInertiaRequests)).group(move |route| {
                    route
                        .post("/orders", move || {
                            orders.fetch_add(1, Ordering::SeqCst);
                            async { inertia::location("https://pay.example.com/1") }
                        })
                        .middleware(lairport::idempotent);
                    route
                        .post("/short", move |inertia: Inertia| {
                            short.fetch_add(1, Ordering::SeqCst);
                            async move {
                                inertia.with_errors(ValidationErrors::from_iter([("title", "Too short.")]));
                                Redirect::to("/")
                            }
                        })
                        .middleware(lairport::idempotent);
                });
            });
        })
        .create();
    (app, runs, SessionFolder(folder))
}

struct SessionFolder(std::path::PathBuf);

impl Drop for SessionFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn inertia_form(app: &Application, phone: &TestResponse, path: &str) -> laravel::testing::TestRequest {
    app.post(path).with_cookies_from(phone).header("x-inertia", "true").header("idempotency-key", KEY)
}

#[tokio::test]
async fn an_inertia_redirect_is_replayed() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    inertia_form(&app, &phone, "/notes").await.assert_redirect_to("/").assert_header_missing("idempotent-replayed");
    inertia_form(&app, &phone, "/notes")
        .await
        .assert_redirect_to("/")
        .assert_header("idempotent-replayed", "true")
        .assert_header_missing("x-lairport-redirect");
    assert_eq!(runs.load(Ordering::SeqCst), 1);

    // The page after the replay still shows the first attempt's message.
    let page = app.get("/").with_cookies_from(&phone).await;
    assert_eq!(page.json()["status"], "Note saved.");
}

#[tokio::test]
async fn a_refused_inertia_form_runs_again_and_shows_its_errors() {
    for (index, key) in ["errors", "inertia.errors"].into_iter().enumerate() {
        let (app, runs, _folder) = app_with_forms(Driver::File);
        let phone = session(&app).await;
        let path = format!("/refused/{key}");
        for _ in 0..3 {
            inertia_form(&app, &phone, &path)
                .await
                .assert_redirect_to("/")
                .assert_header_missing("idempotent-replayed");
        }
        assert_eq!(runs.load(Ordering::SeqCst), 3, "{key}");

        let page = app.get("/").with_cookies_from(&phone).await;
        assert_eq!(page.json()["errors"][index]["default"]["title"][0], "Too short.", "{key}");
    }
}

#[tokio::test]
async fn an_inertia_form_refused_by_the_framework_runs_again() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    for _ in 0..3 {
        inertia_form(&app, &phone, "/short").await.assert_redirect_to("/").assert_header_missing("idempotent-replayed");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 3);

    let page = app.get("/").with_cookies_from(&phone).await;
    assert_eq!(page.json()["errors"][1]["default"]["title"][0], "Too short.");
}

#[tokio::test]
async fn a_refused_inertia_form_runs_again_after_a_dropped_request() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    let request = inertia_form(&app, &phone, "/slow-refused").into_future();
    assert!(tokio::time::timeout(Duration::from_millis(200), request).await.is_err());
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(runs.load(Ordering::SeqCst), 1);

    inertia_form(&app, &phone, "/slow-refused")
        .await
        .assert_redirect_to("/")
        .assert_header_missing("idempotent-replayed");
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    let page = app.get("/").with_cookies_from(&phone).await;
    assert_eq!(page.json()["errors"][0]["default"]["title"][0], "Too short.");
}

#[tokio::test]
async fn an_inertia_location_is_replayed() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    let url = "https://pay.example.com/1";
    inertia_form(&app, &phone, "/orders")
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", url)
        .assert_header_missing("idempotent-replayed");
    inertia_form(&app, &phone, "/orders")
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", url)
        .assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_cookie_driver_does_not_keep_redirects() {
    let (app, runs, _folder) = app_with_forms(Driver::Cookie);
    let phone = session(&app).await;
    for _ in 0..2 {
        inertia_form(&app, &phone, "/notes").await.assert_redirect_to("/").assert_header_missing("idempotent-replayed");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_plain_redirect_runs_again() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    for _ in 0..2 {
        app.post("/notes")
            .with_cookies_from(&phone)
            .header("idempotency-key", KEY)
            .await
            .assert_redirect_to("/")
            .assert_header_missing("idempotent-replayed");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

/// A multipart form with a title and a file, as a browser sends it.
fn upload(app: &Application, phone: &TestResponse, boundary: &str, file: &str) -> laravel::testing::TestRequest {
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nLunch\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"a.txt\"\r\n\
         Content-Type: text/plain\r\n\r\n{file}\r\n--{boundary}--\r\n"
    );
    inertia_form(app, phone, "/uploads")
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
}

#[tokio::test]
async fn the_same_files_with_a_new_boundary_match() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    upload(&app, &phone, "----WebKitFormBoundaryA1", "A photo.").await.assert_redirect_to("/");
    upload(&app, &phone, "----WebKitFormBoundaryB22", "A photo.")
        .await
        .assert_redirect_to("/")
        .assert_header("idempotent-replayed", "true");
    // A boundary may have quotes.
    upload(&app, &phone, "C3", "A photo.")
        .header("content-type", "Multipart/Form-Data; charset=utf-8; Boundary=\"C3\"")
        .await
        .assert_header("idempotent-replayed", "true");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_changed_file_is_refused() {
    let (app, runs, _folder) = app_with_forms(Driver::File);
    let phone = session(&app).await;
    upload(&app, &phone, "A1", "A photo.").await.assert_redirect_to("/");
    upload(&app, &phone, "B2", "Another photo.").await.assert_status(422);
    // The same bytes, split into parts at another place.
    upload(&app, &phone, "B2", "A photo.\r\n--B2\r\n").await.assert_status(422);
    // Without a boundary, the whole body counts.
    upload(&app, &phone, "B2", "A photo.").header("content-type", "multipart/form-data").await.assert_status(422);
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
