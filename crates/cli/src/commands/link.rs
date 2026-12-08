//! `lairport link` and `unlink`: the GitHub repo Lairport Cloud builds the app from, without the dashboard.

use std::path::Path;

use lairport_config::CloudSettings;
use miette::{IntoDiagnostic, Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::project::Project;
use crate::ui;

pub fn link(cwd: &Path, repo: Option<String>, branch: Option<String>) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let file = config.cloud.clone();
    // The file's [cloud] names the repo and branch on a fresh account or machine, as `herd init` does.
    let repo = match repo.or_else(|| file.as_ref().map(|cloud| cloud.repo.clone())) {
        Some(repo) => repo,
        None => origin(&project.root).ok_or_else(|| {
            miette!(
                code = "link::no_repo",
                help = "name it, such as `lairport link acme/notes`",
                "this checkout has no GitHub remote named origin"
            )
        })?,
    };
    let branch = branch.or_else(|| file.as_ref().and_then(|cloud| cloud.branch.clone()));
    let cloud = Cloud::connect()?;
    let app = &config.app.id;
    let linked = cloud.call(
        "PUT",
        &format!("/v1/projects/{app}/repo"),
        Some(json!({ "repo": repo, "ref": branch, "name": config.app.name })),
    )?;
    let (repo, linked_branch) = (linked["repo"].as_str().unwrap_or(&repo), linked["ref"].as_str().unwrap_or_default());
    ui::data("link", &linked);
    ui::success(format!("Linked {app} to {repo}, building its {linked_branch} branch."));

    match file {
        Some(mut settings) if settings.repo.eq_ignore_ascii_case(repo) => {
            settings.branch = settings.branch.or(Some(linked_branch.to_owned()));
            apply(&cloud, &project, app, &settings)?;
        }
        Some(_) => ui::warn(format!(
            "{} names another repo under [cloud], so nothing in it was applied. Change `repo` there to {repo}.",
            project.config_file()
        )),
        None => write_settings(&cloud, &project, app, repo, linked_branch)?,
    }
    ui::info(format!(
        "Build it from the dashboard, or have an automation build each push: {}",
        cloud.app_url(app, "/automations")
    ));
    Ok(0)
}

/// Makes Lairport Cloud hold what [cloud] says. It only adds: what only the cloud has is listed.
fn apply(cloud: &Cloud, project: &Project, app: &str, settings: &CloudSettings) -> Result<()> {
    let result = cloud.call("PUT", &format!("/v1/projects/{app}/settings"), Some(json!({ "cloud": settings })))?;
    ui::data("settings", &result);
    let names = |key: &str| -> Vec<String> {
        result[key].as_array().into_iter().flatten().filter_map(|each| each.as_str().map(str::to_owned)).collect()
    };
    let file = project.config_file();
    let (created, changed, only) = (names("created"), names("changed"), names("only_in_cloud"));
    if !created.is_empty() {
        ui::success(format!("Created {} from {file}.", created.join(", ")));
    }
    if !changed.is_empty() {
        ui::success(format!("Changed {} to match {file}.", changed.join(", ")));
    }
    if created.is_empty() && changed.is_empty() {
        ui::info(format!("Lairport Cloud already has everything {file} lists under [cloud]."));
    }
    if !only.is_empty() {
        ui::warn(format!(
            "Lairport Cloud also has {}, which {file} doesn't list. Add them to [cloud], or remove them in the dashboard.",
            only.join(", ")
        ));
    }

    let missing: Vec<&Value> = result["missing_values"].as_array().into_iter().flatten().collect();
    if missing.is_empty() {
        return Ok(());
    }
    if !ui::interactive() {
        let names: Vec<String> = missing
            .iter()
            .map(|each| {
                format!(
                    "{} in {}",
                    each["name"].as_str().unwrap_or_default(),
                    each["environment"].as_str().unwrap_or_default()
                )
            })
            .collect();
        ui::warn(format!("{} {} no value yet.", names.join(", "), if names.len() == 1 { "has" } else { "have" }));
        ui::info(format!("Set them in the dashboard, at {}.", cloud.app_url(app, "/environments")));
        return Ok(());
    }
    for each in missing {
        let (environment, name) =
            (each["environment"].as_str().unwrap_or_default(), each["name"].as_str().unwrap_or_default());
        let secret = each["secret"].as_bool().unwrap_or(false);
        let prompt = format!("{name} for {environment} (leave empty to set it later)");
        let value: String = if secret {
            cliclack::password(prompt).allow_empty().mask('•').interact().into_diagnostic()?
        } else {
            cliclack::input(prompt).required(false).interact().into_diagnostic()?
        };
        if value.is_empty() {
            continue;
        }
        cloud.call(
            "PUT",
            &format!("/v1/projects/{app}/environments/{environment}/values/{name}"),
            Some(json!({ "value": value, "secret": secret })),
        )?;
        ui::success(format!("Set {name} in {environment}."));
    }
    Ok(())
}

/// Writes [cloud] from what Lairport Cloud holds, when the file has none, so the next machine or
/// account links from it.
fn write_settings(cloud: &Cloud, project: &Project, app: &str, repo: &str, branch: &str) -> Result<()> {
    // The repo and branch alone when the cloud can't say more, such as before it knew [cloud].
    let mut held = cloud
        .call("GET", &format!("/v1/projects/{app}/settings"), None)
        .ok()
        .and_then(|settings| serde_json::from_value::<CloudSettings>(settings["cloud"].clone()).ok())
        .unwrap_or_else(|| CloudSettings {
            repo: repo.to_owned(),
            branch: Some(branch.to_owned()),
            automations: Vec::new(),
            environments: Default::default(),
        });
    for automation in &mut held.automations {
        let default = match automation.platform {
            lairport_config::AutomationPlatform::Android => "apk",
            lairport_config::AutomationPlatform::Desktop => "linux,windows",
        };
        if automation.format.as_deref() == Some(default) {
            automation.format = None;
        }
    }
    let section = toml::to_string(&json!({ "cloud": held })).into_diagnostic()?;
    let path = project.path(project.config_file());
    let source = project.config_source()?;
    let comment = "# Lairport Cloud: the repo it builds, its automations, and the names of each environment's\n\
                   # variables. Values and secrets stay in Lairport Cloud.\n";
    std::fs::write(&path, format!("{}\n\n{comment}{section}", source.trim_end())).into_diagnostic()?;
    if let Err(error) = project.config() {
        std::fs::write(&path, &source).into_diagnostic()?;
        return Err(error);
    }
    ui::success(format!(
        "Added [cloud] to {}. Commit it, and Lairport Cloud applies its changes on each push.",
        project.config_file()
    ));
    Ok(())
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
