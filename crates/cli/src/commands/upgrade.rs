//! `lairport upgrade`: moves an app from the names it had before Lairport 0.5 to today's:
//! `mobile.toml` to `lairport.toml`, `apps/mobile` to `apps/native`, `resources/mobile` to
//! `resources/native`, and the provider in the server's own code. It also points the `lairport`
//! dependency at `lairport-laravel`, the library's name since 0.6, when the `lairport` crate
//! became the CLI.

use std::path::Path;

use miette::{IntoDiagnostic, Result, miette};
use semver::Version;
use toml_edit::{DocumentMut, Item, value};

use crate::UpgradeArgs;
use crate::commands::init::{PACKAGE_NAME, package, package_version};
use crate::commands::sync::{plugin_item, requirement, wanted_version};
use crate::project::{NATIVE_DIR, Project, RENAMED, cli_version, lowest_version};
use crate::tauri::{CORE_PACKAGE, CORE_VERSION};
use crate::ui;

/// One line when the app depends on the `lairport` crate, the library's name before 0.6, or
/// `None` when it uses `lairport-laravel`.
pub fn warning(project: &Project) -> Option<String> {
    cargo_files(project).iter().any(|(_, text)| upgrade_cargo(text).is_ok_and(|updated| updated != *text)).then(|| {
        format!(
            "This app depends on the `lairport` crate, the library's name before Lairport 0.6. Run `lairport upgrade` to use `{PACKAGE_NAME}`."
        )
    })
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

/// A part of the app that is at another version than this CLI goes with.
#[derive(Debug, PartialEq, Eq)]
pub struct Skew {
    /// The crate or npm package, or the CLI in a workflow: `lairport in .github/workflows/lairport.yml`.
    pub name: String,
    pub found: Version,
    pub wanted: Version,
    /// Whether the major or minor version differs, not only the patch.
    pub minor_differs: bool,
}

impl Skew {
    fn new(name: impl Into<String>, found: Version, wanted: Version) -> Self {
        let minor_differs = (found.major, found.minor) != (wanted.major, wanted.minor);
        Self { name: name.into(), found, wanted, minor_differs }
    }
}

/// Every part of the app that is older than this CLI needs: `lairport-laravel`, `@lairport/core`,
/// the CLI its workflows install, and the crates of the enabled plugins. The first three are
/// released with the CLI, so a newer minor version counts too. A `path`, `git`, `file:` or
/// `workspace` dependency is the developer's own and is left out.
pub fn version_skew(project: &Project) -> Vec<Skew> {
    let cli = cli_version();
    let mut skews: Vec<Skew> = library(project)
        .map(|found| (PACKAGE_NAME.to_owned(), found))
        .into_iter()
        .chain(core(project).map(|found| (CORE_PACKAGE.to_owned(), found)))
        .chain(workflow_installs(project))
        .map(|(name, found)| Skew::new(name, found, cli.clone()))
        .filter(|skew| skew.minor_differs || skew.found < skew.wanted)
        .collect();

    let manifest = std::fs::read_to_string(project.native_dir().join("Cargo.toml")).unwrap_or_default();
    if let (Ok(manifest), Ok(config)) = (manifest.parse::<DocumentMut>(), project.config()) {
        skews.extend(config.enabled_plugins().into_iter().filter_map(|plugin| {
            let requirement = requirement(plugin_item(&manifest, plugin.crate_name)?)?;
            let found = version_in_use(project, plugin.crate_name, requirement)?;
            let wanted = lowest_version(wanted_version(plugin))?;
            (found < wanted).then(|| Skew::new(plugin.crate_name, found, wanted))
        }));
    }
    skews
}

/// The oldest version of a crate in `Cargo.lock`, else the lowest its requirement names. `None`
/// when a `[patch]` replaces it, or when the requirement names no version, such as `*`.
fn version_in_use(project: &Project, crate_name: &str, requirement: &str) -> Option<Version> {
    let locked = project.locked(crate_name);
    if locked.is_empty() {
        return named_version(requirement);
    }
    locked.into_iter().filter(|(_, registry)| *registry).filter_map(|(version, _)| Version::parse(&version).ok()).min()
}

/// The lowest version a requirement names, or `None` for one without a lowest, such as `*`.
fn named_version(requirement: &str) -> Option<Version> {
    lowest_version(requirement).filter(|version| *version > Version::new(0, 0, 0))
}

/// The version of the library in the server, under its name today or `lairport`, its name before
/// 0.6. `init` asks for a minor version, so without a `Cargo.lock` this CLI's own counts as current.
fn library(project: &Project) -> Option<Version> {
    let mut texts: Vec<String> = cargo_files(project).into_iter().map(|(_, text)| text).collect();
    texts.extend(project.enclosing_workspace().and_then(|(manifest, _)| std::fs::read_to_string(manifest).ok()));
    let versions = texts.iter().filter_map(|text| text.parse::<DocumentMut>().ok()).flat_map(|doc| {
        let tables = [doc.get("dependencies"), doc.get("workspace").and_then(|w| w.get("dependencies"))];
        let dependencies = tables.into_iter().flatten().filter_map(Item::as_table_like).flat_map(|table| table.iter());
        dependencies
            .filter_map(|(key, item)| {
                let name = item.get("package").and_then(Item::as_str).unwrap_or(key);
                if ![PACKAGE_NAME, "lairport"].contains(&name) {
                    return None;
                }
                let requirement = requirement(item)?;
                if requirement == package_version() && project.locked(name).is_empty() {
                    return Some(cli_version());
                }
                version_in_use(project, name, requirement)
            })
            .collect::<Vec<_>>()
    });
    versions.min()
}

/// The `@lairport/core` version `package.json` asks for.
fn core(project: &Project) -> Option<Version> {
    let text = std::fs::read_to_string(project.path("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let version = ["dependencies", "devDependencies"].iter().find_map(|table| json.get(table)?.get(CORE_PACKAGE))?;
    named_version(version.as_str()?)
}

/// Each workflow that installs a set version of the CLI from crates.io, and that version. The
/// workflows are at the root of the repository, which can be above the app.
fn workflow_installs(project: &Project) -> Vec<(String, Version)> {
    let root = project.root.ancestors().find(|dir| dir.join(".git").exists()).unwrap_or(&project.root);
    let mut files: Vec<_> =
        std::fs::read_dir(root.join(".github/workflows")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "yml" || extension == "yaml"));
    files.sort();
    let mut installs = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let name = format!("lairport in {}", ui::relative(&path, root));
        installs.extend(text.lines().filter_map(installed_version).map(|version| (name.clone(), version)));
    }
    installs
}

/// The version in a workflow's `cargo install lairport --version 0.12.0`, or `None` for any other
/// line, a `--git` or `--path` install, and one that reads the recorded version.
fn installed_version(line: &str) -> Option<Version> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let command = line.split_once("cargo install ")?.1.split(['&', ';', '|']).next()?;
    let command = command.replace(['"', '\''], "");
    let words: Vec<&str> = command.split_whitespace().collect();
    if words.iter().any(|word| word.starts_with("--git") || word.starts_with("--path")) {
        return None;
    }
    let (_, at) = words
        .iter()
        .map(|word| word.split_once('@').map_or((*word, None), |(name, version)| (name, Some(version))))
        .find(|(name, _)| ["lairport", "lairport-cli"].contains(name))?;
    let flag = words.iter().enumerate().find_map(|(index, word)| match word.strip_prefix("--version")? {
        "" => words.get(index + 1).copied(),
        value => value.strip_prefix('='),
    });
    named_version(at.or(flag)?)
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
    let config_file = [lairport_config::FILE_NAME, lairport_config::LEGACY_FILE_NAME]
        .into_iter()
        .find(|name| project.path(name).exists())
        .unwrap_or(lairport_config::FILE_NAME);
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

    /// An app at `dir` whose files name `library`, `core`, `camera` and `cli` as their versions.
    fn app(dir: &Path, library: &str, core: &str, camera: &str, cli: &str) -> Project {
        let write = |path: &str, text: String| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "Cargo.toml",
            format!(
                "[package]\nname = \"acme\"\n\n[dependencies]\nlaravel-rust = \"0.5\"\nlairport = {{ package = \"lairport-laravel\", {library} }}\n"
            ),
        );
        write("package.json", format!("{{ \"dependencies\": {{ \"@lairport/core\": \"{core}\" }} }}"));
        write("lairport.toml", "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n[permissions]\ncamera = \"Scans receipts.\"\n[plugins]\ncamera = true\n".to_owned());
        write(
            "apps/native/Cargo.toml",
            format!("[target.'{}'.dependencies]\nlairport-camera = {camera}\n", crate::commands::sync::MOBILE_TARGET),
        );
        write(
            ".github/workflows/lairport.yml",
            format!("      run: cargo install lairport --version {cli} --locked\n"),
        );
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        Project::find(dir).unwrap()
    }

    /// The camera crate's version in the registry.
    fn camera() -> Version {
        let plugin = lairport_config::PLUGINS.iter().find(|plugin| plugin.key == "camera").unwrap();
        lowest_version(plugin.version).unwrap()
    }

    #[test]
    fn version_skew_lists_each_part_from_another_release() {
        let dir = tempfile::tempdir().unwrap();
        let version = |text: &str| Version::parse(text).unwrap();
        let project = app(dir.path(), "version = \"0.9\"", "^0.9.1", "\"0.1.0-alpha.1\"", "0.9.1");
        let expected = |library: &str| {
            [
                Skew::new("lairport-laravel", version(library), cli_version()),
                Skew::new("@lairport/core", version("0.9.1"), cli_version()),
                Skew::new("lairport in .github/workflows/lairport.yml", version("0.9.1"), cli_version()),
                Skew::new("lairport-camera", version("0.1.0-alpha.1"), camera()),
            ]
        };
        let skews = version_skew(&project);
        assert_eq!(skews, expected("0.9.0"));
        assert_eq!(skews.iter().map(|skew| skew.minor_differs).collect::<Vec<_>>(), [true, true, true, false]);

        // Cargo.lock says what the app builds with.
        let source = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        let lock = format!("version = 4\n\n[[package]]\nname = \"lairport-laravel\"\nversion = \"0.9.3\"\n{source}");
        std::fs::write(dir.path().join("Cargo.lock"), &lock).unwrap();
        assert_eq!(version_skew(&project), expected("0.9.3"));
        // A `[patch]` to a folder has no source there.
        std::fs::write(dir.path().join("Cargo.lock"), lock.replace(source, "")).unwrap();
        assert_eq!(version_skew(&project), expected("0.9.3")[1..]);
    }

    #[test]
    fn version_skew_is_empty_for_current_and_own_versions() {
        let dir = tempfile::tempdir().unwrap();
        let library = format!("version = \"{}\"", package_version());
        let (camera, cli) = (format!("\"{}\"", camera()), cli_version().to_string());
        assert_eq!(version_skew(&app(dir.path(), &library, CORE_VERSION, &camera, &cli)), []);
        let recorded = "\"$(cat apps/native/.lairport-version)\"";
        let own = "{ path = \"../camera\", version = \"0.1.0-alpha.1\" }";
        for core in ["file:../core", "workspace:^", "latest"] {
            let project = app(dir.path(), "path = \"../laravel\", version = \"0.9\"", core, own, recorded);
            assert_eq!(version_skew(&project), [], "{core}");
        }
    }

    #[test]
    fn the_cli_version_a_workflow_installs() {
        let version = Some(Version::new(0, 12, 0));
        for line in [
            "run: cargo install lairport --version 0.12.0 --locked",
            "    cargo install --locked --version=\"0.12.0\" lairport-cli && lairport sync --check",
            "- run: cargo install lairport@0.12.0",
        ] {
            assert_eq!(installed_version(line), version, "{line}");
        }
        for line in [
            "run: cargo install lairport --version \"$(cat apps/native/.lairport-version)\" --locked",
            "run: cargo install lairport --git https://github.com/acme/lairport --version 0.12.0",
            "run: cargo install --path ../lairport lairport --version 0.12.0",
            "run: cargo install lairport --locked",
            "run: cargo install tauri-cli --version 2.0.0",
            "# run: cargo install lairport --version 0.12.0",
        ] {
            assert_eq!(installed_version(line), None, "{line}");
        }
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
