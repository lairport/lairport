//! `lairport upgrade`: moves an app from any earlier Lairport release to this CLI's version. It
//! raises `lairport-laravel` and `@lairport/core`, writes the native files again, and updates the
//! lock files. An app from before Lairport 0.5 gets today's names first: `mobile.toml` becomes
//! `lairport.toml`, `apps/mobile` becomes `apps/native`, `resources/mobile` becomes
//! `resources/native`, and its `lairport` dependency becomes `lairport-laravel`.

use std::path::Path;

use miette::{IntoDiagnostic, Result, miette};
use semver::Version;
use toml_edit::{DocumentMut, Item, TableLike, value};

use crate::UpgradeArgs;
use crate::commands::init::{PACKAGE_NAME, package, package_version};
use crate::commands::sync::{self, plugin_item, raise, requirement, wanted_version};
use crate::process::Process;
use crate::project::{
    NATIVE_DIR, Project, RENAMED, cli_version, laravel_rust_range, laravel_rust_upgrade, lowest_version,
};
use crate::tauri::{CORE_PACKAGE, CORE_VERSION, PackageManager};
use crate::{skill, ui};

/// The library's crate name before Lairport 0.6, when `lairport` became the CLI.
const OLD_PACKAGE_NAME: &str = "lairport";

/// The library's crate name in `laravel-mobile-cli` 0.1, the CLI before Lairport.
const FIRST_PACKAGE_NAME: &str = "laravel-rust-mobile";

/// One line when the app depends on the `lairport` crate, the library's name before 0.6, or
/// `None` when it uses `lairport-laravel`.
pub fn warning(project: &Project) -> Option<String> {
    cargo_files(project).iter().any(|(_, text)| upgrade_cargo(text).is_ok_and(|updated| updated != *text)).then(|| {
        format!(
            "This app depends on the `lairport` crate, the library's name before Lairport 0.6. Run `lairport upgrade` to use `{PACKAGE_NAME}`."
        )
    })
}

/// The app's `Cargo.toml`, the server crate's when it has its own, and that of the workspace
/// around the app when it is a member of one, with their text.
fn cargo_files(project: &Project) -> Vec<(String, String)> {
    let server_dir = project.server_dir();
    let mut paths = vec!["Cargo.toml".to_owned()];
    if !server_dir.is_empty() {
        paths.push(format!("{server_dir}/Cargo.toml"));
    }
    let own_workspace = std::fs::read_to_string(project.path("Cargo.toml"))
        .is_ok_and(|text| text.parse::<DocumentMut>().is_ok_and(|doc| doc.contains_key("workspace")));
    if !own_workspace && let Some((_, prefix)) = project.enclosing_workspace() {
        paths.push(format!("{}Cargo.toml", "../".repeat(prefix.split('/').count())));
    }
    paths
        .into_iter()
        .filter_map(|path| Some((path.clone(), std::fs::read_to_string(project.path(&path)).ok()?)))
        .collect()
}

/// The crate each dependency of a `Cargo.toml` names, under any key, with its entry.
fn dependencies(doc: &DocumentMut) -> impl Iterator<Item = (&str, &Item)> {
    let tables = [doc.get("dependencies"), doc.get("workspace").and_then(|w| w.get("dependencies"))];
    let entries = tables.into_iter().flatten().filter_map(Item::as_table_like).flat_map(|table| table.iter());
    entries.map(|(key, item)| (item.get("package").and_then(Item::as_str).unwrap_or(key), item))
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
    let files = cargo_files(project);
    let docs: Vec<DocumentMut> = files.iter().filter_map(|(_, text)| text.parse().ok()).collect();
    let versions = docs.iter().flat_map(dependencies).filter_map(|(name, item)| {
        if ![PACKAGE_NAME, OLD_PACKAGE_NAME].contains(&name) {
            return None;
        }
        let requirement = requirement(item)?;
        if requirement == package_version() && project.locked(name).is_empty() {
            return Some(cli_version());
        }
        version_in_use(project, name, requirement)
    });
    versions.min()
}

/// The `@lairport/core` version `package.json` asks for.
fn core(project: &Project) -> Option<Version> {
    named_version(&core_requirement(&std::fs::read_to_string(project.path("package.json")).ok()?)?)
}

/// What a `package.json` asks for as `@lairport/core`, such as `^0.9.1` or `file:../core`.
fn core_requirement(package_json: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(package_json).ok()?;
    let version = ["dependencies", "devDependencies"].iter().find_map(|table| json.get(table)?.get(CORE_PACKAGE))?;
    version.as_str().map(str::to_owned)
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

/// An older version of Lairport the developer asks for exactly, which `upgrade` keeps.
struct Pin {
    name: &'static str,
    file: String,
    requirement: String,
    /// What to write there to upgrade it too.
    wanted: String,
}

pub fn run(cwd: &Path, args: UpgradeArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let skews = version_skew(&project);
    refuse_other_apps(&project, &skews)?;
    let from = older_release(&project, &skews)?;
    let (changes, pins) = plan(&project)?;
    let moves = changes.iter().any(|change| matches!(change, Change::Move(..)));
    // An app that moves to today's names has no apps/native to compare yet.
    let syncs = moves || !native_files(&project)?.writes.is_empty();
    let manager = PackageManager::detect(&project.root);
    let raises_core = changes.iter().any(|change| matches!(change, Change::Edit(path, _) if path == "package.json"));
    let installs = raises_core || core_lock_is_behind(&project);

    for pin in &pins {
        ui::warn(format!(
            "Kept `{}` at `{}` in {}, because you ask for that exact version. Set it to `{}` to upgrade it too.",
            pin.name, pin.requirement, pin.file, pin.wanted
        ));
    }
    let summary: Vec<String> = changes
        .iter()
        .map(|change| match change {
            Change::Move(old, new) => format!("move {old} to {new}"),
            Change::Edit(path, _) => format!("update {path}"),
        })
        .collect();
    let locked = locked_behind(&project, &pins);
    let mut commands: Vec<String> = Vec::new();
    if syncs {
        commands.push("lairport sync".to_owned());
    }
    commands.extend(locked.iter().map(|(name, _)| cargo_update(name).display()));
    if let Some(repair) = lock_repair(&project).map(|repair| repair.display())
        && !commands.contains(&repair)
    {
        commands.push(repair);
    }
    if installs && !args.no_install {
        commands.push(manager.install());
    }
    ui::data("dry_run", args.dry_run);
    ui::data("changes", &summary);
    ui::data("commands", &commands);

    if summary.is_empty() && commands.is_empty() {
        if installs {
            ui::warn(format!(
                "The lock file still has an older {CORE_PACKAGE} than package.json asks for. Run `{}`.",
                manager.install()
            ));
        } else if pins.is_empty() {
            ui::info(format!(
                "This app already uses Lairport {}. For a newer release, run `cargo install lairport` first.",
                cli_version()
            ));
        } else {
            ui::info(format!("The rest of this app already uses Lairport {}.", cli_version()));
        }
        return Ok(0);
    }
    if args.dry_run {
        ui::heading("lairport upgrade would:");
        for line in &summary {
            eprintln!("  {line}");
        }
        for command in &commands {
            eprintln!("  run {command}");
        }
        return Ok(0);
    }

    apply(&project, &changes)?;
    if syncs {
        let mut plan = native_files(&project)?;
        // `sync` would ask for this very command.
        plan.moved_from = None;
        for warning in &plan.warnings {
            ui::warn(warning);
        }
        sync::write(&plan)?;
        skill::remove_old_files(&project);
        ui::data("files", plan.writes.iter().map(|(path, _)| ui::relative(path, &project.root)).collect::<Vec<_>>());
        ui::success(format!("Generated {} files from {}.", plan.writes.len(), project.config_file()));
    }
    update_cargo_lock(&project, &pins)?;
    repair_lock(&project);
    if installs && !args.no_install {
        install_packages(&project, manager)?;
    }

    let middleware = project.server_path("src/http/middleware/handle_inertia_requests.rs");
    if std::fs::read_to_string(project.path(&middleware))
        .is_ok_and(|text| crate::source::without_comments(&text, b"\"").contains("Mobile::from"))
    {
        ui::info(format!(
            "Pages still get the `mobile` prop, which works until a later release removes it. To rename it, share `native => lairport::Native::from(request)` in {middleware} instead, then read `props.native` and import `native` from @lairport/core."
        ));
    }
    let what = if pins.is_empty() { "this app" } else { "the rest of this app" };
    let from = from.map(|from| format!(" from Lairport {from}")).unwrap_or_default();
    let to = if from.is_empty() { "to Lairport" } else { "to" };
    ui::success(format!("Upgraded {what}{from} {to} {}.", cli_version()));

    let install = manager.install();
    let mut steps = vec![
        ("git diff", "read what changed"),
        ("lairport doctor", "check the app and your toolchains"),
        ("lairport build", "build it with the new version"),
    ];
    if installs && args.no_install {
        steps.insert(0, (&install, "install the new @lairport/core"));
    }
    ui::next_steps(&steps);
    Ok(0)
}

/// Stops for an app this CLI cannot move: one from a newer release, from before Lairport, or on a
/// `laravel-rust` that Lairport no longer works with.
fn refuse_other_apps(project: &Project, skews: &[Skew]) -> Result<()> {
    project.require_current_cli()?;
    if let Some(newer) = skews.iter().find(|skew| skew.minor_differs && skew.found > skew.wanted) {
        return Err(miette!(
            code = "project::older_cli",
            help = format!("run `cargo install lairport --version {} --locked`", newer.found),
            "this app uses {} {}, and this is Lairport {}",
            newer.name,
            newer.found,
            cli_version()
        ));
    }
    let is_first = |text: &str| {
        text.parse::<DocumentMut>().is_ok_and(|doc| dependencies(&doc).any(|(name, _)| name == FIRST_PACKAGE_NAME))
    };
    if cargo_files(project).iter().any(|(_, text)| is_first(text)) {
        return Err(miette!(
            code = "upgrade::too_old",
            help = "run `lairport init` in a new branch and copy your settings",
            "this app was made with `laravel-mobile-cli` 0.1, which `upgrade` cannot move"
        ));
    }
    if let Some(version) = project.outdated_laravel_rust() {
        return Err(miette!(
            code = "upgrade::laravel_rust_outdated",
            help = laravel_rust_upgrade(),
            "this app uses laravel-rust {version}, and lairport works with {}",
            laravel_rust_range()
        ));
    }
    Ok(())
}

/// The release the app comes from, such as `0.9`, or the full version when only the patch is
/// older. `None` when it is this one, or from before 0.6, when the library had its own versions.
fn older_release(project: &Project, skews: &[Skew]) -> Result<Option<String>> {
    let library = skews.iter().find(|skew| skew.name == PACKAGE_NAME).map(|skew| skew.found.clone());
    let current = cli_version();
    let oldest = project.recorded_version()?.into_iter().chain(library).min();
    Ok(oldest.filter(|version| *version < current && (version.major, version.minor) >= (0, 6)).map(|version| {
        if (version.major, version.minor) == (current.major, current.minor) {
            version.to_string()
        } else {
            format!("{}.{}", version.major, version.minor)
        }
    }))
}

/// The files to move and edit, and the versions that stay because they are pinned.
fn plan(project: &Project) -> Result<(Vec<Change>, Vec<Pin>)> {
    let (mut changes, mut pins) = (Vec::new(), Vec::new());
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
        // `sync` needs a valid one, so say what is wrong before the first change.
        lairport_config::Config::parse(&updated, config_file)?;
        if updated != source {
            changes.push(Change::Edit(lairport_config::FILE_NAME.into(), updated));
        }
    }
    for (path, text) in cargo_files(project) {
        let renamed = if path == "Cargo.toml" { rename_member(&text)? } else { text.clone() };
        let (updated, pinned) = raise_library(&upgrade_cargo(&renamed)?)?;
        pins.extend(pinned.into_iter().map(|requirement| Pin {
            name: PACKAGE_NAME,
            file: path.clone(),
            requirement,
            wanted: package_version(),
        }));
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
        let (updated, pinned) = upgrade_package_json(&text);
        pins.extend(pinned.map(|requirement| Pin {
            name: CORE_PACKAGE,
            file: "package.json".to_owned(),
            requirement,
            wanted: CORE_VERSION.to_owned(),
        }));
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
    Ok((changes, pins))
}

fn apply(project: &Project, changes: &[Change]) -> Result<()> {
    for change in changes {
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
    Ok(())
}

/// What `lairport sync` would write.
fn native_files(project: &Project) -> Result<sync::Plan> {
    sync::plan_with(project, &project.config()?, project.recorded_version()?, skill::outdated(project))
}

/// The crates of Lairport and its plugins that `Cargo.lock` holds below the version this CLI
/// needs, each with the version it has. Pinned ones are left out, as Cargo cannot move them.
fn locked_behind(project: &Project, pins: &[Pin]) -> Vec<(String, Version)> {
    // Updating the library under its name from before 0.6 puts `lairport-laravel` in its place.
    let old = version_in_use(project, OLD_PACKAGE_NAME, "*").map(|found| (OLD_PACKAGE_NAME.to_owned(), found));
    let skews = version_skew(project).into_iter().filter(|skew| {
        skew.found < skew.wanted
            && !project.locked(&skew.name).is_empty()
            && !pins.iter().any(|pin| pin.name == skew.name)
    });
    old.into_iter().chain(skews.map(|skew| (skew.name, skew.found))).collect()
}

fn cargo_update(crate_name: &str) -> Process {
    Process::new("cargo", "cargo", &["update", "-p", crate_name], "")
}

/// Runs `cargo update` for each crate that `Cargo.lock` still holds at an older version.
fn update_cargo_lock(project: &Project, pins: &[Pin]) -> Result<()> {
    for (name, _) in locked_behind(project, pins) {
        // The update of a crate before it can move this one too.
        let Some((_, found)) = locked_behind(project, pins).into_iter().find(|(behind, _)| *behind == name) else {
            continue;
        };
        let update = cargo_update(&name);
        update.run(project).map_err(|error| {
            ui::error(error);
            miette!(
                code = "upgrade::cannot_update",
                help = "fix the error above, then run `lairport upgrade` again",
                "`{}` failed, so Cargo.lock still has {found}",
                update.display()
            )
        })?;
    }
    for (name, found) in locked_behind(project, pins) {
        ui::warn(format!(
            "Cargo.lock still has {name} {found}, because a requirement holds it back. Run `cargo tree -i {name}` to see whose."
        ));
    }
    Ok(())
}

/// The command that takes `Cargo.lock` back to one `laravel-rust` when it holds two, as after a
/// `cargo update` that gave `lairport-laravel` a newer one than the app asks for. `None` when it
/// holds one, or no `lairport-laravel` yet, which Cargo then cannot update.
pub fn lock_repair(project: &Project) -> Option<Process> {
    let two = project.locked_laravel_rust().len() > 1 && !project.locked(PACKAGE_NAME).is_empty();
    two.then(|| cargo_update(PACKAGE_NAME))
}

/// Runs [`lock_repair`]. A failure, such as without a network, is a warning: the caller's own work
/// is done, and only the server's build needs the repair.
pub fn repair_lock(project: &Project) {
    let Some(repair) = lock_repair(project) else { return };
    let failed = repair.run(project).is_err();
    let locked = project.locked_laravel_rust();
    if let [version] = locked.as_slice() {
        ui::success(format!("Cargo.lock has one laravel-rust again, {version}."));
        return;
    }
    let fix = if failed {
        format!("Fix the error above, then run `{}`.", repair.display())
    } else {
        let trees: Vec<String> =
            locked.iter().map(|version| format!("`cargo tree -i laravel-rust@{version}`")).collect();
        format!("Run {} to see which crates ask for them.", trees.join(" and "))
    };
    ui::warn(format!("Cargo.lock still has laravel-rust {}, so the server won't compile. {fix}", locked.join(" and ")));
}

fn install_packages(project: &Project, manager: PackageManager) -> Result<()> {
    let mut install = Process::new("install", manager.name(), &["install"], "");
    install.quiet = true;
    install.run(project).map_err(|error| {
        ui::error(error);
        miette!(
            code = "upgrade::install_failed",
            help = format!("fix the error above, then run `{}`", manager.install()),
            "`{}` failed, so node_modules still has the old {CORE_PACKAGE}",
            manager.install()
        )
    })
}

/// Whether the package manager's lock file was made for another `@lairport/core` range than the
/// one in `package.json`. Each of them records the range beside the name or on the line below.
fn core_lock_is_behind(project: &Project) -> bool {
    let package_json = std::fs::read_to_string(project.path("package.json")).unwrap_or_default();
    let Some(wanted) = core_requirement(&package_json).filter(|wanted| wanted == CORE_VERSION) else { return false };
    ["package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock"].iter().any(|name| {
        let Ok(lock) = std::fs::read_to_string(project.path(name)) else { return false };
        let lines: Vec<&str> = lock.lines().collect();
        !lines.iter().enumerate().any(|(at, line)| {
            line.split_once(CORE_PACKAGE).is_some_and(|(_, rest)| {
                rest.contains(&wanted) || lines.get(at + 1).is_some_and(|next| next.contains(&wanted))
            })
        })
    })
}

/// `package.json` with `@lairport/core` at this CLI's version when it asks for an older one, and
/// the older exact version it keeps instead, such as `0.9.1`.
fn upgrade_package_json(text: &str) -> (String, Option<String>) {
    let unchanged = (text.to_owned(), None);
    let Some(requirement) = core_requirement(text) else { return unchanged };
    if !named_version(&requirement).is_some_and(|version| version < cli_version()) {
        return unchanged;
    }
    // npm reads a full version without `^` as that one version.
    if Version::parse(requirement.trim_start_matches(['=', ' '])).is_ok() {
        return (text.to_owned(), Some(requirement));
    }
    // Edited as text, so the file keeps its formatting.
    let (key, old) = (format!("\"{CORE_PACKAGE}\""), format!("\"{requirement}\""));
    let mut parts = text.split(&key);
    let mut updated = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        updated.push_str(&key);
        let value = part.trim_start().strip_prefix(':').map(str::trim_start);
        match value.and_then(|value| value.strip_prefix(&old)) {
            Some(rest) => {
                updated.push_str(&part[..part.len() - rest.len() - old.len()]);
                updated.push_str(&format!("\"{CORE_VERSION}\"{rest}"));
            }
            None => updated.push_str(part),
        }
    }
    (updated, None)
}

/// `lairport.toml` with its schema comment and any path under `resources/mobile` moved.
fn upgrade_config(source: &str) -> String {
    source
        .replace("./apps/mobile/mobile.schema.json", "./apps/native/lairport.schema.json")
        .replace("\"resources/mobile/", "\"resources/native/")
}

fn parse_cargo(text: &str) -> Result<DocumentMut> {
    text.parse().map_err(|error| miette!(code = "upgrade::invalid_cargo_toml", "Cargo.toml is not valid TOML: {error}"))
}

/// `[dependencies]`, or `[workspace.dependencies]`.
fn dependencies_mut(doc: &mut DocumentMut, of_workspace: bool) -> Option<&mut dyn TableLike> {
    let table = if of_workspace { doc.get_mut("workspace")?.as_table_like_mut()? } else { doc.as_table_mut() };
    table.get_mut("dependencies")?.as_table_like_mut()
}

/// The app's `Cargo.toml` with `apps/native` in `[workspace] members`.
fn rename_member(text: &str) -> Result<String> {
    let mut doc = parse_cargo(text)?;
    if let Some(members) = doc.get_mut("workspace").and_then(|w| w.get_mut("members")).and_then(|m| m.as_array_mut()) {
        for member in members.iter_mut() {
            if member.as_str() == Some("apps/mobile") {
                let decor = member.decor().clone();
                *member = NATIVE_DIR.into();
                *member.decor_mut() = decor;
            }
        }
    }
    Ok(doc.to_string())
}

/// A `Cargo.toml` with `lairport-laravel` at this CLI's version wherever it asks for an older one,
/// and the older exact versions it keeps instead, such as `=0.9.1`.
fn raise_library(text: &str) -> Result<(String, Vec<String>)> {
    let mut doc = parse_cargo(text)?;
    let mut pins = Vec::new();
    for of_workspace in [false, true] {
        let Some(dependencies) = dependencies_mut(&mut doc, of_workspace) else { continue };
        for (key, item) in dependencies.iter_mut() {
            if item.get("package").and_then(Item::as_str).unwrap_or(key.get()) != PACKAGE_NAME {
                continue;
            }
            let Some(asked) = requirement(item).map(str::to_owned) else { continue };
            // `*` names no version, so only Cargo.lock holds it back.
            let Some(version) = named_version(&asked) else { continue };
            if !asked.trim_start().starts_with('=') {
                raise(item, &package_version());
            } else if version < cli_version() {
                pins.push(asked);
            }
        }
    }
    Ok((doc.to_string(), pins))
}

/// A `Cargo.toml` with the `lairport` dependency on `lairport-laravel`.
fn upgrade_cargo(text: &str) -> Result<String> {
    let mut doc = parse_cargo(text)?;
    for of_workspace in [false, true] {
        let Some(dependencies) = dependencies_mut(&mut doc, of_workspace) else { continue };
        let Some(dependency) = dependencies.get_mut("lairport") else { continue };
        rename_package(dependency);
    }
    Ok(doc.to_string())
}

/// Points a `lairport` dependency without `package` at `lairport-laravel`, since `lairport` is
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
        let new = upgrade_cargo(&rename_member(old).unwrap()).unwrap();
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
    fn lairport_laravel_moves_to_this_version_from_any_older_one() {
        let wanted = package_version();
        for old in ["0.6", "^0.9.1", "0.12.2", ">=0.7, <0.9", "~0.8.0"] {
            for text in [
                "[dependencies]\nlairport = { package = \"lairport-laravel\", version = \"OLD\" } # the app\n",
                "[dependencies]\nlairport-laravel = \"OLD\"\n",
                "[workspace.dependencies.native]\npackage = \"lairport-laravel\"\nversion = \"OLD\"\nfeatures = [\"a\"]\n",
            ] {
                let (new, pins) = raise_library(&text.replace("OLD", old)).unwrap();
                assert_eq!(new, text.replace("OLD", &wanted));
                assert!(pins.is_empty());
            }
        }
        // A newer one, one without a version, and the developer's own stay.
        for own in ["\"99.0\"", "\"*\"", "{ path = \"../laravel\", version = \"0.9\" }", "{ workspace = true }"] {
            let text = format!("[dependencies]\nlairport-laravel = {own}\n");
            assert_eq!(raise_library(&text).unwrap(), (text, Vec::new()));
        }
        let pinned = "[dependencies]\nlairport-laravel = \"=0.9.1\"\n";
        assert_eq!(raise_library(pinned).unwrap(), (pinned.to_owned(), vec!["=0.9.1".to_owned()]));
    }

    #[test]
    fn package_json_moves_lairport_core_to_this_version_from_any_older_one() {
        let text = |version: &str| {
            format!(
                "{{\n    \"files\": [\"@lairport/core\"],\n    \"dependencies\": {{\n\t\"@lairport/core\" : \"{version}\",\n\t\"react\": \"^0.9.1\"\n    }}\n}}\n"
            )
        };
        for old in ["^0.2.1", "^0.9.1", "~0.12.0", "0.8", "0.10.x", ">=0.7"] {
            assert_eq!(upgrade_package_json(&text(old)), (text(CORE_VERSION), None), "{old}");
        }
        for own in [CORE_VERSION, "^99.0.0", "file:../packages/mobile", "workspace:*", "latest", "*"] {
            assert_eq!(upgrade_package_json(&text(own)), (text(own), None), "{own}");
        }
        for pin in ["0.9.1", "=0.9.1"] {
            assert_eq!(upgrade_package_json(&text(pin)), (text(pin), Some(pin.to_owned())));
        }
    }

    #[test]
    fn a_package_lock_made_for_an_older_core_is_behind() {
        let dir = tempfile::tempdir().unwrap();
        let project = app(dir.path(), "version = \"0.9\"", CORE_VERSION, "\"0.1.0-alpha.1\"", "0.9.1");
        assert!(!core_lock_is_behind(&project), "no lock file");
        for (file, lock) in [
            ("package-lock.json", "\"dependencies\": {\n  \"@lairport/core\": \"^0.9.1\",\n"),
            ("pnpm-lock.yaml", "dependencies:\n  '@lairport/core':\n    specifier: ^0.9.1\n    version: 0.9.1\n"),
            ("yarn.lock", "\"@lairport/core@^0.9.1\":\n  version \"0.9.1\"\n"),
            ("yarn.lock", "\"@lairport/core@npm:^0.9.1\":\n  version: 0.9.1\n"),
            ("bun.lock", "\"dependencies\": {\n  \"@lairport/core\": \"^0.9.1\",\n"),
        ] {
            let path = dir.path().join(file);
            std::fs::write(&path, lock).unwrap();
            assert!(core_lock_is_behind(&project), "{lock}");
            std::fs::write(&path, lock.replace("^0.9.1", CORE_VERSION)).unwrap();
            assert!(!core_lock_is_behind(&project), "{lock}");
            std::fs::remove_file(path).unwrap();
        }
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
