//! `laravel-mobile sync`: writes the native files in `apps/mobile` from `mobile.toml`.

use std::path::{Path, PathBuf};

use laravel_mobile_config::{ANDROID_GRADLE, ANDROID_MANIFEST, ANDROID_STRINGS, MobileConfig, PLUGINS};
use miette::{IntoDiagnostic, Result, miette};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::SyncArgs;
use crate::project::{MOBILE_DIR, Project};
use crate::ui;

/// The Cargo target table that holds the plugin crates, which only build for phones.
pub const MOBILE_TARGET: &str = r#"cfg(any(target_os = "android", target_os = "ios"))"#;

/// The files that differ from what `mobile.toml` generates.
pub struct Plan {
    pub writes: Vec<(PathBuf, Vec<u8>)>,
    pub warnings: Vec<String>,
}

pub fn plan(project: &Project, config: &MobileConfig) -> Result<Plan> {
    let dir = project.mobile_dir();
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|_| {
        miette!(
            code = "project::no_mobile_app",
            help = "run `laravel-mobile init` to create it",
            "{} has no {MOBILE_DIR}/Cargo.toml",
            project.root.display()
        )
    })?;

    let mut files: Vec<(PathBuf, Vec<u8>)> =
        config.generated_files().into_iter().map(|file| (dir.join(file.path), file.contents.into_bytes())).collect();
    files.push((manifest, update_manifest(&text, config)?.into_bytes()));

    // The Android project exists only after `cargo tauri android init`; patch it when it does.
    let manifest = dir.join(ANDROID_MANIFEST);
    if let Ok(current) = std::fs::read_to_string(&manifest) {
        files.push((manifest, config.patch_android_manifest(&current).into_bytes()));
        files.extend(
            config.android_backup_rules().into_iter().map(|file| (dir.join(file.path), file.contents.into_bytes())),
        );
    }
    let strings = dir.join(ANDROID_STRINGS);
    if let Ok(current) = std::fs::read_to_string(&strings) {
        files.push((strings, config.patch_android_strings(&current).into_bytes()));
    }
    let activity = dir.join(config.android_activity_path());
    if let Ok(current) = std::fs::read_to_string(&activity) {
        files.push((activity, config.patch_android_activity(&current).into_bytes()));
    }
    let gradle = dir.join(ANDROID_GRADLE);
    if let Ok(current) = std::fs::read_to_string(&gradle) {
        files.push((gradle, config.patch_android_gradle(&current).into_bytes()));
    }

    // Gradle writes HTML reports under apps/mobile/gen, and Vite reloads the page on any HTML change.
    for name in ["vite.config.ts", "vite.config.mts", "vite.config.js", "vite.config.mjs"] {
        let path = project.path(name);
        if let Ok(current) = std::fs::read_to_string(&path) {
            if let Some(updated) = ignore_mobile_in_vite(&current) {
                files.push((path, updated.into_bytes()));
            }
            break;
        }
    }

    let mut warnings = Vec::new();
    match std::fs::read(project.path(&config.icon.source)) {
        Ok(icon) => files.push((dir.join("icons/icon.png"), icon)),
        Err(_) => warnings
            .push(format!("icon.source `{}` does not exist. Add a square 1024×1024 PNG there.", config.icon.source)),
    }

    let writes =
        files.into_iter().filter(|(path, contents)| std::fs::read(path).ok().as_deref() != Some(contents)).collect();
    Ok(Plan { writes, warnings })
}

pub fn write(plan: &Plan) -> Result<()> {
    for (path, contents) in &plan.writes {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).into_diagnostic()?;
        }
        std::fs::write(path, contents).map_err(|error| miette!("cannot write {}: {error}", path.display()))?;
    }
    Ok(())
}

/// Adds the enabled plugin crates to `apps/mobile/Cargo.toml` and removes disabled ones,
/// keeping the rest of the file and any version a developer pinned.
pub fn update_manifest(text: &str, config: &MobileConfig) -> Result<String> {
    let invalid = |what: &str| miette!("`{what}` in {MOBILE_DIR}/Cargo.toml must be a table");
    let mut doc: DocumentMut =
        text.parse().map_err(|error| miette!("{MOBILE_DIR}/Cargo.toml is not valid TOML: {error}"))?;
    let enabled: Vec<&str> = config.enabled_plugins().iter().map(|plugin| plugin.crate_name).collect();

    // `generate_context!` calls serde_json when tauri.conf.json has plugin settings. Apps made
    // before the template listed it get it here.
    let needs_json = !config.deep_links.is_empty();
    let regular = doc.entry("dependencies").or_insert(Item::Table(Table::new()));
    if let Some(regular) = regular.as_table_mut()
        && needs_json
        && !regular.contains_key("serde_json")
    {
        regular.insert("serde_json", value("1"));
    }

    let target = doc.entry("target").or_insert(implicit_table()).as_table_mut().ok_or_else(|| invalid("target"))?;
    let cfg =
        target.entry(MOBILE_TARGET).or_insert(implicit_table()).as_table_mut().ok_or_else(|| invalid(MOBILE_TARGET))?;
    let deps = cfg
        .entry("dependencies")
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| invalid("dependencies"))?;

    for plugin in PLUGINS {
        if !enabled.contains(&plugin.crate_name) {
            deps.remove(plugin.crate_name);
        } else if !deps.contains_key(plugin.crate_name) {
            deps.insert(plugin.crate_name, value("2"));
        }
    }
    Ok(doc.to_string())
}

/// The glob Vite's watcher skips, so native builds in `apps/mobile` never reload the page.
const VITE_IGNORE: &str = "'**/apps/mobile/**'";

/// Adds `apps/mobile` to the `server.watch.ignored` list a `laravel new --rust` app's Vite config
/// has. A config without that list, or one that already names `apps/mobile`, is left alone.
fn ignore_mobile_in_vite(text: &str) -> Option<String> {
    if text.contains("apps/mobile") {
        return None;
    }
    let start = text.find("ignored: [")? + "ignored: [".len();
    let end = start + text[start..].find(']')?;
    // Keep the list's style: one line or several, with or without a trailing comma.
    let before = text[..end].trim_end();
    let space = &text[before.len()..end];
    let entry = match before.chars().last() {
        Some('[') => VITE_IGNORE.to_owned(),
        Some(',') => format!(" {VITE_IGNORE},"),
        _ => format!(", {VITE_IGNORE}"),
    };
    Some(format!("{before}{entry}{space}{}", &text[end..]))
}

fn implicit_table() -> Item {
    let mut table = Table::new();
    table.set_implicit(true);
    Item::Table(table)
}

pub fn run(cwd: &Path, args: SyncArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let plan = plan(&project, &config)?;
    for warning in &plan.warnings {
        ui::warn(warning);
    }

    if args.check {
        if plan.writes.is_empty() {
            ui::success("Native files are up to date.");
            return Ok(0);
        }
        ui::warn(match plan.writes.len() {
            1 => "1 generated file is out of date:".to_owned(),
            n => format!("{n} generated files are out of date:"),
        });
        for (path, _) in &plan.writes {
            eprintln!("    {}", ui::relative(path, &project.root));
        }
        eprintln!("  Run {} to update them.", ui::cyan("laravel-mobile sync"));
        return Ok(1);
    }

    write(&plan)?;
    if plan.writes.is_empty() {
        ui::success("Native files are already up to date.");
    }
    for (path, _) in &plan.writes {
        ui::step(format!("Wrote {}.", ui::relative(path, &project.root)));
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::ignore_mobile_in_vite;

    #[test]
    fn vite_ignores_the_mobile_app_in_any_list_style() {
        // The line `laravel new --rust` writes.
        assert_eq!(
            ignore_mobile_in_vite("watch: { ignored: ['**/storage/**', '**/target/**'] },").unwrap(),
            "watch: { ignored: ['**/storage/**', '**/target/**', '**/apps/mobile/**'] },"
        );
        assert_eq!(
            ignore_mobile_in_vite("ignored: [\n    '**/storage/**',\n],").unwrap(),
            "ignored: [\n    '**/storage/**', '**/apps/mobile/**',\n],"
        );
        assert_eq!(ignore_mobile_in_vite("ignored: []").unwrap(), "ignored: ['**/apps/mobile/**']");
        // Already ignored, or no list to add to: left alone, so sync stays idempotent.
        let once = ignore_mobile_in_vite("ignored: ['**/target/**']").unwrap();
        assert_eq!(ignore_mobile_in_vite(&once), None);
        assert_eq!(ignore_mobile_in_vite("server: { host: 'localhost' }"), None);
    }
}
