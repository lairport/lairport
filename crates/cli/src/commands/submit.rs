//! `laravel-mobile submit`: uploads the latest release build to TestFlight or a Google Play track,
//! from this machine.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use miette::{Result, miette};

use crate::play::{Play, ServiceAccount};
use crate::process::Process;
use crate::project::Project;
use crate::{Platform, SubmitArgs, ui};

/// Where `submit android` finds the Play service account's JSON key, unless
/// `GOOGLE_APPLICATION_CREDENTIALS` names another file.
pub const PLAY_KEY_FILE: &str = ".laravel-mobile/google-play.json";

pub fn run(cwd: &Path, args: SubmitArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let (extension, outputs) = match args.platform {
        Platform::Android => ("aab", "gen/android/app/build/outputs/bundle"),
        Platform::Ios => ("ipa", "gen/apple/build"),
    };
    let build = match &args.path {
        Some(path) => std::path::absolute(path).unwrap_or_else(|_| path.clone()),
        None => newest(&project.mobile_dir().join(outputs), extension).ok_or_else(|| {
            miette!(
                code = "submit::no_build",
                help = format!(
                    "run `laravel-mobile build {} --release` first, or pass --path with the .{extension} to upload",
                    args.platform.tauri()
                ),
                "there is no release .{extension} in {}/{outputs}",
                crate::project::MOBILE_DIR
            )
        })?,
    };
    if !build.exists() {
        return Err(miette!(code = "submit::no_build", "{} does not exist", build.display()));
    }
    let shown = ui::relative(&build, &project.root);

    match args.platform {
        Platform::Android => {
            let track = args.track.clone().unwrap_or_else(|| {
                serde_json::to_value(config.release.play_track)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_else(|| "internal".into())
            });
            let key = play_key()?;
            let account = ServiceAccount::read(&key)?;
            if args.dry_run {
                ui::heading("laravel-mobile submit android would:");
                eprintln!("  upload {shown} to the {track} track of {} on Google Play", config.app.id);
                eprintln!("  signed in as {} from {}", account.client_email, key.display());
                return Ok(0);
            }
            ui::step(format!("Signing in to Google Play as {}...", account.client_email));
            let play = Play::sign_in(&account)?;
            ui::step(format!("Uploading {shown} to the {track} track..."));
            let upload = play.upload(&config.app.id, &build, &track)?;
            ui::success(format!(
                "Uploaded {} version code {} to the {track} track on Google Play.",
                config.app.name, upload.version_code
            ));
            if upload.status == "draft" {
                ui::warn(
                    "Google Play keeps releases of an app that has never been released as drafts. Roll this one out in \
                     Play Console (Test and release, then the track), and later uploads go out on their own.",
                );
            }
            Ok(0)
        }
        Platform::Ios => {
            let key_id = env("APPLE_API_KEY")?;
            let issuer = env("APPLE_API_ISSUER")?;
            let mut altool = Process::new(
                "altool",
                "xcrun",
                &[
                    "altool",
                    "--upload-app",
                    "--type",
                    "ios",
                    "--file",
                    &build.display().to_string(),
                    "--apiKey",
                    &key_id,
                    "--apiIssuer",
                    &issuer,
                ],
                "",
            );
            // altool looks for AuthKey_<id>.p8 in ~/.appstoreconnect/private_keys, or this folder.
            if let Some(dir) =
                std::env::var_os("APPLE_API_KEY_PATH").and_then(|p| PathBuf::from(p).parent().map(Path::to_path_buf))
            {
                altool.env.push(("API_PRIVATE_KEYS_DIR".into(), dir.display().to_string()));
            }
            if args.dry_run {
                ui::heading("laravel-mobile submit ios would:");
                eprintln!("  {}", altool.display());
                return Ok(0);
            }
            if !cfg!(target_os = "macos") {
                return Err(miette!(
                    code = "submit::needs_macos",
                    help = "run it on the Mac that built the .ipa",
                    "uploading to App Store Connect needs Xcode's altool, which only runs on macOS"
                ));
            }
            altool.run(&project)?;
            ui::success(format!(
                "Uploaded {shown} to App Store Connect. It reaches TestFlight once Apple finishes processing it, usually within 30 minutes."
            ));
            Ok(0)
        }
    }
}

/// The service account key: `GOOGLE_APPLICATION_CREDENTIALS`, Google's own variable for it, or
/// the file in the home directory.
pub(crate) fn play_key() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("GOOGLE_APPLICATION_CREDENTIALS").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let path = home.join(PLAY_KEY_FILE);
    if path.exists() {
        return Ok(path);
    }
    Err(miette!(
        code = "submit::no_service_account",
        help = format!(
            "create a service account in Google Cloud Console, download its JSON key to ~/{PLAY_KEY_FILE}, then \
             invite its email in Play Console under Users and permissions with Release access. In CI, set \
             GOOGLE_APPLICATION_CREDENTIALS to the key's path instead"
        ),
        "Google Play needs a service account to accept uploads"
    ))
}

fn env(name: &str) -> Result<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty()).ok_or_else(|| {
        miette!(
            code = "submit::no_app_store_key",
            help = "create an API key in App Store Connect (Users and Access, Integrations, App Store Connect API) with the App Manager role. \
                    Set APPLE_API_KEY to its key ID and APPLE_API_ISSUER to the issuer ID, and save the .p8 to \
                    ~/.appstoreconnect/private_keys/ or set APPLE_API_KEY_PATH to it",
            "{name} is not set, so App Store Connect cannot tell who is uploading"
        )
    })
}

/// The newest file with this extension under `dir`, skipping debug builds.
fn newest(dir: &Path, extension: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, extension: &str, best: &mut Option<(SystemTime, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                walk(&path, extension, best);
            } else if path.extension().is_some_and(|ext| ext == extension)
                && !path.to_string_lossy().to_lowercase().contains("debug")
            {
                let modified = entry.metadata().and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                if best.as_ref().is_none_or(|(time, _)| modified > *time) {
                    *best = Some((modified, path));
                }
            }
        }
    }
    let mut best = None;
    walk(dir, extension, &mut best);
    best.map(|(_, path)| path)
}
