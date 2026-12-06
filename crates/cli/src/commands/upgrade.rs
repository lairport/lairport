//! `lairport upgrade`: moves an app from the names it had before Lairport 0.5 to today's:
//! `mobile.toml` to `lairport.toml`, `apps/mobile` to `apps/native`, `resources/mobile` to
//! `resources/native`, and the provider and package in the server's own code.

use std::path::Path;

use miette::{IntoDiagnostic, Result, miette};
use toml_edit::{DocumentMut, value};

use crate::UpgradeArgs;
use crate::project::{NATIVE_DIR, Project, RENAMED};
use crate::ui;

/// The `lairport` crate that has the 0.5 names, with the old ones as deprecated aliases.
const PACKAGE_VERSION: &str = "0.3";

/// One line saying which old names the app still uses, or `None` when it uses none.
pub fn warning(project: &Project) -> Option<String> {
    let old = project.old_names();
    let (last, rest) = old.split_last()?;
    let list = if rest.is_empty() { last.to_string() } else { format!("{} and {last}", rest.join(", ")) };
    Some(format!(
        "This app still uses {list}, the names from before Lairport 0.5. Run `lairport upgrade` to rename them; Lairport 0.6 stops reading them."
    ))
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
    let cargo = std::fs::read_to_string(project.path("Cargo.toml")).into_diagnostic()?;
    let updated = upgrade_cargo(&cargo)?;
    if updated != cargo {
        changes.push(Change::Edit("Cargo.toml".into(), updated));
    }
    let server_dir = project.server_dir();
    if !server_dir.is_empty() {
        let path = format!("{server_dir}/Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(project.path(&path)) {
            let updated = upgrade_cargo(&text)?;
            if updated != text {
                changes.push(Change::Edit(path, updated));
            }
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
        ui::success("This app already uses the Lairport 0.5 names.");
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
    ui::info(
        "Pages still get the `mobile` prop, which works until Lairport 0.6. To rename it, share `native => lairport::Native::from(request)` instead, then read `props.native` and import `native` from @lairport/core.",
    );
    ui::next_steps(&[("lairport sync", "regenerate the native files and the agent skill under the new names")]);
    Ok(0)
}

/// `package.json` with `@lairport/core` at the version that has `native`, when it asks for 0.2.
fn upgrade_package_json(text: &str) -> String {
    let Some(at) = text.find("\"@lairport/core\"") else { return text.to_owned() };
    let Some(open) = text[at + 16..].find('"').map(|i| at + 16 + i + 1) else { return text.to_owned() };
    let Some(close) = text[open..].find('"').map(|i| open + i) else { return text.to_owned() };
    if text[open..close].trim_start_matches(['^', '~', '=']).starts_with("0.2") {
        format!("{}^0.3.0{}", &text[..open], &text[close..])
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

/// A `Cargo.toml` with `apps/native` in `[workspace] members` and the `lairport` package at the
/// version with the new names.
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
        let Some(package) = dependencies.get_mut("lairport") else { continue };
        if package.as_str().is_some_and(|version| version.trim_start_matches(['^', '=', '~']).starts_with("0.2")) {
            let decor = package.as_value().map(|v| v.decor().clone());
            *package = value(PACKAGE_VERSION);
            if let (Some(decor), Some(v)) = (decor, package.as_value_mut()) {
                *v.decor_mut() = decor;
            }
        }
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_toml_gets_the_new_member_and_package_and_keeps_comments() {
        let old = "[package]\nname = \"acme\"\n\n[workspace]\nmembers = [\"apps/mobile\", \"crates/shared\"]\n\n[dependencies]\nlairport = \"0.2\" # the app\n";
        let new = upgrade_cargo(old).unwrap();
        assert!(new.contains("members = [\"apps/native\", \"crates/shared\"]"), "{new}");
        assert!(new.contains("lairport = \"0.3\" # the app"), "{new}");
        assert_eq!(upgrade_cargo(&new).unwrap(), new);
        // A pinned or newer version is the developer's choice.
        let pinned = "[dependencies]\nlairport = { version = \"0.2\", features = [] }\n";
        assert_eq!(upgrade_cargo(pinned).unwrap(), pinned);
    }

    #[test]
    fn package_json_moves_lairport_core_from_0_2_only() {
        let old = "{\n  \"dependencies\": {\n    \"@lairport/core\": \"^0.2.1\",\n    \"react\": \"^19\"\n  }\n}\n";
        assert_eq!(upgrade_package_json(old), old.replace("^0.2.1", "^0.3.0"));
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
