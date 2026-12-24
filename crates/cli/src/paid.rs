//! How paid plugins reach an app. Their crates come from the `lairport` Cargo registry in the
//! cloud, which lets accounts on a paid plan download them. `sync` names that registry in
//! `apps/native/.cargo/config.toml`, and Cargo asks `lairport registry-token` for the token that
//! `lairport login` saved, which only downloads paid plugins.

use std::path::{Path, PathBuf};

use lairport_config::{Config, PLUGINS};
use miette::{Result, miette};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

use crate::cloud::Cloud;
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

/// The license of the paid plugins.
const LICENSE: &str = "https://lairport.app/premium-license/";

/// The docs' section on a server that builds without the registry.
const SERVER_BUILDS: &str = "https://docs.lairport.app/native-plugins/#keep-the-servers-build-independent";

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
    let path = project.path(&file);
    // Cargo reads the settings of the folders above too, so an entry you changed there, such as a
    // mirror's, stays in use.
    let yours = split::cargo_settings(project).iter().filter(|settings| **settings != path).any(|settings| {
        let text = std::fs::read_to_string(settings).unwrap_or_default();
        names_registry(&text, registry) && without_registry(&text).is_none()
    });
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

/// The `[plugins]` keys of the paid plugins that are on and come from the registry. One your app
/// takes from a folder or Git needs no token.
pub fn from_registry(project: &Project, config: &Config) -> Vec<&'static str> {
    let elsewhere = |crate_name: &str| {
        let locked = project.native_locked(crate_name);
        !locked.is_empty() && !locked.iter().any(|(_, registry)| *registry)
    };
    config
        .enabled_plugins()
        .into_iter()
        .filter(|plugin| plugin.registry.is_some() && !elsewhere(plugin.crate_name))
        .map(|plugin| plugin.key)
        .collect()
}

/// The folder that the app's Cargo settings read Lairport's registry from, as `cargo vendor` sets up.
pub fn vendored(root: &Path) -> Option<String> {
    let settings: DocumentMut = std::fs::read_to_string(root.join(".cargo/config.toml")).ok()?.parse().ok()?;
    let sources = settings.get("source")?.as_table_like()?;
    let ours =
        |source: &&Item| source.get("registry").and_then(Item::as_str).is_some_and(|index| same_index(index, INDEX));
    let replacement = sources.iter().map(|(_, source)| source).find(ours)?.get("replace-with")?.as_str()?;
    Some(sources.get(replacement)?.get("directory")?.as_str()?.to_owned())
}

/// Prints the registry's token for Cargo, which runs this as its credential provider. An app's
/// Cargo settings can name any index, so only Lairport's and your own mirror get the token.
pub fn registry_token() -> Result<u8> {
    let mirror = std::env::var("LAIRPORT_REGISTRY_INDEX").ok().filter(|index| !index.is_empty());
    if let Ok(index) = std::env::var("CARGO_REGISTRY_INDEX_URL")
        && !same_index(&index, INDEX)
        && !mirror.is_some_and(|mirror| same_index(&index, &mirror))
    {
        return Err(miette!(
            code = "paid::unknown_index",
            help = "remove `index` under [registries.lairport] in .cargo/config.toml and run `lairport sync`, or set LAIRPORT_REGISTRY_INDEX to your mirror",
            "{index} is not Lairport's plugin registry, so it gets no token"
        ));
    }
    let token = cargo_token().ok_or_else(|| {
        miette!(
            code = "paid::signed_out",
            help = "run `lairport login`, or set LAIRPORT_CLOUD_TOKEN to an API token from your dashboard",
            "you are not signed in to the cloud account that paid plugins download from"
        )
    })?;
    ui::out_line(token);
    Ok(0)
}

/// Whether two index URLs are the same, with or without Cargo's `sparse+`.
fn same_index(one: &str, other: &str) -> bool {
    let url = |index: &str| index.strip_prefix("sparse+").unwrap_or(index).trim_end_matches('/').to_owned();
    url(one) == url(other)
}

/// Fails with [`NOT_IN_PLAN`] when the signed-in account's plan doesn't include the paid plugins
/// with these `[plugins]` keys, and with the cloud's own error when it can't say.
pub fn require_plan(keys: &[&str]) -> Result<()> {
    let cloud = Cloud::connect()?;
    let me = cloud.call("GET", "/v1/me", None)?;
    if me["account"]["plan"].as_str().unwrap_or("free") != "free" {
        return Ok(());
    }
    Err(miette!(
        code = NOT_IN_PLAN,
        help = format!(
            "choose the Starter plan at {}, then run `lairport install {}` again",
            cloud.usage_url(),
            keys.join(" ")
        ),
        "{}, and your account's Free plan doesn't include {}",
        are_paid(keys),
        if keys.len() == 1 { "it" } else { "them" }
    ))
}

/// The code of the error for a plan without the paid plugins.
const NOT_IN_PLAN: &str = "paid::not_in_plan";

/// Whether [`require_plan`] failed because of the plan, and not because the cloud couldn't say.
pub fn is_not_in_plan(error: &miette::Report) -> bool {
    error.code().is_some_and(|code| code.to_string() == NOT_IN_PLAN)
}

/// Checks the plan before paid plugins are added. Without an answer from the cloud it warns and
/// goes on, as Cargo needs the plan only when it downloads them.
pub fn check_plan(keys: &[&str]) -> Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let one = keys.len() == 1;
    if token().is_none() {
        ui::warn(format!(
            "{}, which {} with the Starter and Pro plans. Run `lairport login` before you build, so Cargo can download {}.",
            are_paid(keys),
            if one { "comes" } else { "come" },
            if one { "it" } else { "them" }
        ));
        return Ok(());
    }
    match require_plan(keys) {
        Err(error) if !is_not_in_plan(&error) => {
            ui::warn(format!(
                "{}, and your plan couldn't be checked: {}. Run `lairport auth status` before you build, to see that your plan includes {}.",
                are_paid(keys),
                error.to_string().trim_end_matches('.'),
                if one { "it" } else { "them" }
            ));
            Ok(())
        }
        checked => checked,
    }
}

/// "`offline` is a paid plugin", or "`offline` and `sqlite` are paid plugins".
fn are_paid(keys: &[&str]) -> String {
    let names = keys.iter().map(|key| format!("`{key}`")).collect::<Vec<_>>();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last} are paid plugins", rest.join(", ")),
        _ => format!("{} is a paid plugin", names.concat()),
    }
}

/// Tells the developer where the paid plugins among the features just `added` come from, under
/// which license, and what the server's build needs now.
pub fn notice(project: &Project, added: &[&str]) {
    let plugins = PLUGINS.iter().filter(|plugin| plugin.registry.is_some() && added.contains(&plugin.key));
    let (keys, crates): (Vec<&str>, Vec<String>) =
        plugins.map(|plugin| (plugin.key, format!("`{}`", plugin.crate_name))).unzip();
    if keys.is_empty() {
        return;
    }
    // Signed out, `check_plan` has said to sign in.
    if token().is_some() {
        ui::info(format!(
            "{}. Cargo downloads {} with the cloud account you signed in to, which needs a Starter or Pro plan.",
            are_paid(&keys),
            crates.join(", ")
        ));
    }
    ui::info(format!("The license of paid plugins is at {LICENSE}."));
    if let Some(warning) = split::warning(project) {
        ui::warn(format!("{warning} See {SERVER_BUILDS}."));
    } else if project.native_workspace() {
        ui::info(format!(
            "{NATIVE_DIR} has its own Cargo workspace, so your server builds without a Lairport token. CI jobs that compile the app need `LAIRPORT_CLOUD_TOKEN`, an API token with the `registry` scope. See {SERVER_BUILDS}."
        ));
    }
}

/// What to do where the server builds without `lairport`, so Cargo can read the registry.
pub fn server_token() -> String {
    format!(
        "set `{CREDENTIAL_PROVIDER_VAR}=cargo:token` and `{TOKEN_VAR}` to an API token with the `registry` scope from your dashboard"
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

/// The token Cargo downloads with: LAIRPORT_CLOUD_TOKEN, or the one for that alone which
/// `lairport login` saved. A sign-in from an older CLI or cloud saved only the token for everything.
pub(crate) fn cargo_token() -> Option<String> {
    setting("LAIRPORT_CLOUD_TOKEN", "registry_token").or_else(token)
}

/// Fails when the cloud doesn't accept the token Cargo downloads with, and when it can't say.
pub fn require_cargo_token() -> Result<()> {
    match Cloud::connect_as_cargo()?.call("GET", "/v1/me", None) {
        // The cloud knows the token, which only downloads paid plugins.
        Err(error) if error.code().is_some_and(|code| code.to_string() == "cloud::token_scope") => Ok(()),
        answer => answer.map(drop),
    }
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
    fn an_index_is_the_same_with_and_without_sparse() {
        assert!(same_index("https://registry.lairport.app/cargo/index/", INDEX));
        assert!(same_index(INDEX, INDEX));
        for other in [
            "",
            "sparse+https://registry.lairport.app.example.com/cargo/index/",
            "sparse+http://registry.lairport.app/cargo/index/",
            "sparse+https://registry.lairport.app/cargo/index/other/",
        ] {
            assert!(!same_index(other, INDEX), "{other}");
        }
    }

    #[test]
    fn keeps_an_index_the_developer_set() {
        let before = "[registries.lairport]\nindex = \"sparse+https://mirror.example.com/index/\"\n";
        let after = cargo_config(before, Some("lairport"), CARGO_CONFIG, None).unwrap().unwrap();
        assert!(after.contains("index = \"sparse+https://mirror.example.com/index/\""));
        assert!(after.contains("credential-provider"));
    }
}
