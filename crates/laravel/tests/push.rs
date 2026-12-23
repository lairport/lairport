use std::io::Write;
use std::sync::{Arc, Mutex};

use lairport::NativeServiceProvider;
use lairport::push::{Device, DeviceGone, Platform, Push, PushMessage};
use laravel::Application;
use laravel::http::client;
use laravel::notification;
use laravel::notification::Receives;
use serde_json::{Value, json};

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

fn app(envs: &[(&str, &str)]) -> Application {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app"))
        .with_envs(envs.iter().copied())
        .with_providers(|providers| {
            providers.add(NativeServiceProvider);
        })
        .create()
}

fn credentials() -> Application {
    app(&[
        ("FIREBASE_CREDENTIALS", "../push/firebase.json"),
        ("APNS_KEY", "../push/AuthKey_TEST123456.p8"),
        ("APNS_KEY_ID", "TEST123456"),
    ])
}

/// An APNs device token: 64 hex digits.
const IPHONE: &str = "6f3a9c1e2b4d5f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8";
const OLD_IPHONE: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn phone(token: &str, platform: Platform) -> Device {
    Device { token: token.into(), platform }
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
