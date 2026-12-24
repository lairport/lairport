//! `lairport config`: check `lairport.toml`, print what it generates, and set a key in it.

use std::path::Path;

use lairport_config::Config;
use miette::{Result, miette};
use serde_json::Value;
use toml_edit::{Item, Table};

use crate::ConfigCommand;
use crate::commands::sync;
use crate::project::Project;
use crate::ui;

pub fn run(cwd: &Path, command: ConfigCommand) -> Result<u8> {
    match command {
        ConfigCommand::Schema if ui::json() => ui::data("schema", lairport_config::json_schema()),
        ConfigCommand::Schema => ui::out_line(pretty(&lairport_config::json_schema())),
        ConfigCommand::PathConfig => {
            let config = Project::find(cwd)?.config()?;
            match ui::json() {
                true => ui::data("path_configuration", config.path_configuration()),
                false => ui::out_line(pretty(&config.path_configuration())),
            }
        }
        ConfigCommand::Set { key, value } => set(&Project::find(cwd)?, &key, &value)?,
        ConfigCommand::Check => {
            let project = Project::find(cwd)?;
            let config = project.check()?;
            ui::success(format!("{} is valid.", project.config_file()));
            for warning in config.material_icon_warnings() {
                ui::warn(warning);
            }
            sync::show_config_warnings(&project, &config);
            ui::data("config", &config);
            let mut plugins: Vec<&str> = config.enabled_plugins().iter().map(|plugin| plugin.key).collect();
            // `transfer` has two crates, and so two entries.
            plugins.dedup();
            plugins.extend(config.plugins.custom.keys().map(String::as_str));
            ui::data("plugins", &plugins);
            let rows = [
                (
                    "App",
                    format!(
                        "{} ({}) {} build {}",
                        config.app.name, config.app.id, config.app.version, config.app.build
                    ),
                ),
                ("Server", format!("{}{}", config.server.url, config.server.start_path)),
                (
                    "Dev",
                    format!(
                        "host {}, port {}, Vite port {}",
                        config.dev.host,
                        config.dev.port.map_or("from SERVER_PORT, else 8000".into(), |port| port.to_string()),
                        config.dev.vite_port
                    ),
                ),
                ("Plugins", plugins.join(", ")),
                ("Tabs", if config.tabs.is_empty() { "none".into() } else { config.tabs.len().to_string() }),
            ];
            for (label, value) in rows {
                ui::err_line(format_args!("  {}  {value}", ui::dim(format!("{label:<8}"))));
            }
        }
    }
    Ok(0)
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).expect("JSON values always serialize")
}

/// Sets `key` to `value`, typed as the schema says the key is, and checks the file. A value that
/// doesn't fit leaves the file as it was.
fn set(project: &Project, key: &str, value: &str) -> Result<()> {
    let file = project.config_file();
    let mut document = project.document()?;
    let parts: Vec<&str> = key.split('.').map(str::trim).collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(miette!(
            code = "config::invalid_key",
            help = "name it as the file does, such as `server.url` or `profiles.staging.app.name`",
            "`{key}` is not a lairport.toml key"
        ));
    }
    let typed = typed_value(key, value, &expected_types(&parts))?;

    let (last, tables) = parts.split_last().expect("checked above");
    let mut table: &mut Table = document.as_table_mut();
    for (depth, part) in tables.iter().enumerate() {
        if !table.contains_key(part) {
            let mut new = Table::new();
            // Named tables get headers of their own, [profiles.staging] and
            // [cloud.environments.staging], and below a header, keys are dotted, as `server.url`.
            let named = |at: usize| matches!(tables[..at], ["profiles"] | ["cloud", "environments"]);
            let map = matches!(tables[..=depth], ["profiles"] | ["cloud", "environments"]);
            new.set_implicit(map);
            new.set_dotted(depth > 0 && !map && !named(depth));
            table.insert(part, Item::Table(new));
        }
        table = match table.get_mut(part).and_then(Item::as_table_mut) {
            Some(next) => next,
            None => {
                return Err(miette!(
                    code = "config::invalid_key",
                    help = format!("`{part}` is written inline in {file}; edit it there"),
                    "`{key}` can't be set here"
                ));
            }
        };
    }
    match table.get_mut(last) {
        Some(Item::Value(existing)) => {
            // Keep the comment after the old value.
            let decor = existing.decor().clone();
            *existing = typed;
            *existing.decor_mut() = decor;
        }
        _ => {
            table.insert(last, Item::Value(typed));
        }
    }

    let text = document.to_string();
    // Only the profile being set: another one's mistake must not stop you from fixing this one.
    let profile = match parts[..] {
        ["profiles", name, ..] => Some(name),
        _ => None,
    };
    Config::parse_profile(&text, file, profile)?;
    project.write(file, &text)?;
    ui::success(format!("Set {key} in {file}."));
    Ok(())
}

/// The JSON types lairport.toml's schema allows at `parts`: a profile's keys are the file's own.
pub fn expected_types(parts: &[&str]) -> Vec<String> {
    let schema = lairport_config::json_schema();
    let parts = match parts {
        ["profiles", _, rest @ ..] => rest,
        _ => parts,
    };
    let mut node = &schema;
    for part in parts {
        node = resolve(&schema, node);
        node = match node["properties"]
            .get(*part)
            .or_else(|| node.get("additionalProperties").filter(|each| each.is_object()))
        {
            Some(next) => next,
            None => return Vec::new(),
        };
    }
    let node = resolve(&schema, node);
    let mut types = Vec::new();
    for each in
        std::iter::once(node).chain(node["anyOf"].as_array().into_iter().flatten().map(|each| resolve(&schema, each)))
    {
        match &each["type"] {
            Value::String(name) => types.push(name.clone()),
            Value::Array(names) => types.extend(names.iter().filter_map(Value::as_str).map(str::to_owned)),
            _ if each["enum"].is_array() => types.push("string".into()),
            _ => {}
        }
    }
    types
}

fn resolve<'a>(schema: &'a Value, node: &'a Value) -> &'a Value {
    match node["$ref"].as_str().and_then(|reference| reference.strip_prefix("#/$defs/")) {
        Some(name) => &schema["$defs"][name],
        None => node,
    }
}

/// `value` as the key takes it: text stays text, so `15.0` and `1.0.0` stay versions.
fn typed_value(key: &str, value: &str, types: &[String]) -> Result<toml_edit::Value> {
    let literal = value.parse::<toml_edit::Value>().ok();
    let wants = |name: &str| types.iter().any(|each| each == name);
    let fits = |parsed: &toml_edit::Value| match parsed {
        toml_edit::Value::String(_) => wants("string"),
        toml_edit::Value::Boolean(_) => wants("boolean"),
        toml_edit::Value::Integer(_) => wants("integer") || wants("number"),
        toml_edit::Value::Float(_) => wants("number"),
        toml_edit::Value::Array(_) => wants("array"),
        toml_edit::Value::InlineTable(_) => wants("object"),
        toml_edit::Value::Datetime(_) => false,
    };
    match literal {
        Some(parsed) if types.is_empty() || fits(&parsed) => Ok(parsed.decorated(" ", "")),
        _ if types.is_empty() || wants("string") => Ok(toml_edit::Value::from(value).decorated(" ", "")),
        _ => Err(miette!(
            code = "config::invalid_value",
            help = format!("{key} takes {}", types.join(" or ")),
            "`{value}` doesn't fit {key}"
        )),
    }
}
