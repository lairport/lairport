//! `lairport environments`: the app's environments in Lairport Cloud, without the dashboard.
//! Secrets go in sealed, and nothing here ever reads one back.

use std::io::Read as _;
use std::path::Path;

use miette::{Result, miette};
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::commands::profiles::confirm_delete;
use crate::project::Project;
use crate::{EnvironmentsCommand, ui};

pub fn run(cwd: &Path, command: Option<EnvironmentsCommand>) -> Result<u8> {
    let config = Project::find(cwd)?.config()?;
    let app = config.app.id;
    let cloud = Cloud::connect()?;
    let base = format!("/v1/projects/{app}/environments");
    let environments = cloud.call("GET", &base, None)?;
    let exists = |name: &str| environments.as_array().into_iter().flatten().any(|each| each["name"] == name);

    match command {
        None => list(&cloud, &app, &environments),
        Some(EnvironmentsCommand::Set { name, values, secret }) => {
            // Every value first, so a missing one stops before anything is saved.
            let mut pairs = Vec::new();
            for pair in values {
                match pair.split_once('=') {
                    Some((key, value)) => pairs.push((key.trim().to_owned(), value.to_owned())),
                    None if secret => {
                        let mut value = String::new();
                        std::io::stdin().read_to_string(&mut value).map_err(|error| {
                            miette!(
                                code = "environments::missing_value",
                                help = "pipe the value in on standard input, as UTF-8 text",
                                "cannot read the value of `{pair}`: {error}"
                            )
                        })?;
                        pairs.push((pair, value.trim_end_matches(['\n', '\r']).to_owned()));
                    }
                    None => {
                        return Err(miette!(
                            code = "environments::missing_value",
                            help = format!(
                                "write it as `{pair}=<value>`, or pass --secret to read it from standard input"
                            ),
                            "`{pair}` has no value"
                        ));
                    }
                }
            }
            if secret && pairs.iter().any(|(_, value)| value.is_empty()) {
                return Err(miette!(
                    code = "environments::missing_value",
                    help = "give it a value, or pipe one in on standard input",
                    "a secret's value is empty"
                ));
            }
            if !exists(&name) {
                cloud.call("POST", &base, Some(json!({ "name": name })))?;
                ui::info(format!("Created the {name} environment."));
            }
            for (key, value) in &pairs {
                cloud.call(
                    "PUT",
                    &format!("{base}/{name}/values/{key}"),
                    Some(json!({ "value": value, "secret": secret })),
                )?;
            }
            let names: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();
            ui::data("environment", json!({ "name": name, "set": names, "secret": secret }));
            let what = if secret { "secrets" } else { "variables" };
            ui::success(format!("Set the {what} {} in {name}.", names.join(", ")));
            Ok(0)
        }
        Some(EnvironmentsCommand::Unset { name, keys }) => {
            if !exists(&name) {
                return Err(no_environment(&name, &app));
            }
            for key in &keys {
                cloud.call("DELETE", &format!("{base}/{name}/values/{key}"), None)?;
            }
            ui::success(format!("Removed {} from {name}.", keys.join(", ")));
            Ok(0)
        }
        Some(EnvironmentsCommand::Delete { name, force }) => {
            if !exists(&name) {
                return Err(no_environment(&name, &app));
            }
            if !confirm_delete(&format!("the {name} environment and all its values"), force)? {
                return Ok(1);
            }
            cloud.call("DELETE", &format!("{base}/{name}"), None)?;
            ui::success(format!("Deleted the {name} environment from Lairport Cloud."));
            Ok(0)
        }
    }
}

fn list(cloud: &Cloud, app: &str, environments: &Value) -> Result<u8> {
    let rows: Vec<Value> = environments
        .as_array()
        .into_iter()
        .flatten()
        .map(|each| {
            let names = |list: &str| {
                each[list]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|value| value["name"].as_str())
                    .collect::<Vec<_>>()
            };
            let variables: serde_json::Map<String, Value> = each["variables"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|value| (value["name"].as_str().unwrap_or_default().to_owned(), value["value"].clone()))
                .collect();
            json!({ "name": each["name"], "variables": variables, "secrets": names("secrets") })
        })
        .collect();
    ui::data("environments", &rows);
    if ui::json() {
        return Ok(0);
    }
    if rows.is_empty() {
        ui::info(format!("{app} has no environments yet."));
        ui::next_steps(&[("lairport environments set staging API_URL=https://staging.acme.com", "add one")]);
        return Ok(0);
    }
    for row in &rows {
        ui::heading(row["name"].as_str().unwrap_or_default());
        for (key, value) in row["variables"].as_object().into_iter().flatten() {
            ui::out_line(format!("  {key}={}", value.as_str().unwrap_or_default()));
        }
        for key in row["secrets"].as_array().into_iter().flatten() {
            ui::out_line(format!("  {}  (secret)", key.as_str().unwrap_or_default()));
        }
    }
    ui::info(format!("Manage them in the dashboard too, at {}.", cloud.app_url(app, "/environments")));
    Ok(0)
}

fn no_environment(name: &str, app: &str) -> miette::Report {
    miette!(
        code = "environments::not_found",
        help = format!("run `lairport environments set {name} NAME=value` to create it"),
        "Lairport Cloud has no environment named `{name}` for {app}"
    )
}
