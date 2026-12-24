//! `lairport profiles`: the app's build profiles in Lairport Cloud, without the dashboard. Each is
//! checked against lairport.toml before it is saved, as the cloud build will check it.

use std::path::Path;

use lairport_config::Config;
use miette::{Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::commands::config::expected_types;
use crate::project::{DEV_URL_VAR, DEVELOPMENT, PRODUCTION, Project, local_url, refuse_credentials};
use crate::{ProfilesCommand, ui};

/// Built in: its server deploys `lairport/staging`, where agent runs push every step they applied.
const STAGING: &str = "staging";
/// Staging's name until 0.10. Lairport Cloud still takes it, and it now means staging.
const STAGING_OLD_NAME: &str = "preview";

pub fn run(cwd: &Path, command: Option<ProfilesCommand>) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    // The built-in profile's old name means staging, unless lairport.toml has a profile by that name.
    let mut command = command;
    if let Some(ProfilesCommand::Set { name, .. } | ProfilesCommand::Delete { name, .. }) = &mut command
        && name == STAGING_OLD_NAME
        && !config.profiles.contains_key(STAGING_OLD_NAME)
    {
        ui::info(format!(
            "The built-in {STAGING_OLD_NAME} profile is called {STAGING} now, so this changes {STAGING}."
        ));
        *name = STAGING.to_owned();
    }
    // production's address and yours are files on this machine, so they need no sign-in.
    if let Some(ProfilesCommand::Set { name, cloud: true, .. }) = &command
        && name != DEVELOPMENT
    {
        return Err(miette!(
            code = "profiles::cloud_is_for_development",
            help = "run `lairport profiles set development --url <url> --cloud`, or drop --cloud",
            "--cloud saves the address development builds offer first; the {name} profile is already in {}",
            if name == PRODUCTION { project.config_file().to_string() } else { "Lairport Cloud".to_owned() }
        ));
    }
    if let Some(ProfilesCommand::Set { name, values, url, cloud }) = &command
        && (name == PRODUCTION || (name == DEVELOPMENT && values.is_empty() && url.is_some()))
    {
        let Some(url) = url.as_deref().filter(|_| values.is_empty()) else {
            return Err(miette!(
                code = "profiles::production_is_the_file",
                help = format!("change other keys in {}, or pass only --url", project.config_file()),
                "the production profile is {} itself",
                project.config_file()
            ));
        };
        // The dashboard first, so a refusal leaves .env as it was and the next steps come last.
        if *cloud {
            save_dev_url(&Cloud::connect()?, &config, url)?;
        }
        set_locally(&project, name, url)?;
        return Ok(0);
    }
    let cloud = Cloud::connect()?;
    let base = format!("/v1/projects/{}/profiles", config.app.id);
    let profiles = cloud.call("GET", &base, None)?;
    let find = |name: &str| profiles.as_array().into_iter().flatten().find(|profile| profile["name"] == name).cloned();

    match command {
        None => {
            let environments = cloud.call("GET", &format!("/v1/projects/{}/environments", config.app.id), None)?;
            list(&cloud, &project, &config, &profiles, &environments)
        }
        Some(ProfilesCommand::Set { name, mut values, url, cloud: to_cloud }) => {
            // Refused before anything is saved, including your tunnel in .env.
            if config.profiles.contains_key(&name) {
                return Err(miette!(
                    code = "profiles::in_lairport_toml",
                    help = format!("change it in {}, or rename one of them", project.config_file()),
                    "{} already defines the profile `{name}`, and values from the dashboard would replace the file's in cloud builds",
                    project.config_file()
                ));
            }
            if let Some(url) = url {
                if name == DEVELOPMENT {
                    if to_cloud {
                        save_dev_url(&cloud, &config, &url)?;
                    }
                    set_locally(&project, &name, &url)?;
                } else {
                    values.push(format!("server.url={}", origin(&url)?));
                }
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

/// production's server.url in lairport.toml, or the server development builds offer you first, as
/// LAIRPORT_DEV_URL in .env.
fn set_locally(project: &Project, name: &str, url: &str) -> Result<()> {
    let url = origin(url)?;
    if name == PRODUCTION {
        project.set_server_url(&url)?;
        ui::data("profile", json!({ "name": PRODUCTION, "server_url": url, "from": project.config_file() }));
        ui::success(format!("Set server.url to {url} in {}.", project.config_file()));
        return Ok(());
    }
    project.set_env(DEV_URL_VAR, &url)?;
    ui::data("profile", json!({ "name": DEVELOPMENT, "server_url": url, "from": DEV_URL_VAR }));
    ui::success(format!(
        "Saved {url} as {DEV_URL_VAR} in .env, for you alone. Development builds offer it first on your phone. To offer it to your team, set `url` under [dev] in {}.",
        project.config_file()
    ));
    ui::next_steps(&[
        ("lairport dev", "serve the app at that address"),
        ("lairport build android --cloud --profile development", "build an APK that picks its server on the phone"),
    ]);
    Ok(())
}

/// The dashboard's dev URL for the app, which its development builds load.
fn save_dev_url(cloud: &Cloud, config: &Config, url: &str) -> Result<()> {
    let url = origin(url)?;
    cloud.call("PATCH", &format!("/v1/projects/{}", config.app.id), Some(json!({ "dev_url": url })))?;
    ui::success(format!("Set the dev URL for {} in Lairport Cloud to {url}.", config.app.id));
    Ok(())
}

/// A server's address as an https origin, such as `https://staging.acme.com`.
fn origin(text: &str) -> Result<String> {
    refuse_credentials(text, "--url")?;
    let url = text.trim().trim_end_matches('/');
    let host = url.strip_prefix("https://").unwrap_or_default();
    if host.is_empty() || host.contains(['/', '?', '#', ' ']) || local_url(url) {
        return Err(miette!(
            code = "profiles::bad_url",
            help = "use the https address of a server a phone can reach, without a path, such as `https://staging.acme.com`",
            "`{text}` is not a public https address"
        ));
    }
    Ok(url.to_owned())
}

fn list(cloud: &Cloud, project: &Project, config: &Config, profiles: &Value, environments: &Value) -> Result<u8> {
    let mut rows: Vec<(String, &str, Vec<String>)> =
        vec![(PRODUCTION.to_owned(), "lairport.toml", vec![format!("server.url = {:?}", config.server.url)])];
    let tunnel = match project.development_urls(config)?.as_slice() {
        [] => "picks its server on the phone".to_owned(),
        urls => format!("picks its server on the phone, offering {} first", urls.join(" and ")),
    };
    if !config.profiles.contains_key(DEVELOPMENT) {
        let dashboard = profiles.as_array().into_iter().flatten().any(|profile| profile["name"] == DEVELOPMENT);
        rows.push((DEVELOPMENT.to_owned(), if dashboard { "dashboard" } else { "built in" }, vec![tunnel]));
    }
    let in_dashboard = |name: &str| profiles.as_array().into_iter().flatten().any(|profile| profile["name"] == name);
    if !config.profiles.contains_key(STAGING) && !in_dashboard(STAGING) && !in_dashboard(STAGING_OLD_NAME) {
        rows.push((STAGING.to_owned(), "built in", vec!["server.url = your staging server, not set yet".to_owned()]));
    }
    rows.extend(profiles.as_array().into_iter().flatten().map(|profile| {
        let overrides = profile["overrides"].as_array().cloned().unwrap_or_default();
        let mut keys: Vec<String> = overrides
            .iter()
            .map(|each| format!("{} = {}", each["key"].as_str().unwrap_or_default(), each["value"]))
            .collect();
        // The cloud build gives the staging app its own ID and name, so it installs beside production.
        if profile["name"] == STAGING || profile["name"] == STAGING_OLD_NAME {
            for (key, value) in
                [("app.id", format!("{}.staging", config.app.id)), ("app.name", format!("{} Staging", config.app.name))]
            {
                if !overrides.iter().any(|each| each["key"] == key) {
                    keys.push(format!("{key} = {value:?}"));
                }
            }
        }
        let name = profile["name"].as_str().unwrap_or_default();
        (if name == STAGING_OLD_NAME { STAGING } else { name }.to_owned(), "dashboard", keys)
    }));
    // The dashboard's development profile adds its keys to the built-in row above.
    if let Some(at) = rows.iter().rposition(|(name, from, _)| name == DEVELOPMENT && *from == "dashboard")
        && at > 1
    {
        let (_, _, keys) = rows.remove(at);
        rows[1].2.extend(keys);
    }
    for (name, table) in &config.profiles {
        let mut keys = Vec::new();
        dotted("", table, &mut keys);
        rows.push((name.clone(), "lairport.toml", keys));
    }
    let paired = |name: &str| environments.as_array().into_iter().flatten().any(|each| each["name"] == name);
    ui::data(
        "profiles",
        rows.iter()
            .map(|(name, from, keys)| {
                json!({ "name": name, "from": from, "keys": keys, "environment": paired(name).then_some(name) })
            })
            .collect::<Vec<_>>(),
    );
    if ui::json() {
        return Ok(0);
    }
    let width = rows.iter().map(|(name, ..)| name.len()).max().unwrap_or(0);
    for (name, from, keys) in &rows {
        let environment = if paired(name) { format!("  + the {name} environment") } else { String::new() };
        ui::out_line(format!("{name:<width$}  {from:<13}  {}{environment}", keys.join(", ")));
    }
    if rows.len() <= 3 {
        ui::next_steps(&[(
            "lairport profiles set staging --url https://staging.acme.com",
            "add a staging app, or add [profiles.staging] to lairport.toml",
        )]);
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

/// The value as lairport.toml would hold it: true and false, numbers, or text. A key that the
/// schema says is text stays text when it looks like a number, such as a version of 1.4.
fn value(key: &str, text: &str) -> Value {
    let types = expected_types(&key.split('.').collect::<Vec<_>>());
    if !types.is_empty() && types.iter().all(|each| each == "string" || each == "null") {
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
    ui::answer(cliclack::confirm(format!("Delete {what}? This can't be undone.")).initial_value(false).interact())
}

/// Shows `about`, then asks before `release`, such as `Acme 1.4.0 (build 12) to everyone`, goes out
/// on the production track, or needs --force where nobody can answer.
pub fn confirm_production(release: &str, help: &str, force: bool, about: &[String]) -> Result<bool> {
    for line in about {
        ui::err_line(format_args!("  {line}"));
    }
    if force {
        return Ok(true);
    }
    if !ui::interactive() {
        return Err(miette!(code = "submit::needs_force", help = help, "this releases {release} on Google Play"));
    }
    let question = format!("Release {release} on Google Play?");
    let release = ui::answer(cliclack::confirm(question).initial_value(false).interact())?;
    if !release {
        ui::info("Stopped. Nothing was released.");
    }
    Ok(release)
}
