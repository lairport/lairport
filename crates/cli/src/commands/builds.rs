//! `lairport builds`: the app's builds on Lairport Cloud, without the dashboard. Lists them, and
//! follows or downloads one by its number.

use std::path::Path;

use miette::Result;
use serde_json::Value;

use crate::cloud::{Cloud, build_name, download_build, follow_build};
use crate::project::Project;
use crate::{BuildsArgs, BuildsCommand, Platform, ui};

pub fn run(cwd: &Path, args: BuildsArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    match args.command {
        None => list(&config.app.id, args.platform),
        Some(BuildsCommand::Follow { number }) => follow_build(&project, &config, number, args.platform),
        Some(BuildsCommand::Download { number }) => download_build(&project, &config, number, args.platform),
    }
}

fn list(app: &str, platform: Option<Platform>) -> Result<u8> {
    let cloud = Cloud::connect()?;
    let builds = cloud.builds(app, platform)?;
    ui::data("builds", &builds);
    if ui::json() {
        return Ok(0);
    }
    let rows = builds.as_array().map(Vec::as_slice).unwrap_or_default();
    if rows.is_empty() {
        ui::info(format!("{app} has no {}s yet.", build_name(platform)));
        match platform {
            None | Some(Platform::Android) => ui::next_steps(&[("lairport build android --cloud", "start one")]),
            Some(Platform::Desktop) => ui::next_steps(&[("lairport build desktop --cloud", "start one")]),
            // iOS cloud builds are coming soon.
            Some(Platform::Ios) => {}
        }
        return Ok(0);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    for row in rows {
        ui::out_line(line(row, now));
    }
    ui::info(format!(
        "Download one with `lairport builds download <number>`, or see them all at {}.",
        cloud.app_url(app, "/builds")
    ));
    Ok(0)
}

/// One build of the list, such as `  #12   android  succeeded  0a1b2c3  2 hours ago`.
fn line(build: &Value, now: u64) -> String {
    let text = |key: &str| build[key].as_str().unwrap_or("-");
    let number = format!("#{}", build["number"]);
    let commit: String = text("git_sha").chars().take(7).collect();
    let when = build["created_at"].as_u64().map(|at| ago(now.saturating_sub(at))).unwrap_or_default();
    format!("  {number:<5} {:<8} {:<10} {commit:<8} {when}", text("platform"), text("state"))
}

/// An age in its largest unit, such as `2 hours ago`.
fn ago(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..60 => return "just now".to_owned(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_build_is_one_line_with_its_age() {
        let build = json!({ "number": 12, "platform": "android", "state": "succeeded",
                            "git_sha": "0a1b2c3d4e5f", "created_at": 1_000 });
        assert_eq!(super::line(&build, 1_059), "  #12   android  succeeded  0a1b2c3  just now");
        assert!(super::line(&build, 1_060).ends_with("  1 minute ago"));
        assert!(super::line(&build, 8_200).ends_with("  2 hours ago"));
        assert!(super::line(&build, 1_000 + 86_400 * 3).ends_with("  3 days ago"));

        let without_a_commit = json!({ "number": 3, "platform": "desktop", "state": "queued", "created_at": 1_000 });
        assert_eq!(super::line(&without_a_commit, 1_000), "  #3    desktop  queued     -        just now");
    }
}
