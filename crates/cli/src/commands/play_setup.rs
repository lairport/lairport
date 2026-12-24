//! `lairport credentials android setup`: the Google Play service account, as far as Google lets a
//! tool go. gcloud makes the Cloud project, the API, the account, and its key; only the developer
//! may invite the account in Play Console, so this waits for that and checks it worked.

use std::path::{Path, PathBuf};
use std::process::Command;

use miette::{Result, miette};

use crate::commands::credentials::{app, profile_flag};
use crate::commands::submit::{PLAY_KEY_FILE, play_track};
use crate::play::{PRODUCTION_PERMISSION, Play, ServiceAccount, TESTING_PERMISSION};
use crate::project::{PRODUCTION, cannot_write};
use crate::ui;

/// The service account's name in its project, which makes its email.
const ACCOUNT: &str = "lairport-submit";
const API: &str = "androidpublisher.googleapis.com";
const PLAY_CONSOLE: &str = "https://play.google.com/console";
/// Where Play Console keeps Users and permissions: the developer account, not an app's menu.
const INVITE_STEP: &str =
    "Open https://play.google.com/console, then Users and permissions in the developer account's menu (not an app's)";

pub fn run(cwd: &Path, profile: Option<&str>, project_id: Option<String>, separate: bool, dry_run: bool) -> Result<u8> {
    let (_, config) = app(cwd, profile)?;
    let flag = profile_flag(profile);
    let to_production = play_track(&config) == PRODUCTION;
    let permissions = if to_production {
        format!("{TESTING_PERMISSION} and {PRODUCTION_PERMISSION}")
    } else {
        TESTING_PERMISSION.to_owned()
    };
    let key_path = key_path(&config.app.id, separate)?;

    if !key_path.exists() {
        let id = match &project_id {
            Some(id) => id.clone(),
            None => format!("lairport-play-{}", suffix()?),
        };
        let email = format!("{ACCOUNT}@{id}.iam.gserviceaccount.com");
        let key = key_path.display().to_string();
        let mut steps: Vec<Vec<String>> = Vec::new();
        if project_id.is_none() {
            steps.push(words(&["projects", "create", &id, "--name", "Lairport Play"]));
        }
        steps.push(words(&["services", "enable", API, "--project", &id]));
        steps.push(words(&[
            "iam",
            "service-accounts",
            "create",
            ACCOUNT,
            "--display-name",
            "Lairport submit",
            "--project",
            &id,
        ]));
        let key_step =
            words(&["iam", "service-accounts", "keys", "create", &key, "--iam-account", &email, "--project", &id]);
        if dry_run {
            if Command::new("gcloud").arg("--version").output().is_err() {
                ui::warn(
                    "gcloud is not on your PATH, so these commands won't run yet. Install it from https://cloud.google.com/sdk/docs/install, or add its bin folder to PATH.",
                );
            }
            let mut would: Vec<String> = steps.iter().chain([&key_step]).map(|step| shown(step)).collect();
            would.push(format!(
                "wait for you to invite {email} in Play Console with {permissions}, then check it can reach {}",
                config.app.id
            ));
            ui::plan("lairport credentials android setup would:", &would);
            return Ok(0);
        }
        signed_in_to_gcloud()?;
        for step in &steps {
            match gcloud(step) {
                // A rerun with --project finds the account it made last time.
                Err(error)
                    if step.contains(&"service-accounts".to_owned())
                        && error.to_string().contains("already exists") => {}
                result => result?,
            }
        }
        if let Some(dir) = key_path.parent() {
            std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
        }
        // A new service account can take a few seconds to show up for its key; one key is made.
        ui::step(format!("Running {}...", ui::cyan(shown(&key_step))));
        let mut tries = 0;
        loop {
            match run_gcloud(&key_step) {
                Err(error) if tries < 4 && error.to_string().contains("NOT_FOUND") => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
                result => break result?,
            }
        }
        restrict(&key_path);
        ui::success(format!("Saved the key of {email} to {}, readable only by you.", ui::dim(&key)));
    } else {
        ui::info(format!("Using the service account key in {}.", key_path.display()));
        if dry_run {
            let step = format!("check the service account in {} can reach {}", key_path.display(), config.app.id);
            ui::plan("lairport credentials android setup would:", &[step]);
            return Ok(0);
        }
    }

    let account = ServiceAccount::read(&key_path)?;
    // Google takes up to a minute or two to accept a new key, and says "Invalid JWT Signature"
    // until then, which no invite fixes; so that answer is waited out.
    let check = || {
        let mut result = Play::sign_in(&account).and_then(|play| play.check(&config.app.id));
        let mut waited = 0;
        while waited < 120 && result.as_ref().is_err_and(|error| error.to_string().contains("Invalid JWT Signature")) {
            if waited == 0 {
                ui::info("Google hasn't accepted the new key yet, which can take a minute or two. Waiting...");
            }
            std::thread::sleep(std::time::Duration::from_secs(10));
            waited += 10;
            result = Play::sign_in(&account).and_then(|play| play.check(&config.app.id));
        }
        result
    };
    ui::step(format!("Checking that {} can release {}...", account.client_email, config.app.id));
    let mut result = check();
    // Google names the project of a key whose API is off; enabling it is the fix, not an invite.
    if let Err(error) = &result
        && let Some(project) = disabled_api_project(&error.to_string())
    {
        return Err(miette!(
            code = "credentials::play_api_disabled",
            help = format!(
                "run `gcloud services enable {API} --project {project}`, or enable it at https://console.cloud.google.com/apis/library/{API}?project={project}, then run this again in a few minutes"
            ),
            "the Google Play Android Developer API is off in the Google Cloud project of {}",
            account.client_email
        ));
    }
    // Play answers 404 for an app it doesn't have, whoever asks; an invite can't fix that.
    let missing = result.as_ref().is_err_and(|error| error.to_string().contains("Package not found"));
    if missing {
        ui::warn(format!("Google Play has no app with the package name {} yet.", config.app.id));
        ui::err_line(format_args!("  1. Open {PLAY_CONSOLE} and choose Create app."));
        ui::err_line(format_args!(
            "  2. Enter {} as its package name, exactly as app.id in lairport.toml.",
            ui::cyan(&config.app.id)
        ));
        ui::err_line(format_args!("  3. Then invite {} as below, if you haven't.", account.client_email));
    } else if result.is_err() {
        ui::warn(format!(
            "Google Play doesn't let {} release {} yet. Google lets only you invite it:",
            account.client_email, config.app.id
        ));
        ui::err_line(format_args!("  1. {INVITE_STEP}, then Invite new users."));
        ui::err_line(format_args!("  2. Paste {}.", ui::cyan(&account.client_email)));
        ui::err_line(format_args!(
            "  3. Under App permissions, add {} and tick {permissions}, then Invite user.",
            config.app.name
        ));
        if !to_production {
            ui::err_line(format_args!(
                "  To release to production from the command line, also tick {PRODUCTION_PERMISSION}."
            ));
        }
        ui::err_line(format_args!("  A new key or API can take a few minutes to work, too."));
    }
    while let Err(error) = &result {
        if !ui::interactive() {
            if missing {
                return Err(miette!(
                    code = "credentials::play_app_missing",
                    help = format!(
                        "create the app in Play Console as above, then run `lairport credentials android setup{flag}` again"
                    ),
                    "{error}"
                ));
            }
            return Err(miette!(
                code = "credentials::play_not_invited",
                help = format!(
                    "invite it in Play Console as above, then run `lairport credentials android setup{flag}` again"
                ),
                "{error}"
            ));
        }
        ui::err_line(format_args!("  {}", ui::dim(error.to_string())));
        let again = ui::answer(cliclack::confirm("Check again?").initial_value(true).interact())?;
        if !again {
            ui::info(format!("Run `lairport credentials android setup{flag}` again once it's invited."));
            return Ok(1);
        }
        result = check();
    }
    ui::success(format!("{} can release {} on Google Play.", account.client_email, config.app.id));
    if to_production {
        ui::info(format!(
            "release.play_track is production, so it also needs {PRODUCTION_PERMISSION}. Setup can't check that one: Google Play only says so at the release."
        ));
    }

    if crate::paid::token().is_some() {
        crate::cloud::push_play_key(&crate::cloud::Cloud::connect()?, &config, &key_path)?;
        ui::next_steps(&[(
            &format!("lairport build android --cloud --submit{flag}"),
            "build on Lairport Cloud and send it to Google Play",
        )]);
    } else {
        ui::next_steps(&[
            (&format!("lairport submit android{flag}"), "upload the newest release build from this machine"),
            (
                "lairport login",
                &format!("then `lairport credentials android push{flag}`, to submit from Lairport Cloud"),
            ),
        ]);
    }
    Ok(0)
}

/// Where `submit android` reads the key: `GOOGLE_APPLICATION_CREDENTIALS`, else this app's own key
/// when it has one or --separate asks for it, else the key every app on this machine shares.
fn key_path(app_id: &str, separate: bool) -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("GOOGLE_APPLICATION_CREDENTIALS").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::home_dir().filter(|home| !home.as_os_str().is_empty()).ok_or_else(|| {
        miette!(
            code = "credentials::no_home",
            help = "set HOME to your home folder, or GOOGLE_APPLICATION_CREDENTIALS to where the key should go",
            "this computer has no home folder set, so there is nowhere to keep the key"
        )
    })?;
    let own = home.join(crate::commands::submit::app_play_key_file(app_id));
    Ok(if separate || own.exists() { own } else { home.join(PLAY_KEY_FILE) })
}

/// The project number in Google's "API has not been used in project N" answer.
fn disabled_api_project(message: &str) -> Option<&str> {
    let rest = message.split("has not been used in project ").nth(1)?;
    rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').next().filter(|id| !id.is_empty())
}

/// The gcloud command as a developer would type it, quoting words with spaces.
fn shown(args: &[String]) -> String {
    let words = args.iter().map(|arg| if arg.contains(' ') { format!("\"{arg}\"") } else { arg.clone() });
    std::iter::once("gcloud".to_owned()).chain(words).collect::<Vec<_>>().join(" ")
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Six lowercase letters and digits, so a new project ID is unique across Google Cloud.
fn suffix() -> Result<String> {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0_u8; 6];
    getrandom::fill(&mut bytes)
        .map_err(|error| miette!(code = "credentials::no_randomness", "cannot pick a project ID: {error}"))?;
    Ok(bytes.iter().map(|byte| ALPHABET[usize::from(*byte) % ALPHABET.len()] as char).collect())
}

fn signed_in_to_gcloud() -> Result<()> {
    let output = Command::new("gcloud").args(["config", "get-value", "account"]).output().map_err(|_| {
        miette!(
            code = "credentials::no_gcloud",
            help = "install the Google Cloud CLI from https://cloud.google.com/sdk/docs/install, then run `gcloud auth login`",
            "setting up Google Play needs the gcloud CLI, which is not installed"
        )
    })?;
    let account = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if account.is_empty() || account == "(unset)" {
        return Err(miette!(
            code = "credentials::gcloud_signed_out",
            help = "run `gcloud auth login` with the Google account that owns your Play Console account",
            "gcloud is not signed in"
        ));
    }
    ui::info(format!("Using Google Cloud as {account}."));
    Ok(())
}

/// Runs one gcloud command, showing it first; a failure carries gcloud's own message.
fn gcloud(args: &[String]) -> Result<()> {
    ui::step(format!("Running {}...", ui::cyan(shown(args))));
    run_gcloud(args)
}

fn run_gcloud(args: &[String]) -> Result<()> {
    let output = Command::new("gcloud").args(args).arg("--quiet").output().map_err(|error| {
        miette!(
            code = "credentials::gcloud_failed",
            help = "check that `gcloud --version` works in this terminal, then run this again",
            "cannot run gcloud: {error}"
        )
    })?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let help = if message.contains("disableServiceAccountKeyCreation") {
        "your Google Cloud organization blocks service account keys; pass --project with a project outside it, or ask its admin to allow keys there"
    } else if message.contains("Terms of Service") {
        "accept the Google Cloud terms once at https://console.cloud.google.com, then run this again"
    } else {
        "gcloud's message above says what to change; run this again with --project to reuse a project it made"
    };
    Err(miette!(code = "credentials::gcloud_failed", help = help, "{message}"))
}

fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).ok();
    }
    #[cfg(not(unix))]
    let _ = path;
}
