//! `lairport profiles`: the app's build profiles in Lairport Cloud, without the dashboard. Each is
//! checked against lairport.toml before it is saved, as the cloud build will check it.

use std::path::Path;

use lairport_config::Config;
use miette::{IntoDiagnostic, Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::project::Project;
use crate::{ProfilesCommand, ui};

/// Keys that are always text, even when they look like a number, such as a version of 1.4.
const TEXT_KEYS: &[&str] = &["app.id", "app.name", "app.version", "server.url"];

pub fn run(cwd: &Path, command: Option<ProfilesCommand>) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let cloud = Cloud::connect()?;
    let base = format!("/v1/projects/{}/profiles", config.app.id);
    let profiles = cloud.call("GET", &base, None)?;
    let find = |name: &str| profiles.as_array().into_iter().flatten().find(|profile| profile["name"] == name).cloned();

    match command {
        None => list(&cloud, &config, &profiles),
        Some(ProfilesCommand::Set { name, values }) => {
            if config.profiles.contains_key(&name) {
                return Err(miette!(
                    code = "profiles::in_lairport_toml",
                    help = format!("change it in {}, or rename one of them", project.config_file()),
                    "{} already defines the profile `{name}`, and a cloud build refuses a profile in both places",
                    project.config_file()
                ));
            }
            let mut overrides = find(&name).map(|profile| profile["overrides"].clone()).unwrap_or(json!([]));
            for pair in &values {
                let Some((key, text)) = pair.split_once('=') else {
                    return Err(miette!(
                        code = "profiles::missing_value",
                        help = format!("write it as `{pair}=<value>`"),
                        "`{pair}` has no value"
                    ));
                };
                let key = key.trim();
                let list = overrides.as_array_mut().expect("overrides are a list");
                list.retain(|each| each["key"] != key);
                list.push(json!({ "key": key, "value": value(key, text) }));
            }
            check(&project, &name, &overrides)?;
            cloud.call("PUT", &format!("{base}/{name}"), Some(json!({ "overrides": overrides })))?;
            ui::data("profile", json!({ "name": name, "overrides": overrides }));
            ui::success(format!("Saved the {name} profile for {}.", config.app.id));
            ui::next_steps(&[(&format!("lairport build android --cloud --profile {name}"), "build with it")]);
            Ok(0)
        }
        Some(ProfilesCommand::Unset { name, keys }) => {
            let Some(profile) = find(&name) else { return Err(no_profile(&name, &config)) };
            let mut overrides = profile["overrides"].clone();
            overrides
                .as_array_mut()
                .expect("overrides are a list")
                .retain(|each| !keys.iter().any(|key| each["key"] == **key));
            cloud.call("PUT", &format!("{base}/{name}"), Some(json!({ "overrides": overrides })))?;
            ui::data("profile", json!({ "name": name, "overrides": overrides }));
            ui::success(format!("The {name} profile no longer changes {}.", keys.join(", ")));
            Ok(0)
        }
        Some(ProfilesCommand::Delete { name, force }) => {
            if find(&name).is_none() {
                return Err(no_profile(&name, &config));
            }
            if !confirm_delete(&format!("the {name} profile"), force)? {
                return Ok(1);
            }
            cloud.call("DELETE", &format!("{base}/{name}"), None)?;
            ui::success(format!("Deleted the {name} profile from Lairport Cloud."));
            Ok(0)
        }
    }
}

fn list(cloud: &Cloud, config: &Config, profiles: &Value) -> Result<u8> {
    let mut rows: Vec<(String, &str, Vec<String>)> = profiles
        .as_array()
        .into_iter()
        .flatten()
        .map(|profile| {
            let keys = profile["overrides"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|each| format!("{} = {}", each["key"].as_str().unwrap_or_default(), each["value"]))
                .collect();
            (profile["name"].as_str().unwrap_or_default().to_owned(), "dashboard", keys)
        })
        .collect();
    for (name, table) in &config.profiles {
        let mut keys = Vec::new();
        dotted("", table, &mut keys);
        rows.push((name.clone(), "lairport.toml", keys));
    }
    ui::data(
        "profiles",
        rows.iter().map(|(name, from, keys)| json!({ "name": name, "from": from, "keys": keys })).collect::<Vec<_>>(),
    );
    if ui::json() {
        return Ok(0);
    }
    if rows.is_empty() {
        ui::info(format!("{} has no build profiles yet.", config.app.id));
        ui::next_steps(&[(
            "lairport profiles set staging server.url=https://staging.acme.com",
            "add one, or add [profiles.staging] to lairport.toml",
        )]);
        return Ok(0);
    }
    let width = rows.iter().map(|(name, ..)| name.len()).max().unwrap_or(0);
    for (name, from, keys) in &rows {
        println!("{name:<width$}  {from:<13}  {}", keys.join(", "));
    }
    ui::info(format!("Manage them in the dashboard too, at {}.", cloud.app_url(&config.app.id, "/settings/profiles")));
    Ok(0)
}

/// A profile's keys as `server.url = "..."`, as the dashboard and `set` write them.
fn dotted(prefix: &str, table: &toml::Table, out: &mut Vec<String>) {
    for (key, value) in table {
        let key = format!("{prefix}{key}");
        match value {
            toml::Value::Table(inner) => dotted(&format!("{key}."), inner, out),
            value => out.push(format!("{key} = {value}")),
        }
    }
}

/// The value as lairport.toml would hold it: true and false, numbers, or text.
fn value(key: &str, text: &str) -> Value {
    if TEXT_KEYS.contains(&key) {
        return json!(text);
    }
    match text {
        "true" => json!(true),
        "false" => json!(false),
        _ => text
            .parse::<i64>()
            .map(|n| json!(n))
            .or_else(|_| text.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| json!(n)).ok_or(()))
            .unwrap_or_else(|_| json!(text)),
    }
}

/// Checks the profile as the cloud build will: laid over lairport.toml, with the same rules.
fn check(project: &Project, name: &str, overrides: &Value) -> Result<()> {
    let lines: Vec<String> = overrides
        .as_array()
        .into_iter()
        .flatten()
        .map(|each| format!("{} = {}", each["key"].as_str().unwrap_or_default(), each["value"]))
        .collect();
    let source = format!("{}\n[profiles.{name}]\n{}\n", project.config_source()?, lines.join("\n"));
    let label = format!("{} with the {name} profile", project.config_file());
    Config::parse_profile(&source, &label, Some(name))?;
    Ok(())
}

fn no_profile(name: &str, config: &Config) -> miette::Report {
    miette!(
        code = "profiles::not_found",
        help = "run `lairport profiles` to list them",
        "Lairport Cloud has no profile named `{name}` for {}",
        config.app.id
    )
}

/// Asks before deleting, or needs --force where nobody can answer.
pub fn confirm_delete(what: &str, force: bool) -> Result<bool> {
    if force {
        return Ok(true);
    }
    if !ui::interactive() {
        return Err(miette!(
            code = "cloud::needs_force",
            help = "pass --force to delete it without asking",
            "deleting {what} can't be undone"
        ));
    }
    cliclack::confirm(format!("Delete {what}? This can't be undone.")).initial_value(false).interact().into_diagnostic()
}
