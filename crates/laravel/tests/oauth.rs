use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use lairport::oauth::{IdTokenClaims, IdTokenVerifier};
use laravel::Application;
use laravel::http::client;
use serde_json::{Value, json};

const RSA: &[u8] = include_bytes!("oauth/rsa.pem");
const OTHER_RSA: &[u8] = include_bytes!("oauth/other-rsa.pem");
const EC: &[u8] = include_bytes!("oauth/ec.pem");

const ISSUER: &str = "https://appleid.apple.com";
const APP: &str = "com.acme.app";
const NONCE: &str = "n-0S6WzA2Mj";

fn app() -> Application {
    Application::configure().for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app")).create()
}

fn rsa(pem: &[u8]) -> EncodingKey {
    EncodingKey::from_rsa_pem(pem).unwrap()
}

/// The public half of `key`, as a provider lists it.
fn public(key: &EncodingKey, algorithm: Algorithm, kid: &str) -> Value {
    let mut jwk = Jwk::from_encoding_key(key, algorithm).unwrap();
    jwk.common.key_id = Some(kid.into());
    serde_json::to_value(jwk).unwrap()
}

/// Apple's keys: `rsa` and `ec`.
fn keys() -> Value {
    json!({ "keys": [
        public(&rsa(RSA), Algorithm::RS256, "rsa"),
        public(&EncodingKey::from_ec_pem(EC).unwrap(), Algorithm::ES256, "ec"),
    ] })
}

fn claims() -> Value {
    json!({
        "iss": ISSUER,
        "aud": APP,
        "exp": jsonwebtoken::get_current_timestamp() + 600,
        "iat": jsonwebtoken::get_current_timestamp(),
        "sub": "001234.abcd",
        "email": "taylor@example.com",
        "email_verified": true,
        "name": "Taylor",
        "nonce": NONCE,
        "is_private_email": "true",
    })
}

/// The good claims, with one changed. `null` removes it.
fn claims_with(name: &str, value: Value) -> Value {
    let mut claims = claims();
    if value.is_null() {
        claims.as_object_mut().unwrap().remove(name);
    } else {
        claims[name] = value;
    }
    claims
}

fn sign(claims: &Value, algorithm: Algorithm, key: &EncodingKey, kid: &str) -> String {
    let mut header = Header::new(algorithm);
    header.kid = Some(kid.into());
    jsonwebtoken::encode(&header, claims, key).unwrap()
}

fn token(claims: &Value) -> String {
    sign(claims, Algorithm::RS256, &rsa(RSA), "rsa")
}

/// Verifies `token` against Apple's keys at an address of its own, because the process keeps the
/// keys of each address.
async fn verify(address: &str, token: &str, nonce: Option<&str>) -> laravel::Result<IdTokenClaims> {
    let http = client::fake().with(address, keys()).prevent_stray_requests();
    let verified = IdTokenVerifier::new(ISSUER, APP, address).verify(token, nonce).await;
    assert!(http.sent().len() <= 1);
    verified
}

/// The status and message of the refusal.
fn refusal(verified: laravel::Result<IdTokenClaims>) -> (u16, String) {
    let error = verified.expect_err("the token should be refused");
    (error.status().as_u16(), error.to_string())
}

#[tokio::test]
async fn accepts_good_rs256_and_es256_tokens() {
    app()
        .scope(async || {
            let url = "https://good.test/keys";
            let by_rsa = verify(url, &token(&claims()), Some(NONCE)).await.unwrap();
            assert_eq!(by_rsa.sub, "001234.abcd");
            assert_eq!(by_rsa.email.as_deref(), Some("taylor@example.com"));
            assert_eq!(by_rsa.email_verified, Some(true));
            assert_eq!(by_rsa.name.as_deref(), Some("Taylor"));
            assert_eq!(by_rsa.other["is_private_email"], "true");
            assert_eq!(by_rsa.other["iss"], ISSUER);
            assert!(!by_rsa.other.contains_key("sub"));

            let by_ec = sign(&claims(), Algorithm::ES256, &EncodingKey::from_ec_pem(EC).unwrap(), "ec");
            assert_eq!(verify(url, &by_ec, Some(NONCE)).await.unwrap().sub, "001234.abcd");
        })
        .await;
}

#[tokio::test]
async fn reads_the_forms_that_providers_use() {
    app()
        .scope(async || {
            let url = "https://forms.test/keys";
            let listed = token(&claims_with("aud", json!(["another-app", APP])));
            assert!(verify(url, &listed, Some(NONCE)).await.is_ok());

            // Apple has sent `email_verified` as text.
            let text = token(&claims_with("email_verified", json!("true")));
            assert_eq!(verify(url, &text, Some(NONCE)).await.unwrap().email_verified, Some(true));
            let text = token(&claims_with("email_verified", json!("false")));
            assert_eq!(verify(url, &text, Some(NONCE)).await.unwrap().email_verified, Some(false));

            // A provider library that takes no nonce.
            let without = token(&claims_with("nonce", Value::Null));
            assert!(verify(url, &without, None).await.is_ok());
        })
        .await;
}

#[tokio::test]
async fn refuses_a_token_for_each_wrong_claim() {
    app()
        .scope(async || {
            let url = "https://claims.test/keys";
            let expired = json!(jsonwebtoken::get_current_timestamp() - 120);
            for (name, value, says) in [
                ("iss", json!("https://evil.test"), "`iss`"),
                ("iss", Value::Null, "`iss`"),
                ("aud", json!("com.evil.app"), "`aud`"),
                ("aud", json!(["com.evil.app"]), "`aud`"),
                ("aud", Value::Null, "`aud`"),
                ("exp", expired, "expired"),
                ("exp", Value::Null, "`exp`"),
                ("nonce", json!("another"), "`nonce`"),
                ("nonce", Value::Null, "`nonce`"),
                ("sub", Value::Null, "`sub`"),
                ("sub", json!(""), "`sub`"),
            ] {
                let token = token(&claims_with(name, value.clone()));
                let (status, message) = refusal(verify(url, &token, Some(NONCE)).await);
                assert_eq!(status, 401, "{name} {value}");
                assert!(message.contains(says), "{name} {value}: {message}");
                assert!(!message.contains(&token), "{message}");
            }
        })
        .await;
}

#[tokio::test]
async fn refuses_a_token_that_the_provider_did_not_sign() {
    let app = app();
    app.scope(async || {
        let url = "https://signature.test/keys";
        let good = token(&claims());
        let (message, signature) = good.rsplit_once('.').unwrap();
        let payload = message.split_once('.').unwrap().1;

        let wrong_key = sign(&claims(), Algorithm::RS256, &rsa(OTHER_RSA), "rsa");
        let (status, says) = refusal(verify(url, &wrong_key, Some(NONCE)).await);
        assert_eq!((status, says.contains("signature")), (401, true), "{says}");

        // {"alg":"none","kid":"rsa"}
        let none = format!("eyJhbGciOiJub25lIiwia2lkIjoicnNhIn0.{payload}.");
        assert_eq!(refusal(verify(url, &none, Some(NONCE)).await).0, 401);
        let none = format!("eyJhbGciOiJub25lIiwia2lkIjoicnNhIn0.{payload}.{signature}");
        assert_eq!(refusal(verify(url, &none, Some(NONCE)).await).0, 401);

        // The public key is no secret, so it must not work as one.
        let public = include_bytes!("oauth/rsa.pub.pem");
        let hmac = sign(&claims(), Algorithm::HS256, &EncodingKey::from_secret(public).unwrap(), "rsa");
        let (status, says) = refusal(verify(url, &hmac, Some(NONCE)).await);
        assert_eq!((status, says.contains("algorithm")), (401, true), "{says}");

        // The key says RS256, so its owner's RS512 is refused too.
        let rs512 = sign(&claims(), Algorithm::RS512, &rsa(RSA), "rsa");
        assert_eq!(refusal(verify(url, &rs512, Some(NONCE)).await).0, 401);

        for broken in ["", "a.b", "a.b.c", "not a token"] {
            assert_eq!(refusal(verify(url, broken, Some(NONCE)).await).0, 401, "{broken}");
        }
        let nameless = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims(), &rsa(RSA)).unwrap();
        assert_eq!(refusal(verify(url, &nameless, Some(NONCE)).await).0, 401);
    })
    .await;
}

#[tokio::test]
async fn only_signing_keys_for_rs256_and_es256_count() {
    app()
        .scope(async || {
            let secret = "c2VjcmV0";
            let mut encryption = public(&rsa(RSA), Algorithm::RS256, "encryption");
            encryption["use"] = json!("enc");
            // Entra ID leaves `alg` out.
            let mut bare = public(&rsa(RSA), Algorithm::RS256, "bare");
            bare.as_object_mut().unwrap().remove("alg");
            let url = "https://kinds.test/keys";
            let _http = client::fake()
                .with(
                    url,
                    json!({ "keys": [
                        { "kty": "oct", "k": secret, "alg": "HS256", "kid": "secret" },
                        { "kty": "EC", "crv": "secp256k1", "x": "AA", "y": "AA", "kid": "unknown-curve" },
                        { "kid": 7 },
                        public(&rsa(RSA), Algorithm::RS512, "rs512"),
                        encryption,
                        bare,
                    ] }),
                )
                .prevent_stray_requests();
            let verifier = IdTokenVerifier::new(ISSUER, APP, url);

            let bare = sign(&claims(), Algorithm::RS256, &rsa(RSA), "bare");
            assert!(verifier.verify(&bare, Some(NONCE)).await.is_ok());

            let hmac = sign(&claims(), Algorithm::HS256, &EncodingKey::from_base64_secret(secret).unwrap(), "secret");
            let rs512 = sign(&claims(), Algorithm::RS512, &rsa(RSA), "rs512");
            let encryption = sign(&claims(), Algorithm::RS256, &rsa(RSA), "encryption");
            for token in [hmac, rs512, encryption] {
                let (status, says) = refusal(verifier.verify(&token, Some(NONCE)).await);
                assert_eq!((status, says.contains("RS256 or ES256")), (401, true), "{says}");
            }
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn an_unknown_key_fetches_once_more_and_at_most_once_a_minute() {
    app()
        .scope(async || {
            let url = "https://rotated.test/keys";
            let rotated = json!({ "keys": [public(&rsa(OTHER_RSA), Algorithm::RS256, "rotated")] });
            let http = client::fake()
                .with(url, client::sequence().push(keys()).push(rotated.clone()).when_empty(rotated))
                .prevent_stray_requests();
            let verifier = IdTokenVerifier::new(ISSUER, APP, url);

            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();
            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();
            http.assert_sent_count(1);

            let by_rotated = sign(&claims(), Algorithm::RS256, &rsa(OTHER_RSA), "rotated");
            // Another verifier for the same address shares its keys.
            IdTokenVerifier::new(ISSUER, APP, url).verify(&by_rotated, Some(NONCE)).await.unwrap();
            http.assert_sent_count(2);

            let unknown = sign(&claims(), Algorithm::RS256, &rsa(RSA), "unknown");
            let (status, says) = refusal(verifier.verify(&unknown, Some(NONCE)).await);
            assert_eq!((status, says.contains("key")), (401, true), "{says}");
            http.assert_sent_count(2);

            tokio::time::advance(Duration::from_secs(61)).await;
            assert_eq!(refusal(verifier.verify(&unknown, Some(NONCE)).await).0, 401);
            http.assert_sent_count(3);
            verifier.verify(&by_rotated, Some(NONCE)).await.unwrap();
            http.assert_sent_count(3);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_withdrawn_key_stops_working_within_an_hour() {
    app()
        .scope(async || {
            let url = "https://withdrawn.test/keys";
            let http = client::fake()
                .with(url, client::sequence().push(keys()).when_empty(json!({ "keys": [] })))
                .prevent_stray_requests();
            let verifier = IdTokenVerifier::new(ISSUER, APP, url);
            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();

            tokio::time::advance(Duration::from_secs(60 * 60 + 1)).await;
            assert_eq!(refusal(verifier.verify(&token(&claims()), Some(NONCE)).await).0, 401);
            http.assert_sent_count(2);
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn keys_that_cannot_be_fetched_are_a_503() {
    app()
        .scope(async || {
            let url = "https://down.test/keys";
            let http = client::fake()
                .with(
                    url,
                    client::sequence()
                        .push(500)
                        .push(client::failed_connection())
                        .push("<html>")
                        .push(json!({ "error": "gone" }))
                        .push(keys())
                        .when_empty(500),
                )
                .prevent_stray_requests();
            let verifier = IdTokenVerifier::new(ISSUER, APP, url);
            for _ in 0..4 {
                let (status, says) = refusal(verifier.verify(&token(&claims()), Some(NONCE)).await);
                assert_eq!((status, says.contains(url)), (503, true), "{says}");
            }
            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();
            http.assert_sent_count(5);

            // A key that could be new can't be checked now, and the keys at hand still work.
            let unknown = sign(&claims(), Algorithm::RS256, &rsa(OTHER_RSA), "new");
            assert_eq!(refusal(verifier.verify(&unknown, Some(NONCE)).await).0, 503);
            assert_eq!(refusal(verifier.verify(&unknown, Some(NONCE)).await).0, 503);
            http.assert_sent_count(6);
            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();
        })
        .await;
}

/// A provider that takes a moment to answer, and the count of its answers. A fake answers at once,
/// before a second sign-in can ask.
///
/// Its first answer lists `keys()`. Later ones also list `OTHER_RSA` as `rotated`.
fn slow_provider() -> (String, Arc<AtomicUsize>) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/keys", server.local_addr().unwrap());
    let answers = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&answers);
    std::thread::spawn(move || {
        for connection in server.incoming() {
            let count = Arc::clone(&count);
            std::thread::spawn(move || {
                let mut connection = connection.unwrap();
                let _ = connection.read(&mut [0; 4096]).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                let mut body = keys();
                if count.fetch_add(1, Ordering::SeqCst) > 0 {
                    let rotated = public(&rsa(OTHER_RSA), Algorithm::RS256, "rotated");
                    body["keys"].as_array_mut().unwrap().push(rotated);
                }
                let body = body.to_string();
                write!(
                    connection,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
        }
    });
    (url, answers)
}

#[tokio::test]
async fn sign_ins_at_the_same_time_share_one_fetch() {
    app()
        .scope(async || {
            let (url, answers) = slow_provider();
            let verifier = IdTokenVerifier::new(ISSUER, APP, &url);
            let token = token(&claims());

            let (first, second) =
                tokio::join!(verifier.verify(&token, Some(NONCE)), verifier.verify(&token, Some(NONCE)));
            first.unwrap();
            second.unwrap();
            assert_eq!(answers.load(Ordering::SeqCst), 1);
        })
        .await;
}

#[tokio::test]
async fn a_dropped_sign_in_does_not_stop_its_fetch() {
    app()
        .scope(async || {
            let (url, answers) = slow_provider();
            let verifier = IdTokenVerifier::new(ISSUER, APP, &url);
            let rotated = sign(&claims(), Algorithm::RS256, &rsa(OTHER_RSA), "rotated");
            verifier.verify(&token(&claims()), Some(NONCE)).await.unwrap();

            // The provider has a new key, and a phone disconnects during the fetch for it.
            let dropped = tokio::time::timeout(Duration::from_millis(30), verifier.verify(&rotated, Some(NONCE))).await;
            assert!(dropped.is_err());

            verifier.verify(&rotated, Some(NONCE)).await.unwrap();
            assert_eq!(answers.load(Ordering::SeqCst), 2);
        })
        .await;
}
