//! A small App Store Connect API client, signed in with an API key's .p8 file.
//! https://developer.apple.com/documentation/appstoreconnectapi

use std::cell::RefCell;
use std::path::PathBuf;

use miette::{Result, miette};
use serde_json::{Value, json};
use ureq::Agent;
use ureq::http::Response;

use crate::{cloud, http};

/// Overrides the App Store Connect host, for tests.
const API_ENV: &str = "LAIRPORT_APPLE_API";

const KEY_HELP: &str = "create an API key in App Store Connect (Users and Access, Integrations, App Store Connect API) \
                        with the App Manager role. Set APPLE_API_KEY to its key ID and APPLE_API_ISSUER to the issuer \
                        ID, and save the .p8 to ~/.appstoreconnect/private_keys/ or set APPLE_API_KEY_PATH to it";

/// How long one token is used, in seconds. Waiting for a build takes longer than any token lasts.
const TOKEN_AGE: u64 = 5 * 60;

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
                let home = std::env::home_dir().unwrap_or_default();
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
    key_id: String,
    issuer: String,
    encoding: jsonwebtoken::EncodingKey,
    /// The last token, and when it was signed.
    token: RefCell<Option<(u64, String)>>,
    base: String,
}

impl AppStore {
    /// Reads the private key that signs each request's token.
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
        let agent = http::agent();
        let base = std::env::var(API_ENV).unwrap_or_else(|_| "https://api.appstoreconnect.apple.com".into());
        let (key_id, issuer) = (key.id.clone(), key.issuer.clone());
        Ok(Self { agent, key_id, issuer, encoding, token: RefCell::default(), base })
    }

    /// The token for a request at `now`, in seconds since 1970: the last one, or a new one when that
    /// is 5 minutes old.
    fn token(&self, now: u64) -> Result<String> {
        if let Some((signed, token)) = &*self.token.borrow()
            && now.abs_diff(*signed) < TOKEN_AGE
        {
            return Ok(token.clone());
        }
        // A minute back, because Apple refuses a token from a clock that runs ahead of its own.
        let claims = json!({ "iss": self.issuer, "iat": now - 60, "exp": now + 600, "aud": "appstoreconnect-v1" });
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
        header.kid = Some(self.key_id.clone());
        let token = jsonwebtoken::encode(&header, &claims, &self.encoding).map_err(|error| {
            miette!(
                code = "app_store::bad_key",
                help = "check that APPLE_API_KEY points to the .p8 key App Store Connect gave you",
                "cannot sign the App Store Connect token: {error}"
            )
        })?;
        *self.token.borrow_mut() = Some((now, token.clone()));
        Ok(token)
    }

    fn authorization(&self) -> Result<String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Ok(format!("Bearer {}", self.token(now.as_secs())?))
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

    /// The App Store Connect ID of the app for this bundle ID, if one has been created.
    pub fn app_id(&self, identifier: &str) -> Result<Option<String>> {
        let body = self.get(&format!("/v1/apps?filter[bundleId]={identifier}"), "read apps")?;
        Ok(data(&body)
            .find(|item| item["attributes"]["bundleId"] == identifier)
            .and_then(|item| item["id"].as_str().map(str::to_owned)))
    }

    /// The IDs of the app's TestFlight groups with these names, in order. A name the app has no
    /// group for fails, listing the groups it has.
    pub fn beta_groups(&self, app: &str, names: &[String]) -> Result<Vec<String>> {
        let body = self.get(&format!("/v1/betaGroups?filter[app]={app}&limit=200"), "read TestFlight groups")?;
        let groups: Vec<(&str, &str)> = data(&body)
            .filter_map(|group| Some((group["attributes"]["name"].as_str()?, group["id"].as_str()?)))
            .collect();
        names
            .iter()
            .map(|name| {
                groups.iter().find(|(group, _)| group == name).map(|(_, id)| (*id).to_owned()).ok_or_else(|| {
                    let known: Vec<&str> = groups.iter().map(|(group, _)| *group).collect();
                    miette!(
                        code = "submit::unknown_testflight_group",
                        help = match known.is_empty() {
                            true => "create it in App Store Connect under TestFlight".to_owned(),
                            false => format!("use one of the app's groups: {}", known.join(", ")),
                        },
                        "the app has no TestFlight group called `{name}`, which release.testflight_groups names"
                    )
                })
            })
            .collect()
    }

    /// The ID of build `build` of version `version` once Apple has processed it; `None` while
    /// it hasn't appeared, is still processing, or App Store Connect can't be reached.
    pub fn processed_build(&self, app: &str, version: &str, build: &str) -> Result<Option<String>> {
        let url = format!(
            "{}/v1/builds?filter[app]={app}&filter[version]={build}&filter[preReleaseVersion.version]={version}",
            self.base
        );
        // Sent once, as the caller asks again until the build is ready.
        let response = match self.agent.get(&url).header("Authorization", self.authorization()?).call() {
            Ok(response) if !cloud::transient(response.status().as_u16()) => http::text(response),
            _ => return Ok(None),
        };
        let body = accepted(response, "read builds")?;
        let Some(found) = data(&body).next() else { return Ok(None) };
        match found["attributes"]["processingState"].as_str() {
            Some("VALID") if found["attributes"]["usesNonExemptEncryption"].is_null() => Err(miette!(
                code = "submit::missing_compliance",
                help = "answer it in App Store Connect under TestFlight, then add the build to its groups there. For later \
                        builds, set `ITSAppUsesNonExemptEncryption` under [ios.info_plist] in lairport.toml",
                "the upload worked, but build {build} waits for an export compliance answer"
            )),
            Some("VALID") => Ok(found["id"].as_str().map(str::to_owned)),
            Some(state @ ("FAILED" | "INVALID")) => Err(miette!(
                code = "submit::build_rejected",
                help = "App Store Connect's email about this build says why",
                "Apple could not process build {build} ({state})"
            )),
            _ => Ok(None),
        }
    }

    /// The highest build number App Store Connect has for the iOS app, or for one `version` of it;
    /// 0 for none. Of a number such as `7.1`, only the 7 counts.
    pub fn highest_build(&self, app: &str, version: Option<&str>) -> Result<u64> {
        let mut path = format!(
            "/v1/builds?filter[app]={app}&filter[preReleaseVersion.platform]=IOS&fields[builds]=version&limit=200"
        );
        if let Some(version) = version {
            path.push_str(&format!("&filter[preReleaseVersion.version]={version}"));
        }
        let mut highest = 0;
        loop {
            let body = self.get(&path, "read builds")?;
            for build in data(&body) {
                let number = build["attributes"]["version"].as_str().unwrap_or_default();
                let first = number.split('.').next().and_then(|first| first.parse().ok()).ok_or_else(|| {
                    miette!(
                        code = "app_store::unexpected_answer",
                        help = "look up the highest build number in App Store Connect under TestFlight",
                        "App Store Connect has a build with the number `{number}`, which is not a number"
                    )
                })?;
                highest = highest.max(first);
            }
            let Some(next) = body["links"]["next"].as_str() else { return Ok(highest) };
            path = next
                .strip_prefix(&self.base)
                .ok_or_else(|| {
                    miette!(
                        code = "app_store::unexpected_answer",
                        help = "look up the highest build number in App Store Connect under TestFlight",
                        "App Store Connect's next page of builds is at another address: {next}"
                    )
                })?
                .to_owned();
        }
    }

    /// Gives these TestFlight groups the build.
    pub fn add_to_groups(&self, build: &str, groups: &[String]) -> Result<()> {
        let data: Vec<Value> = groups.iter().map(|id| json!({ "type": "betaGroups", "id": id })).collect();
        self.send(
            "POST",
            &format!("/v1/builds/{build}/relationships/betaGroups"),
            Some(json!({ "data": data })),
            "add the build to its TestFlight groups",
        )
        .map(|_| ())
    }

    fn get(&self, path: &str, action: &str) -> Result<Value> {
        self.send("GET", path, None, action)
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>, action: &str) -> Result<Value> {
        let url = format!("{}{path}", self.base);
        let authorization = self.authorization()?;
        let response = match body {
            Some(body) => self.agent.post(&url).header("Authorization", &authorization).send_json(body).map(http::text),
            None if method == "GET" => {
                http::retry(|| self.agent.get(&url).header("Authorization", &authorization).call())
            }
            None => self.agent.post(&url).header("Authorization", &authorization).send_empty().map(http::text),
        };
        let response = response.map_err(|error| {
            miette!(code = "app_store::network", help = "check your internet connection", "cannot {action}: {error}")
        })?;
        accepted(response, action)
    }
}

/// The body of an answer that says the request worked, or the error App Store Connect gave.
fn accepted(response: Response<String>, action: &str) -> Result<Value> {
    let status = response.status();
    let body: Value = serde_json::from_str(response.body()).unwrap_or(Value::Null);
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

fn data(body: &Value) -> impl Iterator<Item = &Value> {
    body["data"].as_array().into_iter().flatten()
}

#[cfg(test)]
impl AppStore {
    /// An App Store Connect at `base`, for tests.
    pub fn at(base: &str) -> Self {
        // A P-256 private key in PKCS#8, whose 32 secret bytes are all 1.
        let mut key = b"\x30\x41\x02\x01\x00\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\
            \x03\x01\x07\x04\x27\x30\x25\x02\x01\x01\x04\x20"
            .to_vec();
        key.extend([1; 32]);
        Self {
            agent: http::agent(),
            key_id: "KEY1234567".into(),
            issuer: "issuer-uuid".into(),
            encoding: jsonwebtoken::EncodingKey::from_ec_der(&key),
            token: RefCell::default(),
            base: base.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(server: &mockito::Server) -> AppStore {
        AppStore::at(&server.url())
    }

    #[test]
    fn a_token_is_signed_again_after_five_minutes() {
        let store = store(&mockito::Server::new());
        let now = 1_800_000_000;
        let first = store.token(now).unwrap();
        let claims = jsonwebtoken::dangerous::insecure_decode::<Value>(&first).unwrap().claims;
        assert_eq!((claims["iat"].as_u64(), claims["exp"].as_u64()), (Some(now - 60), Some(now + 600)));

        assert_eq!(store.token(now + 299).unwrap(), first);
        let second = store.token(now + 300).unwrap();
        let claims = jsonwebtoken::dangerous::insecure_decode::<Value>(&second).unwrap().claims;
        assert_eq!(claims["iat"], now + 240);
    }

    #[test]
    fn waiting_for_a_build_goes_on_while_app_store_connect_is_down() {
        let mut server = mockito::Server::new();
        let mut store = store(&server);
        for status in [429, 503] {
            let busy = server.mock("GET", "/v1/builds").match_query(mockito::Matcher::Any).with_status(status).create();
            assert_eq!(store.processed_build("app-1", "1.2.0", "7").unwrap(), None);
            busy.remove();
        }
        store.base = "http://127.0.0.1:9".into();
        assert_eq!(store.processed_build("app-1", "1.2.0", "7").unwrap(), None);

        store.base = server.url();
        server
            .mock("GET", "/v1/builds")
            .match_query(mockito::Matcher::UrlEncoded("filter[version]".into(), "7.1".into()))
            .with_body(
                r#"{"data":[{"id":"b-7","attributes":{"processingState":"VALID","usesNonExemptEncryption":false}}]}"#,
            )
            .create();
        assert_eq!(store.processed_build("app-1", "1.2.0", "7.1").unwrap().as_deref(), Some("b-7"));

        // A key without access never gets better by waiting.
        server.mock("GET", "/v1/builds").match_query(mockito::Matcher::Any).with_status(403).create();
        assert!(store.processed_build("app-1", "1.2.0", "7").is_err());
    }

    #[test]
    fn testflight_groups_are_found_by_name_and_get_the_processed_build() {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/v1/betaGroups")
            .match_query(mockito::Matcher::UrlEncoded("filter[app]".into(), "app-1".into()))
            .with_body(
                r#"{"data":[{"id":"g-1","attributes":{"name":"Team"}},{"id":"g-2","attributes":{"name":"Beta"}}]}"#,
            )
            .create();
        let store = store(&server);

        assert_eq!(store.beta_groups("app-1", &["Beta".into(), "Team".into()]).unwrap(), ["g-2", "g-1"]);
        let missing = store.beta_groups("app-1", &["QA".into()]).unwrap_err();
        assert!(format!("{missing:?}").contains("use one of the app's groups: Team, Beta"), "{missing:?}");

        let builds = |state: &str| {
            format!(
                r#"{{"data":[{{"id":"b-7","attributes":{{"version":"7","processingState":"{state}","usesNonExemptEncryption":false}}}}]}}"#
            )
        };
        let processing = server
            .mock("GET", "/v1/builds")
            .match_query(mockito::Matcher::Any)
            .with_body(builds("PROCESSING"))
            .create();
        assert_eq!(store.processed_build("app-1", "1.2.0", "7").unwrap(), None);
        processing.remove();
        let valid =
            server.mock("GET", "/v1/builds").match_query(mockito::Matcher::Any).with_body(builds("VALID")).create();
        assert_eq!(store.processed_build("app-1", "1.2.0", "7").unwrap().as_deref(), Some("b-7"));
        valid.remove();
        server.mock("GET", "/v1/builds").match_query(mockito::Matcher::Any).with_body(builds("INVALID")).create();
        assert!(store.processed_build("app-1", "1.2.0", "7").is_err());

        let added = server
            .mock("POST", "/v1/builds/b-7/relationships/betaGroups")
            .match_header("authorization", mockito::Matcher::Regex("^Bearer .+".into()))
            .match_body(mockito::Matcher::Json(json!({ "data": [{ "type": "betaGroups", "id": "g-2" }] })))
            .with_status(204)
            .create();
        store.add_to_groups("b-7", &["g-2".into()]).unwrap();
        added.assert();
    }
}
