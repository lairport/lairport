//! `lairport promote` and `lairport rollout`: what happens to a release once Google Play has it,
//! done by Lairport Cloud with the app's service account, without building or uploading again.

use std::path::Path;

use lairport_config::Config;
use miette::{Result, miette};
use serde_json::{Value, json};

use crate::cloud::{Cloud, add_dashboard_keys, built_app};
use crate::commands::credentials::profile_flag;
use crate::commands::profiles::confirm_production;
use crate::commands::submit::{PASS_FORCE, confirm_release, release_steps};
use crate::project::{PRODUCTION, Project};
use crate::{PromoteArgs, RolloutArgs, ui};

/// How many of an app's submissions Lairport Cloud lists at most.
const LISTED: usize = 100;

pub fn promote(cwd: &Path, args: PromoteArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let flag = profile_flag(args.profile.as_deref());
    let app = config.app.id.clone();
    let release = args.release.release()?;
    let cloud = Cloud::connect()?;
    let track = cloud.track(&app, &args.to)?;
    // Lairport Cloud asks for --profile when it was sent for more than one app ID, so only one is named.
    let submissions = cloud.get_retrying(&format!("/v1/projects/{app}/submissions"))?;
    let submissions = submissions.as_array().map(Vec::as_slice).unwrap_or_default();
    let profile_of = |sent: &Value| sent["profile"].as_str().unwrap_or(PRODUCTION).to_owned();
    let with_code: Vec<_> = submissions
        .iter()
        .filter(|sent| sent["version_code"] == args.version_code && sent["state"] == "succeeded")
        .collect();
    let sent = with_code.iter().find(|sent| args.profile.as_ref().is_none_or(|name| profile_of(sent) == *name));
    if sent.is_none() {
        // An older submission may have the profile, and the cloud looks through all of them.
        if let (Some(name), [newest, ..], true) = (&args.profile, &with_code[..], submissions.len() < LISTED) {
            let mut others: Vec<_> = with_code.iter().map(|sent| format!("`{}`", profile_of(sent))).collect();
            others.sort();
            others.dedup();
            return Err(miette!(
                code = "submit::bundle_mismatch",
                help = format!(
                    "pass `--profile {}`, or run `lairport builds` to find the build you mean",
                    profile_of(newest)
                ),
                "version code {} was sent to Google Play with the {} {}, not `{name}`",
                args.version_code,
                others.join(" and "),
                if others.len() == 1 { "profile" } else { "profiles" }
            ));
        }
        ui::warn(format!(
            "The app's latest submissions don't have version code {}, so its app ID and commit can't be shown.",
            args.version_code
        ));
    }
    let profile = sent.map(|sent| profile_of(sent)).or_else(|| args.profile.clone());
    let package_id = sent.map_or(&Value::Null, |sent| &sent["package_id"]);
    let built = built_app(&project, &config, profile.as_deref().unwrap_or(PRODUCTION), package_id);
    let of = sent.map(|_| format!(" of {}", built.app.id)).unwrap_or_default();
    let mut steps = vec![
        format!("release version code {}{of} to {} on Google Play", args.version_code, args.to),
        format!("the {track} track"),
    ];
    if let Some(sent) = sent {
        steps.push(format!("app ID {}", built.app.id));
        steps.push(format!("profile {}", profile_of(sent)));
        steps.extend(sent["git_sha"].as_str().map(|sha| format!("commit {sha}")));
    }
    steps.extend(release_steps(&release));
    if args.dry_run {
        ui::plan("lairport promote would:", &steps);
        return Ok(0);
    }
    let what = format!("{} version code {}", built.app.name, args.version_code);
    if track == PRODUCTION && !confirm_release(&what, &release, args.force, &steps)? {
        return Ok(1);
    }
    ui::step(format!("Promoting version code {} to {}...", args.version_code, args.to));
    let body = json!({ "version_code": args.version_code, "rollout": release.rollout, "notes": release.notes });
    let promoted = cloud.call(
        "POST",
        &format!("/v1/projects/{app}/destinations/{}/promote", encode(&args.to)),
        Some(with_profile(body, args.profile.as_deref())),
    )?;
    ui::data("submission", &promoted);
    let track = promoted["track"].as_str().unwrap_or_default();
    match release.rollout.filter(|_| promoted["release_status"] == "inProgress") {
        Some(percent) => {
            ui::success(format!(
                "Promoted version code {} to the {track} track on Google Play, rolling out to {percent}% of users.",
                args.version_code
            ));
            let widen = format!("lairport rollout {track} 50%{flag}");
            let complete = format!("lairport rollout {track} --complete{flag}");
            ui::next_steps(&[(widen.as_str(), "reach more users"), (complete.as_str(), "release it to everyone")]);
        }
        None => {
            ui::success(format!("Promoted version code {} to the {track} track on Google Play.", args.version_code))
        }
    }
    if promoted["release_status"] == "draft" {
        ui::warn(
            "Google Play kept this release as a draft, as it does for apps never released. Roll it out in Play Console \
             (Test and release, then the track).",
        );
    }
    if promoted["sent_for_review"] == false {
        ui::warn(
            "Google Play would not send this change for review on its own. Send it from Play Console \
             (Publishing overview, then Send changes for review).",
        );
    }
    ui::info(format!("Google Play's review state shows at {}.", cloud.app_url(&app, "/submissions")));
    crate::cloud::warn_about_app_links(&built);
    Ok(0)
}

/// Names the build's profile in a request, only when the developer did: it confirms that a build of
/// another profile than production may go to everyone.
pub(crate) fn with_profile(mut body: Value, profile: Option<&str>) -> Value {
    if let Some(name) = profile {
        body["profile"] = json!(name);
    }
    body
}

pub fn rollout(cwd: &Path, args: RolloutArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let app = &config.app.id;
    let cloud = Cloud::connect()?;
    // A profile can have its own app on the track. Only the cloud knows one that lairport.toml doesn't define.
    let mut built = project.config_with(args.profile.as_deref()).ok();
    if let (Some(built), Some(name), false) = (&mut built, &args.profile, args.halt) {
        add_dashboard_keys(&cloud, &config, name, built)?;
    }
    let named = |own: fn(&Config) -> &String| match (&built, &args.profile) {
        (None, Some(name)) => format!("the {name} profile's app"),
        (built, _) => own(built.as_ref().unwrap_or(&config)).clone(),
    };
    let rollout = format!("the rollout of {} on {}", named(|config| &config.app.id), args.destination);
    let everyone = (format!("complete {rollout}, which releases it to everyone"), "everyone".to_owned());
    // What to send, what it does, and who gets the release.
    let (body, (step, reach)) = match (args.percent, args.halt, args.resume) {
        (Some(percent), ..) if percent == 100.0 => (json!({ "rollout": percent }), everyone),
        (Some(percent), ..) => {
            let users = format!("{percent}% of users");
            (json!({ "rollout": percent }), (format!("change {rollout} to {users}"), users))
        }
        (_, true, _) => (json!({ "action": "halt" }), (format!("halt {rollout}"), String::new())),
        (_, _, true) => (json!({ "action": "resume" }), (format!("resume {rollout}"), "more users".to_owned())),
        _ => (json!({ "action": "complete" }), everyone),
    };
    // Halting never waits for an answer, not even the track's, so a bad release stops at once.
    let track = if args.halt { None } else { Some(cloud.track(app, &args.destination)?) };
    let mut steps = vec![step];
    steps.extend(track.iter().map(|track| format!("the {track} track")));
    steps.extend(args.profile.iter().map(|name| format!("profile {name}")));
    if args.dry_run {
        ui::plan("lairport rollout would:", &steps);
        return Ok(0);
    }
    if track.is_some_and(|track| track == PRODUCTION) {
        let release = format!("{} to {reach}", named(|config| &config.app.name));
        if !confirm_production(&release, PASS_FORCE, args.force, &steps)? {
            return Ok(1);
        }
    }
    let changed = cloud.call(
        "POST",
        &format!("/v1/projects/{app}/destinations/{}/rollout", encode(&args.destination)),
        Some(with_profile(body, args.profile.as_deref())),
    )?;
    ui::data("rollout", &changed);
    let version = changed["version_code"].as_u64().unwrap_or_default();
    let on = &args.destination;
    let of = changed["package_id"].as_str().filter(|id| id != app).map(|id| format!(" of {id}")).unwrap_or_default();
    let flag = profile_flag(args.profile.as_deref());
    match (changed["status"].as_str(), changed["rollout"].as_f64()) {
        (Some("halted"), _) => ui::success(format!(
            "Halted the rollout of version code {version}{of} on {on}. Users who have it keep it; `lairport rollout {on} --resume{flag}` carries on."
        )),
        (Some("inProgress"), Some(percent)) => {
            ui::success(format!("Version code {version}{of} now rolls out to {percent}% of users on {on}."))
        }
        _ => ui::success(format!("Released version code {version}{of} to everyone on {on}.")),
    }
    Ok(0)
}

/// A destination's name as one path segment, such as `QA%20testers`.
pub(crate) fn encode(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
