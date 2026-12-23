use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lairport::NativeServiceProvider;
use lairport::push::{Device, DeviceGone, Platform, Push, PushMessage};
use laravel::Application;
use laravel::cache::Store;
use laravel::config::cache::StoreConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::http::client;
use laravel::notification;
use laravel::notification::{Channel, Receives};
use serde_json::{Value, json};
use tokio::time::Instant;

struct User {
    devices: Vec<Device>,
}

impl Receives<Push> for User {
    fn route(&self) -> Option<Vec<Device>> {
        Some(self.devices.clone())
    }
}

struct ReceiptApproved {
    title: &'static str,
}

#[notification]
impl ReceiptApproved {
    #[via(Push)]
    fn push(&self, _user: &User) -> PushMessage {
        PushMessage::new(self.title).body("Lunch at Joe's was approved.").url("/receipts/42").data("receipt", "42")
    }
}

fn configure(envs: &[(&str, &str)]) -> ApplicationBuilder {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app"))
        .with_envs(envs.iter().copied())
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
}

fn app(envs: &[(&str, &str)]) -> Application {
    configure(envs).create()
}

const CREDENTIALS: [(&str, &str); 3] = [
    ("FIREBASE_CREDENTIALS", "../push/firebase.json"),
    ("APNS_KEY", "../push/AuthKey_TEST123456.p8"),
    ("APNS_KEY_ID", "TEST123456"),
];

fn credentials() -> Application {
    app(&CREDENTIALS)
}

/// An APNs device token: 64 hex digits.
const IPHONE: &str = "6f3a9c1e2b4d5f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8";
const OLD_IPHONE: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn phone(token: &str, platform: Platform) -> Device {
    Device::new(token, platform)
}

fn fake_providers() -> client::HttpFake {
    client::fake()
        .with("oauth2.googleapis.com/*", json!({ "access_token": "ya29.test", "expires_in": 3600 }))
        .with("fcm.googleapis.com/*", json!({ "name": "projects/acme-push/messages/1" }))
        .with("api.sandbox.push.apple.com/*", client::response())
        .prevent_stray_requests()
}

#[tokio::test]
async fn sends_to_android_through_firebase_and_to_iphones_through_apple() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let user = User { devices: vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)] };

            notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();

            let sent = http.sent();
            let firebase = sent.iter().find(|request| request.url().contains("fcm.googleapis.com")).unwrap();
            assert_eq!(firebase.url(), "https://fcm.googleapis.com/v1/projects/acme-push/messages:send");
            assert_eq!(firebase.header("authorization"), Some("Bearer ya29.test"));
            assert_eq!(
                firebase.json::<Value>().unwrap(),
                json!({ "message": {
                    "token": "fcm-token",
                    "notification": { "title": "Receipt approved", "body": "Lunch at Joe's was approved." },
                    "data": { "receipt": "42", "url": "/receipts/42" },
                } })
            );

            let apple = sent.iter().find(|request| request.url().contains("push.apple.com")).unwrap();
            assert_eq!(apple.url(), format!("https://api.sandbox.push.apple.com/3/device/{IPHONE}"));
            // The topic and team come from lairport.toml's app.id and ios.team_id.
            assert_eq!(apple.header("apns-topic"), Some("com.acme.app"));
            let bearer = apple.header("authorization").unwrap().strip_prefix("bearer ").unwrap();
            let header = jsonwebtoken::decode_header(bearer).unwrap();
            assert_eq!(header.kid.as_deref(), Some("TEST123456"));
            assert_eq!(header.alg, jsonwebtoken::Algorithm::ES256);
            let claims = bearer.split('.').nth(1).unwrap();
            let claims: Value = serde_json::from_slice(&base64_url(claims)).unwrap();
            assert_eq!(claims["iss"], "ABCDE12345");
            assert_eq!(
                apple.json::<Value>().unwrap(),
                json!({
                    "aps": { "alert": { "title": "Receipt approved", "body": "Lunch at Joe's was approved." }, "sound": "default" },
                    "receipt": "42",
                    "url": "/receipts/42",
                })
            );
        })
        .await;
}

#[tokio::test]
async fn push_works_from_env_when_production_cannot_read_lairport_toml() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("push-without-lairport-toml");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("lairport.toml"), "[app").unwrap();
    let key = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/push/AuthKey_TEST123456.p8");
    let app = configure(&[
        ("APP_ENV", "production"),
        ("APNS_KEY", key),
        ("APNS_KEY_ID", "TEST123456"),
        ("APNS_TEAM_ID", "ABCDE12345"),
        ("APNS_TOPIC", "com.acme.app"),
    ])
    .with_env("APP_BASE_PATH", folder.to_str().unwrap())
    .create();

    app.scope(async || {
        let http = fake_providers();
        let user = User { devices: vec![phone(IPHONE, Platform::Ios)] };
        notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();
        assert_eq!(http.sent()[0].header("apns-topic"), Some("com.acme.app"));
    })
    .await;
}

struct UnreadMessages;

#[notification]
impl UnreadMessages {
    #[via(Push)]
    fn push(&self, _user: &User) -> PushMessage {
        PushMessage::new("3 new messages").badge(3)
    }
}

#[tokio::test]
async fn a_badge_sets_the_count_on_the_app_icon() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let user = User { devices: vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)] };

            notification::to(&user).send(UnreadMessages).await.unwrap();

            let sent = http.sent();
            let firebase = sent.iter().find(|request| request.url().contains("fcm.googleapis.com")).unwrap();
            assert_eq!(
                firebase.json::<Value>().unwrap()["message"]["android"]["notification"]["notification_count"],
                3
            );
            let apple = sent.iter().find(|request| request.url().contains("push.apple.com")).unwrap();
            assert_eq!(apple.json::<Value>().unwrap()["aps"]["badge"], 3);
        })
        .await;
}

#[tokio::test]
async fn an_uninstalled_app_does_not_keep_the_other_devices_from_their_push() {
    credentials()
        .scope(async || {
            let http = client::fake()
                .with("oauth2.googleapis.com/*", json!({ "access_token": "ya29.test", "expires_in": 3600 }))
                .with(
                    "fcm.googleapis.com/*",
                    client::sequence()
                        .push(client::response().status(404).json(json!({ "error": { "status": "UNREGISTERED" } })))
                        .push(client::response().status(404).json(
                            json!({ "error": { "code": 404, "message": "NotRegistered", "status": "NOT_FOUND" } }),
                        ))
                        .push(json!({ "name": "projects/acme-push/messages/2" })),
                )
                .with(
                    "api.sandbox.push.apple.com/*",
                    client::response().status(410).json(json!({ "reason": "Unregistered" })),
                );
            let user = User {
                devices: vec![
                    phone("old-phone", Platform::Android),
                    phone("forgotten-phone", Platform::Android),
                    phone(OLD_IPHONE, Platform::Ios),
                    // Never sent: it isn't an APNs token, and would change the request's path.
                    phone("../../3/device/other", Platform::Ios),
                    phone("new-phone", Platform::Android),
                ],
            };

            let events = laravel::event::fake();

            notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();

            http.assert_sent(|request| request.body().windows(9).any(|bytes| bytes == b"new-phone"));
            // Each device the providers called gone is reported once, so the app can delete it.
            let gone: Vec<String> =
                events.dispatched::<DeviceGone>().iter().map(|event| event.device.token.clone()).collect();
            assert_eq!(gone, ["old-phone", "forgotten-phone", OLD_IPHONE, "../../3/device/other"]);
            assert!(!http.sent().iter().any(|request| request.url().contains("other")));
        })
        .await;
}

/// Apple's refusal of a push, with the reason it gives.
fn refusal(status: u16, reason: &str) -> client::FakeResponse {
    client::response().status(status).json(json!({ "reason": reason }))
}

/// Sends a push to one iPhone with `APNS_PRODUCTION` unset, for the answers of Apple's development
/// and production hosts. Returns the send's error, the hosts asked and the devices called gone.
async fn send_to_an_iphone(
    development: client::FakeResponse,
    production: impl Into<client::FakeHandler>,
) -> (Option<String>, Vec<String>, Vec<String>) {
    credentials()
        .scope(async || {
            let http = client::fake()
                .with("api.sandbox.push.apple.com/*", development)
                .with("api.push.apple.com/*", production)
                .prevent_stray_requests();
            let events = laravel::event::fake();
            let user = User { devices: vec![phone(IPHONE, Platform::Ios)] };

            let sent = notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await;

            let hosts = http.sent().iter().map(|request| request.url().split('/').nth(2).unwrap().into()).collect();
            let gone = events.dispatched::<DeviceGone>().iter().map(|event| event.device.token.clone()).collect();
            (sent.err().map(|error| format!("{error:#}")), hosts, gone)
        })
        .await
}

const BOTH_HOSTS: [&str; 2] = ["api.sandbox.push.apple.com", "api.push.apple.com"];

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

// The warning is logged once per process, so every check of it belongs in this test.
#[tokio::test]
async fn a_token_of_the_other_apns_environment_is_sent_there() {
    let log = Log::default();
    let writer = log.clone();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish(),
    );

    for _ in 0..2 {
        let (error, hosts, gone) = send_to_an_iphone(refusal(400, "BadDeviceToken"), client::response()).await;

        assert_eq!(error, None);
        assert_eq!(hosts, BOTH_HOSTS);
        assert!(gone.is_empty(), "{gone:?}");
    }

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert_eq!(log.matches("an iPhone's token belongs to Apple's other push environment").count(), 1, "{log}");
    assert!(log.contains("WARN") && log.contains("`APNS_PRODUCTION=true`"), "{log}");
}

#[tokio::test]
async fn apns_production_picks_the_host_that_is_asked_first() {
    app(&[("APNS_KEY", "../push/AuthKey_TEST123456.p8"), ("APNS_KEY_ID", "TEST123456"), ("APNS_PRODUCTION", "true")])
        .scope(async || {
            let http = client::fake()
                .with("api.push.apple.com/*", refusal(400, "BadDeviceToken"))
                .with("api.sandbox.push.apple.com/*", refusal(400, "BadDeviceToken"))
                .prevent_stray_requests();
            let _events = laravel::event::fake();
            let user = User { devices: vec![phone(IPHONE, Platform::Ios)] };

            notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();

            let urls: Vec<String> = http.sent().iter().map(|request| request.url().to_owned()).collect();
            assert_eq!(
                urls,
                [
                    format!("https://api.push.apple.com/3/device/{IPHONE}"),
                    format!("https://api.sandbox.push.apple.com/3/device/{IPHONE}"),
                ]
            );
        })
        .await;
}

#[tokio::test]
async fn a_token_both_environments_refuse_is_gone() {
    let (error, hosts, gone) = send_to_an_iphone(refusal(400, "BadDeviceToken"), refusal(400, "BadDeviceToken")).await;

    assert_eq!(error, None);
    assert_eq!(hosts, BOTH_HOSTS);
    assert_eq!(gone, [IPHONE]);
}

#[tokio::test]
async fn a_second_answer_of_410_is_gone() {
    let (error, hosts, gone) = send_to_an_iphone(refusal(400, "BadDeviceToken"), refusal(410, "Unregistered")).await;

    assert_eq!(error, None);
    assert_eq!(hosts, BOTH_HOSTS);
    assert_eq!(gone, [IPHONE]);
}

#[tokio::test]
async fn an_outage_on_the_second_host_keeps_the_device() {
    for (outage, cause) in [
        (refusal(503, "ServiceUnavailable").into(), "ServiceUnavailable"),
        (client::failed_connection(), "the connection failed"),
    ] {
        let (error, hosts, gone) = send_to_an_iphone(refusal(400, "BadDeviceToken"), outage).await;

        let error = error.expect("the send reports the outage");
        assert!(
            error.contains(
                "Apple refused the token in the environment `APNS_PRODUCTION` picks, and the other one could not be checked: "
            ),
            "{error}"
        );
        assert!(error.contains(cause), "{error}");
        assert_eq!(hosts, BOTH_HOSTS);
        assert!(gone.is_empty(), "{gone:?}");
    }
}

#[tokio::test]
async fn a_key_for_one_environment_keeps_the_device() {
    // The key isn't for the environment that is asked first.
    let (error, hosts, gone) = send_to_an_iphone(refusal(403, "BadEnvironmentKeyIdInToken"), client::response()).await;
    let error = error.expect("the send reports the key");
    assert!(error.contains("`APNS_PRODUCTION`") && error.contains("`APNS_KEY`"), "{error}");
    assert_eq!(hosts, BOTH_HOSTS[..1]);
    assert!(gone.is_empty(), "{gone:?}");

    // The key is for the first environment only, so the other can't be checked.
    let (error, hosts, gone) =
        send_to_an_iphone(refusal(400, "BadDeviceToken"), refusal(403, "BadEnvironmentKeyIdInToken")).await;
    let error = error.expect("the send reports the key");
    assert!(error.contains("could not be checked") && error.contains("BadEnvironmentKeyIdInToken"), "{error}");
    assert_eq!(hosts, BOTH_HOSTS);
    assert!(gone.is_empty(), "{gone:?}");
}

#[tokio::test]
async fn a_refused_message_fails_the_send_with_the_providers_reason_after_the_other_devices() {
    credentials()
        .scope(async || {
            let http = client::fake()
                .with("oauth2.googleapis.com/*", json!({ "access_token": "ya29.test", "expires_in": 3600 }))
                .with(
                    "fcm.googleapis.com/*",
                    client::sequence()
                        .push(client::response().status(400).json(
                            json!({ "error": { "status": "INVALID_ARGUMENT", "message": "Invalid data payload key" } }),
                        ))
                        .push(json!({ "name": "projects/acme-push/messages/3" })),
                );
            let user =
                User { devices: vec![phone("fcm-token", Platform::Android), phone("next-phone", Platform::Android)] };

            let error = notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap_err();

            http.assert_sent(|request| request.body().windows(10).any(|bytes| bytes == b"next-phone"));

            let error = format!("{error:#}");
            assert!(error.contains("couldn't send the push notification"), "{error}");
            assert!(error.contains("Invalid data payload key"), "{error}");
        })
        .await;
}

#[tokio::test]
async fn the_firebase_key_may_be_the_json_itself() {
    // As Laravel Cloud and other hosts pass it: the file's contents, with `\n` escapes in the key.
    let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/push/firebase.json")).unwrap();
    app(&[("FIREBASE_CREDENTIALS", json.as_str())])
        .scope(async || {
            let http = fake_providers();
            let user = User { devices: vec![phone("fcm-token", Platform::Android)] };

            notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();

            assert!(http.sent().iter().any(|request| request.url().contains("fcm.googleapis.com")));
        })
        .await;
}

#[tokio::test]
async fn missing_credentials_name_the_variable_to_set() {
    app(&[])
        .scope(async || {
            let http = client::fake();
            let user = User { devices: vec![phone("fcm-token", Platform::Android)] };

            let error = notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap_err();

            assert!(error.to_string().contains("FIREBASE_CREDENTIALS"), "{error}");
            http.assert_nothing_sent();
        })
        .await;
}

#[tokio::test]
async fn missing_credentials_for_both_platforms_return_one_error_and_report_the_other() {
    let (app, reports) = reporting(&[]);
    app.scope(async || {
        let http = client::fake();
        let devices = vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)];

        let error = Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap_err();

        assert!(error.to_string().contains("`FIREBASE_CREDENTIALS`"), "{error}");
        http.assert_nothing_sent();
    })
    .await;

    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].contains("`APNS_KEY`"), "{reports:?}");
}

#[tokio::test]
async fn an_unreadable_credential_is_not_repeated_in_the_error() {
    for (key, value, platform) in [
        // As some hosts store them: the JSON as base64, and the key without its `-----BEGIN` line.
        ("FIREBASE_CREDENTIALS", "eyJ0eXBlIjoic2VydmljZV9hY2NvdW50".repeat(20), Platform::Android),
        ("APNS_KEY", "MIGTAgEAMBMGByqGSM49AgEGCCqGSM49".into(), Platform::Ios),
    ] {
        app(&[(key, &value), CREDENTIALS[2]])
            .scope(async || {
                let _http = client::fake().prevent_stray_requests();
                let token = if platform == Platform::Ios { IPHONE } else { "fcm-token" };

                let error = Push::send(vec![phone(token, platform)], PushMessage::new("Hello")).await.unwrap_err();

                let error = format!("{error:#}");
                assert!(error.contains(&format!("`{key}` is neither the key file's contents nor the path")), "{error}");
                assert!(!error.contains(&value), "{error}");
            })
            .await;
    }
}

#[tokio::test]
async fn a_credential_file_that_is_missing_is_named_in_the_error() {
    app(&[("FIREBASE_CREDENTIALS", "storage/firebase.json")])
        .scope(async || {
            let devices = vec![phone("fcm-token", Platform::Android)];

            let error = Push::send(devices, PushMessage::new("Hello")).await.unwrap_err();

            assert!(error.to_string().contains("storage/firebase.json, which can't be read"), "{error}");
        })
        .await;
}

/// The errors the application reported.
type Reports = Arc<Mutex<Vec<String>>>;

/// An application that keeps the errors it reports, for a test to read.
fn reporting(envs: &[(&str, &str)]) -> (Application, Reports) {
    let reports = Reports::default();
    let app = configure(envs)
        .with_errors({
            let reports = Arc::clone(&reports);
            move |errors, _| {
                errors.report_all(move |error| reports.lock().unwrap().push(format!("{error:#}")));
            }
        })
        .create();
    (app, reports)
}

/// How many of the requests were for the phone with this token.
fn sent_to(http: &client::HttpFake, token: &str) -> usize {
    let token = token.as_bytes();
    let has = |bytes: &[u8]| bytes.windows(token.len()).any(|window| window == token);
    http.sent().iter().filter(|request| has(request.url().as_bytes()) || has(request.body())).count()
}

/// Firebase's sign-in, and its answers to the pushes.
fn firebase(answers: impl Into<client::FakeHandler>) -> client::HttpFake {
    client::fake()
        .with("oauth2.googleapis.com/*", json!({ "access_token": "ya29.test", "expires_in": 3600 }))
        .with("fcm.googleapis.com/*", answers)
        .prevent_stray_requests()
}

#[tokio::test]
async fn a_second_try_skips_phones_already_served() {
    credentials()
        .scope(async || {
            let http = firebase(
                client::sequence()
                    .push(json!({ "name": "projects/acme-push/messages/1" }))
                    .push(client::response().status(503))
                    .when_empty(json!({ "name": "projects/acme-push/messages/2" })),
            );
            let devices = vec![phone("first-phone", Platform::Android), phone("second-phone", Platform::Android)];
            // The queue keeps the message as JSON between tries.
            let queued = serde_json::to_string(&PushMessage::new("Receipt approved")).unwrap();
            let message = || serde_json::from_str::<PushMessage>(&queued).unwrap();

            assert!(Push::send(devices.clone(), message()).await.is_err());
            Push::send(devices.clone(), message()).await.unwrap();
            assert_eq!((sent_to(&http, "first-phone"), sent_to(&http, "second-phone")), (1, 2));

            // Every phone is served, so another try sends nothing.
            Push::send(devices.clone(), message()).await.unwrap();
            assert_eq!((sent_to(&http, "first-phone"), sent_to(&http, "second-phone")), (1, 2));

            // The same words in a new message are a new push.
            Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap();
            assert_eq!((sent_to(&http, "first-phone"), sent_to(&http, "second-phone")), (2, 3));
        })
        .await;
}

#[tokio::test]
async fn a_message_queued_by_an_older_version_is_sent_on_each_try() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let queued = json!({ "title": "Receipt approved", "body": null, "url": null, "data": {} });

            for _ in 0..2 {
                let message = serde_json::from_value::<PushMessage>(queued.clone()).unwrap();
                Push::send(vec![phone("fcm-token", Platform::Android)], message).await.unwrap();
            }

            assert_eq!(sent_to(&http, "fcm-token"), 2);
        })
        .await;
}

#[test]
fn messages_that_say_the_same_are_equal() {
    assert_eq!(PushMessage::new("Receipt approved").badge(1), PushMessage::new("Receipt approved").badge(1));
    assert_ne!(PushMessage::new("Receipt approved").badge(1), PushMessage::new("Receipt approved").badge(2));
}

#[tokio::test]
async fn an_unconfigured_platform_does_not_stop_the_other() {
    let (app, reports) = reporting(&CREDENTIALS[1..]);
    app.scope(async || {
        let http = fake_providers();
        let user = User {
            devices: vec![
                phone("fcm-token", Platform::Android),
                phone("other-fcm-token", Platform::Android),
                phone(IPHONE, Platform::Ios),
            ],
        };

        notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap();

        assert_eq!(http.sent().len(), 1);
        assert_eq!(sent_to(&http, IPHONE), 1);
    })
    .await;

    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].contains("`FIREBASE_CREDENTIALS`"), "{reports:?}");
}

#[tokio::test]
async fn a_failed_sign_in_does_not_stop_the_other_platform() {
    // An account of its own, because the process keeps the token of the one the other tests use.
    let account = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/push/firebase.json")).unwrap();
    let mut account: Value = serde_json::from_str(&account).unwrap();
    account["client_email"] = json!("closed@acme-push.iam.gserviceaccount.com");
    app(&[("FIREBASE_CREDENTIALS", &account.to_string()), CREDENTIALS[1], CREDENTIALS[2]])
        .scope(async || {
            let http = client::fake()
                .with("oauth2.googleapis.com/*", client::response().status(404))
                .with("api.sandbox.push.apple.com/*", client::response())
                .prevent_stray_requests();
            let events = laravel::event::fake();
            let user = User {
                devices: vec![
                    phone("fcm-token", Platform::Android),
                    phone("other-fcm-token", Platform::Android),
                    phone(IPHONE, Platform::Ios),
                ],
            };

            let error = notification::to(&user).send(ReceiptApproved { title: "Receipt approved" }).await.unwrap_err();

            // One sign-in for both Android phones, whose 404 says nothing about them.
            assert_eq!(http.sent().iter().filter(|request| request.url().contains("oauth2")).count(), 1);
            assert_eq!(sent_to(&http, IPHONE), 1);
            assert!(events.dispatched::<DeviceGone>().is_empty());
            assert!(format!("{error:#}").contains("couldn't sign in to Firebase"), "{error:#}");
        })
        .await;
}

/// How a [`SlowCache`] behaves.
#[derive(Clone, Copy)]
enum Speed {
    /// Takes a second to save a value.
    Slow,
    /// Takes requests and never answers.
    Hangs,
    /// Can't be reached.
    Down,
}

struct SlowCache(Speed);

impl SlowCache {
    async fn answer(&self) -> laravel::Result<()> {
        match self.0 {
            Speed::Slow => Ok(()),
            Speed::Hangs => std::future::pending().await,
            Speed::Down => Err(laravel::Error::msg("The cache is down.")),
        }
    }
}

impl Store for SlowCache {
    async fn get(&self, _key: &str) -> laravel::Result<Option<String>> {
        self.answer().await?;
        Ok(None)
    }

    async fn put(&self, _key: &str, _value: String, _ttl: Duration) -> laravel::Result<()> {
        self.answer().await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        Ok(())
    }

    async fn add(&self, _key: &str, _value: String, _ttl: Duration) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn increment(&self, _key: &str, _by: i64) -> laravel::Result<Option<i64>> {
        unimplemented!()
    }

    async fn forget(&self, _key: &str) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn flush(&self) -> laravel::Result<()> {
        unimplemented!()
    }
}

fn with_slow_cache(speed: Speed) -> Application {
    configure(&CREDENTIALS)
        .with_config(|config, _| {
            config.cache.add_store("slow", StoreConfig::custom("slow"));
            config.cache.default = "slow".into();
        })
        .with_services(move |app| {
            app.cache().extend("slow", move |_, _| async move { Ok(SlowCache(speed)) });
        })
        .create()
}

// The HTTP fakes answer at once, so the second each phone takes comes from the cache.
#[tokio::test(start_paused = true)]
async fn devices_are_sent_at_the_same_time() {
    with_slow_cache(Speed::Slow)
        .scope(async || {
            let http = fake_providers();
            for (phones, seconds) in [(8, 1), (9, 2)] {
                let devices = (0..phones).map(|n| phone(&format!("phone-{n}"), Platform::Android)).collect();
                let started = Instant::now();

                Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap();

                assert_eq!(started.elapsed().as_secs(), seconds, "for {phones} phones");
            }
            assert_eq!(sent_to(&http, "phone-"), 17);
        })
        .await;
}

#[tokio::test]
async fn a_cache_that_is_down_does_not_stop_the_push() {
    with_slow_cache(Speed::Down)
        .scope(async || {
            let http = fake_providers();

            Push::send(vec![phone("fcm-token", Platform::Android)], PushMessage::new("Hello")).await.unwrap();

            assert_eq!(sent_to(&http, "fcm-token"), 1);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_cache_that_hangs_does_not_use_up_the_jobs_time() {
    with_slow_cache(Speed::Hangs)
        .scope(async || {
            let http = fake_providers();
            let devices = (0..16).map(|n| phone(&format!("phone-{n}"), Platform::Android)).collect();
            let started = Instant::now();

            Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap();

            // One read for all the phones, and one round of saves for each 8, of 2 seconds each.
            assert_eq!(started.elapsed().as_secs(), 6);
            assert_eq!(sent_to(&http, "phone-"), 16);
        })
        .await;
}

#[tokio::test]
async fn the_failures_that_are_not_returned_are_reported() {
    let (app, reports) = reporting(&CREDENTIALS);
    app.scope(async || {
        let denied = json!({ "error": { "status": "PERMISSION_DENIED", "message": "Wrong role" } });
        let _http = client::fake()
            .with("oauth2.googleapis.com/*", json!({ "access_token": "ya29.test", "expires_in": 3600 }))
            .with("fcm.googleapis.com/*", client::response().status(403).json(denied))
            .with("api.sandbox.push.apple.com/*", refusal(503, "ServiceUnavailable"));
        let devices = vec![
            phone("fcm-token", Platform::Android),
            phone("other-fcm-token", Platform::Android),
            phone(IPHONE, Platform::Ios),
        ];

        let error = Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap_err();

        assert!(format!("{error:#}").contains("ServiceUnavailable"), "{error:#}");
    })
    .await;

    // Once for both Android phones.
    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].contains("Wrong role"), "{reports:?}");
}

#[tokio::test]
async fn a_failure_that_can_be_retried_is_returned_first() {
    credentials()
        .scope(async || {
            let refused =
                || client::response().status(400).json(json!({ "error": { "message": "Invalid data payload key" } }));
            let busy = client::response().status(503).json(json!({ "error": { "message": "Try again" } }));
            let _http = firebase(client::sequence().push(refused()).push(busy).push(refused()));
            let devices = ["one", "two", "three"].map(|token| phone(token, Platform::Android)).to_vec();

            let error = Push::send(devices, PushMessage::new("Receipt approved")).await.unwrap_err();

            // The queue ends a job for the 400, and then the second phone would get no other try.
            assert!(format!("{error:#}").contains("Try again"), "{error:#}");
        })
        .await;
}

#[tokio::test]
async fn a_message_without_a_title_fails_before_anything_is_sent() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let user = User { devices: vec![phone("fcm-token", Platform::Android)] };

            let error = notification::to(&user).send(ReceiptApproved { title: " " }).await.unwrap_err();

            assert!(error.to_string().contains("needs a title"), "{error}");
            http.assert_nothing_sent();
        })
        .await;
}

/// The error of a message that `check` refuses, after making sure no request was sent.
async fn refused(message: PushMessage) -> String {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let devices = vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)];

            let error = notification::to(&User { devices }).send(Prepared(message)).await.unwrap_err();

            http.assert_nothing_sent();
            error.to_string()
        })
        .await
}

/// A notification that sends the message it holds.
struct Prepared(PushMessage);

#[notification]
impl Prepared {
    #[via(Push)]
    fn push(&self, _user: &User) -> PushMessage {
        self.0.clone()
    }
}

#[tokio::test]
async fn a_reserved_data_key_fails_before_anything_is_sent() {
    for key in ["aps", "from", "message_type", "google.sent_time", "gcm.message_id"] {
        let error = refused(PushMessage::new("Hello").data(key, "1")).await;
        assert!(error.contains(&format!("data key `{key}` is reserved")), "{error}");
    }
}

#[tokio::test]
async fn a_payload_over_4096_bytes_fails() {
    // Each payload is over the limit by what is added around the text.
    let error = refused(PushMessage::new("Hello").body("a".repeat(4050))).await;
    assert!(error.contains("for Apple is 41") && error.contains("at most 4096"), "{error}");

    let error = refused(PushMessage::new("Hello").apns(json!({ "extra": "a".repeat(4096) }))).await;
    assert!(error.contains("for Apple"), "{error}");
    let error = refused(PushMessage::new("Hello").fcm(json!({ "data": { "extra": "a".repeat(4096) } }))).await;
    assert!(error.contains("for Firebase"), "{error}");
}

#[tokio::test]
async fn a_collapse_key_over_64_bytes_fails() {
    let key = "k".repeat(65);
    let error = refused(PushMessage::new("Hello").collapse(&key)).await;
    assert!(error.contains(&key) && error.contains("is 65 bytes; Apple accepts at most 64"), "{error}");
}

#[tokio::test]
async fn provider_changes_must_be_objects() {
    let error = refused(PushMessage::new("Hello").apns(json!("loud"))).await;
    assert!(error.contains("`apns` value must be a JSON object"), "{error}");
    let error = refused(PushMessage::new("Hello").fcm(json!([1]))).await;
    assert!(error.contains("`fcm` value must be a JSON object"), "{error}");
}

fn seconds_now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_secs()
}

#[tokio::test]
async fn delivery_options_reach_both_providers() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let devices = vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)];
            let message = PushMessage::new("Goal!")
                .badge(1)
                .ttl(Duration::from_secs(600))
                .collapse("k".repeat(64))
                .channel("scores")
                .sound("goal.wav")
                .apns(json!({ "aps": { "interruption-level": "time-sensitive", "badge": 2 } }))
                .fcm(json!({ "token": "another-phone", "android": { "priority": "high" } }));
            // As the queue does.
            let message = serde_json::from_str(&serde_json::to_string(&message).unwrap()).unwrap();
            let before = seconds_now();

            Push::send(devices, message).await.unwrap();

            let sent = http.sent();
            let firebase = sent.iter().find(|request| request.url().contains("fcm.googleapis.com")).unwrap();
            assert_eq!(
                firebase.json::<Value>().unwrap(),
                json!({ "message": {
                    "token": "fcm-token",
                    "notification": { "title": "Goal!" },
                    "data": {},
                    "android": {
                        "ttl": "600s",
                        "collapse_key": "k".repeat(64),
                        "priority": "high",
                        "notification": { "notification_count": 1, "channel_id": "scores", "sound": "goal" },
                    },
                } })
            );

            let apple = sent.iter().find(|request| request.url().contains("push.apple.com")).unwrap();
            let expires: u64 = apple.header("apns-expiration").unwrap().parse().unwrap();
            assert!((before + 600..=seconds_now() + 600).contains(&expires), "{expires}");
            assert_eq!(apple.header("apns-collapse-id"), Some("k".repeat(64).as_str()));
            assert_eq!(
                apple.json::<Value>().unwrap(),
                json!({ "aps": {
                    "alert": { "title": "Goal!" },
                    "sound": "goal.wav",
                    "badge": 2,
                    "interruption-level": "time-sensitive",
                } })
            );
        })
        .await;
}

#[tokio::test]
async fn a_ttl_of_zero_tries_once() {
    credentials()
        .scope(async || {
            let http = fake_providers();
            let devices = vec![phone("fcm-token", Platform::Android), phone(IPHONE, Platform::Ios)];

            Push::send(devices, PushMessage::new("Ring").ttl(Duration::ZERO)).await.unwrap();

            let sent = http.sent();
            let firebase = sent.iter().find(|request| request.url().contains("fcm.googleapis.com")).unwrap();
            assert_eq!(firebase.json::<Value>().unwrap()["message"]["android"]["ttl"], "0s");
            let apple = sent.iter().find(|request| request.url().contains("push.apple.com")).unwrap();
            assert_eq!(apple.header("apns-expiration"), Some("0"));
        })
        .await;
}

#[test]
fn a_queued_message_from_0_13_still_loads() {
    let queued = json!({
        "title": "Receipt approved",
        "body": "Lunch",
        "url": "/receipts/42",
        "data": { "receipt": "42" },
        "badge": 3,
    });

    let message: PushMessage = serde_json::from_value(queued).unwrap();

    let same = PushMessage::new("Receipt approved").body("Lunch").url("/receipts/42").data("receipt", "42").badge(3);
    assert_eq!(message, same);
    assert_ne!(message, same.collapse("receipt-42"));
}

fn base64_url(segment: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bits = 0u32;
    let mut count = 0;
    let mut bytes = Vec::new();
    for c in segment.bytes() {
        bits = (bits << 6) | ALPHABET.iter().position(|&a| a == c).unwrap() as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    bytes
}
