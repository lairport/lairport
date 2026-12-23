//! How paid plugins reach an app. Their crates come from the `lairport` Cargo registry in the
//! cloud, which lets accounts on a paid plan download them. `sync` names that registry in
//! `apps/native/.cargo/config.toml`, and Cargo asks `lairport registry-token` for the token that
//! `lairport login` saved, so one sign-in covers cloud builds and paid plugins.

use std::path::PathBuf;

use lairport_config::{Config, PLUGINS};
use miette::{Result, miette};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

use crate::project::{NATIVE_DIR, Project};
use crate::{split, ui};

/// The version of the paid plugins this CLI installs.
pub const VERSION: &str = "0.2";

/// The name of the paid plugins' registry.
pub const REGISTRY: &str = "lairport";

/// The Cargo settings that name the registry, in the folder of the native app's workspace.
pub const CARGO_CONFIG: &str = ".cargo/config.toml";

/// Where Cargo finds the paid plugins.
pub const INDEX: &str = "sparse+https://registry.lairport.app/cargo/index/";

/// The command that gives Cargo the registry's token.
const CREDENTIAL_PROVIDER: [&str; 3] = ["cargo:token-from-stdout", "lairport", "registry-token"];

/// The registry the app's paid plugins come from. `None` when none is on.
pub fn registry(config: &Config) -> Option<&'static str> {
    config.enabled_plugins().into_iter().find_map(|plugin| plugin.registry)
}

/// A paid plugin's dependency, from the registry the app's `.cargo/config.toml` defines.
pub fn dependency(registry: &str) -> Item {
    let mut table = InlineTable::new();
    table.insert("version", VERSION.into());
    table.insert("registry", registry.into());
    value(table)
}

/// The `.cargo/config.toml` of the native app's workspace with the paid plugins' registry, when a
/// paid plugin is on and the file doesn't name the registry yet. With `own_workspace`, the native
/// app has one of its own, which keeps building into the server's folder.
pub fn configure(project: &Project, config: &Config, own_workspace: bool) -> Result<Option<(PathBuf, Vec<u8>)>> {
    let Some(registry) = registry(config) else { return Ok(None) };
    let (file, target_dir) = match own_workspace {
        true => (format!("{NATIVE_DIR}/{CARGO_CONFIG}"), split::target_dir(project)),
        false => (CARGO_CONFIG.to_owned(), None),
    };
    // Cargo reads the root's settings from apps/native too, so an entry you changed there, such as
    // a mirror's, stays in use.
    let shared = std::fs::read_to_string(project.path(CARGO_CONFIG)).unwrap_or_default();
    let yours = own_workspace && names_registry(&shared, registry) && without_registry(&shared).is_none();
    let path = project.path(&file);
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let registry = (!yours).then_some(registry);
    Ok(cargo_config(&current, registry, &file, target_dir.as_deref())?.map(|text| (path, text.into_bytes())))
}

/// `text`, from `file`, with the registry's index and credential provider and the build folder
/// `target_dir` added, keeping everything else. `None` when they are already set.
fn cargo_config(text: &str, name: Option<&str>, file: &str, target_dir: Option<&str>) -> Result<Option<String>> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "paid::invalid_cargo_config", "{file} is not valid TOML: {error}"))?;
    let mut changed = false;
    if let Some(name) = name {
        let registries = doc.entry("registries").or_insert_with(implicit_table).as_table_mut();
        let Some(registry) = registries
            .and_then(|registries| registries.entry(name).or_insert(Item::Table(Table::new())).as_table_mut())
        else {
            return Err(miette!(code = "paid::invalid_cargo_config", "`registries` in {file} must be a table"));
        };
        if !registry.contains_key("index") {
            registry.insert("index", value(INDEX));
            changed = true;
        }
        if !registry.contains_key("credential-provider") {
            registry.insert("credential-provider", value(Array::from_iter(CREDENTIAL_PROVIDER)));
            changed = true;
        }
    }
    if let Some(target_dir) = target_dir {
        let build = doc
            .entry("build")
            .or_insert(Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or_else(|| miette!(code = "paid::invalid_cargo_config", "`build` in {file} must be a table"))?;
        if !build.contains_key("target-dir") {
            build.insert("target-dir", value(target_dir));
            changed = true;
        }
    }
    Ok(changed.then(|| doc.to_string()))
}

/// Whether the Cargo settings `text` have an entry for the registry.
fn names_registry(text: &str, name: &str) -> bool {
    let doc = text.parse::<DocumentMut>().unwrap_or_default();
    doc.get("registries").and_then(|registries| registries.get(name)).is_some()
}

/// The Cargo settings `text` without the registry `sync` added there. `None` when they don't name
/// it, or when you changed its entry.
pub fn without_registry(text: &str) -> Option<String> {
    let mut doc: DocumentMut = text.parse().ok()?;
    let registries = doc.get_mut("registries")?.as_table_like_mut()?;
    let entry = registries.get(REGISTRY)?.as_table_like()?;
    let provider = entry.get("credential-provider")?.as_array()?;
    let unchanged = entry.len() == 2
        && entry.get("index")?.as_str() == Some(INDEX)
        && provider.iter().map(|word| word.as_str()).eq(CREDENTIAL_PROVIDER.map(Some));
    if !unchanged {
        return None;
    }
    registries.remove(REGISTRY);
    if registries.is_empty() {
        doc.remove("registries");
    }
    Some(doc.to_string())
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
            help = "run `lairport login`, or set LAIRPORT_CLOUD_TOKEN to an API token from your dashboard",
            "you are not signed in to the cloud account that paid plugins download from"
        )
    })?;
    ui::out_line(token);
    Ok(0)
}

/// Tells the developer where a paid plugin's crate comes from, by its `[plugins]` key.
pub fn notice(project: &Project, key: &str) {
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
            "`{key}` is a paid plugin, which comes with the Starter and Pro plans. Run `lairport login` before you build, so Cargo can download `{}`.",
            plugin.crate_name
        ));
    }
    if let Some(warning) = split::warning(project) {
        ui::warn(warning);
    }
}

/// What to do where the server builds without `lairport`, so Cargo can read the registry.
pub fn server_token() -> String {
    format!(
        "set `{CREDENTIAL_PROVIDER_VAR}=cargo:token` and `{TOKEN_VAR}` to a read-only API token from your dashboard"
    )
}

/// What a server builder without `lairport`, such as Laravel Cloud, sets so Cargo reads the
/// registry token from the environment instead of running `lairport registry-token`.
const CREDENTIAL_PROVIDER_VAR: &str = "CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER";
const TOKEN_VAR: &str = "CARGO_REGISTRIES_LAIRPORT_TOKEN";

/// The cloud API token: LAIRPORT_CLOUD_TOKEN, as in CI, or the one `lairport login` saved.
pub(crate) fn token() -> Option<String> {
    setting("LAIRPORT_CLOUD_TOKEN", "token")
}

fn setting(variable: &str, key: &str) -> Option<String> {
    std::env::var(variable).ok().filter(|value| !value.is_empty()).or_else(|| {
        let saved = std::fs::read_to_string(crate::commands::login::settings_file()?).ok()?;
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
        let after = cargo_config(before, Some("lairport"), CARGO_CONFIG, None).unwrap().unwrap();
        assert_eq!(
            after,
            "# Shared build folder.\n[build]\nbuild-dir = \"{cargo-cache-home}/build\"\n\n\
             [registries.lairport]\n\
             index = \"sparse+https://registry.lairport.app/cargo/index/\"\n\
             credential-provider = [\"cargo:token-from-stdout\", \"lairport\", \"registry-token\"]\n"
        );
        assert_eq!(cargo_config(&after, Some("lairport"), CARGO_CONFIG, None).unwrap(), None);
        assert_eq!(without_registry(&after).unwrap(), before);
    }

    #[test]
    fn an_entry_you_changed_stays() {
        let ours = cargo_config("", Some("lairport"), CARGO_CONFIG, None).unwrap().unwrap();
        assert_eq!(without_registry(&ours).unwrap().trim(), "");
        for yours in [
            ours.replace("registry.lairport.app", "mirror.example.com"),
            ours.replace("\"registry-token\"", "\"registry-token\", \"--mine\""),
            format!("{ours}token = \"mine\"\n"),
            "[registries.mine]\nindex = \"sparse+https://example.com/\"\n".to_owned(),
        ] {
            assert_eq!(without_registry(&yours), None, "{yours}");
        }
    }

    #[test]
    fn a_native_workspace_builds_into_the_servers_folder() {
        let after = cargo_config("", Some("lairport"), CARGO_CONFIG, Some("../../target")).unwrap().unwrap();
        assert!(after.ends_with("\n[build]\ntarget-dir = \"../../target\"\n"), "{after}");
        assert_eq!(cargo_config(&after, Some("lairport"), CARGO_CONFIG, Some("../../target")).unwrap(), None);
        // One you set stays.
        let yours = after.replace("../../target", "/var/cache/target");
        assert_eq!(cargo_config(&yours, Some("lairport"), CARGO_CONFIG, Some("../../target")).unwrap(), None);
    }

    #[test]
    fn keeps_an_index_the_developer_set() {
        let before = "[registries.lairport]\nindex = \"sparse+https://mirror.example.com/index/\"\n";
        let after = cargo_config(before, Some("lairport"), CARGO_CONFIG, None).unwrap().unwrap();
        assert!(after.contains("index = \"sparse+https://mirror.example.com/index/\""));
        assert!(after.contains("credential-provider"));
    }
}
