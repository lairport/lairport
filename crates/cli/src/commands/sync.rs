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

    let commands = app_commands(&dir.join("src"));
    let mut files: Vec<(PathBuf, Vec<u8>)> = config
        .generated_files(&commands)
        .into_iter()
        .map(|file| (dir.join(file.path), file.contents.into_bytes()))
        .collect();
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
        files.push((dir.join(config.android_plugin_path()), config.android_plugin().into_bytes()));
        files.extend(
            config.android_tab_icons().into_iter().map(|file| (dir.join(file.path), file.contents.into_bytes())),
        );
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
    for name in config.unknown_material_icons() {
        warnings.push(format!(
            "The Android tab bar has no `{name}` icon, so that tab shows its `icon` instead. Use one of the names `laravel-mobile config schema` lists for `icon`."
        ));
    }
    match std::fs::read(project.path(&config.icon.source)) {
        Ok(icon) => files.push((dir.join("icons/icon.png"), icon)),
        Err(_) => warnings
            .push(format!("icon.source `{}` does not exist. Add a square 1024×1024 PNG there.", config.icon.source)),
    }

    let writes =
        files.into_iter().filter(|(path, contents)| std::fs::read(path).ok().as_deref() != Some(contents)).collect();
    Ok(Plan { writes, warnings })
}

/// The commands the app registers with `tauri::generate_handler![...]` in the `.rs` files under
/// `src`, by the name pages invoke them with: `commands::check_amount` is `check_amount`.
fn app_commands(src: &Path) -> Vec<String> {
    let mut commands = Vec::new();
    let mut dirs = vec![src.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                commands.extend(handler_commands(&text));
            }
        }
    }
    commands.sort();
    commands.dedup();
    commands
}

fn handler_commands(text: &str) -> Vec<String> {
    let mut commands = Vec::new();
    for (at, _) in text.match_indices("generate_handler!") {
        let rest = text[at + "generate_handler!".len()..].trim_start();
        let Some(close) = rest.chars().next().and_then(|open| match open {
            '[' => Some(']'),
            '(' => Some(')'),
            '{' => Some('}'),
            _ => None,
        }) else {
            continue;
        };
        let Some(end) = rest.find(close) else { continue };
        commands.extend(
            rest[1..end]
                .split(',')
                .map(|item| item.rsplit("::").next().unwrap_or_default().trim())
                .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .map(str::to_owned),
        );
    }
    commands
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

    // build.rs links ios/LaravelMobilePlugin.swift with tauri-utils. Apps made before it get it here.
    let build = doc.entry("build-dependencies").or_insert(Item::Table(Table::new()));
    if let Some(build) = build.as_table_mut()
        && !build.contains_key("tauri-utils")
    {
        let mut utils = toml_edit::InlineTable::new();
        utils.insert("version", "2".into());
        utils.insert("features", toml_edit::Array::from_iter(["build-2"]).into());
        build.insert("tauri-utils", value(utils));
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

/// The glob Vite skips, so native builds in `apps/mobile` never reload the page, and Vite+'s
/// formatter and linter never rewrite the files `sync` generates there.
const VITE_IGNORE: &str = "'**/apps/mobile/**'";

/// Adds `apps/mobile` to each ignore list a `laravel new --rust` app's Vite config has: the
/// watcher's `ignored` and Vite+'s `ignorePatterns` for `fmt` and `lint`. Lists that already name
/// `apps/mobile` are left alone; `None` when nothing changes.
fn ignore_mobile_in_vite(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text;
    while let Some(at) =
        ["ignored: [", "ignorePatterns: ["].iter().filter_map(|key| rest.find(key).map(|at| at + key.len())).min()
    {
        let Some(close) = rest[at..].find(']').map(|close| at + close) else { break };
        let list = &rest[at..close];
        out.push_str(&rest[..at]);
        if list.contains("apps/mobile") {
            out.push_str(list);
        } else {
            // Keep the list's style: one line or several, with or without a trailing comma.
            let items = list.trim_end();
            let space = &list[items.len()..];
            let entry = match items.chars().last() {
                None => VITE_IGNORE.to_owned(),
                Some(',') => format!(" {VITE_IGNORE},"),
                _ => format!(", {VITE_IGNORE}"),
            };
            out.push_str(&format!("{items}{entry}{space}"));
        }
        rest = &rest[close..];
    }
    out.push_str(rest);
    (out != text).then_some(out)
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
    use super::{handler_commands, ignore_mobile_in_vite};

    #[test]
    fn app_commands_are_named_as_pages_invoke_them() {
        let lib = "builder\n    .invoke_handler(tauri::generate_handler![\n        check_amount,\n        commands::export_csv,\n    ])";
        assert_eq!(handler_commands(lib), ["check_amount", "export_csv"]);
        assert_eq!(handler_commands("tauri::generate_handler!(greet)"), ["greet"]);
        assert!(handler_commands("plugins::register(tauri::Builder::default())").is_empty());
    }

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

    #[test]
    fn vite_plus_formatting_and_linting_skip_the_generated_files() {
        // A formatter rewriting tauri.conf.json makes `sync --check` fail in CI.
        let config = "lint: { ignorePatterns: ['public/**'] },\nfmt: { ignorePatterns: ['**/*.md'] },\nserver: { watch: { ignored: ['**/target/**', '**/apps/mobile/**'] } },";
        let updated = ignore_mobile_in_vite(config).unwrap();
        assert_eq!(updated.matches("'**/apps/mobile/**'").count(), 3, "{updated}");
        assert!(updated.contains("fmt: { ignorePatterns: ['**/*.md', '**/apps/mobile/**'] }"), "{updated}");
        assert_eq!(ignore_mobile_in_vite(&updated), None);
    }
}
