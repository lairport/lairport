//! `lairport destinations`: the app's saved store targets in Lairport Cloud, without the
//! dashboard. Each sends with the app's own Google Play service account, so none holds a key.

use std::path::Path;

use miette::Result;
use serde_json::{Value, json};

use crate::cloud::Cloud;
use crate::commands::profiles::confirm_delete;
use crate::project::Project;
use crate::{DestinationsCommand, ui};

pub fn run(cwd: &Path, command: Option<DestinationsCommand>) -> Result<u8> {
    let app = Project::find(cwd)?.config()?.app.id;
    let cloud = Cloud::connect()?;
    let base = format!("/v1/projects/{app}/destinations");

    match command {
        None => list(&cloud, &app, &cloud.call("GET", &base, None)?),
        Some(DestinationsCommand::Create { name, track }) => {
            let saved = cloud.call("POST", &base, Some(json!({ "name": name, "track": track })))?;
            let name = saved["name"].as_str().unwrap_or_default();
            ui::data("destination", &saved);
            ui::success(format!("Saved {name}, which sends to the {track} track on Google Play."));
            let send = format!("lairport build android --cloud --submit=\"{name}\"");
            ui::next_steps(&[(send.as_str(), "build and send a build there")]);
            Ok(0)
        }
        Some(DestinationsCommand::Delete { name, force }) => {
            if !confirm_delete(&format!("the destination {name}"), force)? {
                return Ok(1);
            }
            cloud.call("DELETE", &format!("{base}/{}", encode(&name)), None)?;
            ui::success(format!("Deleted the destination {name}. What was sent there stays in its history."));
            Ok(0)
        }
    }
}

fn list(cloud: &Cloud, app: &str, destinations: &Value) -> Result<u8> {
    let rows = destinations.as_array().cloned().unwrap_or_default();
    ui::data("destinations", &rows);
    if ui::json() {
        return Ok(0);
    }
    if rows.is_empty() {
        ui::info(format!("{app} has no destinations yet."));
        ui::next_steps(&[
            ("lairport destinations create --track internal", "save Google Play internal testing"),
            ("lairport credentials android setup", "first, the service account every destination sends with"),
        ]);
        return Ok(0);
    }
    for row in &rows {
        let last = &row["last"];
        let sent = if last.is_null() {
            "nothing sent yet".to_owned()
        } else {
            format!("last sent #{} ({})", last["build_number"], last["state"].as_str().unwrap_or_default())
        };
        println!(
            "  {}  {}  {}",
            row["name"].as_str().unwrap_or_default(),
            ui::dim(format!("{} track", row["track"].as_str().unwrap_or_default())),
            ui::dim(sent)
        );
    }
    ui::info(format!("See what was sent to each at {}.", cloud.app_url(app, "/destinations")));
    Ok(0)
}

/// A destination's name as one path segment, such as `QA%20testers`.
fn encode(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
