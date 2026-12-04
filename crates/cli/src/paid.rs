//! How paid plugins reach an app. Their crates come from the `laravel-mobile` Cargo registry in the
//! cloud, which lets accounts on a paid plan download them. `sync` names that registry in the app's
//! `.cargo/config.toml`, and Cargo asks `laravel-mobile registry-token` for the token that
//! `laravel-mobile login` saved, so one sign-in covers cloud builds and paid plugins.

use std::path::PathBuf;

use laravel_mobile_config::{MobileConfig, PLUGINS};
use miette::{Result, miette};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

use crate::project::Project;
use crate::ui;

/// The version of the paid plugins this CLI installs.
const VERSION: &str = "0.1";

/// The app's Cargo settings, where the registry is named.
const CARGO_CONFIG: &str = ".cargo/config.toml";

/// A paid plugin's dependency, from the registry the app's `.cargo/config.toml` defines.
pub fn dependency(registry: &str) -> Item {
    let mut table = InlineTable::new();
    table.insert("version", VERSION.into());
    table.insert("registry", registry.into());
    value(table)
}

/// The app's `.cargo/config.toml` with the paid plugins' registry, when a paid plugin is on and
/// the file doesn't name the registry yet.
pub fn configure(
    project: &Project,
    config: &MobileConfig,
    warnings: &mut Vec<String>,
) -> Result<Option<(PathBuf, Vec<u8>)>> {
    let Some((plugin, registry)) =
        config.enabled_plugins().into_iter().find_map(|plugin| Some((plugin, plugin.registry?)))
    else {
        return Ok(None);
    };
    let path = project.path(CARGO_CONFIG);
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let url = cloud_url();
    if url.is_none() && !names_registry(&current, registry) {
        warnings.push(format!(
            "Run `laravel-mobile login`, then `laravel-mobile sync`, so Cargo can download `{}` from your cloud account.",
            plugin.crate_name
        ));
        return Ok(None);
    }
    Ok(cargo_config(&current, registry, url.as_deref().unwrap_or_default())?.map(|text| (path, text.into_bytes())))
}

fn names_registry(text: &str, registry: &str) -> bool {
    text.parse::<DocumentMut>().is_ok_and(|doc| doc.get("registries").and_then(|r| r.get(registry)).is_some())
}

/// `text` with the registry's index and credential provider added, keeping everything else.
/// `None` when both are already set.
fn cargo_config(text: &str, name: &str, url: &str) -> Result<Option<String>> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "paid::invalid_cargo_config", "{CARGO_CONFIG} is not valid TOML: {error}"))?;
    let registries = doc.entry("registries").or_insert_with(implicit_table).as_table_mut();
    let Some(registry) =
        registries.and_then(|registries| registries.entry(name).or_insert(Item::Table(Table::new())).as_table_mut())
    else {
        return Err(miette!(code = "paid::invalid_cargo_config", "`registries` in {CARGO_CONFIG} must be a table"));
    };
    let mut changed = false;
    if !registry.contains_key("index") {
        registry.insert("index", value(format!("sparse+{}/cargo/index/", url.trim_end_matches('/'))));
        changed = true;
    }
    if !registry.contains_key("credential-provider") {
        registry.insert(
            "credential-provider",
            value(Array::from_iter(["cargo:token-from-stdout", "laravel-mobile", "registry-token"])),
        );
        changed = true;
    }
    Ok(changed.then(|| doc.to_string()))
}

fn implicit_table() -> Item {
    let mut table = Table::new();
    table.set_implicit(true);
    Item::Table(table)
}

/// Prints the cloud token for Cargo, which runs this as the registry's credential provider.
pub fn registry_token() -> Result<u8> {
    let token = token().ok_or_else(|| {
        miette!(
            code = "paid::signed_out",
            help = "run `laravel-mobile login`, or set LRM_CLOUD_TOKEN to an API token from your dashboard",
            "you are not signed in to the cloud account that paid plugins download from"
        )
    })?;
    println!("{token}");
    Ok(0)
}

/// Tells the developer where a paid plugin's crate comes from, by its `[plugins]` key.
pub fn notice(key: &str) {
    let Some(plugin) = PLUGINS.iter().find(|plugin| plugin.key == key) else { return };
    if plugin.registry.is_none() {
        return;
    }
    if token().is_some() {
        ui::info(format!(
            "`{key}` is a paid plugin. Cargo downloads `{}` with the cloud account you signed in to, which needs a Starter or Pro plan.",
            plugin.crate_name
        ));
    } else {
        ui::warn(format!(
            "`{key}` is a paid plugin, which comes with the Starter and Pro plans. Run `laravel-mobile login` before you build, so Cargo can download `{}`.",
            plugin.crate_name
        ));
    }
}

/// The cloud's address: LRM_CLOUD_URL, or the one `laravel-mobile login` saved.
fn cloud_url() -> Option<String> {
    setting("LRM_CLOUD_URL", "url")
}

/// The cloud API token: LRM_CLOUD_TOKEN, as in CI, or the one `laravel-mobile login` saved.
fn token() -> Option<String> {
    setting("LRM_CLOUD_TOKEN", "token")
}

fn setting(variable: &str, key: &str) -> Option<String> {
    std::env::var(variable).ok().filter(|value| !value.is_empty()).or_else(|| {
        let saved = std::fs::read_to_string(std::env::home_dir()?.join(".laravel-mobile/cloud.json")).ok()?;
        let saved: serde_json::Value = serde_json::from_str(&saved).ok()?;
        saved.get(key)?.as_str().filter(|value| !value.is_empty()).map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_registry_and_keeps_the_developers_settings() {
        let before = "# Shared build folder.\n[build]\nbuild-dir = \"{cargo-cache-home}/build\"\n";
        let after = cargo_config(before, "laravel-mobile", "https://cloud.example.com/").unwrap().unwrap();
        assert_eq!(
            after,
            "# Shared build folder.\n[build]\nbuild-dir = \"{cargo-cache-home}/build\"\n\n\
             [registries.laravel-mobile]\n\
             index = \"sparse+https://cloud.example.com/cargo/index/\"\n\
             credential-provider = [\"cargo:token-from-stdout\", \"laravel-mobile\", \"registry-token\"]\n"
        );
        assert_eq!(cargo_config(&after, "laravel-mobile", "https://elsewhere.example.com").unwrap(), None);
    }

    #[test]
    fn keeps_an_index_the_developer_set() {
        let before = "[registries.laravel-mobile]\nindex = \"sparse+https://mirror.example.com/index/\"\n";
        let after = cargo_config(before, "laravel-mobile", "https://cloud.example.com").unwrap().unwrap();
        assert!(after.contains("index = \"sparse+https://mirror.example.com/index/\""));
        assert!(after.contains("credential-provider"));
    }
}
