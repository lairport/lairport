//! Checks the ID token of a sign-in that the app made with a provider such as Apple, Auth0, or
//! Entra ID.
//!
//! The app signs in with `native.oauth.signIn()` and posts the ID token to your server. Anyone can
//! post a token, so a token that is only decoded, and not verified, lets anyone sign in as anyone.
//! [`IdTokenVerifier`] checks that the provider signed it, for your app, for this sign-in, and that
//! it has not expired.
//!
//! Add the `oauth` feature of `lairport-laravel` in `Cargo.toml`. Then make a nonce on the server,
//! keep it in the session, and give it to the page:
//!
//! ```
//! use lairport::oauth::{IdTokenClaims, IdTokenVerifier};
//! use laravel::auth::Auth;
//! use laravel::http::Redirect;
//! use laravel::inertia::{self, Page, props};
//! use laravel::session::Session;
//! use laravel::validation::Valid;
//! # use laravel::auth::Authenticatable;
//! # use laravel::hash::PasswordHash;
//! # #[derive(Clone)]
//! # struct User { id: u64 }
//! # impl Authenticatable for User {
//! #     type Id = u64;
//! #     fn auth_id(&self) -> u64 { self.id }
//! #     fn auth_password(&self) -> Option<&PasswordHash> { None }
//! #     fn remember_token(&self) -> Option<&str> { None }
//! # }
//! # impl User {
//! #     async fn for_sign_in(_: &IdTokenClaims) -> laravel::Result<Self> { Ok(Self { id: 1 }) }
//! # }
//! # struct Users;
//! # impl laravel::auth::UserProvider for Users {
//! #     type User = User;
//! #     async fn find(&self, id: &u64) -> laravel::Result<Option<User>> { Ok(Some(User { id: *id })) }
//! #     async fn find_for_login(&self, _: &str) -> laravel::Result<Option<User>> { Ok(None) }
//! #     async fn update_password(&self, _: &User, _: &PasswordHash) -> laravel::Result<()> { Ok(()) }
//! #     async fn update_remember_token(&self, _: &User, _: &str) -> laravel::Result<()> { Ok(()) }
//! # }
//!
//! #[laravel::input]
//! #[validate(anyone)]
//! pub struct SignIn {
//!     #[validate(required)]
//!     id_token: String,
//! }
//!
//! pub async fn create(session: Session) -> Page {
//!     let nonce = session.get::<String>("oauth_nonce").unwrap_or_else(|| laravel::str::random(40));
//!     session.put("oauth_nonce", &nonce);
//!
//!     inertia::render("auth/Mobile", props! { nonce })
//! }
//!
//! pub async fn store(session: Session, auth: Auth<User>, Valid(input): Valid<SignIn>) -> laravel::Result<Redirect> {
//!     // Without a nonce, stop here: `verify` does not check the nonce when it gets `None`.
//!     let nonce = session
//!         .get::<String>("oauth_nonce")
//!         .ok_or_else(|| laravel::abort_with(401, "The sign-in has expired. Load the page again."))?;
//!
//!     let claims = IdTokenVerifier::new(
//!         "https://acme.us.auth0.com/",
//!         "k3Yb…",
//!         "https://acme.us.auth0.com/.well-known/jwks.json",
//!     )
//!     .verify(&input.id_token, Some(&nonce))
//!     .await?;
//!
//!     // Find or create your user by `claims.sub`, which never changes. An email address can.
//!     let user = User::for_sign_in(&claims).await?;
//!     auth.login(&user).await?;
//!
//!     // A token works once. Until then the nonce stays, so the page can try a failed sign-in again.
//!     session.forget("oauth_nonce");
//!
//!     Ok(Redirect::to("/"))
//! }
//! #
//! # // A sign-in that failed because the provider was down can be tried again. A used token can't.
//! # #[tokio::main]
//! # async fn main() {
//! #     use jsonwebtoken::{Algorithm, EncodingKey, Header, jwk::Jwk};
//! #     use laravel::{http::client, testing::prelude::*};
//! #     use serde_json::json;
//! #     let app = laravel::Application::configure()
//! #         .for_testing(env!("CARGO_MANIFEST_DIR"))
//! #         .with_services(|app| { app.singleton(|_| async { Ok(Users) }); })
//! #         .with_auth(|auth, _| { auth.session::<Users>(); })
//! #         .with_routing(|routing, _| { routing.web(|route| { route.post("/auth/mobile", store); }); })
//! #         .create();
//! #     let pem = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oauth/ec.pem")).unwrap();
//! #     let key = EncodingKey::from_ec_pem(&pem).unwrap();
//! #     let mut public = Jwk::from_encoding_key(&key, Algorithm::ES256).unwrap();
//! #     public.common.key_id = Some("key".into());
//! #     let claims = json!({
//! #         "iss": "https://acme.us.auth0.com/", "aud": "k3Yb…", "sub": "auth0|1", "nonce": "n-0S6WzA2Mj",
//! #         "exp": jsonwebtoken::get_current_timestamp() + 600,
//! #     });
//! #     let mut header = Header::new(Algorithm::ES256);
//! #     header.kid = Some("key".into());
//! #     let input = json!({ "id_token": jsonwebtoken::encode(&header, &claims, &key).unwrap() });
//! #     app.scope(async || {
//! #         let answers = client::sequence().push(500).push(json!({ "keys": [public] }));
//! #         let _http = client::fake().with("https://acme.us.auth0.com/.well-known/jwks.json", answers);
//! #         let session = json!({ "oauth_nonce": "n-0S6WzA2Mj" });
//! #         let down = app.post("/auth/mobile").with_session(session).json(&input).await;
//! #         down.assert_status(503);
//! #         let signed_in = app.post("/auth/mobile").with_cookies_from(&down).json(&input).await;
//! #         signed_in.assert_redirect();
//! #         app.post("/auth/mobile").with_cookies_from(&signed_in).json(&input).await.assert_status(401);
//! #     }).await;
//! # }
//! ```
//!
//! The page passes the nonce to the provider, which puts it in the token:
//!
//! ```ts
//! const tokens = await native.oauth.signIn({
//!     authorizeUrl: 'https://acme.us.auth0.com/authorize',
//!     tokenUrl: 'https://acme.us.auth0.com/oauth/token',
//!     clientId: 'k3Yb…',
//!     scopes: ['openid', 'profile', 'email'],
//!     params: { nonce },
//! });
//!
//! if (tokens) {
//!     router.post('/auth/mobile', { id_token: tokens.idToken });
//! }
//! ```

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jsonwebtoken::errors::{Error, ErrorKind};
use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve, Jwk, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use laravel::http::client;
use laravel::task;
use serde_json::{Map, Value};
use tokio::time::Instant;

/// How long fetched keys are used, so a key that the provider withdraws stops working.
const KEYS_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// How long to wait before unknown key IDs, which anyone can send, fetch the keys again.
const REFETCH_AFTER: Duration = Duration::from_secs(60);

/// Verifies the ID tokens of one provider for one app. See the [module's example](self).
///
/// The provider's keys stay in the process for up to an hour, for each JWKS address, so you can
/// make a verifier for each request.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct IdTokenVerifier {
    issuer: String,
    audience: String,
    jwks_url: String,
}

/// What a verified ID token says about the person who signed in.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct IdTokenClaims {
    /// The provider's ID for the person. It never changes, so find your user by it.
    pub sub: String,
    pub email: Option<String>,
    /// Whether the provider checked that the email address belongs to the person. Do not connect
    /// the sign-in to an existing user by email unless this is `Some(true)`.
    pub email_verified: Option<bool>,
    pub name: Option<String>,
    /// Every other claim in the token, by its name.
    pub other: Map<String, Value>,
}

impl IdTokenVerifier {
    /// A verifier for tokens that `issuer` signs for `audience`, with the keys at `jwks_url`.
    ///
    /// The provider's `/.well-known/openid-configuration` lists the `issuer`, which must match to
    /// the last slash, and the `jwks_uri`. The audience is your client ID. For Sign in with Apple
    /// in the app, it is `app.id` from `lairport.toml`:
    ///
    /// ```
    /// # use lairport::oauth::IdTokenVerifier;
    /// IdTokenVerifier::new("https://appleid.apple.com", "com.acme.app", "https://appleid.apple.com/auth/keys");
    /// ```
    #[must_use]
    pub fn new(issuer: &str, audience: &str, jwks_url: &str) -> Self {
        Self { issuer: issuer.into(), audience: audience.into(), jwks_url: jwks_url.into() }
    }

    /// Checks the token's signature, issuer, audience, expiry, and `nonce`, and returns its claims.
    ///
    /// Pass the nonce that your server made for this sign-in. It ties the token to the session, so
    /// a token taken from somewhere else does not work. Pass `None`, which skips that check, only
    /// for a provider library that takes no nonce, such as Google's on Android. Never pass `None`
    /// because the session has no nonce.
    ///
    /// Only RS256 and ES256 signatures are accepted. An expired token still works for a minute, for
    /// clocks that differ.
    ///
    /// # Errors
    ///
    /// A token that fails a check is a `401` error that names the check. When the provider's keys
    /// can't be fetched, the error is a `503`.
    pub async fn verify(&self, token: &str, nonce: Option<&str>) -> laravel::Result<IdTokenClaims> {
        let header = jsonwebtoken::decode_header(token).map_err(|error| self.refusal(&error))?;
        let kid = header.kid.ok_or_else(|| refused("The ID token doesn't name the key that signed it."))?;
        let key = cache(&self.jwks_url).key(&self.jwks_url, &kid).await?;

        // The token's own `alg` is the sender's choice, so the key decides.
        let algorithm =
            algorithm(&key).ok_or_else(|| refused("The ID token's key is not a signing key for RS256 or ES256."))?;
        let key = DecodingKey::from_jwk(&key).map_err(|error| unavailable(&self.jwks_url, error))?;
        let mut validation = Validation::new(algorithm);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);
        validation.set_required_spec_claims(&["iss", "aud", "exp"]);
        let mut claims = jsonwebtoken::decode::<Map<String, Value>>(token, &key, &validation)
            .map_err(|error| self.refusal(&error))?
            .claims;

        if nonce.is_some() && claims.get("nonce").and_then(Value::as_str) != nonce {
            return Err(refused("The ID token's `nonce` is not the one of this sign-in. Sign in again."));
        }
        Ok(IdTokenClaims {
            sub: text(&mut claims, "sub")
                .filter(|sub| !sub.is_empty())
                .ok_or_else(|| refused("The ID token has no `sub`, the ID of the person."))?,
            email: text(&mut claims, "email"),
            email_verified: claims.remove("email_verified").and_then(|verified| match verified {
                Value::Bool(verified) => Some(verified),
                // Apple's documentation allows text here.
                Value::String(verified) => verified.parse().ok(),
                _ => None,
            }),
            name: text(&mut claims, "name"),
            other: claims,
        })
    }

    /// What the token failed, without the token.
    fn refusal(&self, error: &Error) -> laravel::Error {
        let Self { issuer, audience, .. } = self;
        refused(match error.kind() {
            ErrorKind::ExpiredSignature => "The ID token has expired. Sign in again.".to_owned(),
            ErrorKind::InvalidSignature => "The ID token's signature is wrong.".to_owned(),
            ErrorKind::InvalidAlgorithm => "The ID token's algorithm is not the one of its key.".to_owned(),
            ErrorKind::InvalidIssuer => {
                format!("The ID token's `iss` is not `{issuer}`, the issuer given to `IdTokenVerifier::new`.")
            }
            ErrorKind::InvalidAudience => {
                format!("The ID token's `aud` is not `{audience}`, the audience given to `IdTokenVerifier::new`.")
            }
            ErrorKind::MissingRequiredClaim(claim) | ErrorKind::InvalidClaimFormat(claim) => {
                format!("The ID token has no usable `{claim}`.")
            }
            _ => "The ID token can't be read. Send the provider's ID token, not its access token.".to_owned(),
        })
    }
}

fn text(claims: &mut Map<String, Value>, name: &str) -> Option<String> {
    claims.remove(name).and_then(|value| value.as_str().map(str::to_owned))
}

fn refused(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(401, message)
}

fn unknown_key() -> laravel::Error {
    refused("The ID token is signed with a key that the provider doesn't list.")
}

/// The context is for the log. Responses leave it out.
fn unavailable(url: &str, reason: impl std::fmt::Display) -> laravel::Error {
    laravel::abort_with(503, "The sign-in provider's keys can't be fetched. Try again in a minute.").context(format!(
        "the keys at {url}, the JWKS address given to `IdTokenVerifier::new`, can't be used: {reason}"
    ))
}

/// The algorithm a key signs with, when it is one that ID tokens may use.
fn algorithm(key: &Jwk) -> Option<Algorithm> {
    if !matches!(key.common.public_key_use, None | Some(PublicKeyUse::Signature)) {
        return None;
    }
    match (&key.algorithm, key.common.key_algorithm) {
        (AlgorithmParameters::RSA(_), None | Some(KeyAlgorithm::RS256)) => Some(Algorithm::RS256),
        (AlgorithmParameters::EllipticCurve(key), None | Some(KeyAlgorithm::ES256))
            if key.curve == EllipticCurve::P256 =>
        {
            Some(Algorithm::ES256)
        }
        _ => None,
    }
}

/// The keys of one JWKS address.
#[derive(Default)]
struct KeyCache {
    keys: Mutex<Keys>,
    /// Held while the keys are fetched, so sign-ins at the same time share one fetch.
    fetching: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Default)]
struct Keys {
    list: Vec<Jwk>,
    fetched: Option<Instant>,
    /// When an unknown key ID last fetched the keys again.
    refetched: Option<Instant>,
    failed: Option<Instant>,
}

/// The process's keys for `url`.
fn cache(url: &str) -> Arc<KeyCache> {
    static CACHES: LazyLock<Mutex<HashMap<String, Arc<KeyCache>>>> = LazyLock::new(Mutex::default);

    let mut caches = CACHES.lock().unwrap_or_else(PoisonError::into_inner);
    caches.entry(url.to_owned()).or_default().clone()
}

impl KeyCache {
    async fn key(self: Arc<Self>, url: &str, kid: &str) -> laravel::Result<Jwk> {
        if let Some(key) = self.keys().find(kid) {
            return Ok(key);
        }
        let asked = Instant::now();
        let fetching = self.fetching.clone().lock_owned().await;
        {
            let mut keys = self.keys();
            if let Some(key) = keys.find(kid) {
                return Ok(key);
            }
            // The fetch this one waited for has failed. Its own would only keep the next one waiting.
            if keys.failed.is_some_and(|failed| failed > asked) {
                return Err(unavailable(url, "the last request for them failed"));
            }
            if keys.fresh() {
                if let Some(refetched) = keys.refetched.filter(|at| at.elapsed() < REFETCH_AFTER) {
                    return Err(if keys.failed.is_some_and(|failed| failed >= refetched) {
                        unavailable(url, "the last request for them failed")
                    } else {
                        unknown_key()
                    });
                }
                keys.refetched = Some(Instant::now());
            }
        }
        // In a task of its own, so a dropped connection doesn't stop the fetch and still count as the
        // one of this minute.
        let fetched = task::spawn({
            let (cache, url) = (self.clone(), url.to_owned());
            async move {
                let _fetching = fetching;
                let fetched = fetch(&url).await;
                let mut keys = cache.keys();
                match fetched {
                    Ok(list) => {
                        keys.list = list;
                        keys.fetched = Some(Instant::now());
                        keys.failed = None;
                        Ok(())
                    }
                    Err(reason) => {
                        keys.failed = Some(Instant::now());
                        Err(reason)
                    }
                }
            }
        });
        fetched.await?.map_err(|reason| unavailable(url, reason))?;
        self.keys().find(kid).ok_or_else(unknown_key)
    }

    fn keys(&self) -> MutexGuard<'_, Keys> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Keys {
    fn fresh(&self) -> bool {
        self.fetched.is_some_and(|fetched| fetched.elapsed() < KEYS_LIFETIME)
    }

    fn find(&self, kid: &str) -> Option<Jwk> {
        self.list.iter().find(|key| self.fresh() && key.common.key_id.as_deref() == Some(kid)).cloned()
    }
}

/// The keys at `url`, without those of a kind this version doesn't know.
async fn fetch(url: &str) -> Result<Vec<Jwk>, String> {
    let response = client::get(url)
        .accept_json()
        .timeout(Duration::from_secs(10))
        .ensure_successful()
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let mut answer: Value = response.json().map_err(|error| error.to_string())?;
    let Some(Value::Array(keys)) = answer.get_mut("keys").map(Value::take) else {
        return Err("the answer has no list of `keys`".to_owned());
    };
    Ok(keys.into_iter().filter_map(|key| serde_json::from_value(key).ok()).collect())
}
