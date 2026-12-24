//! `lairport link` and `unlink`: the GitHub repo Lairport Cloud builds the app from, without the dashboard.

use std::path::Path;

use lairport_config::{Automation, CloudSettings, Config};
use miette::{Result, miette};
use serde_json::{Value, json};
use toml_edit::Array;

use crate::cloud::Cloud;
use crate::commands::init::PACKAGE_NAME;
use crate::project::{Project, RESOURCES_DIR, minor_version};
use crate::tauri::PackageManager;
use crate::ui;

/// The first `lairport-laravel` that knows an automation's `paths` and `ignore_paths`. An older one
/// doesn't start on a lairport.toml that has them.
const PATHS_SINCE: (u64, u64) = (0, 14);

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
            add_paths(&cloud, &project, app, &mut settings)?;
            apply(&cloud, &project, app, &settings)?;
            show_paths(&settings.automations);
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

/// Whether the app's server starts on a lairport.toml that has an automation's paths.
fn takes_paths(project: &Project) -> bool {
    let locked = project.locked(PACKAGE_NAME);
    !locked.is_empty()
        && locked.iter().all(|(version, _)| minor_version(version).is_some_and(|version| version >= PATHS_SINCE))
}

/// What a new automation's builds depend on, as the dashboard fills it in: the app, not the website.
fn new_paths(project: &Project, config: &Config) -> Vec<String> {
    let mut paths: Vec<String> = [
        project.config_file(),
        "apps/native/**",
        "resources/native/**",
        "crates/**",
        ".cargo/**",
        "Cargo.toml",
        "Cargo.lock",
        "package.json",
    ]
    .map(str::to_owned)
    .into();
    // The tabs, buttons and messages of the native app are translated from here.
    paths.push(format!("{}/**", project.server_path("lang")));
    // The app's icon can be elsewhere in the app. A path has no way to name a folder above it.
    let icon = config.icon.source.trim_start_matches("./");
    let outside = icon.starts_with('/') || icon.split('/').any(|part| part == "..");
    if !outside && !icon.starts_with(&format!("{RESOURCES_DIR}/")) {
        paths.push(icon.to_owned());
    }
    // Not one in a folder above the app: these paths start at the repo's root, which is the app's.
    let lock = PackageManager::lock_file(&project.root);
    paths.extend(lock.and_then(|lock| Some(lock.strip_prefix(&project.root).ok()?.to_str()?.to_owned())));
    paths
}

/// Gives each automation that Lairport Cloud doesn't have yet the paths of a new one, in `settings`
/// and in lairport.toml, unless the file sets its own.
fn add_paths(cloud: &Cloud, project: &Project, app: &str, settings: &mut CloudSettings) -> Result<()> {
    let unset = |each: &Automation| each.paths.is_none() && each.ignore_paths.is_none();
    if !takes_paths(project) || !settings.automations.iter().any(unset) {
        return Ok(());
    }
    let held = cloud.call("GET", &format!("/v1/projects/{app}/settings"), None)?;
    let held: Vec<&Value> = held["cloud"]["automations"].as_array().into_iter().flatten().collect();
    let mut document = project.document()?;
    let config = project.config()?;
    let mut added = Vec::new();
    for (index, automation) in settings.automations.iter_mut().enumerate() {
        if unset(automation) && !held.iter().any(|each| each["name"] == automation.name.as_str()) {
            let paths = new_paths(project, &config);
            document["cloud"]["automations"][index]["paths"] = toml_edit::value(paths.iter().collect::<Array>());
            automation.paths = Some(paths);
            added.push(automation.name.as_str());
        }
    }
    if added.is_empty() {
        return Ok(());
    }
    let text = document.to_string();
    let file = project.config_file();
    Config::parse(&text, file)?;
    project.write(file, &text)?;
    ui::success(format!(
        "Added `paths` to {} in {file}, so a push that only changes the website builds nothing. Commit the file, or \
         set `paths = []` there to build every push.",
        added.join(", ")
    ));
    Ok(())
}

/// Says which pushes start a build, for the automations that don't build each one.
fn show_paths(automations: &[Automation]) {
    let list = |patterns: &Option<Vec<String>>| {
        let patterns = patterns.as_deref().unwrap_or_default();
        patterns.iter().map(|pattern| format!("`{pattern}`")).collect::<Vec<_>>().join(", ")
    };
    for automation in automations {
        let (name, paths, ignored) = (&automation.name, list(&automation.paths), list(&automation.ignore_paths));
        match (paths.is_empty(), ignored.is_empty()) {
            (true, true) => {}
            (false, true) => ui::info(format!("{name} builds when a push changes {paths}.")),
            (true, false) => ui::info(format!("{name} builds each push, ignoring changes to {ignored}.")),
            (false, false) => {
                ui::info(format!("{name} builds when a push changes {paths}, ignoring changes to {ignored}."));
            }
        }
    }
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
        let value: std::io::Result<String> = if secret {
            cliclack::password(prompt).allow_empty().mask('•').interact()
        } else {
            cliclack::input(prompt).required(false).interact()
        };
        let value = ui::answer(value)?;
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
    let takes_paths = takes_paths(project);
    let mut waiting = Vec::new();
    for automation in &mut held.automations {
        for paths in [&mut automation.paths, &mut automation.ignore_paths] {
            // The cloud's empty list means no filter, which the file says by leaving the key out.
            if paths.as_ref().is_some_and(Vec::is_empty) {
                *paths = None;
            }
        }
        if !takes_paths && (automation.paths.take().is_some() | automation.ignore_paths.take().is_some()) {
            waiting.push(automation.name.clone());
        }
        let default = match automation.platform {
            lairport_config::AutomationPlatform::Android => "apk",
            lairport_config::AutomationPlatform::Desktop => "linux,windows",
        };
        if automation.format.as_deref() == Some(default) {
            automation.format = None;
        }
    }
    let section = toml::to_string(&json!({ "cloud": held })).expect("[cloud] always serializes");
    let source = project.config_source()?;
    let comment = "# Lairport Cloud: the repo it builds, its automations, and the names of each environment's\n\
                   # variables. Values and secrets stay in Lairport Cloud.\n";
    let text = format!("{}\n\n{comment}{section}", source.trim_end());
    Config::parse(&text, project.config_file())?;
    project.write(project.config_file(), &text)?;
    ui::success(format!(
        "Added [cloud] to {}. Commit it, and Lairport Cloud applies its changes on each push.",
        project.config_file()
    ));
    show_paths(&held.automations);
    if !waiting.is_empty() {
        ui::warn(format!(
            "The paths of {} are only in Lairport Cloud, and builds use them. {} can have them once the app uses \
             Lairport {}.{} or later: run `lairport upgrade`, then push.",
            waiting.join(", "),
            project.config_file(),
            PATHS_SINCE.0,
            PATHS_SINCE.1
        ));
    }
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
