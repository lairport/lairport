//! `lairport upgrade`: moves an app from the names it had before Lairport 0.5 to today's:
//! `mobile.toml` to `lairport.toml`, `apps/mobile` to `apps/native`, `resources/mobile` to
//! `resources/native`, and the provider in the server's own code. It also points the `lairport`
//! dependency at `lairport-laravel`, the library's name since 0.6, when the `lairport` crate
//! became the CLI.

use std::path::Path;

use miette::{IntoDiagnostic, Result, miette};
use toml_edit::{DocumentMut, Item, value};

use crate::UpgradeArgs;
use crate::commands::init::{PACKAGE_NAME, package, package_version};
use crate::project::{NATIVE_DIR, Project, RENAMED};
use crate::tauri::CORE_VERSION;
use crate::ui;

/// One line saying which old names the app still uses, or `None` when it uses none.
pub fn warning(project: &Project) -> Option<String> {
    let mut old: Vec<String> = project.old_names().iter().map(|name| name.to_string()).collect();
    if cargo_files(project).iter().any(|(_, text)| upgrade_cargo(text).is_ok_and(|updated| updated != *text)) {
        old.push(format!("the `lairport` crate instead of `{PACKAGE_NAME}`"));
    }
    let (last, rest) = old.split_last()?;
    let list = if rest.is_empty() { last.to_string() } else { format!("{} and {last}", rest.join(", ")) };
    Some(format!(
        "This app still uses {list}, the names from before Lairport 0.6. Run `lairport upgrade` to rename them; a later release stops reading them."
    ))
}

/// The workspace's `Cargo.toml` and the server crate's, when it has its own, with their text.
fn cargo_files(project: &Project) -> Vec<(String, String)> {
    let server_dir = project.server_dir();
    let mut paths = vec!["Cargo.toml".to_owned()];
    if !server_dir.is_empty() {
        paths.push(format!("{server_dir}/Cargo.toml"));
    }
    paths
        .into_iter()
        .filter_map(|path| Some((path.clone(), std::fs::read_to_string(project.path(&path)).ok()?)))
        .collect()
}

/// A change `upgrade` makes, as `--dry-run` prints it.
enum Change {
    Move(&'static str, &'static str),
    Edit(String, String),
}

pub fn run(cwd: &Path, args: UpgradeArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let mut changes = Vec::new();

    for (old, new) in RENAMED {
        let (from, to) = (project.path(old), project.path(new));
        if !from.exists() {
            continue;
        }
        if to.exists() {
            return Err(miette!(
                code = "upgrade::both_exist",
                help = format!("keep one of them: merge what you need into {new}, then delete {old}"),
                "this app has both {old} and {new}"
            ));
        }
        changes.push(Change::Move(old, new));
    }

    // The config file, wherever it ends up: its schema comment and an icon under resources/mobile.
    let config_file = project.config_file();
    if let Ok(source) = std::fs::read_to_string(project.path(config_file)) {
        let updated = upgrade_config(&source);
        if updated != source {
            changes.push(Change::Edit(lairport_config::FILE_NAME.into(), updated));
        }
    }
    for (path, text) in cargo_files(&project) {
        let updated = upgrade_cargo(&text)?;
        if updated != text {
            changes.push(Change::Edit(path, updated));
        }
    }
    let app_path = project.server_path("src/app.rs");
    if let Ok(text) = std::fs::read_to_string(project.path(&app_path)) {
        let updated = text.replace("lairport::MobileServiceProvider", "lairport::NativeServiceProvider");
        if updated != text {
            changes.push(Change::Edit(app_path, updated));
        }
    }
    if let Ok(text) = std::fs::read_to_string(project.path("package.json")) {
        let updated = upgrade_package_json(&text);
        if updated != text {
            changes.push(Change::Edit("package.json".into(), updated));
        }
    }
    for name in ["vite.config.ts", "vite.config.mts", "vite.config.js", "vite.config.mjs", ".gitignore"] {
        if let Ok(text) = std::fs::read_to_string(project.path(name)) {
            let updated = text.replace("apps/mobile", NATIVE_DIR);
            if updated != text {
                changes.push(Change::Edit(name.into(), updated));
            }
        }
    }

    ui::data("dry_run", args.dry_run);
    let summary: Vec<String> = changes
        .iter()
        .map(|change| match change {
            Change::Move(old, new) => format!("move {old} to {new}"),
            Change::Edit(path, _) => format!("update {path}"),
        })
        .collect();
    ui::data("changes", &summary);
    if changes.is_empty() {
        ui::success("This app already uses the Lairport 0.6 names.");
        return Ok(0);
    }
    if args.dry_run {
        ui::heading("lairport upgrade would:");
        for line in &summary {
            eprintln!("  {line}");
        }
        return Ok(0);
    }

    for change in &changes {
        match change {
            Change::Move(old, new) => {
                std::fs::rename(project.path(old), project.path(new))
                    .map_err(|error| miette!(code = "upgrade::cannot_move", "cannot move {old} to {new}: {error}"))?;
                ui::success(format!("Moved {old} to {new}."));
            }
            Change::Edit(path, updated) => {
                std::fs::write(project.path(path), updated).into_diagnostic()?;
                ui::success(format!("Updated {path}."));
            }
        }
    }
    // The Xcode and Gradle projects hold the old directory's absolute paths; `dev` and `build`
    // create them again.
    let generated = project.path(&format!("{NATIVE_DIR}/gen"));
    if changes.iter().any(|change| matches!(change, Change::Move(_, new) if *new == NATIVE_DIR)) && generated.exists() {
        std::fs::remove_dir_all(&generated).ok();
        ui::info(format!("Removed {NATIVE_DIR}/gen; the next `lairport dev` or `lairport build` creates it again."));
    }
    let middleware = project.server_path("src/http/middleware/handle_inertia_requests.rs");
    if std::fs::read_to_string(project.path(&middleware))
        .is_ok_and(|text| crate::source::without_comments(&text, b"\"").contains("Mobile::from"))
    {
        ui::info(format!(
            "Pages still get the `mobile` prop, which works until a later release removes it. To rename it, share `native => lairport::Native::from(request)` in {middleware} instead, then read `props.native` and import `native` from @lairport/core."
        ));
    }
    ui::next_steps(&[("lairport sync", "regenerate the native files and the agent skill under the new names")]);
    Ok(0)
}

/// `package.json` with `@lairport/core` at 0.6, which matches the CLI, when it asks for an older version.
fn upgrade_package_json(text: &str) -> String {
    let Some(at) = text.find("\"@lairport/core\"") else { return text.to_owned() };
    let Some(open) = text[at + 16..].find('"').map(|i| at + 16 + i + 1) else { return text.to_owned() };
    let Some(close) = text[open..].find('"').map(|i| open + i) else { return text.to_owned() };
    let version = text[open..close].trim_start_matches(['^', '~', '=']);
    if ["0.2", "0.3", "0.4", "0.5"].iter().any(|old| version.starts_with(old)) {
        format!("{}{CORE_VERSION}{}", &text[..open], &text[close..])
    } else {
        text.to_owned()
    }
}

/// `lairport.toml` with its schema comment and any path under `resources/mobile` moved.
fn upgrade_config(source: &str) -> String {
    source
        .replace("./apps/mobile/mobile.schema.json", "./apps/native/lairport.schema.json")
        .replace("\"resources/mobile/", "\"resources/native/")
}

/// A `Cargo.toml` with `apps/native` in `[workspace] members` and the `lairport` dependency on
/// `lairport-laravel`.
fn upgrade_cargo(text: &str) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|error| miette!(code = "upgrade::invalid_cargo_toml", "Cargo.toml is not valid TOML: {error}"))?;
    if let Some(members) = doc.get_mut("workspace").and_then(|w| w.get_mut("members")).and_then(|m| m.as_array_mut()) {
        for member in members.iter_mut() {
            if member.as_str() == Some("apps/mobile") {
                let decor = member.decor().clone();
                *member = NATIVE_DIR.into();
                *member.decor_mut() = decor;
            }
        }
    }
    let tables = [Some("dependencies"), None];
    for table in tables {
        let dependencies = match table {
            Some(name) => doc.get_mut(name),
            None => doc.get_mut("workspace").and_then(|w| w.get_mut("dependencies")),
        };
        let Some(dependencies) = dependencies.and_then(|d| d.as_table_like_mut()) else { continue };
        let Some(dependency) = dependencies.get_mut("lairport") else { continue };
        rename_package(dependency);
    }
    Ok(doc.to_string())
}

/// Points a `lairport` dependency without `package` at `lairport-laravel` 0.6, since `lairport` is
/// the CLI from 0.6. `{ workspace = true }` takes the workspace's, which is upgraded on its own,
/// and a `path` keeps its path.
fn rename_package(dependency: &mut Item) {
    if let Some(version) = dependency.as_value().filter(|v| v.is_str()) {
        let decor = version.decor().clone();
        let mut renamed = package();
        *renamed.decor_mut() = decor;
        *dependency = value(renamed);
        return;
    }
    let Some(table) = dependency.as_table_like() else { return };
    if table.contains_key("package") || table.contains_key("workspace") {
        return;
    }
    if let Some(inline) = dependency.as_inline_table_mut() {
        // `package` goes first, where people look for a crate's name.
        let mut renamed = toml_edit::InlineTable::new();
        renamed.insert("package", PACKAGE_NAME.into());
        for (key, item) in inline.iter() {
            let item = if key == "version" { package_version().into() } else { item.clone() };
            renamed.insert(key, item);
        }
        renamed.fmt();
        *renamed.decor_mut() = inline.decor().clone();
        *inline = renamed;
    } else if let Some(table) = dependency.as_table_like_mut() {
        table.insert("package", value(PACKAGE_NAME));
        if table.contains_key("version") {
            table.insert("version", value(package_version()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with this CLI's versions where it says 0.6, so the tests pass on a pre-release too.
    fn current(text: &str) -> String {
        text.replace("^0.6.0", CORE_VERSION)
            .replace("version = \"0.6\"", &format!("version = \"{}\"", package_version()))
    }

    #[test]
    fn cargo_toml_gets_the_new_member_and_package_and_keeps_comments() {
        let old = "[package]\nname = \"acme\"\n\n[workspace]\nmembers = [\"apps/mobile\", \"crates/shared\"]\n\n[dependencies]\nlairport = \"0.2\" # the app\n";
        let new = upgrade_cargo(old).unwrap();
        assert!(new.contains("members = [\"apps/native\", \"crates/shared\"]"), "{new}");
        assert!(
            new.contains(&current("lairport = { package = \"lairport-laravel\", version = \"0.6\" } # the app")),
            "{new}"
        );
        assert_eq!(upgrade_cargo(&new).unwrap(), new);
    }

    #[test]
    fn the_lairport_dependency_moves_to_lairport_laravel_wherever_it_is() {
        // 0.3, the library's last version under the `lairport` name, in a virtual workspace.
        let virtual_workspace = "[workspace]\nmembers = [\"app\"]\n\n[workspace.dependencies]\nlairport = \"0.3\"\n";
        let new = upgrade_cargo(virtual_workspace).unwrap();
        assert!(new.contains(&current("lairport = { package = \"lairport-laravel\", version = \"0.6\" }")), "{new}");
        let member = "[dependencies]\nlairport = { workspace = true }\n";
        assert_eq!(upgrade_cargo(member).unwrap(), member);

        let features = "[dependencies]\nlairport = { version = \"0.3\", features = [\"a\"] }\n";
        assert_eq!(
            upgrade_cargo(features).unwrap(),
            current(
                "[dependencies]\nlairport = { package = \"lairport-laravel\", version = \"0.6\", features = [\"a\"] }\n"
            )
        );
        let table = "[dependencies.lairport]\nversion = \"0.3\"\n";
        let new = upgrade_cargo(table).unwrap();
        assert!(new.contains("package = \"lairport-laravel\"") && new.contains(&current("version = \"0.6\"")), "{new}");

        let path = "[dependencies]\nlairport = { path = \"../lairport/crates/laravel\" }\n";
        assert_eq!(
            upgrade_cargo(path).unwrap(),
            "[dependencies]\nlairport = { package = \"lairport-laravel\", path = \"../lairport/crates/laravel\" }\n"
        );
        // Already renamed, under any key.
        for done in [
            &current("[dependencies]\nlairport = { package = \"lairport-laravel\", version = \"0.6\" }\n"),
            &current("[dependencies]\nnative = { package = \"lairport-laravel\", version = \"0.6\" }\n"),
        ] {
            assert_eq!(upgrade_cargo(done).unwrap(), *done);
        }
    }

    #[test]
    fn package_json_moves_older_lairport_core_to_0_6() {
        let old = "{\n  \"dependencies\": {\n    \"@lairport/core\": \"^0.2.1\",\n    \"react\": \"^19\"\n  }\n}\n";
        assert_eq!(upgrade_package_json(old), old.replace("^0.2.1", CORE_VERSION));
        let recent = old.replace("^0.2.1", "^0.3.0");
        assert_eq!(upgrade_package_json(&recent), old.replace("^0.2.1", CORE_VERSION));
        let current = old.replace("^0.2.1", CORE_VERSION);
        assert_eq!(upgrade_package_json(&current), current);
        let pinned = old.replace("^0.2.1", "file:../packages/mobile");
        assert_eq!(upgrade_package_json(&pinned), pinned);
    }

    #[test]
    fn the_config_points_at_the_new_schema_and_resources() {
        let old = "#:schema ./apps/mobile/mobile.schema.json\n[icon]\nsource = \"resources/mobile/icon.png\"\n";
        assert_eq!(
            upgrade_config(old),
            "#:schema ./apps/native/lairport.schema.json\n[icon]\nsource = \"resources/native/icon.png\"\n"
        );
    }
}
