//! A small Google Play Developer API client: it uploads an AAB to a track in one edit, signed in
//! as a service account. https://developers.google.com/android-publisher/edits

use std::cell::RefCell;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use miette::{Result, miette};
use serde::Deserialize;
use serde_json::{Value, json};
use ureq::http::Response;
use ureq::{Agent, Body, SendBody};

use crate::project::cannot_read;
use crate::{cloud, http};

/// Overrides the Google API hosts, for tests.
const API_ENV: &str = "LAIRPORT_GOOGLE_API";
const SCOPE: &str = "https://www.googleapis.com/auth/androidpublisher";

/// The permissions a release needs in Play Console, by the names it gives them.
pub const TESTING_PERMISSION: &str = "Release to testing tracks";
pub const PRODUCTION_PERMISSION: &str = "Release to production, exclude devices, and use Play App Signing";

/// How much of a bundle one request sends. Google takes multiples of 256 KiB.
const PART: u64 = 8 * 1024 * 1024;

/// How long before its end an access token is replaced, in seconds.
const TOKEN_MARGIN: u64 = 10 * 60;

/// The fields of a service account's JSON key that sign in.
#[derive(Clone, Deserialize)]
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

/// What the account signs at `now`, in seconds since 1970, to get an access token.
fn claims(account: &ServiceAccount, now: u64) -> Value {
    // A minute back, because Google refuses a token from a clock that runs ahead of its own. It also
    // refuses one that lasts more than an hour.
    let issued = now - 60;
    json!({
        "iss": account.client_email,
        "scope": SCOPE,
        "aud": account.token_uri,
        "iat": issued,
        "exp": issued + 3600,
    })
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
    account: ServiceAccount,
    /// The last access token, and when it stops working, in seconds since 1970.
    token: RefCell<Option<(u64, String)>>,
    base: String,
}

impl Play {
    /// Signs in as the service account.
    pub fn sign_in(account: &ServiceAccount) -> Result<Self> {
        let agent = http::agent();
        let base = std::env::var(API_ENV).unwrap_or_else(|_| "https://androidpublisher.googleapis.com".into());
        let mut account = account.clone();
        if let Ok(api) = std::env::var(API_ENV) {
            account.token_uri = format!("{api}/token");
        }
        let play = Self { agent, account, token: RefCell::default(), base };
        play.auth()?;
        Ok(play)
    }

    /// The `Authorization` header for a request. It signs in again when the last access token is
    /// about to end, because a slow upload takes longer than the hour one lasts.
    fn auth(&self) -> Result<String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        if let Some((ends, token)) = &*self.token.borrow()
            && now + TOKEN_MARGIN < *ends
        {
            return Ok(format!("Bearer {token}"));
        }
        let claims = claims(&self.account, now);
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(self.account.private_key.as_bytes()).map_err(|error| {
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
        let response = http::retry(|| {
            self.agent
                .post(&self.account.token_uri)
                .send_form([("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", &assertion)])
        });
        let body = check(response, "sign in to Google")?;
        let token = body["access_token"].as_str().ok_or_else(|| {
            miette!(
                code = "play::no_token",
                help = "check that the service account has access to your app in Google Play Console",
                "Google's sign-in answer has no access token"
            )
        })?;
        let ends = now + body["expires_in"].as_u64().unwrap_or(3600);
        *self.token.borrow_mut() = Some((ends, token.to_owned()));
        Ok(format!("Bearer {token}"))
    }

    /// Checks the account may release `package`: opens an edit and discards it, changing nothing.
    pub fn check(&self, package: &str) -> Result<()> {
        let edit = self.start_edit(package)?;
        self.discard(package, &edit);
        Ok(())
    }

    /// The highest version code Google Play has for `package` in any bundle or APK, or 0 for none.
    /// Reads them in an edit, which it then discards.
    pub fn highest_version_code(&self, package: &str) -> Result<u64> {
        let edit = self.start_edit(package)?;
        let list = |kind: &str| {
            let (url, auth) = (format!("{}/edits/{edit}/{kind}", self.app_url(package)), self.auth()?);
            let body = check(
                http::retry(|| self.agent.get(&url).header("Authorization", &auth).call()),
                "list the app's version codes",
            )?;
            Ok(body[kind].as_array().into_iter().flatten().filter_map(|item| item["versionCode"].as_u64()).max())
        };
        let highest = list("bundles").and_then(|bundles| Ok(bundles.max(list("apks")?)));
        self.discard(package, &edit);
        highest.map(Option::unwrap_or_default)
    }

    fn app_url(&self, package: &str) -> String {
        format!("{}/androidpublisher/v3/applications/{package}", self.base)
    }

    fn start_edit(&self, package: &str) -> Result<String> {
        let (url, auth) = (format!("{}/edits", self.app_url(package)), self.auth()?);
        let edit =
            check(http::retry(|| self.agent.post(&url).header("Authorization", &auth).send_empty()), "start an edit")?;
        edit["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| miette!(code = "play::unexpected_answer", "Google Play's answer has no edit ID"))
    }

    /// Deletes an edit that will not be committed. If that fails, Google drops the edit later.
    fn discard(&self, package: &str, edit: &str) {
        let url = format!("{}/edits/{edit}", self.app_url(package));
        if let Ok(auth) = self.auth() {
            let _ = self.agent.delete(&url).header("Authorization", &auth).call();
        }
    }

    /// Sends `file` in parts, and returns Google's answer about the bundle. After an error it asks
    /// Google how much arrived and goes on from there.
    /// https://developers.google.com/android-publisher/upload#resumable
    fn send_bundle(&self, package: &str, edit: &str, bundle: &Path, file: &File) -> Result<Value> {
        const ACTION: &str = "upload the bundle";
        let size = file.metadata().map_err(cannot_read(bundle))?.len();
        // Google processes the bundle before it answers the last part.
        let agent = http::agent_waiting(Duration::from_secs(600));
        let url = format!(
            "{}/upload/androidpublisher/v3/applications/{package}/edits/{edit}/bundles?uploadType=resumable",
            self.base
        );
        let auth = self.auth()?;
        let started = http::retry(|| {
            self.agent
                .post(&url)
                .header("Authorization", &auth)
                .header("X-Upload-Content-Type", "application/octet-stream")
                .header("X-Upload-Content-Length", size)
                .send_empty()
        });
        let session = started.as_ref().ok().and_then(|answer| answer.headers().get("location")?.to_str().ok());
        let session = session.map(str::to_owned);
        check(started, ACTION)?;
        let session = session.ok_or_else(|| {
            miette!(
                code = "play::unexpected_answer",
                help = "run the same command again; nothing was released",
                "Google Play's answer has no address to upload the bundle to"
            )
        })?;

        let progress = http::Progress::new(size);
        // How much Google has, and the failures since that last grew.
        let (mut arrived, mut failures) = (0, 0);
        let mut ask = false;
        loop {
            let asked = ask || arrived >= size;
            let length = if asked { 0 } else { PART.min(size - arrived) };
            let range = match asked {
                true => format!("bytes */{size}"),
                false => format!("bytes {arrived}-{}/{size}", arrived + length - 1),
            };
            let mut from = file;
            from.seek(SeekFrom::Start(arrived)).map_err(cannot_read(bundle))?;
            let mut part = progress.reader(from.take(length));
            let answer = agent
                .put(&session)
                // Google's 308 says how much arrived; it isn't a redirect.
                .config()
                .max_redirects(0)
                .build()
                .header("Content-Type", "application/octet-stream")
                .header("Content-Range", range)
                .header("Content-Length", length)
                .send(SendBody::from_reader(&mut part));
            let why = match answer {
                Ok(answer) if answer.status() == 308 => {
                    let now = received(&answer);
                    progress.set(now);
                    ask = false;
                    let grew = now > arrived;
                    arrived = now;
                    if grew {
                        failures = 0;
                        continue;
                    }
                    if asked && now < size {
                        continue;
                    }
                    "Google Play took none of the last part".to_owned()
                }
                Ok(answer) if cloud::transient(answer.status().as_u16()) => {
                    format!("Google Play answered {}", answer.status())
                }
                Ok(mut answer) if answer.status().is_success() => match answer.body_mut().read_to_string() {
                    Ok(text) => return Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
                    Err(error) => error.to_string(),
                },
                // Google forgot this upload.
                Ok(answer) if matches!(answer.status().as_u16(), 404 | 410) => {
                    return Err(upload_stopped(&format!("Google Play answered {}", answer.status())));
                }
                Ok(answer) => return read(Ok(answer), ACTION),
                Err(error) => error.to_string(),
            };
            failures += 1;
            if failures > cloud::RETRIES {
                return Err(upload_stopped(&why));
            }
            cloud::pause(failures);
            ask = true;
        }
    }

    /// Uploads `bundle` to `edit`, and returns its version code and the release notes in the store
    /// listing's own language.
    fn prepare(
        &self,
        package: &str,
        edit: &str,
        bundle: &Path,
        file: &File,
        options: &Release,
    ) -> Result<(u64, Option<Value>)> {
        let uploaded = self.send_bundle(package, edit, bundle, file)?;
        let version_code = uploaded["versionCode"]
            .as_u64()
            .ok_or_else(|| miette!(code = "play::unexpected_answer", "Google Play's answer has no versionCode"))?;
        let Some(text) = &options.notes else { return Ok((version_code, None)) };
        let (url, auth) = (format!("{}/edits/{edit}/details", self.app_url(package)), self.auth()?);
        let details = check(
            http::retry(|| self.agent.get(&url).header("Authorization", &auth).call()),
            "read the app's default language",
        )?;
        let language = details["defaultLanguage"].as_str().unwrap_or("en-US");
        Ok((version_code, Some(json!([{ "language": language, "text": text }]))))
    }

    /// Uploads `bundle` and releases it on `track`, all in one edit that Play applies at once. An
    /// edit that fails before its commit is deleted. A commit is never sent again on a guess: when
    /// its answer is lost, the release may be out.
    pub fn upload(&self, package: &str, bundle: &Path, track: &str, options: &Release) -> Result<Upload> {
        let file = File::open(bundle).map_err(|error| {
            miette!(
                code = "play::cannot_read_bundle",
                help = "build it again with `lairport build android --release`",
                "cannot read {}: {error}",
                bundle.display()
            )
        })?;
        let edit = self.start_edit(package)?;
        let discard = |_: &miette::Report| self.discard(package, &edit);
        let (version_code, notes) = self.prepare(package, &edit, bundle, &file, options).inspect_err(discard)?;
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
        let tracks = format!("{}/edits/{edit}/tracks/{track}", self.app_url(package));
        let set_track = |status: &str| {
            let set = || {
                let auth = self.auth()?;
                let put = || self.agent.put(&tracks).header("Authorization", &auth).send_json(release(status));
                check(http::retry(put), "release it")
            };
            set().inspect_err(discard)
        };
        set_track(status)?;
        match self.commit(package, &edit, track, "") {
            Ok(()) => Ok(Upload { version_code, status, sent_for_review: true }),
            // An app that has never been released only takes draft releases.
            Err(error) if error.to_string().contains("draft") => {
                set_track("draft")?;
                self.commit(package, &edit, track, "")?;
                Ok(Upload { version_code, status: "draft", sent_for_review: true })
            }
            // After a rejected review, or with managed publishing on, Play will not send changes for
            // review from the API and asks for this flag instead (catalog SUB-08).
            Err(error) if error.to_string().contains("changesNotSentForReview") => {
                self.commit(package, &edit, track, "?changesNotSentForReview=true")?;
                Ok(Upload { version_code, status, sent_for_review: false })
            }
            Err(error) => Err(error),
        }
    }

    /// Asks once for `edit` to go out. When Google's answer is lost, the error says that the release
    /// may be out.
    fn commit(&self, package: &str, edit: &str, track: &str, query: &str) -> Result<()> {
        let url = format!("{}/edits/{edit}:commit{query}", self.app_url(package));
        let auth = self.auth()?;
        let answer = self.agent.post(&url).header("Authorization", &auth).send_empty();
        let why = match &answer {
            Ok(answer) if cloud::transient(answer.status().as_u16()) => format!("it answered {}", answer.status()),
            Err(error) => error.to_string(),
            Ok(_) => return read(answer, "commit the release").map(drop),
        };
        Err(miette!(
            code = "play::commit_unknown",
            help = format!(
                "the release may be out: look at the {track} track in Play Console before you run this command again"
            ),
            "Google Play did not say whether it took the release: {why}"
        ))
    }
}

/// How much of the bundle Google has, from the `Range: bytes=0-<last>` of its 308; without that
/// header, nothing.
fn received(answer: &Response<Body>) -> u64 {
    let range = answer.headers().get("range").and_then(|range| range.to_str().ok());
    range.and_then(|range| range.rsplit_once('-')?.1.parse::<u64>().ok()).map_or(0, |last| last + 1)
}

fn upload_stopped(why: &str) -> miette::Report {
    miette!(
        code = "play::upload_stopped",
        help = "check your internet connection, then run the same command again; nothing was released",
        "the upload to Google Play stopped: {why}"
    )
}

/// Reads the response to a request that is sent once, then [`check`]s it.
fn read(response: Result<Response<Body>, ureq::Error>, action: &str) -> Result<Value> {
    check(response.map(http::text), action)
}

/// The JSON body of a successful response, or an error that says what Google Play answered.
fn check(response: Result<Response<String>, ureq::Error>, action: &str) -> Result<Value> {
    let response = response.map_err(|error| {
        miette!(code = "submit::network", help = "check your internet connection", "cannot {action}: {error}")
    })?;
    let status = response.status();
    let body: Value = serde_json::from_str(response.body()).unwrap_or(Value::Null);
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
            "raise app.build in lairport.toml above the highest version code Google Play has, or build again with `--build-number auto`"
        }
        401 | 403 => &format!(
            "in Play Console, open Users and permissions in the developer account's menu (not an app's), invite the service account's email, and give it {TESTING_PERMISSION} for this app. The production track also needs {PRODUCTION_PERMISSION}"
        ),
        404 => "create the app in Play Console with app.id as its package name first; the API cannot create apps",
        // Play's bare FAILED_PRECONDITION gives no reason; on production it's usually missing access.
        400 if message.to_lowercase().contains("precondition check failed") => {
            "Google Play gives no reason for this. For a first production release, it usually means the developer account doesn't have production access yet: Play Console's Dashboard shows whether closed testing requirements are met and offers Apply for production. Otherwise, check Play Console's Publishing overview and Policy status for anything blocking releases"
        }
        _ => "the message from Google Play says what to change",
    };
    Err(miette!(code = "submit::google_play", help = help, "Google Play could not {action} ({status}): {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_starts_a_minute_back_and_lasts_an_hour() {
        let account = ServiceAccount {
            client_email: "release@acme.iam.gserviceaccount.com".into(),
            private_key: String::new(),
            token_uri: "https://oauth2.googleapis.com/token".into(),
        };
        let claims = claims(&account, 1_800_000_000);
        assert_eq!((claims["iat"].as_u64(), claims["exp"].as_u64()), (Some(1_799_999_940), Some(1_800_003_540)));
    }

    #[test]
    fn a_commit_that_loses_the_connection_says_the_release_may_be_out() {
        let account =
            ServiceAccount { client_email: String::new(), private_key: String::new(), token_uri: String::new() };
        let token = RefCell::new(Some((u64::MAX, "t".to_owned())));
        let play = Play { agent: http::agent(), account, token, base: "http://127.0.0.1:9".into() };
        let error = play.commit("com.acme.app", "e", "production", "").unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "play::commit_unknown");
        let help = error.help().unwrap().to_string();
        assert!(help.contains("the release may be out") && help.contains("the production track"), "{help}");
    }
}
