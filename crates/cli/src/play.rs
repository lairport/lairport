//! A small Google Play Developer API client: it uploads an AAB to a track in one edit, signed in
//! as a service account. https://developers.google.com/android-publisher/edits

use std::path::Path;
use std::time::Duration;

use miette::{Result, miette};
use serde::Deserialize;
use serde_json::{Value, json};
use ureq::Agent;

use crate::http;

/// Overrides the Google API hosts, for tests.
const API_ENV: &str = "LAIRPORT_GOOGLE_API";
const SCOPE: &str = "https://www.googleapis.com/auth/androidpublisher";

/// The fields of a service account's JSON key that sign in.
#[derive(Deserialize)]
pub struct ServiceAccount {
    pub client_email: String,
    private_key: String,
    token_uri: String,
}

impl ServiceAccount {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            miette!(
                code = "play::cannot_read_key",
                help =
                    "check the service account key in ~/.lairport/google-play.json or GOOGLE_APPLICATION_CREDENTIALS",
                "cannot read {}: {error}",
                path.display()
            )
        })?;
        serde_json::from_str(&text).map_err(|_| {
            miette!(
                code = "submit::invalid_service_account",
                help = "download a JSON key for the service account in Google Cloud Console (IAM, Service accounts, Keys, Add key, JSON)",
                "{} is not a Google service account JSON key",
                path.display()
            )
        })
    }
}

/// What goes out with a release besides the build.
#[derive(Debug, Default, Clone)]
pub struct Release {
    /// The percent of users a staged rollout reaches first, below 100; everyone when `None`.
    pub rollout: Option<f64>,
    /// What's new, in the store listing's language.
    pub notes: Option<String>,
}

/// What the upload did.
pub struct Upload {
    pub version_code: u64,
    /// `completed`, `inProgress` for a staged rollout, or `draft` for an app that has never been
    /// released, whose releases Play keeps as drafts until one is rolled out in Play Console.
    pub status: &'static str,
    /// False when Play would not send the change for review automatically, so someone must send it
    /// from Play Console.
    pub sent_for_review: bool,
}

pub struct Play {
    agent: Agent,
    token: String,
    base: String,
}

impl Play {
    /// Signs in as the service account.
    pub fn sign_in(account: &ServiceAccount) -> Result<Self> {
        let agent = http::agent();
        let base = std::env::var(API_ENV).unwrap_or_else(|_| "https://androidpublisher.googleapis.com".into());
        let token_uri = match std::env::var(API_ENV) {
            Ok(api) => format!("{api}/token"),
            Err(_) => account.token_uri.clone(),
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let claims = json!({
            "iss": account.client_email,
            "scope": SCOPE,
            "aud": account.token_uri,
            "iat": now,
            "exp": now + 3600,
        });
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(account.private_key.as_bytes()).map_err(|error| {
            miette!(
                code = "submit::invalid_service_account",
                "the service account's private_key is not usable: {error}"
            )
        })?;
        let assertion = jsonwebtoken::encode(&jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256), &claims, &key)
            .map_err(|error| {
                miette!(
                    code = "play::bad_key",
                    help = "download a new JSON key for the service account in the Google Cloud console",
                    "cannot sign the Google sign-in request: {error}"
                )
            })?;
        let response = agent
            .post(&token_uri)
            .send_form([("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", &assertion)]);
        let body = read(response, "sign in to Google")?;
        let token = body["access_token"].as_str().ok_or_else(|| {
            miette!(
                code = "play::no_token",
                help = "check that the service account has access to your app in Google Play Console",
                "Google's sign-in answer has no access token"
            )
        })?;
        Ok(Self { agent, token: token.to_owned(), base })
    }

    /// Checks the account may release `package`: opens an edit and discards it, changing nothing.
    pub fn check(&self, package: &str) -> Result<()> {
        let app = format!("{}/androidpublisher/v3/applications/{package}", self.base);
        let auth = format!("Bearer {}", self.token);
        let edit = read(
            self.agent.post(&format!("{app}/edits")).header("Authorization", &auth).send_empty(),
            "start an edit",
        )?;
        if let Some(id) = edit["id"].as_str() {
            read(
                self.agent.delete(&format!("{app}/edits/{id}")).header("Authorization", &auth).call(),
                "discard the edit",
            )
            .ok();
        }
        Ok(())
    }

    /// Uploads `bundle` and releases it on `track`, all in one edit that Play applies at once.
    pub fn upload(&self, package: &str, bundle: &Path, track: &str, options: &Release) -> Result<Upload> {
        let app = format!("{}/androidpublisher/v3/applications/{package}", self.base);
        let auth = format!("Bearer {}", self.token);

        let edit = read(
            self.agent.post(&format!("{app}/edits")).header("Authorization", &auth).send_empty(),
            "start an edit",
        )?;
        let edit = edit["id"]
            .as_str()
            .ok_or_else(|| miette!(code = "play::unexpected_answer", "Google Play's answer has no edit ID"))?
            .to_owned();

        let file = std::fs::File::open(bundle).map_err(|error| {
            miette!(
                code = "play::cannot_read_bundle",
                help = "build it again with `lairport build android --release`",
                "cannot read {}: {error}",
                bundle.display()
            )
        })?;
        // Google processes the bundle before it answers.
        let uploaded = read(
            http::agent_waiting(Duration::from_secs(600))
                .post(&format!(
                    "{}/upload/androidpublisher/v3/applications/{package}/edits/{edit}/bundles?uploadType=media",
                    self.base
                ))
                .header("Authorization", &auth)
                .header("Content-Type", "application/octet-stream")
                .send(ureq::SendBody::from_owned_reader(file)),
            "upload the bundle",
        )?;
        let version_code = uploaded["versionCode"]
            .as_u64()
            .ok_or_else(|| miette!(code = "play::unexpected_answer", "Google Play's answer has no versionCode"))?;

        // Release notes are written in the store listing's own language.
        let notes = match &options.notes {
            Some(text) => {
                let details = read(
                    self.agent.get(&format!("{app}/edits/{edit}/details")).header("Authorization", &auth).call(),
                    "read the app's default language",
                )?;
                let language = details["defaultLanguage"].as_str().unwrap_or("en-US").to_owned();
                Some(json!([{ "language": language, "text": text }]))
            }
            None => None,
        };
        let release = |status: &str| {
            let mut release = json!({ "versionCodes": [version_code.to_string()], "status": status });
            if status == "inProgress" {
                release["userFraction"] = json!(options.rollout.unwrap_or(100.0) / 100.0);
            }
            if let Some(notes) = &notes {
                release["releaseNotes"] = notes.clone();
            }
            json!({ "track": track, "releases": [release] })
        };
        let status = if options.rollout.is_some() { "inProgress" } else { "completed" };
        let tracks = format!("{app}/edits/{edit}/tracks/{track}");
        let commit = format!("{app}/edits/{edit}:commit");
        read(self.agent.put(&tracks).header("Authorization", &auth).send_json(release(status)), "release it")?;
        let commit_edit =
            || read(self.agent.post(&commit).header("Authorization", &auth).send_empty(), "commit the release");
        match commit_edit() {
            Ok(_) => Ok(Upload { version_code, status, sent_for_review: true }),
            // An app that has never been released only takes draft releases.
            Err(error) if error.to_string().contains("draft") => {
                read(self.agent.put(&tracks).header("Authorization", &auth).send_json(release("draft")), "release it")?;
                commit_edit()?;
                Ok(Upload { version_code, status: "draft", sent_for_review: true })
            }
            // After a rejected review, or with managed publishing on, Play will not send changes for
            // review from the API and asks for this flag instead (catalog SUB-08).
            Err(error) if error.to_string().contains("changesNotSentForReview") => {
                read(
                    self.agent
                        .post(&format!("{commit}?changesNotSentForReview=true"))
                        .header("Authorization", &auth)
                        .send_empty(),
                    "commit the release",
                )?;
                Ok(Upload { version_code, status, sent_for_review: false })
            }
            Err(error) => Err(error),
        }
    }
}

/// The JSON body of a successful response, or an error that says what Google Play answered.
fn read(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>, action: &str) -> Result<Value> {
    let mut response = response.map_err(|error| {
        miette!(code = "submit::network", help = "check your internet connection", "cannot {action}: {error}")
    })?;
    let status = response.status();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body);
    }
    let message = body["error"]["message"]
        .as_str()
        .or_else(|| body["error_description"].as_str())
        .unwrap_or("no details")
        .to_owned();
    // Play answers a used version code with 403, so it is told apart from a missing permission.
    let used = message.to_lowercase().contains("version code") && message.contains("already been used");
    let help = match status.as_u16() {
        _ if used => {
            "raise app.build in lairport.toml above the highest version code Google Play has, or pass --build-number, then build again"
        }
        401 | 403 => {
            "in Play Console, open Users and permissions in the developer account's menu (not an app's), invite the service account's email, and give it Release to testing tracks for this app"
        }
        404 => "create the app in Play Console with app.id as its package name first; the API cannot create apps",
        // Play's bare FAILED_PRECONDITION gives no reason; on production it's usually missing access.
        400 if message.to_lowercase().contains("precondition check failed") => {
            "Google Play gives no reason for this. For a first production release, it usually means the developer account doesn't have production access yet: Play Console's Dashboard shows whether closed testing requirements are met and offers Apply for production. Otherwise, check Play Console's Publishing overview and Policy status for anything blocking releases"
        }
        _ => "the message from Google Play says what to change",
    };
    Err(miette!(code = "submit::google_play", help = help, "Google Play could not {action} ({status}): {message}"))
}
