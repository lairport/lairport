//! `lairport link` and `unlink`: the GitHub repo Lairport Cloud builds the app from, without the dashboard.

use std::path::Path;

use miette::{Result, miette};
use serde_json::json;

use crate::cloud::Cloud;
use crate::project::Project;
use crate::ui;

pub fn link(cwd: &Path, repo: Option<String>, branch: Option<String>) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let repo = match repo {
        Some(repo) => repo,
        None => origin(&project.root).ok_or_else(|| {
            miette!(
                code = "link::no_repo",
                help = "name it, such as `lairport link acme/notes`",
                "this checkout has no GitHub remote named origin"
            )
        })?,
    };
    let cloud = Cloud::connect()?;
    let linked = cloud.call(
        "PUT",
        &format!("/v1/projects/{}/repo", config.app.id),
        Some(json!({ "repo": repo, "ref": branch, "name": config.app.name })),
    )?;
    let (repo, branch) = (linked["repo"].as_str().unwrap_or(&repo), linked["ref"].as_str().unwrap_or_default());
    ui::data("link", &linked);
    ui::success(format!("Linked {} to {repo}, building its {branch} branch.", config.app.id));
    ui::info(format!(
        "Build it from the dashboard, or have an automation build each push: {}",
        cloud.app_url(&config.app.id, "/automations")
    ));
    Ok(0)
}

pub fn unlink(cwd: &Path) -> Result<u8> {
    let config = Project::find(cwd)?.config()?;
    Cloud::connect()?.call("DELETE", &format!("/v1/projects/{}/repo", config.app.id), None)?;
    ui::success(format!("Unlinked {}'s GitHub repo. The CLI still builds it with `build --cloud`.", config.app.id));
    Ok(0)
}

/// `owner/name` of the checkout's origin remote, when it is on GitHub.
pub(crate) fn origin(root: &Path) -> Option<String> {
    let out =
        std::process::Command::new("git").args(["remote", "get-url", "origin"]).current_dir(root).output().ok()?;
    let url = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let path = ["https://github.com/", "git@github.com:", "ssh://git@github.com/"]
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    (path.split('/').count() == 2).then(|| path.to_owned())
}
