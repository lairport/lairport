//! `lairport build android --cloud` (stable) and `lairport build desktop --cloud` (alpha): packs the
//! app, uploads it to Lairport Cloud, starts the build, streams its log, and downloads the APK or
//! AAB, or the Linux and Windows installers. Also sends or creates the Android
//! upload key that cloud builds are signed with. Uses the account `lairport login` signed in to,
//! or LAIRPORT_CLOUD_TOKEN in CI.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use flate2::Compression;
use flate2::write::GzEncoder;
use lairport_config::Config;
use miette::{Result, miette};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::artifact;
use crate::commands::credentials::profile_flag;
use crate::commands::init::PACKAGE_NAME;
use crate::commands::release::with_profile;
use crate::commands::submit::{confirm_release, play_track, release_steps, warn_about_media};
use crate::http::Progress;
use crate::play::Release;
use crate::project::{
    DEVELOPMENT, NATIVE_DIR, PRODUCTION, Project, cannot_read, cannot_write, member_dirs, workspace_path,
};
use crate::{BuildNumber, DesktopTarget, Platform, ui};

/// Above this size, warn that the project is unusually large. The cloud enforces the plan's limit.
const WARN_UPLOAD: u64 = 150 * 1000 * 1000;
/// Parts uploaded at once.
const UPLOAD_THREADS: usize = 4;
/// Never uploaded, whatever .gitignore says: Cargo's build output at the project root,
/// dependencies and Git's folder anywhere, the generated native projects, and the build output of a
/// native app with its own workspace.
const ROOT_SKIP: &[&str] = &["target", "apps/native/gen", "apps/native/target", "apps/mobile/gen"];
const ALWAYS_SKIP: &[&str] = &["node_modules", ".git"];
const SECRET_EXTENSIONS: &[&str] = &["jks", "keystore", "p12", "p8", "pem", "key", "pfx", "mobileprovision", "ppk"];
const SECRET_NAMES: &[&str] = &[".netrc", ".pypirc", "id_rsa", "id_ed25519"];
/// Google's service account keys are a few KB; a larger .json file isn't one.
const MAX_SERVICE_ACCOUNT: u64 = 64 * 1024;
/// Where downloaded builds go, relative to the project.
const OUTPUT_DIR: &str = "target/mobile-cloud";

fn not_signed_in(message: &str) -> miette::Report {
    miette!(
        code = "cloud::not_signed_in",
        help = "run `lairport login`, or set LAIRPORT_CLOUD_TOKEN to an API token from your dashboard",
        "{message}"
    )
}

pub(crate) struct Cloud {
    url: String,
    token: String,
    agent: ureq::Agent,
}

impl Cloud {
    pub(crate) fn connect() -> Result<Self> {
        Self::connect_with(crate::paid::token())
    }

    /// Connects with the token that Cargo downloads paid plugins with.
    pub(crate) fn connect_as_cargo() -> Result<Self> {
        Self::connect_with(crate::paid::cargo_token())
    }

    fn connect_with(token: Option<String>) -> Result<Self> {
        let saved: Value = crate::commands::login::settings_file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let url = crate::commands::login::api_url(&saved)?;
        let token = token.ok_or_else(|| not_signed_in("you are not signed in to Lairport Cloud"))?;
        Ok(Self { url, token, agent: crate::http::agent() })
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }

    fn unreachable(&self, error: impl std::fmt::Display) -> miette::Report {
        miette!(
            code = "cloud::unreachable",
            help = "check your connection, or LAIRPORT_CLOUD_URL if you set it",
            "couldn't reach {}: {error}",
            self.url
        )
    }

    /// The app's page in the dashboard, such as `/settings/profiles`.
    pub(crate) fn app_url(&self, app_id: &str, rest: &str) -> String {
        format!("{}/apps/{app_id}{rest}", self.url)
    }

    /// The dashboard's page to choose a plan on.
    pub(crate) fn usage_url(&self) -> String {
        format!("{}/usage", self.url)
    }

    /// The build's page in the dashboard.
    fn build_url(&self, id: &str) -> String {
        format!("{}/builds/{id}", self.url)
    }

    /// Sends one request and returns its status and JSON. A reply that was cut short is an error.
    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<(u16, Value), ureq::Error> {
        let url = format!("{}{path}", self.url);
        let response = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &self.auth()).call(),
            ("PUT", Some(body)) => self.agent.put(&url).header("Authorization", &self.auth()).send_json(body),
            ("PATCH", Some(body)) => self.agent.patch(&url).header("Authorization", &self.auth()).send_json(body),
            ("DELETE", _) => self.agent.delete(&url).header("Authorization", &self.auth()).call(),
            (_, Some(body)) => self.agent.post(&url).header("Authorization", &self.auth()).send_json(body),
            (_, None) => self.agent.post(&url).header("Authorization", &self.auth()).send_empty(),
        };
        let mut response = response?;
        let text = response.body_mut().read_to_string()?;
        Ok((response.status().as_u16(), serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    /// Calls the API and returns its JSON, turning its errors into ones the developer can act on.
    pub(crate) fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        match self.send(method, path, body).map_err(|error| self.unreachable(error))? {
            (200..=299, value) => Ok(value),
            (status, value) => Err(self.refusal(status, &value)),
        }
    }

    /// Reads from the API, asking again after a network error or while the server is busy. Only
    /// those end in `cloud::unreachable`; any other refusal fails at once.
    pub(crate) fn get_retrying(&self, path: &str) -> Result<Value> {
        let mut failures = 0;
        loop {
            let reason = match self.send("GET", path, None) {
                Ok((200..=299, value)) => return Ok(value),
                Ok((status, value)) if !transient(status) => return Err(self.refusal(status, &value)),
                Ok((status, value)) => busy(status, &value),
                Err(error) => error.to_string(),
            };
            failures += 1;
            if failures > RETRIES {
                return Err(self.unreachable(reason));
            }
            pause(failures);
        }
    }

    /// Starts the build once. When the reply is lost, the build itself says whether it started, so
    /// it is only asked to start again while it waits for that. Returns the build.
    fn start(&self, id: &str) -> Result<Value> {
        let mut failures = 0;
        loop {
            let reason = match self.send("POST", &format!("/v1/builds/{id}/start"), None) {
                Ok((200..=299, build)) => return Ok(build),
                Ok((409, value)) if value["error"] == "already_started" => {
                    return self.get_retrying(&format!("/v1/builds/{id}"));
                }
                Ok((status, value)) if !transient(status) => return Err(self.refusal(status, &value)),
                Ok((status, value)) => busy(status, &value),
                Err(error) => error.to_string(),
            };
            failures += 1;
            if failures > RETRIES {
                return Err(self.unreachable(reason));
            }
            // First, so a start that is still on its way can land before the build is read.
            pause(failures);
            let build = self.get_retrying(&format!("/v1/builds/{id}"))?;
            if build["state"] != "created" {
                return Ok(build);
            }
        }
    }

    /// Has the cloud send `build` to a store, and asks only once. When the reply is lost, a submission
    /// that `build` didn't have before says that the cloud took it.
    fn submit(&self, app_id: &str, build: &Value, track: &str, body: Value) -> Result<()> {
        let path = format!("/v1/builds/{}", build["id"].as_str().unwrap_or_default());
        let reason = match self.send("POST", &format!("{path}/submit"), Some(body)) {
            Ok((200..=299, _)) => return Ok(()),
            Ok((status, value)) if !transient(status) => return Err(self.refusal(status, &value)),
            Ok((status, value)) => busy(status, &value),
            Err(error) => error.to_string(),
        };
        // First, so a request that is still on its way can land before the build is read.
        pause(1);
        let submissions = |build: &Value| build["submissions"].as_array().cloned().unwrap_or_default();
        let earlier = submissions(build);
        let taken = self.get_retrying(&path).is_ok_and(|now| {
            submissions(&now)
                .iter()
                .any(|each| each["track"] == track && !earlier.iter().any(|other| other["id"] == each["id"]))
        });
        if taken {
            return Ok(());
        }
        Err(miette!(
            code = "cloud::submit_unknown",
            help = format!(
                "it may still show up: look at {} before you run this command again",
                self.app_url(app_id, "/submissions")
            ),
            "Lairport Cloud did not say whether it took the submission: {reason}"
        ))
    }

    /// The source of a build an earlier run made, with its `state` and the parts already uploaded.
    /// `None` when that build failed, was canceled, or is gone, so the app needs a new one.
    fn earlier_source(&self, id: &str) -> Result<Option<Value>> {
        match self.get_retrying(&format!("/v1/builds/{id}/source")) {
            Ok(source) => {
                Ok(Some(source).filter(|source| source["state"].as_str().is_some_and(|state| !unsuccessful(state))))
            }
            // It may be running, so a second one could be charged for the same upload.
            Err(error) if is_unreachable(&error) => Err(error),
            Err(_) => Ok(None),
        }
    }

    /// The app's latest cloud builds, newest first: 50 at most, which is what the API gives at once.
    pub(crate) fn builds(&self, app_id: &str, platform: Option<Platform>) -> Result<Value> {
        let platform = platform.map(|platform| format!("&platform={}", platform.tauri())).unwrap_or_default();
        self.call("GET", &format!("/v1/builds?project={app_id}{platform}&limit=50"), None)
    }

    /// The Google Play track `to` sends to: a track's own name, or a saved destination's track.
    pub(crate) fn track(&self, app_id: &str, to: &str) -> Result<String> {
        let to = to.trim();
        if ["internal", "alpha", "beta", PRODUCTION].contains(&to) {
            return Ok(to.to_owned());
        }
        let destinations = self.call("GET", &format!("/v1/projects/{app_id}/destinations"), None)?;
        let saved = destinations.as_array().into_iter().flatten().find(|each| each["name"] == to);
        saved.and_then(|each| each["track"].as_str()).map(str::to_owned).ok_or_else(|| {
            miette!(
                code = "cloud::no_such_destination",
                help =
                    "run `lairport destinations` to list them, or name a track: internal, alpha, beta, or production",
                "{app_id} has no destination named \"{to}\""
            )
        })
    }

    /// The app's cloud build with this number, as the list of builds has it.
    fn find_build(&self, app_id: &str, number: u32, platform: Option<Platform>) -> Result<Value> {
        let builds = self.builds(app_id, platform)?;
        builds.as_array().into_iter().flatten().find(|build| build["number"] == number).cloned().ok_or_else(|| {
            miette!(
                code = "cloud::no_such_build",
                help = format!(
                    "run `lairport builds` to list them, or see older ones at {}",
                    self.app_url(app_id, "/builds")
                ),
                "{app_id} has no {} #{number} among its latest 50",
                build_name(platform)
            )
        })
    }

    /// The error for a build that failed or was canceled.
    fn unsuccessful_build(&self, id: &str, state: &str, build: &Value) -> miette::Report {
        let refund = match build["refunded"].as_u64() {
            None | Some(0) => String::new(),
            Some(1) => " Its 1 credit was refunded.".to_owned(),
            Some(count) => format!(" Its {count} credits were refunded."),
        };
        miette!(
            code = "cloud::build_failed",
            help =
                format!("fix what the build's log shows, then build it again; the build is at {}", self.build_url(id)),
            "the cloud build {state}: {}.{refund}",
            build["error"].as_str().unwrap_or("see its log").trim_end_matches('.')
        )
    }

    /// Adds the build to the command's JSON output.
    fn report_build(&self, id: &str, build: &Value) {
        let refunded = build["refunded"].as_u64().unwrap_or(0);
        ui::data("build", json!({ "id": id, "url": self.build_url(id), "refunded": refunded }));
    }

    /// Downloads a file from the API, such as an agent run's changes, up to 500 MB.
    pub(crate) fn fetch(&self, path: &str) -> Result<Vec<u8>> {
        let mut response = self
            .agent
            .get(format!("{}{path}", self.url))
            .header("Authorization", &self.auth())
            .call()
            .map_err(|error| self.unreachable(error))?;
        if !response.status().is_success() {
            let value: Value = response.body_mut().read_json().unwrap_or(Value::Null);
            return Err(self.refusal(response.status().as_u16(), &value));
        }
        response.body_mut().with_config().limit(500_000_000).read_to_vec().map_err(|error| self.unreachable(error))
    }

    /// The API's error, as one the developer can act on.
    fn refusal(&self, status: u16, value: &Value) -> miette::Report {
        let message = value["message"].as_str().unwrap_or("Lairport Cloud gave no reason").to_owned();
        match status {
            401 => not_signed_in("Lairport Cloud didn't accept your sign-in; it may have been revoked"),
            402 => miette!(
                code = "cloud::no_credits",
                help = format!("see your plan and buy a credit pack at {}", self.url),
                "{message}"
            ),
            413 => miette!(code = "cloud::too_large", "{message}"),
            403 if value["error"] == "token_scope" => miette!(code = "cloud::token_scope", "{message}"),
            403 | 409 if value["error"] == "github_no_access" || value["error"] == "github_not_installed" => miette!(
                code = "cloud::github_no_access",
                help =
                    "install Lairport's GitHub App on the repo at https://github.com/apps/lairport/installations/new",
                "{message}"
            ),
            // Each of these messages names the account or the profile to use, or the person to ask.
            _ if matches!(
                value["error"].as_str(),
                Some(
                    "app_in_other_account"
                        | "other_account"
                        | "linked_elsewhere"
                        | "owner_required"
                        | "profile_not_production"
                        | "which_profile"
                )
            ) =>
            {
                miette!(code = format!("cloud::{}", value["error"].as_str().unwrap_or_default()), "{message}")
            }
            409 if value["error"] == "key_exists" => miette!(code = "cloud::key_exists", "{message}"),
            404 if value["error"] == "project_not_found" => miette!(
                code = "cloud::no_app",
                help = "Lairport Cloud adds an app the first time you run `lairport build android --cloud`, \
                        `lairport credentials android push`, or `lairport credentials android setup`",
                "Lairport Cloud doesn't have this app yet: {message}"
            ),
            // The cloud's messages already say what is wrong and how to fix it.
            _ => miette!(code = "cloud::refused", "{message}"),
        }
    }
}

/// Whether the cloud stayed out of reach, so what it was doing may go on without this command.
fn is_unreachable(error: &miette::Report) -> bool {
    error.code().is_some_and(|code| code.to_string() == "cloud::unreachable")
}

/// Gives an error from an unreachable cloud `help` that says what goes on; others stay as they are.
fn help_when_unreachable(error: miette::Report, help: impl std::fmt::Display) -> miette::Report {
    if is_unreachable(&error) {
        miette!(code = "cloud::unreachable", help = help.to_string(), "{error}")
    } else {
        error
    }
}

/// What a cloud build makes.
pub enum Kind {
    /// `apk` for a phone, `aab` for Google Play.
    Android(&'static str),
    /// Installers for these systems, signed for each one the app has a key for in the cloud.
    Desktop(Vec<DesktopTarget>),
}

impl Kind {
    fn platform(&self) -> &'static str {
        match self {
            Self::Android(_) => "android",
            Self::Desktop(_) => "desktop",
        }
    }

    /// The build's format as the API takes it: `apk`, `aab`, or the systems, such as `linux,windows`.
    fn format(&self) -> String {
        match self {
            Self::Android(format) => (*format).to_owned(),
            Self::Desktop(targets) => targets
                .iter()
                .map(|target| if *target == DesktopTarget::Windows { "windows" } else { "linux" })
                .collect::<Vec<_>>()
                .join(","),
        }
    }
}

/// `build android --cloud` and `build desktop --cloud`.
// Each argument is one of `build`'s flags, passed through as it is.
#[allow(clippy::too_many_arguments)]
pub fn build(
    project: &Project,
    config: &Config,
    kind: Kind,
    number: Option<BuildNumber>,
    profile: Option<&str>,
    environment: Option<&str>,
    wait: bool,
    submit: Option<&str>,
    allow_dirty: bool,
    mut allow_unsigned: bool,
    force: bool,
    release: &Release,
) -> Result<u8> {
    let cloud = Cloud::connect()?;
    let root = &project.root;
    if !check_uncommitted(root, submit.is_some(), allow_dirty)? {
        ui::info("Stopped. Nothing was uploaded.");
        return Ok(1);
    }
    // The cloud builds with the version that made the native files, else the newest in Cargo.lock, as
    // it reads a repository.
    let locked = || project.locked(PACKAGE_NAME).iter().filter_map(|(version, _)| Version::parse(version).ok()).max();
    let lairport_version = project.recorded_version()?.or_else(locked).map(|version| version.to_string());
    check_sources(project, config)?;
    let format = kind.format();
    let format = format.as_str();
    // Only the cloud knows what a profile that lairport.toml doesn't define changes.
    let mut built = project.config_with(profile).ok();
    if let (Some(built), Some(name)) = (&mut built, profile) {
        add_dashboard_keys(&cloud, config, name, built)?;
    }
    let signed_as = SignedAs::new(project, built.as_ref().unwrap_or(config), config, profile);
    let id = &signed_as.app.app.id;
    // The cloud takes only lowercase app IDs, and builds another one without its ID.
    let lowercase = !id.contains(|letter: char| letter.is_ascii_uppercase());
    if let (Some(name), Some(_), false) = (profile.filter(|_| *id != config.app.id), submit, lowercase) {
        return Err(miette!(
            code = "cloud::uppercase_app_id",
            help = format!(
                "write profiles.{name}.app.id in lowercase, or build and send it from this machine with `lairport build \
                 android --release --profile {name}` and `lairport submit android --profile {name}`"
            ),
            "Lairport Cloud sends only apps with a lowercase app ID to Google Play, and the {name} profile's is `{id}`"
        ));
    }
    // The dashboard's development profile can set an app ID too, unless the file defines its own.
    let in_file = profile != Some(DEVELOPMENT) || config.profiles.contains_key(DEVELOPMENT);
    let package_id = built.as_ref().map(|built| &built.app.id).filter(|_| lowercase && in_file);
    let app_version = &signed_as.app.app.version;
    if let Kind::Android(format) = kind {
        allow_unsigned = check_signing(&cloud, &signed_as, format, submit.is_some(), allow_unsigned)?;
    }
    if submit.is_some() {
        check_submission(&cloud, &signed_as)?;
    }
    // The cloud picks the number itself when it gets none.
    let build_number = match number {
        Some(BuildNumber::Number(number)) => Some(number),
        Some(BuildNumber::Auto) => {
            warn_when_not_read(&cloud, &signed_as, format);
            None
        }
        None => None,
    };
    // Read before packing, which can take long enough for another commit.
    let git = commit(root);
    if let Some(to) = submit
        && cloud.track(&config.app.id, to)? == PRODUCTION
        && !confirm_build(config, built.as_ref(), to, profile, build_number, &git, force, release)?
    {
        return Ok(1);
    }
    let dir = root.join(OUTPUT_DIR);
    std::fs::create_dir_all(&dir).map_err(cannot_write(&dir))?;
    let tarball = dir.join("source.tar.gz");

    ui::step("Packing the app, without build output, .env files, or keys...");
    let sources = Sources::of(root)?;
    sources.report_skipped();
    pack(root, &sources.files, std::fs::File::create(&tarball).map_err(cannot_write(&tarball))?)?;
    let size = std::fs::metadata(&tarball).map_err(cannot_read(&tarball))?.len();
    if size > WARN_UPLOAD {
        ui::warn(format!(
            "The app packs to {} MB, where most pack to a few. Add build output and large media to .gitignore.",
            size / 1_000_000
        ));
    }

    // An upload that was interrupted resumes when the app packs to the same bytes.
    let digest = sha256(&tarball).map_err(cannot_read(&tarball))?;
    let pending_file = dir.join("pending.json");
    let pending: Value = std::fs::read_to_string(&pending_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    // A resumed upload keeps the build it was started for, so its commit and every setting must match.
    let same = pending["sha256"] == json!(digest)
        && pending["git"] == git
        && pending["platform"] == json!(kind.platform())
        && pending["format"] == json!(format)
        && pending["build_number"] == json!(build_number)
        && pending["profile"] == json!(profile)
        && pending["package_id"] == json!(package_id)
        && pending["app_version"] == json!(app_version)
        && pending["environment"] == json!(environment)
        && pending["submit"] == json!(submit)
        && pending["rollout"] == json!(release.rollout)
        && pending["notes"] == json!(release.notes);
    let resumed = match pending["id"].as_str() {
        Some(id) if same => cloud
            .earlier_source(id)
            .map_err(|error| help_when_unreachable(error, SAME_BUILD))?
            .map(|source| (id.to_owned(), source)),
        _ => None,
    };
    let (id, source) = match resumed {
        Some((id, source)) => {
            if source["state"] == "created" {
                ui::info("Resuming the upload that was interrupted.");
            }
            (id, source)
        }
        None => {
            let build = cloud.call(
                "POST",
                "/v1/builds",
                Some(json!({
                    "app_id": config.app.id,
                    "name": config.app.name,
                    "platform": kind.platform(),
                    "format": format,
                    "build_number": build_number,
                    "profile": profile,
                    "package_id": package_id,
                    "app_version": app_version,
                    "environment": environment,
                    "submit": submit,
                    "rollout": release.rollout,
                    "notes": release.notes,
                    "size": size,
                    "git": git,
                    "lairport_version": lairport_version,
                    "dev_url": config.dev.url,
                    // lairport.toml's, for the dashboard's production profile.
                    "server_url": config.server.url,
                    // The development profile's address, when this machine knows it: yours before the team's.
                    "development_url": profile
                        .filter(|name| *name == DEVELOPMENT && !config.profiles.contains_key(*name))
                        .map(|_| project.development_url(config))
                        .transpose()?
                        .flatten()
                        .map(|(url, _)| url),
                })),
            )?;
            let id = build["id"].as_str().unwrap_or_default().to_owned();
            let pending = json!({
                "id": id,
                "sha256": digest,
                "git": git,
                "platform": kind.platform(),
                "format": format,
                "build_number": build_number,
                "profile": profile,
                "package_id": package_id,
                "app_version": app_version,
                "environment": environment,
                "submit": submit,
                "rollout": release.rollout,
                "notes": release.notes,
            });
            std::fs::write(&pending_file, pending.to_string()).map_err(cannot_write(&pending_file))?;
            let mut source = build["upload"].clone();
            source["uploaded"] = json!([]);
            source["state"] = json!("created");
            (id, source)
        }
    };
    let started = if source["state"] == "created" {
        upload(&cloud, &id, &tarball, &source)?;
        Some(cloud.start(&id).map_err(|error| help_when_unreachable(error, SAME_BUILD))?)
    } else {
        None
    };
    let _ = std::fs::remove_file(&pending_file);
    let _ = std::fs::remove_file(&tarball);
    cloud.report_build(&id, started.as_ref().unwrap_or(&Value::Null));
    match &started {
        Some(build) => {
            // The cloud ends a build it couldn't queue, which a retried start finds out here.
            if let Some(state) = build["state"].as_str().filter(|state| unsuccessful(state)) {
                return Err(cloud.unsuccessful_build(&id, state, build));
            }
            ui::success(format!("Queued the cloud build{}.", charge(build)));
        }
        None => ui::info("An earlier run already started this cloud build, so nothing was uploaded or charged again."),
    }
    suggest_link(&cloud, config, root);
    if !wait {
        ui::info(format!("It runs without you. Follow it and download it at {}.", cloud.build_url(&id)));
        if let Some(number) = started.as_ref().and_then(|build| build["number"].as_u64()) {
            ui::next_steps(&[(&format!("lairport builds follow {number}"), "follow its log, then download it")]);
        }
        return Ok(0);
    }
    ui::info(format!("Its page is {}.", cloud.build_url(&id)));
    let finished = follow_log(&cloud, &id)?;
    save(&cloud, project, config, &id, &finished, format, submit.is_some(), allow_unsigned)?;
    match submit {
        Some(_) => follow_submission(&cloud, config, signed_as.app, &id),
        None => Ok(0),
    }
}

/// Lays the dashboard's keys for a profile over the ones in lairport.toml, as the cloud does until the
/// file has them too: the ones that say which app the build makes. A staging or development profile in
/// the file replaces the dashboard's instead.
pub(crate) fn add_dashboard_keys(cloud: &Cloud, config: &Config, name: &str, built: &mut Config) -> Result<()> {
    if !config.profiles.contains_key(name) || ["staging", "preview", DEVELOPMENT].contains(&name) {
        return Ok(());
    }
    let profiles = match cloud.get_retrying(&format!("/v1/projects/{}/profiles", config.app.id)) {
        // The app's first cloud build adds it.
        Err(error) if error.code().is_some_and(|code| code.to_string() == "cloud::no_app") => return Ok(()),
        profiles => profiles?,
    };
    let saved = profiles.as_array().into_iter().flatten().find(|saved| saved["name"] == name);
    for each in saved.and_then(|saved| saved["overrides"].as_array()).into_iter().flatten() {
        let Some(value) = each["value"].as_str() else { continue };
        let key = match each["key"].as_str() {
            Some("app.id") => &mut built.app.id,
            Some("app.name") => &mut built.app.name,
            Some("app.version") => &mut built.app.version,
            Some("server.url") => &mut built.server.url,
            _ => continue,
        };
        value.clone_into(key);
    }
    Ok(())
}

/// Asks before a build with --submit goes to the production track, while nothing is uploaded yet.
#[allow(clippy::too_many_arguments)]
fn confirm_build(
    config: &Config,
    built: Option<&Config>,
    to: &str,
    profile: Option<&str>,
    build_number: Option<u32>,
    git: &Value,
    force: bool,
    release: &Release,
) -> Result<bool> {
    let mut what = config.app.name.clone();
    let mut about = Vec::new();
    if let Some(built) = built {
        what = format!("{} {}", built.app.name, built.app.version);
        about.push(format!("app ID {}", built.app.id));
    }
    about.push(format!("profile {}", profile.unwrap_or(PRODUCTION)));
    about.extend(built.map(|built| format!("server {}", built.server.url)));
    if let Some(number) = build_number {
        what.push_str(&format!(" (build {number})"));
    }
    about.extend(git["sha"].as_str().map(|sha| format!("commit {sha}")));
    about.push(format!("to {to}, the {PRODUCTION} track"));
    about.extend(release_steps(release));
    confirm_release(&what, release, force, &about)
}

/// `build <platform> --cloud --dry-run`: lists the files the upload would have, and sends nothing.
pub(crate) fn list_sources(root: &Path) -> Result<u8> {
    let sources = Sources::of(root)?;
    let Counted(size) = pack(root, &sources.files, Counted(0))?;
    let paths: Vec<String> = sources.files.iter().map(|file| file.path.display().to_string()).collect();
    ui::plan("lairport build would upload:", &paths);
    ui::data("size", size);
    sources.report_skipped();
    ui::info(format!(
        "The upload would have {} and be {} packed. Nothing was sent.",
        if paths.len() == 1 { "1 file".to_owned() } else { format!("{} files", paths.len()) },
        if size < 1_000_000 {
            format!("{} KB", size.div_ceil(1000))
        } else {
            format!("{:.1} MB", size as f64 / 1_000_000.0)
        }
    ));
    Ok(0)
}

/// `builds follow <number>`: shows the build's log to its end, downloads what it made, then waits
/// for its submission when it has one.
pub(crate) fn follow_build(project: &Project, config: &Config, number: u32, platform: Option<Platform>) -> Result<u8> {
    let cloud = Cloud::connect()?;
    let found = cloud.find_build(&config.app.id, number, platform)?;
    if found["state"] == "created" {
        return Err(not_started(number));
    }
    let id = found["id"].as_str().unwrap_or_default();
    ui::info(format!("Its page is {}.", cloud.build_url(id)));
    let build = follow_log(&cloud, id)?;
    let submitted = has_submission(&build);
    // An unsigned bundle that was built was allowed when it started, so it only warns here.
    save(&cloud, project, config, id, &build, format_of(&build), submitted, true)?;
    if !submitted {
        return Ok(0);
    }
    let built = built_app(project, config, profile_of(&build), &build["package_id"]);
    follow_submission(&cloud, config, &built, id)
}

/// `builds download <number>`: downloads what a finished build made, again or for the first time.
pub(crate) fn download_build(
    project: &Project,
    config: &Config,
    number: u32,
    platform: Option<Platform>,
) -> Result<u8> {
    let cloud = Cloud::connect()?;
    let found = cloud.find_build(&config.app.id, number, platform)?;
    let id = found["id"].as_str().unwrap_or_default();
    match found["state"].as_str().unwrap_or_default() {
        "succeeded" => {}
        "created" => return Err(not_started(number)),
        state if unsuccessful(state) => return Err(cloud.unsuccessful_build(id, state, &found)),
        state => {
            return Err(miette!(
                code = "cloud::not_finished",
                help = format!("run `lairport builds follow {number}` to wait for it and download it"),
                "cloud build #{number} is still {state}"
            ));
        }
    }
    let build = cloud.get_retrying(&format!("/v1/builds/{id}"))?;
    cloud.report_build(id, &build);
    save(&cloud, project, config, id, &build, format_of(&build), has_submission(&build), true)?;
    Ok(0)
}

fn not_started(number: u32) -> miette::Report {
    miette!(
        code = "cloud::not_started",
        help = "run the `lairport build` command that made it again, to finish its upload and start it",
        "cloud build #{number} hasn't started, because its upload hasn't finished"
    )
}

/// The format a build was made in: `apk`, `aab`, `simulator`, or a desktop build's systems.
fn format_of(build: &Value) -> &str {
    build["format"].as_str().unwrap_or("aab")
}

/// Whether the build was sent to Google Play, or is sent there once it's signed.
fn has_submission(build: &Value) -> bool {
    !build["settings"]["destination"].is_null() || !build["submissions"][0].is_null()
}

/// What messages call the app's cloud builds, such as `Android cloud build`.
pub(crate) fn build_name(platform: Option<Platform>) -> &'static str {
    match platform {
        None => "cloud build",
        Some(Platform::Android) => "Android cloud build",
        Some(Platform::Ios) => "iOS cloud build",
        Some(Platform::Desktop) => "desktop cloud build",
    }
}

/// What starting the build cost, such as `, using 1 credit`.
fn charge(build: &Value) -> String {
    let charged: Vec<String> = build["charged"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|charge| match charge["bucket"].as_str() {
            Some(bucket) if bucket.starts_with("bonus") => "a bonus build".to_owned(),
            _ => match charge["credits"].as_u64() {
                Some(1) => "1 credit".to_owned(),
                Some(credits) => format!("{credits} credits"),
                None => "credits".to_owned(),
            },
        })
        .collect();
    if charged.is_empty() { String::new() } else { format!(", using {}", charged.join(" and ")) }
}

/// Warns when the upload won't match its commit. A build for Google Play then needs a yes, or
/// --allow-dirty where nobody can answer. False when the developer says no.
fn check_uncommitted(root: &Path, submit: bool, allow_dirty: bool) -> Result<bool> {
    let stops = submit && !allow_dirty && !ui::interactive();
    match uncommitted(root) {
        Ok(0) => return Ok(true),
        Ok(count) => {
            let files = if count == 1 { "1 file has".to_owned() } else { format!("{count} files have") };
            if stops {
                return Err(miette!(
                    code = "cloud::uncommitted_changes",
                    help = "commit them, or pass `--allow-dirty` to submit them as they are",
                    "{files} uncommitted changes"
                ));
            }
            ui::warn(format!("{files} uncommitted changes, so this build won't match its commit."));
        }
        Err(why) if stops => {
            return Err(miette!(
                code = "cloud::git_failed",
                help = "run `git status` to see how to fix it, or pass `--allow-dirty` to submit the files as they are",
                "Git can't tell whether files have uncommitted changes: {why}"
            ));
        }
        Err(why) => ui::warn(format!(
            "Git can't tell whether files have uncommitted changes, so this build may not match its commit. It says: {why}"
        )),
    }
    if !submit || allow_dirty {
        return Ok(true);
    }
    ui::answer(cliclack::confirm("Send them to Google Play as they are?").initial_value(false).interact())
}

/// Before anything is uploaded or charged, checks what a cloud build can't fix: a path outside the
/// app, which the upload leaves behind, and paid plugins on a plan that doesn't include them. The
/// cloud serves the paid plugins to the account that builds.
fn check_sources(project: &Project, config: &Config) -> Result<()> {
    let outside = outside_paths(project)?;
    if !outside.is_empty() {
        return Err(miette!(
            code = "cloud::path_outside_app",
            help = "a cloud build gets only this app's folder; depend on these from a registry, or move them inside the app",
            "{} outside the app, so the cloud build can't find {}: {}",
            if outside.len() == 1 { "a Cargo path points" } else { "Cargo paths point" },
            if outside.len() == 1 { "it" } else { "them" },
            outside.join(", ")
        ));
    }

    let paid: Vec<&str> = config
        .enabled_plugins()
        .into_iter()
        .filter(|plugin| plugin.registry.is_some())
        .map(|plugin| plugin.key)
        .collect();
    if paid.is_empty() {
        return Ok(());
    }
    crate::paid::require_plan(&paid).map_err(|error| {
        if !crate::paid::is_not_in_plan(&error) {
            return error;
        }
        miette!(
            code = "cloud::paid_plugins_not_in_plan",
            help = "upgrade to a Starter or Pro plan in your dashboard, or turn these off under [plugins]",
            "this app uses paid plugins ({}), and your account's Free plan doesn't include them",
            paid.join(", ")
        )
    })?;
    ui::info(format!("Your plan includes the paid plugins, so the cloud build downloads {}.", paid.join(", ")));
    Ok(())
}

/// Each path in the app's `Cargo.toml` files that leaves its folder, and so the upload. It reads the
/// root, every workspace member, `apps/native`, and the crates inside the app they reach by path.
/// Fails when one of them inherits from a workspace around the app.
fn outside_paths(project: &Project) -> Result<Vec<String>> {
    let root = std::fs::canonicalize(&project.root).map_err(cannot_read(&project.root))?;
    let read = |dir: &Path| std::fs::read_to_string(dir.join("Cargo.toml")).ok()?.parse::<toml::Table>().ok();
    let native = root.join(NATIVE_DIR);
    let own_native = project.native_workspace();
    // Cargo skips an excluded folder that only a glob in `members` matches.
    let named = project.workspace_members();
    let excluded = |dir: &str| project.workspace_excludes(dir) && !named.iter().any(|member| member == dir);

    let mut members = project.workspace_member_dirs();
    members.retain(|dir| !excluded(dir));
    if own_native {
        members.extend(native_members(&native));
    }
    let mut outside = Vec::new();
    // Each crate to read, and whether Cargo reads its dev-dependencies, as it does for a member.
    let mut crates = vec![(root.clone(), true), (native.clone(), true)];
    for member in members {
        match std::fs::canonicalize(root.join(&member)) {
            Ok(dir) if dir.starts_with(&root) => crates.push((dir, true)),
            Ok(_) => outside.push(format!("{member} (a workspace member)")),
            // Cargo names a missing member itself.
            Err(_) => {}
        }
    }

    let mut next = 0;
    while let Some((dir, member)) = crates.get(next).cloned() {
        next += 1;
        let Some(doc) = read(&dir) else { continue };
        let file = ui::relative(&dir.join("Cargo.toml"), &root);
        // The folder of the workspace this crate inherits from.
        let workspace = if doc.contains_key("workspace") {
            &dir
        } else if own_native && dir.starts_with(&native) {
            &native
        } else {
            &root
        };
        let inherited = read(workspace).and_then(|mut doc| doc.remove("workspace"));
        if inherited.is_none() && project.enclosing_workspace().is_some() && inherits(&doc) {
            return Err(miette!(
                code = "cloud::app_in_larger_workspace",
                help = format!(
                    "in {file}, replace each `workspace = true` with the value itself, or build on this machine without `--cloud`"
                ),
                "this app uses its parent workspace's Cargo.toml, which isn't uploaded (`workspace = true` in {file})"
            ));
        }

        let mut dependencies: Vec<_> =
            dependencies(&doc, member).into_iter().map(|(name, dependency)| (name, dependency, true)).collect();
        if dir == root || (own_native && dir == native) {
            dependencies.extend(patches(&doc).into_iter().map(|(name, patch)| (name, patch, false)));
        }
        for (name, dependency, joins) in dependencies {
            // `workspace = true` takes the path from the workspace's own Cargo.toml.
            let (dependency, from) = if is_inherited(dependency) {
                let shared = inherited.as_ref().and_then(|workspace| workspace.get("dependencies")?.get(name));
                let Some(shared) = shared else { continue };
                (shared, workspace)
            } else {
                (dependency, &dir)
            };
            let Some(path) = dependency.get("path").and_then(toml::Value::as_str) else { continue };
            match std::fs::canonicalize(from.join(path)) {
                Ok(found) if found.starts_with(&root) => {
                    if !crates.iter().any(|(dir, _)| *dir == found) {
                        // Cargo makes a path dependency in the workspace's folder a member, but not a patch.
                        let member = joins && !excluded(&ui::relative(&found, &root));
                        crates.push((found, member));
                    }
                }
                _ => {
                    let file = ui::relative(&from.join("Cargo.toml"), &root);
                    let path = format!("{name} ({path}, in {file})");
                    if !outside.contains(&path) {
                        outside.push(path);
                    }
                }
            }
        }
    }
    Ok(outside)
}

/// The members of the native app's own workspace, relative to the app's root.
fn native_members(native: &Path) -> Vec<String> {
    let doc = std::fs::read_to_string(native.join("Cargo.toml")).ok().and_then(|text| text.parse::<toml::Table>().ok());
    let members = doc.as_ref().and_then(|doc| doc.get("workspace")?.get("members")?.as_array());
    let members = members.into_iter().flatten().filter_map(|member| member.as_str().map(workspace_path)).collect();
    member_dirs(native, members).into_iter().map(|member| format!("{NATIVE_DIR}/{member}")).collect()
}

/// Every dependency in a `Cargo.toml`, those under `[target]` included.
pub(crate) fn dependencies(doc: &toml::Table, dev: bool) -> Vec<(&str, &toml::Value)> {
    let targets = doc.get("target").and_then(toml::Value::as_table);
    let targets = targets.into_iter().flat_map(|targets| targets.values()).filter_map(toml::Value::as_table);
    let kinds: &[&str] = if dev {
        &["dependencies", "build-dependencies", "dev-dependencies"]
    } else {
        &["dependencies", "build-dependencies"]
    };
    std::iter::once(doc)
        .chain(targets)
        .flat_map(|table| kinds.iter().filter_map(|kind| table.get(*kind)?.as_table()))
        .flatten()
        .map(|(name, dependency)| (name.as_str(), dependency))
        .collect()
}

/// Every crate under `[patch]` and `[replace]`, which Cargo reads in a workspace's root only.
pub(crate) fn patches(doc: &toml::Table) -> Vec<(&str, &toml::Value)> {
    let sources = doc.get("patch").and_then(toml::Value::as_table);
    let sources = sources.into_iter().flat_map(|sources| sources.values());
    sources
        .chain(doc.get("replace"))
        .filter_map(toml::Value::as_table)
        .flatten()
        .map(|(name, patch)| (name.as_str(), patch))
        .collect()
}

/// Whether a value in a `Cargo.toml` is `{ workspace = true }`.
pub(crate) fn is_inherited(value: &toml::Value) -> bool {
    value.get("workspace").and_then(toml::Value::as_bool) == Some(true)
}

/// Whether a crate takes a dependency, its lints or a `[package]` value from its workspace.
fn inherits(doc: &toml::Table) -> bool {
    let package = doc.get("package").and_then(toml::Value::as_table);
    doc.get("lints").is_some_and(is_inherited)
        || package.is_some_and(|package| package.values().any(is_inherited))
        || dependencies(doc, true).into_iter().any(|(_, dependency)| is_inherited(dependency))
}

/// The apps whose credentials a cloud build uses: the one it makes, which a profile can give its own
/// app ID, and lairport.toml's own for each credential the first one lacks.
struct SignedAs<'a> {
    app: &'a Config,
    main: &'a Config,
    /// The profile that gives `credentials` the build's own app, when lairport.toml has one.
    profile: Option<&'a str>,
}

impl<'a> SignedAs<'a> {
    fn new(project: &Project, app: &'a Config, main: &'a Config, profile: Option<&'a str>) -> Self {
        let own =
            app.app.id != main.app.id && project.config_with(profile).is_ok_and(|in_file| in_file.app.id == app.app.id);
        Self { app, main, profile: profile.filter(|_| own) }
    }

    /// Whether Lairport Cloud has a credential of this kind for the build, in its list of apps.
    fn has(&self, projects: &Value, kind: &str) -> bool {
        let ids = [&self.app.app.id, &self.main.app.id];
        projects
            .as_array()
            .into_iter()
            .flatten()
            .filter(|project| ids.iter().any(|id| project["app_id"] == json!(id)))
            .flat_map(|project| project["credentials"].as_array().into_iter().flatten())
            .any(|credential| credential["kind"] == kind)
    }

    /// The flag that makes `credentials` work on the build's own app, when that isn't the main one.
    fn flag(&self) -> String {
        profile_flag(self.profile)
    }
}

/// Before a build with --submit, makes sure the cloud has what Google Play needs, so a build
/// that can't be submitted isn't charged: the upload key, and a Play service account it can send
/// from this machine when it has one.
fn check_submission(cloud: &Cloud, signed_as: &SignedAs) -> Result<()> {
    let config = signed_as.app;
    let projects = cloud.call("GET", "/v1/projects", None)?;
    if !signed_as.has(&projects, "android-upload-key") {
        return Err(no_upload_key(signed_as, ""));
    }
    if signed_as.has(&projects, "play-service-account") {
        return Ok(());
    }
    let local = crate::commands::submit::play_key(&config.app.id, None).ok();
    if let Some(path) = local.filter(|_| ui::interactive()) {
        let send = ui::answer(
            cliclack::confirm(format!(
                "Lairport Cloud has no Google Play service account for {}. Send the one in {}?",
                config.app.id,
                path.display()
            ))
            .initial_value(true)
            .interact(),
        )?;
        if send {
            return push_play_key(cloud, config, &path);
        }
    }
    Err(miette!(
        code = "cloud::no_service_account",
        help = format!(
            "run `lairport credentials android push{}` with the service account's JSON key in ~/{}, or add it on the app's Submissions page at {}",
            signed_as.flag(),
            crate::commands::submit::PLAY_KEY_FILE,
            cloud.app_url(&signed_as.main.app.id, "/submissions")
        ),
        "Lairport Cloud needs a Google Play service account to upload {}",
        config.app.id
    ))
}

/// Says that `--build-number auto` will not be above Google Play's highest: the cloud reads Google
/// Play only for a bundle, and only with a service account.
fn warn_when_not_read(cloud: &Cloud, signed_as: &SignedAs, format: &str) {
    const INSTEAD: &str = "It uses the number of this cloud build, or app.build if that is higher.";
    if format != "aab" {
        ui::warn(format!(
            "Lairport Cloud reads the highest build number from Google Play only for a bundle, not for an APK. {INSTEAD} \
             Pass --aab for a bundle."
        ));
        return;
    }
    // A cloud that can't say goes on, as in `check_signing`.
    let Ok(projects) = cloud.call("GET", "/v1/projects", None) else { return };
    if !signed_as.has(&projects, "play-service-account") {
        ui::warn(format!(
            "Lairport Cloud has no Google Play service account for {}, so it can't read the highest build number there. \
             {INSTEAD} Run `lairport credentials android push{}` first, or pass the number yourself, such as \
             `--build-number 42`.",
            signed_as.app.app.id,
            signed_as.flag()
        ));
    }
}

/// `submit android --build <number>`: has Lairport Cloud send a build it already made, without
/// downloading it, then waits for Google Play's answer. A dry run only looks the build up.
/// `profile` is the one the developer named, if any.
pub(crate) fn submit_build(
    project: &Project,
    number: u32,
    to: Option<String>,
    profile: Option<&str>,
    release: &Release,
    force: bool,
    dry_run: bool,
) -> Result<u8> {
    // The cloud files every build under lairport.toml's own app ID, whatever its profile sets.
    let config = &project.config()?;
    let cloud = Cloud::connect()?;
    let found = cloud.find_build(&config.app.id, number, Some(Platform::Android))?;
    let id = found["id"].as_str().unwrap_or_default();
    // Only the build itself has its settings, not the list.
    let build = cloud.get_retrying(&format!("/v1/builds/{id}"))?;
    let made_with = profile_of(&build);
    if let Some(name) = profile.filter(|name| *name != made_with) {
        return Err(miette!(
            code = "submit::bundle_mismatch",
            help = format!("pass `--profile {made_with}`, or run `lairport builds` to find the build you mean"),
            "cloud build {number} was built with the `{made_with}` profile, not `{name}`"
        ));
    }
    let built = built_app(project, config, made_with, &build["package_id"]);
    let to = &to.unwrap_or_else(|| play_track(&built));
    let track = cloud.track(&config.app.id, to)?;
    let code = build["build_number"].as_u64();
    let mut steps = vec![
        format!("send cloud build {number} of {} to {to} on Google Play", built.app.id),
        format!("the {track} track"),
        format!("app ID {}", built.app.id),
        format!("profile {made_with}"),
    ];
    steps.extend(build["app_version"].as_str().map(|version| format!("version {version}")));
    steps.extend(code.map(|code| format!("version code {code}")));
    steps.extend(build["git"]["sha"].as_str().map(|sha| format!("commit {sha}")));
    steps.extend(release_steps(release));
    warn_about_media(&built);
    if dry_run {
        ui::plan("lairport submit android would:", &steps);
        return Ok(0);
    }
    let what = match code {
        Some(code) => format!("{} version code {code}", built.app.name),
        None => format!("{} cloud build {number}", built.app.name),
    };
    ui::info(format!("Submitting cloud build {number}."));
    for step in &steps {
        ui::err_line(format_args!("  {step}"));
    }
    if track == PRODUCTION && !confirm_release(&what, release, force, &[])? {
        return Ok(1);
    }
    let body = json!({ "destination": to, "rollout": release.rollout, "notes": release.notes });
    cloud.submit(&config.app.id, &build, &track, with_profile(body, profile))?;
    follow_submission(&cloud, config, &built, id)
}

/// The profile a cloud build was made with.
fn profile_of(build: &Value) -> &str {
    build["settings"]["profile"].as_str().unwrap_or(PRODUCTION)
}

/// The app a cloud build made with `profile`, whose ID the cloud gives as `package_id`. One that only
/// the dashboard describes goes by its ID, and has the rest from `config`, lairport.toml's own.
pub(crate) fn built_app(project: &Project, config: &Config, profile: &str, package_id: &Value) -> Config {
    let mut built = project.config_with(Some(profile)).unwrap_or_else(|_| config.clone());
    if let Some(id) = package_id.as_str().filter(|id| *id != built.app.id) {
        built.app.name = if id == config.app.id { config.app.name.clone() } else { id.to_owned() };
        built.app.id = id.to_owned();
    }
    built
}

/// After a build with --submit: waits for Google Play's answer to the upload the cloud started.
/// Returns 3 when it is still pending after 20 minutes. `config` is lairport.toml's own, which has
/// the dashboard's page, and `built` is the app that was sent.
fn follow_submission(cloud: &Cloud, config: &Config, built: &Config, id: &str) -> Result<u8> {
    ui::step("Sending it to Google Play...");
    let page = cloud.app_url(&config.app.id, "/submissions");
    let started = std::time::Instant::now();
    let submission = loop {
        let build = cloud.get_retrying(&format!("/v1/builds/{id}")).map_err(|error| {
            help_when_unreachable(error, format!("the submission goes on without you; see how it went at {page}"))
        })?;
        let latest = build["submissions"].get(0).cloned().unwrap_or(Value::Null);
        if latest["state"] == "succeeded" || latest["state"] == "failed" {
            break latest;
        }
        // The build queues its submission as it succeeds; none a minute later means it couldn't,
        // and the build's log says why, such as a key removed while it built.
        if latest.is_null() && started.elapsed() > seconds(60) {
            return Err(miette!(
                code = "cloud::not_submitted",
                help = format!("see the end of the build's log at {}", cloud.build_url(id)),
                "Lairport Cloud didn't send the build to Google Play"
            ));
        }
        if started.elapsed() > seconds(20 * 60) {
            ui::data("submission", &latest);
            ui::warn(format!(
                "Google Play hasn't answered after 20 minutes. The submission goes on without you; see how it went at {page}."
            ));
            if let Some(number) = build["number"].as_u64() {
                ui::next_steps(&[(&format!("lairport builds follow {number}"), "wait for its answer again")]);
            }
            return Ok(3);
        }
        std::thread::sleep(seconds(5));
    };
    if submission["state"] == "failed" {
        return Err(miette!(
            code = "cloud::submit_failed",
            help = format!("resubmit it from {}", cloud.build_url(id)),
            "{}",
            submission["error"].as_str().unwrap_or("Google Play didn't take the build.")
        ));
    }
    let track = submission["track"].as_str().unwrap_or("internal");
    let mut to = match submission["destination"].as_str() {
        Some(name) => format!("{name}, the {track} track on Google Play"),
        None => format!("the {track} track on Google Play"),
    };
    if let Some(share) = submission["rollout"].as_f64().filter(|_| submission["release_status"] == "inProgress") {
        to.push_str(&format!(", rolling out to {}% of users", share * 100.0));
    }
    ui::success(format!(
        "Sent {} version code {} to {to}.",
        built.app.name,
        submission["version_code"].as_u64().unwrap_or_default()
    ));
    ui::data("submission", &submission);
    if submission["release_status"] == "draft" {
        ui::warn(
            "Google Play kept this release as a draft, as it does for some apps never released. Roll this one out in \
             Play Console (Test and release, then the track), and later uploads go out on their own.",
        );
    }
    if submission["sent_for_review"] == false {
        ui::warn(
            "Google Play would not send this change for review on its own. Send it from Play Console \
             (Publishing overview, then Send changes for review).",
        );
    }
    warn_about_app_links(built);
    Ok(0)
}

/// After a release: says when a `[deep_links]` host's link file misses the key Play signs with.
pub(crate) fn warn_about_app_links(config: &Config) {
    use crate::commands::doctor::{Status, app_link_checks};
    for check in app_link_checks(config).into_iter().filter(|check| check.status != Status::Ok) {
        ui::warn(format!(
            "{}: {}. {}.",
            check.name,
            check.detail,
            check.hint.unwrap_or_default().trim_end_matches('.')
        ));
    }
}

/// Sends the Play service account's JSON key at `path` to Lairport Cloud for this app.
pub(crate) fn push_play_key(cloud: &Cloud, config: &Config, path: &Path) -> Result<()> {
    let key = std::fs::read_to_string(path).map_err(|error| {
        miette!(code = "cloud::no_service_account", "couldn't read the service account key {}: {error}", path.display())
    })?;
    let sent = cloud.call(
        "PUT",
        &format!("/v1/projects/{}/credentials/google-play", config.app.id),
        Some(json!({ "key": key })),
    )?;
    ui::success(format!(
        "Sent the Google Play service account {} for {} to Lairport Cloud.",
        sent["client_email"].as_str().unwrap_or("key"),
        config.app.id
    ));
    Ok(())
}

/// A Google Play bundle that Lairport Cloud has no key to sign. `otherwise` ends the help.
fn no_upload_key(signed_as: &SignedAs, otherwise: &str) -> miette::Report {
    let flag = signed_as.flag();
    miette!(
        code = "cloud::no_upload_key",
        help = format!(
            "run `lairport credentials android push{flag}` to send this machine's upload key, or `lairport credentials \
             android create --cloud{flag}` for an app Google Play hasn't seen{otherwise}"
        ),
        "Google Play only takes bundles signed with the app's upload key, and Lairport Cloud has none for {}",
        signed_as.app.app.id
    )
}

/// Before an Android build, says so when Lairport Cloud has no upload key for the app and offers
/// to set one up. Without one, the app's test key signs an APK, which installs on phones but not
/// on Google Play, and an AAB stays unsigned, so it stops where nobody can answer. Returns whether
/// the developer accepts an unsigned build.
fn check_signing(
    cloud: &Cloud,
    signed_as: &SignedAs,
    format: &str,
    submitting: bool,
    allow_unsigned: bool,
) -> Result<bool> {
    // A cloud that can't say goes on; the build itself reports how it was signed.
    let Ok(projects) = cloud.call("GET", "/v1/projects", None) else { return Ok(allow_unsigned) };
    if signed_as.has(&projects, "android-upload-key") {
        return Ok(allow_unsigned);
    }
    if format == "aab" && !allow_unsigned && !ui::interactive() {
        let otherwise = if submitting { "" } else { "; to build it unsigned, pass `--allow-unsigned`" };
        return Err(no_upload_key(signed_as, otherwise));
    }
    let without = if format == "apk" {
        "A test key signs this APK, so it installs on phones, but Google Play won't take it."
    } else {
        "This AAB will be unsigned, so Google Play won't take it."
    };
    let config = signed_as.app;
    let flag = signed_as.flag();
    ui::warn(format!("Lairport Cloud has no upload key for {}. {without}", config.app.id));
    let local = local_key(config).iter().any(|(key, _)| key == "storeFile");
    if !ui::interactive() {
        ui::info(if local {
            format!("Run `lairport credentials android push{flag}` to send this machine's upload key first.")
        } else {
            format!("Run `lairport credentials android create --cloud{flag}` to create one first.")
        });
        return Ok(allow_unsigned);
    }
    if allow_unsigned {
        return Ok(true);
    }
    let mut choice = cliclack::select("Set up an upload key before this build?");
    if local {
        let push = format!("lairport credentials android push{flag}");
        choice = choice.item("push", "Send this machine's upload key", push);
    }
    let skip = if format == "apk" { "Build with the test key" } else { "Build unsigned" };
    let mut choice = choice
        .item("create", "Create one in Lairport Cloud", "for an app Google Play hasn't seen yet")
        .item("skip", skip, "set up a key later");
    match ui::answer(choice.interact())? {
        "push" => push_android_key(config, &flag).map(|_| false),
        "create" => create_android_key(config).map(|_| false),
        _ => Ok(true),
    }
}

/// Suggests `lairport link` when the checkout is on GitHub but the app isn't linked to a repo, so
/// the dashboard and automations can build it too.
fn suggest_link(cloud: &Cloud, config: &Config, root: &Path) {
    let Some(repo) = crate::commands::link::origin(root) else { return };
    let Ok(projects) = cloud.call("GET", "/v1/projects", None) else { return };
    let unlinked =
        projects.as_array().into_iter().flatten().any(|project| {
            project["app_id"] == json!(config.app.id) && project.get("repo").is_some_and(Value::is_null)
        });
    if unlinked {
        ui::info(format!(
            "Run `lairport link` to link {} to {repo}, so the dashboard and automations can build it too.",
            config.app.id
        ));
    }
}

/// This machine's upload key for the app: the properties file `credentials android create` writes.
fn local_key(config: &Config) -> Vec<(String, String)> {
    let file = std::env::home_dir().unwrap_or_default().join(config.android_key_file());
    lairport_config::parse_properties(&std::fs::read_to_string(file).unwrap_or_default())
}

/// The dashboard's install QR code for a finished APK, with the link it opens.
fn show_install_link(cloud: &Cloud, id: &str) {
    let Ok(link) = cloud.call("GET", &format!("/v1/builds/{id}/install"), None) else { return };
    let Some(url) = link["url"].as_str() else { return };
    ui::data("install", json!({ "url": url, "expires_at": link["expires_at"] }));
    if ui::json() {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let hours = link["expires_at"].as_u64().unwrap_or(now).saturating_sub(now).div_ceil(3600);
    ui::err_line(format_args!("\n  Scan with your Android phone's camera to install it:"));
    ui::qr(url);
    ui::err_line(format_args!("  {}", ui::dim(format!("The link works without signing in for {hours} hours: {url}"))));
}

/// The file's SHA-256, in hex.
pub(crate) fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The packages in `package.json` that `package-lock.json` doesn't have, which make the cloud's
/// `npm ci` fail. `None` when the project has no npm lockfile at all.
pub fn missing_from_npm_lock(root: &Path) -> Option<Vec<String>> {
    let read =
        |file: &str| -> Option<Value> { serde_json::from_str(&std::fs::read_to_string(root.join(file)).ok()?).ok() };
    let lock = read("package-lock.json")?;
    let package = read("package.json").unwrap_or(Value::Null);
    let locked = &lock["packages"][""];
    let mut missing = Vec::new();
    for table in ["dependencies", "devDependencies"] {
        for (name, wanted) in package[table].as_object().into_iter().flatten() {
            if locked[table][name] != *wanted {
                missing.push(name.clone());
            }
        }
    }
    Some(missing)
}

/// Sends the parts of `tarball` the cloud doesn't have yet, a few at a time, retrying each.
fn upload(cloud: &Cloud, id: &str, tarball: &Path, source: &Value) -> Result<()> {
    let size = source["size"].as_u64().unwrap_or_default();
    let part_size = source["part_size"].as_u64().unwrap_or(u64::MAX).max(1);
    let count = source["parts"].as_u64().unwrap_or_default();
    let done: Vec<u64> = source["uploaded"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
    let missing: Vec<u64> = (1..=count).filter(|part| !done.contains(part)).collect();
    let left: u64 = missing.iter().map(|part| part_size.min(size.saturating_sub((part - 1) * part_size))).sum();
    ui::step(format!("Uploading {} MB...", left.div_ceil(1_000_000).max(1)));

    let next = AtomicUsize::new(0);
    let progress = Progress::new(left);
    let failure: Mutex<Option<miette::Report>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..UPLOAD_THREADS.min(missing.len()) {
            scope.spawn(|| {
                while let Some(&part) = missing.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if failure.lock().unwrap().is_some() {
                        return;
                    }
                    let offset = (part - 1) * part_size;
                    let length = part_size.min(size - offset);
                    if let Err(error) = send_part(cloud, id, tarball, part, offset, length, &progress) {
                        failure.lock().unwrap().get_or_insert(error);
                        return;
                    }
                }
            });
        }
    });
    match failure.into_inner().unwrap() {
        Some(error) => Err(error.wrap_err("the upload stopped; run the same command again to resume it")),
        None => Ok(()),
    }
}

fn send_part(
    cloud: &Cloud,
    id: &str,
    tarball: &Path,
    part: u64,
    offset: u64,
    length: u64,
    progress: &Progress,
) -> Result<()> {
    let mut bytes = vec![0; length as usize];
    std::fs::File::open(tarball)
        .and_then(|mut file| {
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut bytes)
        })
        .map_err(cannot_read(tarball))?;
    let mut last = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(seconds(2 << attempt));
        }
        let mut body = progress.reader(&bytes[..]);
        let response = cloud
            .agent
            .put(format!("{}/v1/builds/{id}/source/{part}", cloud.url))
            .header("Authorization", &cloud.auth())
            .header("Content-Length", length)
            .send(ureq::SendBody::from_reader(&mut body));
        match response {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(mut response) => {
                last = format!("{} {}", response.status(), response.body_mut().read_to_string().unwrap_or_default());
                if response.status().is_client_error() {
                    break;
                }
            }
            Err(error) => last = error.to_string(),
        }
        body.undo();
    }
    Err(miette!(code = "cloud::upload_failed", "part {part} of the upload failed: {last}"))
}

/// Streams the build's log until it finishes, then returns the build. One that didn't succeed is an
/// error.
fn follow_log(cloud: &Cloud, id: &str) -> Result<Value> {
    ui::step("Following its log...");
    let mut offset = 0u64;
    // With --json, stdout is the JSON document alone, so the log goes to stderr.
    let mut log: Box<dyn Write> = if ui::json() { Box::new(std::io::stderr()) } else { Box::new(std::io::stdout()) };
    let mut failures = 0u32;
    let goes_on = format!("the build goes on without you; follow it at {}", cloud.build_url(id));
    let state = loop {
        let response = cloud
            .agent
            .get(format!("{}/v1/builds/{id}/logs?from={offset}", cloud.url))
            .header("Authorization", &cloud.auth())
            .call();
        // A blip in the connection or a busy server shouldn't stop following a build that runs on. A
        // part that was cut short is read again from the same offset, with nothing of it shown.
        let part = match response {
            Ok(mut response) if response.status().is_success() => {
                let mut bytes = Vec::new();
                match response.body_mut().as_reader().read_to_end(&mut bytes) {
                    Ok(_) => Ok((response, bytes)),
                    Err(error) => Err(error.to_string()),
                }
            }
            Ok(response) if !transient(response.status().as_u16()) => {
                return Err(miette!(
                    code = "cloud::log_failed",
                    help = goes_on,
                    "Lairport Cloud answered {} when asked for the build's log",
                    response.status()
                ));
            }
            Ok(response) => Err(busy(response.status().as_u16(), &Value::Null)),
            Err(error) => Err(error.to_string()),
        };
        let (response, bytes) = match part {
            Ok(part) => part,
            Err(reason) => {
                failures += 1;
                if failures > RETRIES {
                    return Err(miette!(code = "cloud::unreachable", help = goes_on, "lost the build's log: {reason}"));
                }
                pause(failures);
                continue;
            }
        };
        failures = 0;
        let header = |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
        let next: u64 = header("x-next-offset").and_then(|value| value.parse().ok()).unwrap_or(offset);
        let state = header("x-build-state").unwrap_or_default();
        // A closed pipe doesn't stop the build, so follow it to the end and download what it made.
        let _ = log.write_all(&bytes).and_then(|()| log.flush());
        offset = next;
        if state == "succeeded" || unsuccessful(&state) {
            break state;
        }
        std::thread::sleep(seconds(2));
    };

    let build = cloud.get_retrying(&format!("/v1/builds/{id}")).map_err(|error| {
        help_when_unreachable(error, format!("the build {state}; see it at {}", cloud.build_url(id)))
    })?;
    cloud.report_build(id, &build);
    if state != "succeeded" {
        return Err(cloud.unsuccessful_build(id, &state, &build));
    }
    Ok(build)
}

/// Downloads what a finished build made to target/mobile-cloud, and says what to do with it. An
/// unsigned AAB is an error, unless the developer accepted one.
#[allow(clippy::too_many_arguments)]
fn save(
    cloud: &Cloud,
    project: &Project,
    config: &Config,
    id: &str,
    build: &Value,
    format: &str,
    submitting: bool,
    allow_unsigned: bool,
) -> Result<()> {
    let number = build["number"].as_u64().map_or_else(|| id.chars().take(8).collect(), |n| n.to_string());
    let dir = project.root.join(OUTPUT_DIR);
    std::fs::create_dir_all(&dir).map_err(cannot_write(&dir))?;
    let artifact = format!("/v1/builds/{id}/artifact");
    match format {
        "apk" | "aab" => {}
        "simulator" => {
            let path = dir.join(format!("build-{number}-simulator.zip"));
            download(cloud, id, build, &artifact, &path)?;
            let shown = ui::relative(&path, &project.root);
            ui::data("artifacts", [&shown]);
            ui::success(format!("Built {shown}, the app for the iOS simulator."));
            return Ok(());
        }
        _ => return download_installers(cloud, project, id, build, &dir.join(format!("build-{number}"))),
    }
    let signed = build["signed"].as_bool().unwrap_or(false);
    let path = dir.join(format!("build-{number}{}.{format}", if signed { "" } else { "-unsigned" }));
    download(cloud, id, build, &artifact, &path)?;
    let test_key = build["signing"] == "test_key";
    let profile = profile_of(build);
    if format == "aab" {
        artifact::record_cloud_aab(&path, profile, build["git"]["sha"].as_str(), signed && !test_key)
            .map_err(cannot_write(&dir))?;
    }

    let shown = ui::relative(&path, &project.root);
    ui::data("artifacts", [&shown]);
    let app = built_app(project, config, profile, &build["package_id"]);
    let signed_as = SignedAs::new(project, &app, config, Some(profile));
    let (app_id, flag) = (&app.app.id, signed_as.flag());
    let push = format!("lairport credentials android push{flag}");
    let create = format!("lairport credentials android create --cloud{flag}");
    let set_up_key = [
        (push.as_str(), "send this machine's upload key, if you have one"),
        (create.as_str(), "or create one that never leaves the cloud"),
    ];
    if !signed && format == "aab" && !allow_unsigned {
        return Err(miette!(
            code = "cloud::unsigned",
            help = format!(
                "run `{push}` to send this machine's upload key, or `{create}` for an app Google Play hasn't seen, then \
                 build again"
            ),
            "Lairport Cloud built {shown}, but it is unsigned, because the cloud has no upload key for {app_id}"
        ));
    }
    if !signed {
        ui::warn(format!(
            "Built {shown}, unsigned because Lairport Cloud has no upload key for {app_id}, so phones and Google Play won't take it."
        ));
        ui::next_steps(&set_up_key);
        return Ok(());
    }
    if test_key {
        ui::warn(format!(
            "Built {shown}, signed with a test key because Lairport Cloud has no upload key for {app_id}. It installs on phones, but Google Play won't take it."
        ));
    } else {
        ui::success(format!("Built and signed {shown}."));
    }
    if format == "apk" {
        show_install_link(cloud, id);
    }
    if test_key {
        ui::info("Once the app has an upload key, uninstall test builds from phones before installing the next build.");
        ui::next_steps(&set_up_key);
        return Ok(());
    }
    // Lairport Cloud uploads it next, so uploading it by hand would only spend a version code.
    if submitting {
        return Ok(());
    }
    let next = if format == "apk" {
        (format!("adb install {shown}"), "install it on a phone connected by USB")
    } else if project.config_with(Some(profile)).is_ok() {
        let flag = profile_flag(Some(profile).filter(|name| *name != PRODUCTION));
        (format!("lairport submit android --path {shown}{flag}"), "upload it to Google Play")
    } else {
        // This machine doesn't know a profile that only the dashboard has.
        (format!("lairport submit android --build {number}"), "have Lairport Cloud send it to Google Play")
    };
    ui::next_steps(&[(next.0.as_str(), next.1)]);
    Ok(())
}

/// Downloads one of the build's files from `path` on the API to `to`, trying up to three times. It
/// is `<name>.part` until all of it is there, so a broken download never looks like a build.
fn download(cloud: &Cloud, id: &str, build: &Value, path: &str, to: &Path) -> Result<()> {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let part = to.with_file_name(format!("{name}.part"));
    ui::step(format!("Downloading {name}..."));
    let mut failures = 0;
    let result = loop {
        match download_part(cloud, path, &part) {
            Ok(None) => break std::fs::rename(&part, to).map_err(cannot_write(to)),
            Ok(Some(_)) if failures < 2 => {
                failures += 1;
                pause(failures);
            }
            Ok(Some(reason)) => {
                break Err(miette!(
                    code = "cloud::download_failed",
                    help = match build["number"].as_u64() {
                        Some(number) => format!("run `lairport builds download {number}`"),
                        None => format!("download it from {}", cloud.build_url(id)),
                    },
                    "couldn't download {name}: {reason}"
                ));
            }
            Err(error) => break Err(error),
        }
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Downloads `path` on the API to `part` once. Returns why another try may help, or `None` when all
/// of the file is there.
fn download_part(cloud: &Cloud, path: &str, part: &Path) -> Result<Option<String>> {
    let url = format!("{}{path}", cloud.url);
    let mut response = match cloud.agent.get(url).header("Authorization", &cloud.auth()).call() {
        Ok(response) => response,
        Err(error) => return Ok(Some(error.to_string())),
    };
    let status = response.status().as_u16();
    if !response.status().is_success() {
        let value: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        return if transient(status) {
            Ok(Some(format!("Lairport Cloud answered {status}")))
        } else {
            Err(cloud.refusal(status, &value))
        };
    }
    let size = response.body().content_length();
    // Lairport Cloud has no hash for older builds.
    let hash = response.headers().get("x-sha256").and_then(|value| value.to_str().ok()).map(str::to_owned);

    let mut file = std::fs::File::create(part).map_err(cannot_write(part))?;
    let mut reader = response.body_mut().with_config().limit(8_000_000_000).reader();
    let mut buffer = vec![0; 1 << 16];
    let mut saved = 0;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => return Ok(Some(error.to_string())),
        };
        file.write_all(&buffer[..read]).map_err(cannot_write(part))?;
        saved += read as u64;
    }
    if let Some(size) = size.filter(|size| *size != saved) {
        return Ok(Some(format!("{saved} of its {size} bytes arrived")));
    }
    match hash {
        Some(hash) if !sha256(part).map_err(cannot_read(part))?.eq_ignore_ascii_case(&hash) => {
            Ok(Some("its SHA-256 isn't the one Lairport Cloud has for it".to_owned()))
        }
        _ => Ok(None),
    }
}

/// A desktop build's installers, each listed in the build's `artifacts`, into `dir`.
fn download_installers(cloud: &Cloud, project: &Project, id: &str, build: &Value, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
    let mut shown = Vec::new();
    let mut unsigned_windows = false;
    for artifact in build["artifacts"].as_array().into_iter().flatten() {
        let Some(name) = artifact["name"].as_str().filter(|name| safe_file_name(name)) else { continue };
        let path = dir.join(name);
        download(cloud, id, build, &format!("/v1/builds/{id}/artifacts/{name}"), &path)?;
        shown.push(ui::relative(&path, &project.root));
        unsigned_windows |= (name.ends_with(".exe") || name.ends_with(".msi")) && artifact["signed"].is_null();
    }
    if shown.is_empty() {
        return Err(miette!(
            code = "cloud::download_failed",
            help = format!("see the build at {}", cloud.build_url(id)),
            "the build finished without any installers"
        ));
    }
    ui::data("artifacts", &shown);
    ui::success("Built the installers:");
    for path in &shown {
        ui::err_line(format_args!("  {}", ui::cyan(path)));
    }
    // The cloud signs each system the app has a key for; a .asc beside a package is its signature.
    if unsigned_windows {
        ui::info(format!(
            "The Windows installers are unsigned, so SmartScreen asks people to choose More info, then Run anyway, the first time. Add a Windows certificate at {} to sign them.",
            cloud.app_url(build["app_id"].as_str().unwrap_or_default(), "/signing")
        ));
    }
    Ok(())
}

/// A name the cloud gave a file, safe to write into the download folder.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\']) && name != ".."
}

/// A build state that ends without the app.
fn unsuccessful(state: &str) -> bool {
    matches!(state, "failed" | "canceled")
}

/// Statuses worth asking again for: rate limits and a server or gateway that is busy or down.
pub(crate) fn transient(status: u16) -> bool {
    matches!(status, 408 | 425 | 429 | 500..=599)
}

/// Why a server with a [`transient`] status couldn't help: its own message, or the status.
fn busy(status: u16, value: &Value) -> String {
    value["message"].as_str().map_or_else(|| format!("it answered {status}"), str::to_owned)
}

/// Failed requests in a row before a command gives up, about a minute and a half of waiting.
pub(crate) const RETRIES: u32 = 6;

/// The help when a build may have started but the cloud can't say so.
const SAME_BUILD: &str = "check your connection, then run the same command again; it goes on with this build and never \
                          starts a second one";

/// Waits before the next try: 2 seconds after the first failure, and up to 32.
pub(crate) fn pause(failures: u32) {
    std::thread::sleep(seconds(2u64.pow(failures.min(5))));
}

/// `count` seconds of waiting. `LAIRPORT_CLOUD_SECOND_MS` makes each one shorter, for tests.
fn seconds(count: u64) -> Duration {
    let second = std::env::var("LAIRPORT_CLOUD_SECOND_MS").ok().and_then(|ms| ms.parse().ok()).unwrap_or(1000);
    Duration::from_millis(count * second)
}

/// How many of the app's files have changes that aren't committed, new files included. Zero outside
/// a Git checkout. In one that Git can't read, such as another user's, the first line of its error.
fn uncommitted(root: &Path) -> std::result::Result<usize, String> {
    // Lists each new file, where Git shows only its folder by default.
    let status = git_output(root, &["status", "--porcelain", "--untracked-files=all", "--", "."])?;
    Ok(String::from_utf8_lossy(&status).lines().count())
}

/// What a Git command prints in `dir`, and nothing outside a checkout. In a checkout that Git can't
/// read, the first line of its error.
pub(crate) fn git_output(dir: &Path, args: &[&str]) -> std::result::Result<Vec<u8>, String> {
    let why = match std::process::Command::new("git").args(args).current_dir(dir).output() {
        Ok(out) if out.status.success() => return Ok(out.stdout),
        Ok(out) => String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("it gave no reason").to_owned(),
        Err(error) => format!("git did not start: {error}"),
    };
    if dir.ancestors().any(|folder| folder.join(".git").exists()) { Err(why) } else { Ok(Vec::new()) }
}

/// The commit the app is checked out at, and whether its files have changes since, for the build's
/// history. Null outside a Git checkout.
pub(crate) fn commit(root: &Path) -> Value {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    let Some(sha) = git(&["rev-parse", "HEAD"]) else { return Value::Null };
    json!({
        "sha": sha,
        "ref": git(&["rev-parse", "--abbrev-ref", "HEAD"]).filter(|name| name != "HEAD"),
        "message": git(&["log", "-1", "--format=%s"]),
        "author": git(&["log", "-1", "--format=%an"]),
        "dirty": uncommitted(root) != Ok(0),
    })
}

/// `credentials android push`: sends this machine's upload key to Lairport Cloud, so cloud builds
/// of the app are signed with it.
fn push_android_key(config: &Config, flag: &str) -> Result<u8> {
    let properties = local_key(config);
    let property = |key: &str| properties.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let (Some(store), Some(store_password), Some(alias)) =
        (property("storeFile"), property("storePassword"), property("keyAlias"))
    else {
        return Err(miette!(
            code = "cloud::no_upload_key",
            help = format!(
                "run `lairport credentials android create{flag}` to make one here, or `lairport credentials android create --cloud{flag}` to make one in the cloud"
            ),
            "~/{} has no upload key",
            config.android_key_file()
        ));
    };
    let keystore = std::fs::read(&store)
        .map_err(|error| miette!(code = "cloud::no_upload_key", "couldn't read the keystore {store}: {error}"))?;
    let mut body = json!({
        "keystore": base64::engine::general_purpose::STANDARD.encode(keystore),
        "storePassword": store_password,
        "keyAlias": alias,
    });
    if let Some(password) = property("keyPassword") {
        body["keyPassword"] = json!(password);
    }
    Cloud::connect()?.call("PUT", &format!("/v1/projects/{}/credentials/android", config.app.id), Some(body))?;
    ui::success(format!(
        "Sent the upload key {alias} for {} to Lairport Cloud. Cloud builds of this app are now signed.",
        config.app.id
    ));
    Ok(0)
}

/// `credentials android push`: sends this machine's upload key and Play service account, whichever
/// it has, to Lairport Cloud.
pub fn push_credentials(config: &Config, profile: Option<&str>) -> Result<u8> {
    let flag = profile_flag(profile);
    let upload_key = local_key(config).iter().any(|(key, _)| key == "storeFile");
    let play = crate::commands::submit::play_key(&config.app.id, None).ok();
    if !upload_key && play.is_none() {
        return Err(miette!(
            code = "cloud::nothing_to_push",
            help = format!(
                "run `lairport credentials android create{flag}` to make an upload key here, and save the Play service \
                 account's JSON key to ~/{}",
                crate::commands::submit::PLAY_KEY_FILE
            ),
            "this machine has no upload key in ~/{} and no Google Play service account",
            config.android_key_file()
        ));
    }
    if upload_key {
        push_android_key(config, &flag)?;
    }
    if let Some(path) = play {
        push_play_key(&Cloud::connect()?, config, &path)?;
    }
    Ok(0)
}

/// `credentials android create --cloud`: creates an upload key that lives only in Lairport Cloud,
/// for an app Google Play has never seen. The dashboard offers a backup.
pub fn create_android_key(config: &Config) -> Result<u8> {
    ui::step(format!("Creating an upload key for {} in Lairport Cloud...", config.app.id));
    let created = Cloud::connect()?.call(
        "POST",
        &format!("/v1/projects/{}/credentials/android/generate", config.app.id),
        Some(json!({ "name": config.app.name })),
    )?;
    ui::success(format!(
        "Created the upload key {}. Cloud builds of this app are now signed.",
        created["key_alias"].as_str().unwrap_or("upload")
    ));
    ui::info(format!(
        "Its certificate's SHA-256 fingerprint is {}.",
        created["sha256"].as_str().unwrap_or("in your dashboard")
    ));
    ui::warn(
        "Download a backup from the app's page in your dashboard and keep it safe. Google Play needs this key for every update.",
    );
    Ok(0)
}

/// What a cloud build uploads: the files Git tracks and the new ones it doesn't ignore, minus build
/// output and secrets.
struct Sources {
    /// Sorted by path.
    files: Vec<Source>,
    skipped: Vec<Skipped>,
    /// Each checkout that Git couldn't list, with its error. The ignore rules chose its files.
    unlisted: Vec<(PathBuf, String)>,
}

struct Source {
    /// Relative to the app, as every path here.
    path: PathBuf,
    /// The file or folder a symbolic link leads to.
    link: Option<PathBuf>,
}

/// A file the upload leaves out, though the app's Git checkout has it.
struct Skipped {
    path: PathBuf,
    reason: &'static str,
}

impl Sources {
    fn of(root: &Path) -> Result<Self> {
        let real_root = std::fs::canonicalize(root).map_err(cannot_read(root))?;
        let mut found = BTreeMap::new();
        let mut sources = Self { files: Vec::new(), skipped: Vec::new(), unlisted: Vec::new() };
        find_files(root, Path::new(""), &mut found, &mut sources.unlisted)?;
        for (path, tracked) in found {
            if let Some(folder) = build_folder(&path) {
                // One line for the folder, which may hold thousands of files.
                if tracked && sources.skipped.last().is_none_or(|last| last.path != folder) {
                    sources.skipped.push(Skipped { path: folder.to_owned(), reason: "the cloud makes its own" });
                }
                continue;
            }
            let full = root.join(&path);
            // Git still lists a file that was deleted, or whose folder became a link.
            let moved =
                path.ancestors().skip(1).any(|folder| root.join(folder).is_symlink() && folder != Path::new(""));
            let metadata = match full.symlink_metadata() {
                Ok(metadata) if !moved => metadata,
                Err(error) if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                    return Err(cannot_pack(&path, &error));
                }
                _ => continue,
            };
            let mut link = None;
            let mut reason = secret_name(&path);
            if reason.is_none() && metadata.is_symlink() {
                match link_inside(&real_root, root, &path) {
                    Ok(target) => link = Some(target),
                    Err(why) => reason = Some(why),
                }
            } else if reason.is_none() && metadata.is_file() {
                reason = secret_contents(&full, metadata.len()).map_err(|error| cannot_pack(&path, &error))?;
            } else if reason.is_none() {
                continue;
            }
            match reason {
                Some(reason) => sources.skipped.push(Skipped { path, reason }),
                None => sources.files.push(Source { path, link }),
            }
        }
        sources.leave_out_broken_links();
        Ok(sources)
    }

    /// Leaves out each link to a file or folder that isn't in the upload itself.
    fn leave_out_broken_links(&mut self) {
        loop {
            let packed = |target: &Path| {
                let at = self.files.partition_point(|file| file.path.as_path() < target);
                self.files.get(at).is_some_and(|file| file.path.starts_with(target))
            };
            // The cloud installs the npm packages before it builds.
            let installed = |target: &Path| target.iter().any(|name| name == "node_modules");
            let leads_nowhere = |target: &PathBuf| !packed(target) && !installed(target);
            let broken = self.files.iter().filter(|file| file.link.as_ref().is_some_and(leads_nowhere));
            let broken: Vec<PathBuf> = broken.map(|file| file.path.clone()).collect();
            // A folder may have held only such links, so look again after each round.
            if broken.is_empty() {
                break;
            }
            self.files.retain(|file| !broken.contains(&file.path));
            let reason = "it links to a file the upload leaves out";
            self.skipped.extend(broken.into_iter().map(|path| Skipped { path, reason }));
        }
        self.skipped.sort_by(|a, b| a.path.cmp(&b.path));
    }

    fn report_skipped(&self) {
        let skipped =
            self.skipped.iter().map(|file| json!({ "path": file.path.display().to_string(), "reason": file.reason }));
        ui::data("skipped", skipped.collect::<Vec<_>>());
        for (checkout, why) in &self.unlisted {
            let files = if checkout == Path::new("") {
                "the app's files".to_owned()
            } else {
                format!("the files in {}", checkout.display())
            };
            ui::warn(format!(
                "Git can't list {files}, so the upload leaves out every file that .gitignore matches, even one you \
                 added to Git. Run `git status` to see how to fix it. It says: {why}"
            ));
        }
        for Skipped { path, reason } in &self.skipped {
            ui::warn(format!("Left {} out of the upload, because {reason}.", path.display()));
        }
    }
}

/// Adds the files under `dir` to `found`, with whether Git tracks each one. In a checkout Git says
/// which files count, so one added by force stays, whatever the ignore rules say.
fn find_files(
    root: &Path,
    dir: &Path,
    found: &mut BTreeMap<PathBuf, bool>,
    unlisted: &mut Vec<(PathBuf, String)>,
) -> Result<()> {
    let files = git_files(&root.join(dir)).unwrap_or_else(|why| {
        unlisted.push((dir.to_owned(), why));
        Vec::new()
    });
    if !files.is_empty() {
        for (path, tracked) in files {
            let path = dir.join(path);
            let full = root.join(&path);
            // Git lists a submodule, or another checkout inside this one, as only its folder.
            let checkout = path != dir && !full.is_symlink() && full.join(".git").exists();
            if checkout && build_folder(&path).is_none() {
                find_files(root, &path, found, unlisted)?;
            } else {
                found.insert(path, tracked);
            }
        }
        return Ok(());
    }
    // Only the app's own .gitignore files count, so every machine packs the same files.
    let top = root.to_path_buf();
    let walk = ignore::WalkBuilder::new(root.join(dir))
        .hidden(false)
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .filter_entry(move |entry| build_folder(entry.path().strip_prefix(&top).unwrap_or(entry.path())).is_none())
        .build();
    for entry in walk {
        let entry = entry.map_err(|error| cannot_pack(root, &error))?;
        if entry.file_type().is_some_and(|kind| !kind.is_dir()) {
            let path = entry.path().strip_prefix(root).expect("the walk stays under the root");
            found.insert(path.to_owned(), false);
        }
    }
    Ok(())
}

/// The files Git tracks in `dir`, and the new ones it doesn't ignore. Empty outside a checkout, and
/// when Git lists nothing, as in an app inside a checkout that ignores the app's folder.
fn git_files(dir: &Path) -> std::result::Result<Vec<(PathBuf, bool)>, String> {
    let list = |tracked: bool, args: &[&str]| {
        let out = git_output(dir, &[&["ls-files", "-z"], args].concat())?;
        let paths = out.split(|byte| *byte == 0).filter(|path| !path.is_empty());
        Ok::<_, String>(paths.map(|path| (path_from(path), tracked)).collect::<Vec<_>>())
    };
    Ok([list(true, &["--cached"])?, list(false, &["--others", "--exclude-standard"])?].concat())
}

#[cfg(unix)]
fn path_from(bytes: &[u8]) -> PathBuf {
    <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes).into()
}

#[cfg(not(unix))]
fn path_from(bytes: &[u8]) -> PathBuf {
    String::from_utf8_lossy(bytes).into_owned().into()
}

/// The folder of build output, dependencies or Git's own files that `path` is in, or is.
fn build_folder(path: &Path) -> Option<&Path> {
    let named = |folder: &&Path| folder.file_name().is_some_and(|name| ALWAYS_SKIP.iter().any(|skip| name == *skip));
    let at_root = |folder: &&Path| ROOT_SKIP.iter().any(|skip| *folder == Path::new(skip));
    path.ancestors().filter(|folder| named(folder) || at_root(folder)).last()
}

/// Why the path alone keeps a file out of the upload, if it does.
fn secret_name(path: &Path) -> Option<&'static str> {
    let names = || path.iter().map(|name| name.to_string_lossy().to_ascii_lowercase());
    if names().any(|name| name.starts_with(".env") && name != ".env.example") {
        return Some("it may hold secrets");
    }
    if names().any(|name| SECRET_EXTENSIONS.iter().any(|extension| name.ends_with(&format!(".{extension}")))) {
        return Some("it looks like a signing file or a private key");
    }
    let login = names().next_back().is_some_and(|name| SECRET_NAMES.contains(&&*name))
        || path.ends_with(".cargo/credentials")
        || path.ends_with(".cargo/credentials.toml");
    login.then_some("it looks like a login or a private key")
}

/// Why the contents of a file keep it out of the upload, if they do.
fn secret_contents(file: &Path, size: u64) -> std::io::Result<Option<&'static str>> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let text = || std::fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    if [".npmrc", ".yarnrc.yml"].contains(&&*name) && text()?.lines().any(npm_login) {
        return Ok(Some("it holds a login; name a variable there instead, such as ${NPM_TOKEN}, to upload it"));
    }
    if name.ends_with(".json") && size < MAX_SERVICE_ACCOUNT {
        let text: String = text()?.split_whitespace().collect();
        if text.contains(r#""type":"service_account""#) {
            return Ok(Some("it is a service account key"));
        }
    }
    Ok(None)
}

/// Whether a line of .npmrc or .yarnrc.yml holds a token or password itself, not the name of the
/// variable that has it.
fn npm_login(line: &str) -> bool {
    let line = hide_variables(line.trim());
    if line.starts_with(['#', ';']) {
        return false;
    }
    if line.split("://").skip(1).any(url_password) {
        return true;
    }
    // `_auth` is also the start of `_authToken`, as `npmAuth` is of yarn's npmAuthToken and npmAuthIdent.
    let Some(at) = ["_auth", "_password", "npmAuth"].iter().filter_map(|key| line.find(key)).min() else {
        return false;
    };
    let (key, value) = line[at..].split_once(['=', ':']).unwrap_or((&line[at..], ""));
    let value = without_comment(value).trim();
    // Yarn also reads a value from the next line.
    if value.is_empty() {
        return true;
    }
    // Yarn's npmAuthIdent is `user:password`, and the user is no secret.
    let secret = match value.split_once(':') {
        Some((_, password)) if key.starts_with("npmAuthIdent") => password,
        _ => value,
    };
    !secret.trim_matches(['"', '\'', ':', VARIABLE]).is_empty()
}

/// Stands for a `${NAME}` in a line of npm settings.
const VARIABLE: char = '\0';

/// The line with [`VARIABLE`] for each `${NAME}`. `${NAME?}` and `${NAME:-}` allow a variable that
/// isn't set, but the default in `${NAME:-abc}` may be a secret, so that one stays.
fn hide_variables(line: &str) -> String {
    let mut hidden = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("${") {
        hidden.push_str(before);
        let variable = after.split_once('}').filter(|(name, _)| {
            let name = name.trim_end_matches(['?', '-', ':']);
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        match variable {
            Some((_, after)) => {
                hidden.push(VARIABLE);
                rest = after;
            }
            None => {
                hidden.push_str("${");
                rest = after;
            }
        }
    }
    hidden + rest
}

/// Whether a URL has a password, as in `user:password@host`. `url` starts after its `://`.
fn url_password(url: &str) -> bool {
    let host = url.split(['/', '?', '#', '"', '\'', ' ', '\t']).next().unwrap_or_default();
    let password =
        host.rsplit_once('@').and_then(|(login, _)| login.split_once(':')).map_or("", |(_, password)| password);
    !password.trim_matches(VARIABLE).is_empty()
}

/// The value up to a comment, which starts after a space and outside quotes.
fn without_comment(value: &str) -> &str {
    let comment = value.match_indices(['#', ';']).map(|(at, _)| &value[..at]).find(|before| {
        before.ends_with([' ', '\t']) && ['"', '\''].iter().all(|quote| before.matches(*quote).count() % 2 == 0)
    });
    comment.unwrap_or(value)
}

/// The file or folder in the app that the link at `path` leads to. Otherwise, why it can't be
/// uploaded.
fn link_inside(real_root: &Path, root: &Path, path: &Path) -> Result<PathBuf, &'static str> {
    let target = std::fs::canonicalize(root.join(path)).map_err(|_| "it links to a file that doesn't exist")?;
    target.strip_prefix(real_root).map(Path::to_owned).map_err(|_| "it links to a file outside the app")
}

/// The way from the folder of the link at `path` to its target, so the link works wherever the app
/// is unpacked.
fn relative_link(path: &Path, target: &Path) -> PathBuf {
    let up = path.parent().into_iter().flat_map(Path::components).map(|_| Path::new(".."));
    let link: PathBuf = up.chain(target.iter().map(Path::new)).collect();
    if link.as_os_str().is_empty() { ".".into() } else { link }
}

fn cannot_pack(what: &Path, error: &dyn std::fmt::Display) -> miette::Report {
    miette!(
        code = "cloud::cannot_pack",
        help =
            "make the app's files readable for your user, check that the disk has space, then run this command again",
        "cannot pack {} for the upload: {error}",
        what.display()
    )
}

/// Counts what is written, for the size of an upload that isn't sent.
struct Counted(u64);

impl Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The files as a gzip tarball. The same files always give the same bytes, so an interrupted
/// upload can resume.
fn pack<W: Write>(root: &Path, files: &[Source], out: W) -> Result<W> {
    let mut archive = tar::Builder::new(GzEncoder::new(out, Compression::fast()));
    for Source { path, link } in files {
        // Only the path, size, contents, and whether it runs: a touched file or another user's
        // checkout packs to the same bytes, so an interrupted upload resumes.
        let mut header = tar::Header::new_gnu();
        header.set_mtime(0);
        header.set_uid(0);
        header.set_gid(0);
        if let Some(target) = link {
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            let link = relative_link(path, target);
            archive.append_link(&mut header, path, link).map_err(|error| cannot_pack(path, &error))?;
            continue;
        }
        let file = std::fs::File::open(root.join(path)).map_err(|error| cannot_pack(path, &error))?;
        let metadata = file.metadata().map_err(|error| cannot_pack(path, &error))?;
        header.set_size(metadata.len());
        header.set_mode(if executable(&metadata) { 0o755 } else { 0o644 });
        archive.append_data(&mut header, path, file).map_err(|error| cannot_pack(path, &error))?;
    }
    archive.into_inner().and_then(GzEncoder::finish).map_err(|error| cannot_pack(root, &error))
}

#[cfg(unix)]
fn executable(metadata: &std::fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::path::Path;

    use super::{Sources, outside_paths, pack};
    use crate::project::Project;

    /// The tarball of the app at `root`, and each file it leaves out with the reason.
    fn packed(root: &Path) -> (Vec<u8>, Vec<(String, &'static str)>) {
        let sources = Sources::of(root).unwrap();
        let tarball = pack(root, &sources.files, Vec::new()).unwrap();
        (tarball, sources.skipped.into_iter().map(|file| (file.path.display().to_string(), file.reason)).collect())
    }

    /// Each path in the tarball, in its order, and where a link points.
    fn entries(tarball: &[u8]) -> Vec<String> {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tarball));
        let entry = |entry: std::io::Result<tar::Entry<_>>| {
            let mut entry = entry.unwrap();
            entry.read_to_end(&mut Vec::new()).unwrap();
            let path = entry.path().unwrap().display().to_string();
            match entry.link_name().unwrap() {
                Some(target) => format!("{path} -> {}", target.display()),
                None => path,
            }
        };
        archive.entries().unwrap().map(entry).collect()
    }

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (file, contents) in files {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), contents).unwrap();
        }
    }

    fn git(root: &Path, args: &[&str]) {
        let run = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
    }

    #[test]
    fn pack_leaves_out_secrets_build_output_and_ignored_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for file in [
            "Cargo.toml",
            "src/main.rs",
            "apps/native/src/lib.rs",
            ".env.example",
            ".env",
            ".env.production",
            "upload.jks",
            "keys/release.keystore",
            "keys/UPLOAD.JKS",
            "keys/AuthKey_ABC123.P8",
            "storage/oauth-private.key",
            "target/debug/app",
            "node_modules/vite/index.js",
            "apps/native/gen/android/build.gradle.kts",
            "apps/native/target/debug/native",
            "apps/native/Cargo.lock",
            "apps/native/.cargo/config.toml",
            "public/build/app.js",
            "src/target/mod.rs",
            "resources/js/node_modules/x.js",
        ] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), "x").unwrap();
        }
        std::fs::write(root.join(".gitignore"), "/public/build\n").unwrap();

        let (tarball, _) = packed(root);
        assert_eq!(
            entries(&tarball),
            [
                ".env.example",
                ".gitignore",
                "Cargo.toml",
                "apps/native/.cargo/config.toml",
                "apps/native/Cargo.lock",
                "apps/native/src/lib.rs",
                "src/main.rs",
                "src/target/mod.rs"
            ]
        );

        // Touching a file changes nothing in the tarball, so an interrupted upload resumes.
        let file = std::fs::File::options().write(true).open(root.join("src/main.rs")).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)).unwrap();
        assert_eq!(packed(root).0, tarball);
    }

    #[test]
    fn pack_reports_each_secret_file_it_leaves_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let secrets = [
            (".cargo/credentials", "x"),
            (".cargo/credentials.toml", "x"),
            (".env", "x"),
            (".netrc", "x"),
            (".npmrc", "//registry.npmjs.org/:_authToken=npm_abc\n"),
            (".pypirc", "x"),
            (".yarnrc.yml", "npmAuthToken: \"abc\"\n"),
            ("firebase.json", "{ \"type\" : \"service_account\" }"),
            ("keys/acme.mobileprovision", "x"),
            ("keys/acme.pfx", "x"),
            ("keys/acme.ppk", "x"),
            ("keys/id_ed25519", "x"),
            ("keys/id_rsa", "x"),
        ];
        write(root, &secrets);
        write(root, &[("credentials.toml", "x"), ("package.json", r#"{"type":"module"}"#)]);
        git(root, &["init", "--quiet"]);
        git(root, &["add", "--force", "."]);

        let (tarball, skipped) = packed(root);
        assert_eq!(entries(&tarball), ["credentials.toml", "package.json"]);
        let names: Vec<&str> = skipped.iter().map(|(path, _)| &**path).collect();
        assert_eq!(names, secrets.map(|(path, _)| path));
        assert!(skipped.contains(&("firebase.json".into(), "it is a service account key")), "{skipped:?}");
    }

    #[test]
    fn pack_keeps_npm_settings_that_hold_no_login() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let settings = "# _authToken=old\n@acme:registry=https://npm.acme.com/\nalways-auth=true\n\
                        //npm.acme.com/:_authToken=${NPM_TOKEN}\n";
        write(root, &[(".npmrc", settings)]);
        write(root, &[(".yarnrc.yml", "nodeLinker: node-modules\nnpmAuthToken: \"${NPM_TOKEN:-}\"\n")]);
        let (tarball, skipped) = packed(root);
        assert_eq!(entries(&tarball), [".npmrc", ".yarnrc.yml"]);
        assert!(skipped.is_empty(), "{skipped:?}");

        for kept in [
            "npmAuthIdent: \"${NPM_USER}:${NPM_PASSWORD}\"",
            "npmAuthIdent: acme:${NPM_PASSWORD}",
            "npmAuthToken: \"${NPM_TOKEN}\" # from CI",
            "registry=https://npm.acme.com/@acme:80/",
            "registry=https://ci@npm.acme.com/",
            "registry=https://${NPM_USER}:${NPM_PASSWORD}@npm.acme.com/",
            "registry=https://ci:${NPM_PASSWORD?}@npm.acme.com/",
        ] {
            write(root, &[(".npmrc", kept)]);
            let skipped = packed(root).1;
            assert!(skipped.is_empty(), "{kept}: {skipped:?}");
        }

        for login in [
            "registry=https://ci:s3cret@npm.acme.com/",
            "https-proxy=http://user:pass@proxy.acme.com:8080",
            "npmRegistryServer: \"https://ci:s3cret@npm.acme.com\"",
            "registry=https://ci:${NPM_PASSWORD:-abc}@npm.acme.com/",
            "npmAuthIdent: \"${NPM_USER}:abc\"",
            "npmAuthToken: \"${NPM_TOKEN} #abc\"",
            "npmAuthToken: abc # ${NPM_TOKEN}",
            "npmAuthToken:",
            "_auth=YWNtZTpzZWNyZXQ=",
            "//npm.acme.com/:_password = \"abc\"",
            "_authToken=${NPM_TOKEN}abc",
            "npmAuthIdent: acme:abc",
            "npmAuthToken: ${NPM_TOKEN:-abc}",
        ] {
            write(root, &[(".npmrc", login)]);
            assert_eq!(packed(root).1[0].0, ".npmrc", "{login}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn pack_keeps_links_inside_the_app_and_reports_the_others() {
        use std::os::unix::fs::symlink;
        let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = dir.path();
        write(root, &[("docs/guide.md", "x"), ("storage/app/public/logo.png", "x"), ("public/index.html", "x")]);
        symlink("docs/guide.md", root.join("README.md")).unwrap();
        // As `storage:link` makes it. Its own path would point nowhere in the cloud.
        symlink(root.join("storage/app/public"), root.join("public/storage")).unwrap();
        symlink(other.path(), root.join("outside")).unwrap();
        symlink("gone.md", root.join("broken")).unwrap();

        for checkout in [false, true] {
            if checkout {
                git(root, &["init", "--quiet"]);
                git(root, &["add", "."]);
            }
            let (tarball, skipped) = packed(root);
            assert_eq!(
                entries(&tarball),
                [
                    "README.md -> docs/guide.md",
                    "docs/guide.md",
                    "public/index.html",
                    "public/storage -> ../storage/app/public",
                    "storage/app/public/logo.png",
                ]
            );
            assert_eq!(
                skipped,
                [
                    ("broken".into(), "it links to a file that doesn't exist"),
                    ("outside".into(), "it links to a file outside the app"),
                ]
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn pack_reports_links_to_what_the_upload_leaves_out() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, &[(".gitignore", "/storage\n"), ("storage/data.json", "x"), ("keys/upload.jks", "x")]);
        write(root, &[("node_modules/acme/icon.png", "x"), ("target/app", "x"), ("resources/app.css", "x")]);
        for (target, link) in [
            ("../storage/data.json", "resources/data.json"),
            ("../keys", "resources/keys"),
            ("../keys/upload.jks", "resources/upload"),
            ("../node_modules/acme/icon.png", "resources/icon.png"),
            ("../target/app", "resources/app"),
            // Its folder holds only a link that is left out too.
            ("links", "all"),
        ] {
            symlink(target, root.join(link)).unwrap();
        }
        std::fs::create_dir(root.join("links")).unwrap();
        symlink("../storage", root.join("links/storage")).unwrap();
        git(root, &["init", "--quiet"]);
        git(root, &["add", "."]);

        let (tarball, skipped) = packed(root);
        let icon = "resources/icon.png -> ../node_modules/acme/icon.png";
        assert_eq!(entries(&tarball), [".gitignore", "resources/app.css", icon]);
        let gone = "it links to a file the upload leaves out";
        let left: Vec<&str> = skipped.iter().filter(|(_, why)| *why == gone).map(|(path, _)| &**path).collect();
        let links =
            ["all", "links/storage", "resources/app", "resources/data.json", "resources/keys", "resources/upload"];
        assert_eq!(left, links);
    }

    #[test]
    fn pack_keeps_a_force_added_file_whatever_the_ignore_rules_say() {
        let dir = tempfile::tempdir().unwrap();
        // The app may be a folder of a larger checkout.
        let root = &dir.path().join("app");
        write(
            root,
            &[
                (".gitignore", "*.log\n/public/build\n"),
                ("deleted.md", "x"),
                ("kept.log", "x"),
                ("new.log", "x"),
                ("new.md", "x"),
                ("notes/todo.md", "x"),
                ("notes/private.md", "x"),
                ("public/build/app.js", "x"),
                ("apps/native/gen/android/build.gradle.kts", "x"),
                ("apps/native/gen/android/settings.gradle", "x"),
                ("node_modules/vite/index.js", "x"),
            ],
        );
        write(dir.path(), &[("beside.md", "x")]);
        git(dir.path(), &["init", "--quiet"]);
        std::fs::write(dir.path().join(".git/info/exclude"), "notes\n").unwrap();
        let force = ["add", "--force", "deleted.md", "kept.log", "notes/todo.md", "public/build", "apps"];
        git(root, &force);
        std::fs::remove_file(root.join("deleted.md")).unwrap();

        let (tarball, skipped) = packed(root);
        assert_eq!(entries(&tarball), [".gitignore", "kept.log", "new.md", "notes/todo.md", "public/build/app.js"]);
        assert_eq!(skipped, [("apps/native/gen".into(), "the cloud makes its own")]);

        // Committing the same files changes nothing in the tarball, so an interrupted upload resumes.
        git(root, &["add", "."]);
        git(root, &["commit", "--quiet", "--message", "First"]);
        assert_eq!(packed(root).0, tarball);
    }

    #[test]
    fn pack_keeps_the_files_of_a_checkout_inside_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, &[("Cargo.toml", "x"), ("crates/acme/.gitignore", "/out\n"), ("crates/acme/lib.rs", "x")]);
        write(root, &[("crates/acme/new.rs", "x"), ("crates/acme/out/x", "x")]);
        let nested = root.join("crates/acme");
        git(&nested, &["init", "--quiet"]);
        git(&nested, &["add", "lib.rs"]);
        git(&nested, &["commit", "--quiet", "--message", "First"]);
        git(root, &["init", "--quiet"]);
        let files = ["Cargo.toml", "crates/acme/.gitignore", "crates/acme/lib.rs", "crates/acme/new.rs"];
        assert_eq!(entries(&packed(root).0), files);
        // Tracked, as a submodule is.
        git(root, &["add", "."]);
        assert_eq!(entries(&packed(root).0), files);
    }

    #[test]
    fn pack_walks_an_app_that_the_checkout_around_it_ignores() {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().join("app");
        write(root, &[("Cargo.toml", "x"), (".gitignore", "/out\n"), ("out/x", "x")]);
        write(dir.path(), &[(".gitignore", "*\n")]);
        git(dir.path(), &["init", "--quiet"]);
        assert_eq!(entries(&packed(root).0), [".gitignore", "Cargo.toml"]);
    }

    /// What `outside_paths` finds for the app in `app`, inside a temporary folder with `files`. The
    /// folder also has a crate next to the app, `ui`.
    fn outside(files: &[(&str, &str)]) -> miette::Result<Vec<String>> {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &[("ui/Cargo.toml", "[package]\nname = \"ui\"\n")]);
        write(dir.path(), files);
        outside_paths(&Project::find(&dir.path().join("app")).unwrap())
    }

    const SERVER: &str = "[package]\nname = \"app\"\n[dependencies]\nlaravel-rust = \"0.5\"\n";

    #[test]
    fn outside_paths_reads_every_dependency_table() {
        let root = format!(
            "{SERVER}form = {{ workspace = true }}\ninside = {{ path = \"crates/inside\" }}\n\
             [dev-dependencies]\ntesting = {{ path = \"../ui\" }}\n\
             [target.'cfg(unix)'.dev-dependencies]\nunix = {{ path = \"../ui\" }}\n\
             [workspace]\nmembers = [\"apps/native\", \"crates/*\", \"../ui\"]\nexclude = [\"crates/old\"]\n\
             [workspace.dependencies]\nform = {{ path = \"../ui\" }}\nunused = {{ path = \"../ui\" }}\n\
             [patch.crates-io]\npatched = {{ path = \"../ui\" }}\nfork = {{ path = \"vendor/fork\" }}\n\
             [replace]\n\"replaced:1.0.0\" = {{ path = \"../ui\" }}\n"
        );
        let found = outside(&[
            ("app/Cargo.toml", &root),
            // Inherits the same path, which is named once.
            ("app/apps/native/Cargo.toml", "[package]\nname = \"native\"\n[dependencies]\nform.workspace = true\n"),
            // Not a member by name: Cargo reaches it through the path in crates/inside.
            ("app/crates/inside/Cargo.toml", "[dependencies]\ndeeper = { path = \"../../deeper\" }\n"),
            ("app/deeper/Cargo.toml", "[build-dependencies]\ncodegen = { path = \"../../ui\" }\n"),
            // Cargo reads neither an excluded crate nor the dev-dependencies of a patch.
            ("app/crates/old/Cargo.toml", "[dependencies]\nold = { path = \"../../../ui\" }\n"),
            ("app/vendor/fork/Cargo.toml", "[dev-dependencies]\nfork-tests = { path = \"../fork-tests\" }\n"),
        ])
        .unwrap();
        assert_eq!(
            found,
            [
                "../ui (a workspace member)",
                "form (../ui, in Cargo.toml)",
                "testing (../ui, in Cargo.toml)",
                "unix (../ui, in Cargo.toml)",
                "patched (../ui, in Cargo.toml)",
                "replaced:1.0.0 (../ui, in Cargo.toml)",
                "codegen (../../ui, in deeper/Cargo.toml)",
            ]
        );
    }

    #[test]
    fn outside_paths_reads_the_members_any_glob_matches() {
        let found = outside(&[
            (
                "app/Cargo.toml",
                &format!("{SERVER}[workspace]\nmembers = [\"modules/*/server\", \"tools/**/cli-?\", \"none/*/x\"]\n"),
            ),
            ("app/modules/billing/server/Cargo.toml", "[dependencies]\nui = { path = \"../../../../ui\" }\n"),
            ("app/modules/billing/client/Cargo.toml", "[dependencies]\nno = { path = \"../../../../ui\" }\n"),
            ("app/modules/docs/readme.md", ""),
            ("app/tools/cli-1/Cargo.toml", "[dependencies]\none = { path = \"../../../ui\" }\n"),
            ("app/tools/a/b/cli-2/Cargo.toml", "[dependencies]\ntwo = { path = \"../../../../../ui\" }\n"),
            ("app/tools/a/cli-10/Cargo.toml", "[dependencies]\nno = { path = \"../../../../ui\" }\n"),
        ]);
        assert_eq!(
            found.unwrap(),
            [
                "ui (../../../../ui, in modules/billing/server/Cargo.toml)",
                "two (../../../../../ui, in tools/a/b/cli-2/Cargo.toml)",
                "one (../../../ui, in tools/cli-1/Cargo.toml)",
            ]
        );
    }

    #[test]
    fn outside_paths_reads_a_virtual_workspaces_server() {
        let found = outside(&[
            ("app/lairport.toml", ""),
            ("app/Cargo.toml", "[workspace]\nmembers = [\"server\", \"apps/native\"]\n"),
            (
                "app/server/Cargo.toml",
                "[package]\nname = \"server\"\n[dependencies]\nlaravel-rust = \"0.5\"\nui = { path = \"../../ui\" }\n",
            ),
        ]);
        assert_eq!(found.unwrap(), ["ui (../../ui, in server/Cargo.toml)"]);
    }

    #[test]
    fn outside_paths_reads_a_split_apps_native_workspace() {
        let found = outside(&[
            (
                "app/Cargo.toml",
                &format!("{SERVER}[workspace]\nmembers = [\"crates/shared\"]\nexclude = [\"apps/native\"]\n"),
            ),
            ("app/crates/shared/Cargo.toml", "[package]\nname = \"shared\"\n"),
            (
                "app/apps/native/Cargo.toml",
                "[package]\nname = \"native\"\n[dependencies]\nshared = { path = \"../../crates/shared\" }\nui.workspace = true\n\
                 [workspace]\nmembers = [\"extra\"]\n[workspace.dependencies]\nui = { path = \"../../../ui\" }\n\
                 [patch.crates-io]\npatched = { path = \"../../../ui\" }\n",
            ),
            ("app/apps/native/extra/Cargo.toml", "[dev-dependencies]\nextra-ui = { path = \"../../../../ui\" }\n"),
        ]);
        assert_eq!(
            found.unwrap(),
            [
                "ui (../../../ui, in apps/native/Cargo.toml)",
                "patched (../../../ui, in apps/native/Cargo.toml)",
                "extra-ui (../../../../ui, in apps/native/extra/Cargo.toml)",
            ]
        );
    }

    #[test]
    fn outside_paths_refuses_an_app_that_inherits_from_a_larger_workspace() {
        let parent = ("Cargo.toml", "[workspace]\nmembers = [\"app\", \"app/apps/native\"]\n");
        for inherited in [
            "[dependencies]\nserde.workspace = true\n",
            "[package]\nversion.workspace = true\n",
            "[lints]\nworkspace = true\n",
        ] {
            let error =
                outside(&[parent, ("app/Cargo.toml", SERVER), ("app/apps/native/Cargo.toml", inherited)]).unwrap_err();
            assert_eq!(error.code().unwrap().to_string(), "cloud::app_in_larger_workspace");
            assert!(error.help().unwrap().to_string().starts_with("in apps/native/Cargo.toml, replace each"));
            assert!(error.to_string().contains("`workspace = true` in apps/native/Cargo.toml"), "{error}");
        }
        // Nothing of the parent's is used, or the app has its own workspace.
        assert!(outside(&[parent, ("app/Cargo.toml", SERVER)]).unwrap().is_empty());
        let own =
            format!("{SERVER}[workspace]\nmembers = [\"apps/native\"]\n[workspace.dependencies]\nserde = \"1\"\n");
        let native = ("app/apps/native/Cargo.toml", "[dependencies]\nserde.workspace = true\n");
        assert!(outside(&[parent, ("app/Cargo.toml", &own), native]).unwrap().is_empty());
    }
}
