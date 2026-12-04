//! A small App Store Connect API client, signed in with an API key's .p8 file.
//! https://developer.apple.com/documentation/appstoreconnectapi

use std::path::PathBuf;

use miette::{Result, miette};
use serde_json::{Value, json};
use ureq::Agent;

/// Overrides the App Store Connect host, for tests.
const API_ENV: &str = "LARAVEL_MOBILE_APPLE_API";

const KEY_HELP: &str = "create an API key in App Store Connect (Users and Access, Integrations, App Store Connect API) \
                        with the App Manager role. Set APPLE_API_KEY to its key ID and APPLE_API_ISSUER to the issuer \
                        ID, and save the .p8 to ~/.appstoreconnect/private_keys/ or set APPLE_API_KEY_PATH to it";

/// The App Store Connect API key from the environment, as altool and Xcode read it.
pub struct ApiKey {
    pub id: String,
    pub issuer: String,
    /// The .p8 file: `APPLE_API_KEY_PATH`, else `~/.appstoreconnect/private_keys/AuthKey_<id>.p8`.
    pub path: PathBuf,
}

impl ApiKey {
    pub fn find() -> Result<Self> {
        let id = env("APPLE_API_KEY")?;
        let issuer = env("APPLE_API_ISSUER")?;
        let path =
            std::env::var_os("APPLE_API_KEY_PATH").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
                home.join(format!(".appstoreconnect/private_keys/AuthKey_{id}.p8"))
            });
        Ok(Self { id, issuer, path })
    }
}

fn env(name: &str) -> Result<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty()).ok_or_else(|| {
        miette!(
            code = "app_store::no_key",
            help = KEY_HELP,
            "{name} is not set, so App Store Connect cannot tell who you are"
        )
    })
}

/// A bundle ID registered in the Apple developer account.
pub struct BundleId {
    /// The team the bundle ID belongs to (Apple's `seedId`).
    pub team: String,
}

pub struct AppStore {
    agent: Agent,
    token: String,
    base: String,
}

impl AppStore {
    /// Signs a token with the key. App Store Connect accepts it for at most 20 minutes.
    pub fn sign_in(key: &ApiKey) -> Result<Self> {
        let pem = std::fs::read(&key.path).map_err(|_| {
            miette!(
                code = "app_store::no_key_file",
                help = format!(
                    "download AuthKey_{}.p8 from App Store Connect (it can only be downloaded once) and save it there, or set APPLE_API_KEY_PATH to it",
                    key.id
                ),
                "the private key for {} is not at {}",
                key.id,
                key.path.display()
            )
        })?;
        let encoding = jsonwebtoken::EncodingKey::from_ec_pem(&pem).map_err(|_| {
            miette!(
                code = "app_store::invalid_key_file",
                help = "use the AuthKey_<key ID>.p8 file App Store Connect downloaded, unchanged",
                "{} is not an App Store Connect private key",
                key.path.display()
            )
        })?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let claims = json!({ "iss": key.issuer, "iat": now, "exp": now + 1200, "aud": "appstoreconnect-v1" });
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
        header.kid = Some(key.id.clone());
        let token = jsonwebtoken::encode(&header, &claims, &encoding)
            .map_err(|error| miette!("cannot sign the App Store Connect token: {error}"))?;
        let agent: Agent = Agent::config_builder().http_status_as_error(false).build().into();
        let base = std::env::var(API_ENV).unwrap_or_else(|_| "https://api.appstoreconnect.apple.com".into());
        Ok(Self { agent, token, base })
    }

    /// The registered bundle ID with exactly this identifier, if any.
    pub fn bundle_id(&self, identifier: &str) -> Result<Option<BundleId>> {
        let body = self.get(&format!("/v1/bundleIds?filter[identifier]={identifier}&limit=200"), "read bundle IDs")?;
        // The filter also matches identifiers that start with this one.
        Ok(data(&body)
            .find(|item| item["attributes"]["identifier"] == identifier)
            .map(|item| BundleId { team: item["attributes"]["seedId"].as_str().unwrap_or_default().to_owned() }))
    }

    /// The name of the App Store Connect app for this bundle ID, if one has been created.
    pub fn app_name(&self, identifier: &str) -> Result<Option<String>> {
        let body = self.get(&format!("/v1/apps?filter[bundleId]={identifier}"), "read apps")?;
        Ok(data(&body)
            .find(|item| item["attributes"]["bundleId"] == identifier)
            .map(|item| item["attributes"]["name"].as_str().unwrap_or(identifier).to_owned()))
    }

    fn get(&self, path: &str, action: &str) -> Result<Value> {
        let response = self
            .agent
            .get(&format!("{}{path}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call();
        let mut response = response.map_err(|error| {
            miette!(code = "app_store::network", help = "check your internet connection", "cannot {action}: {error}")
        })?;
        let status = response.status();
        let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(body);
        }
        let message = body["errors"][0]["detail"].as_str().unwrap_or("no details").to_owned();
        let help = match status.as_u16() {
            401 => {
                "check that APPLE_API_ISSUER is the issuer ID shown above the keys in App Store Connect, and that the key has not been revoked"
            }
            403 => "give the key the App Manager or Admin role in App Store Connect (Users and Access, Integrations)",
            _ => "the message from App Store Connect says what to change",
        };
        Err(miette!(code = "app_store::api", help = help, "App Store Connect could not {action} ({status}): {message}"))
    }
}

fn data(body: &Value) -> impl Iterator<Item = &Value> {
    body["data"].as_array().into_iter().flatten()
}
