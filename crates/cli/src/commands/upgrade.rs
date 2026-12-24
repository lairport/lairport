//! `lairport upgrade`: moves an app from any earlier Lairport release to this CLI's version. It
//! raises `lairport-laravel` and `@lairport/core`, writes the native files again, updates the lock
//! files, and has the app's workflows install the same CLI. An app from before Lairport 0.5 gets today's names first: `mobile.toml` becomes
//! `lairport.toml`, `apps/mobile` becomes `apps/native`, `resources/mobile` becomes
//! `resources/native`, and its `lairport` dependency becomes `lairport-laravel`. The old names in
//! the developer's own code are listed, not changed.

use std::ops::Range;
use std::path::{Path, PathBuf};

use lairport_config::{Config, LEGACY_FILE_NAME, PLUGINS};
use miette::{Result, miette};
use semver::{Version, VersionReq};
use toml_edit::{DocumentMut, Item, TableLike, value};

use crate::UpgradeArgs;
use crate::commands::init::{PACKAGE_NAME, package, package_version};
use crate::commands::sync::{self, plugin_item, raise, requirement, wanted_version};
use crate::process::Process;
use crate::project::{
    NATIVE_DIR, Project, RENAMED, VERSION_FILE, cli_version, laravel_rust_range, laravel_rust_upgrade, lowest_version,
};
use crate::source::{closing, open_brackets, without_comments};
use crate::tauri::{CORE_PACKAGE, CORE_VERSION, PackageManager};
use crate::{skill, ui};

/// The library's crate name before Lairport 0.6, when `lairport` became the CLI.
const OLD_PACKAGE_NAME: &str = "lairport";
/// The native app's manifest before Lairport 0.5.
const OLD_NATIVE_MANIFEST: &str = "apps/mobile/Cargo.toml";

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

/// The app's `Cargo.toml`, those of its workspace's members, the server crate's among them, and that
/// of the workspace around the app when it is a member of one, with their text.
fn cargo_files(project: &Project) -> Vec<(String, String)> {
    let server_dir = project.server_dir();
    let mut paths = vec!["Cargo.toml".to_owned()];
    if !server_dir.is_empty() {
        paths.push(format!("{server_dir}/Cargo.toml"));
    }
    let members = project.workspace_members();
    for dir in project.workspace_member_dirs() {
        // Cargo leaves out an excluded folder that a glob matches.
        let excluded = !members.contains(&dir) && project.workspace_excludes(&dir);
        let path = format!("{}/Cargo.toml", dir.trim_start_matches("./").trim_end_matches('/'));
        // A folder with a name from before 0.5 moves first. Its crates never had the library.
        let moves = RENAMED.iter().any(|(old, _)| path.starts_with(&format!("{old}/")));
        if dir != "." && !excluded && !moves && !paths.contains(&path) {
            paths.push(path);
        }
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

    /// Whether it is a plugin's crate, which has versions of its own.
    pub fn is_plugin(&self) -> bool {
        PLUGINS.iter().any(|plugin| plugin.crate_name == self.name)
    }

    /// What differs, such as `lairport-laravel is 0.12, and this CLI is 0.14`. Whole versions when
    /// only the patch does.
    pub fn sentence(&self) -> String {
        let shown = |version: &Version| match self.minor_differs {
            true => format!("{}.{}", version.major, version.minor),
            false => version.to_string(),
        };
        let verb = if self.is_plugin() { "needs" } else { "is" };
        format!("{} is {}, and this CLI {verb} {}", self.name, shown(&self.found), shown(&self.wanted))
    }
}

/// The command that brings the parts in `skews` and this CLI to one version.
pub fn skew_fix(project: &Project, skews: &[Skew]) -> String {
    // `upgrade` never lowers a version, and refuses an app that is newer than the CLI.
    if let Some(newer) = skews.iter().filter(|skew| skew.found > skew.wanted).max_by_key(|skew| &skew.found) {
        return format!("cargo install lairport --version {} --locked", newer.found);
    }
    match skews {
        [one] if only_lock_is_behind(project, one) => cargo_update(project, &one.name, &one.found).display(),
        _ => "lairport upgrade".to_owned(),
    }
}

/// Whether every `Cargo.toml` already allows the version this CLI needs, so `cargo update` is enough.
fn only_lock_is_behind(project: &Project, skew: &Skew) -> bool {
    if locked(project, &skew.name).is_empty() {
        return false;
    }
    let mut files = cargo_files(project);
    files.extend(
        std::fs::read_to_string(project.path(&format!("{NATIVE_DIR}/Cargo.toml"))).map(|text| (String::new(), text)),
    );
    let docs: Vec<DocumentMut> = files.iter().filter_map(|(_, text)| text.parse().ok()).collect();
    let direct = docs.iter().flat_map(dependencies).filter(|(name, _)| *name == skew.name).map(|(_, item)| item);
    let in_targets = docs.iter().filter_map(|doc| plugin_item(doc, &skew.name));
    direct
        .chain(in_targets)
        .filter_map(requirement)
        .all(|asked| VersionReq::parse(asked).is_ok_and(|asked| asked.matches(&skew.wanted)))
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

    // An app from before 0.5 has both under their old names until `upgrade` moves them.
    let read = |name: &str| std::fs::read_to_string(project.path(name));
    let manifest = read(&format!("{NATIVE_DIR}/Cargo.toml")).or_else(|_| read(OLD_NATIVE_MANIFEST));
    let config = project.config().or_else(|error| match read(LEGACY_FILE_NAME) {
        Ok(source) => Ok(Config::parse(&upgrade_config(&source), LEGACY_FILE_NAME)?),
        Err(_) => Err(error),
    });
    if let (Ok(manifest), Ok(config)) = (manifest.unwrap_or_default().parse::<DocumentMut>(), config) {
        skews.extend(config.enabled_plugins().into_iter().filter_map(|plugin| {
            let requirement = requirement(plugin_item(&manifest, plugin.crate_name)?)?;
            let found = version_in_use(project, plugin.crate_name, requirement)?;
            let wanted = lowest_version(wanted_version(plugin))?;
            (found < wanted).then(|| Skew::new(plugin.crate_name, found, wanted))
        }));
    }
    skews
}

/// Whether the server depends on this crate, under its name today or the one from before 0.6. Every
/// other crate `upgrade` moves is a plugin's, which only the native app depends on.
fn is_library(crate_name: &str) -> bool {
    [PACKAGE_NAME, OLD_PACKAGE_NAME].contains(&crate_name)
}

/// The versions of a crate in the `Cargo.lock` of the workspace that depends on it.
fn locked(project: &Project, crate_name: &str) -> Vec<(String, bool)> {
    if is_library(crate_name) { project.locked(crate_name) } else { project.native_locked(crate_name) }
}

/// The oldest version of a crate in `Cargo.lock`, else the lowest its requirement names. `None`
/// when a `[patch]` replaces it, or when the requirement names no version, such as `*`.
fn version_in_use(project: &Project, crate_name: &str, requirement: &str) -> Option<Version> {
    let locked = locked(project, crate_name);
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
        if !is_library(name) {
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
    asked_version(project, CORE_PACKAGE)
}

/// The version of an npm package that `package.json` asks for.
pub fn asked_version(project: &Project, package: &str) -> Option<Version> {
    npm_version(&package_requirement(&std::fs::read_to_string(project.path("package.json")).ok()?, package)?)
}

/// The lowest version an npm requirement names, of the newest range in one with `||`, which is the
/// one npm installs from.
fn npm_version(requirement: &str) -> Option<Version> {
    npm_ranges(requirement).iter().filter_map(|range| named_version(range)).max()
}

/// The ranges of an npm requirement as Cargo writes them: `>=0.9.1, <0.11` for `>=0.9.1 <0.11`, and
/// two for `^0.9.1 || ^0.10.0`. Empty for anything else, such as `latest` or `file:../core`.
fn npm_ranges(requirement: &str) -> Vec<String> {
    let range = |text: &str| {
        let text = text.split_once(" - ").map_or(text.to_owned(), |(from, to)| format!(">={from} <={to}"));
        let mut range = String::new();
        for word in text.split_whitespace() {
            // npm allows a space after the operator, and a `v` before the version.
            let version = word.trim_start_matches(['<', '>', '=', '^', '~']);
            let operator = &word[..word.len() - version.len()];
            if !range.is_empty() && !range.ends_with(['<', '>', '=', '^', '~']) {
                range.push_str(", ");
            }
            range.push_str(operator);
            range.push_str(version.strip_prefix('v').unwrap_or(version));
        }
        VersionReq::parse(&range).is_ok().then_some(range)
    };
    requirement.split("||").map(range).collect::<Option<_>>().unwrap_or_default()
}

/// What a `package.json` asks for as `@lairport/core`, such as `^0.9.1` or `file:../core`.
fn core_requirement(package_json: &str) -> Option<String> {
    package_requirement(package_json, CORE_PACKAGE)
}

/// What a `package.json` asks for as `package`.
fn package_requirement(package_json: &str, package: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(package_json).ok()?;
    let version = ["dependencies", "devDependencies"].iter().find_map(|table| json.get(table)?.get(package))?;
    version.as_str().map(str::to_owned)
}

/// The root of the repository, which can be above the app.
fn repository_root(project: &Project) -> &Path {
    project.root.ancestors().find(|dir| dir.join(".git").exists()).unwrap_or(&project.root)
}

/// The workflows at the root of the repository, with their text.
fn workflows(project: &Project) -> Vec<(PathBuf, String)> {
    let dir = repository_root(project).join(".github/workflows");
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "yml" || extension == "yaml"));
    files.sort();
    files.into_iter().filter_map(|path| Some((path.clone(), std::fs::read_to_string(path).ok()?))).collect()
}

/// Each workflow that installs a set version of the CLI from crates.io, and that version.
fn workflow_installs(project: &Project) -> Vec<(String, Version)> {
    let root = repository_root(project);
    let mut installs = Vec::new();
    for (path, text) in workflows(project) {
        let name = format!("lairport in {}", ui::relative(&path, root));
        installs.extend(cli_installs(&text).iter().filter_map(CliInstall::version).map(|found| (name.clone(), found)));
    }
    installs
}

/// A `cargo install lairport` from crates.io in a workflow.
struct CliInstall<'a> {
    /// `lairport` or `lairport-cli`, with the `@0.12.0` after it, and where that is in the file.
    package: &'a str,
    package_at: Range<usize>,
    /// The value of `--version` and where it is, with its quotes.
    flag: Option<(&'a str, Range<usize>)>,
    /// Whether it installs other crates too, which `--version` does not allow.
    with_others: bool,
    locked: bool,
    /// Whether it is inside double quotes, as in `run: "cargo install lairport"`.
    in_quotes: bool,
}

impl CliInstall<'_> {
    fn requirement(&self) -> Option<&str> {
        let version = self.package.split_once('@').map(|(_, version)| version);
        version.or(self.flag.as_ref().map(|(version, _)| *version)).map(|version| version.trim_matches(['"', '\'']))
    }

    /// The version it asks for, or `None` without one, or with an expression such as `$(cat ...)`.
    fn version(&self) -> Option<Version> {
        named_version(self.requirement()?)
    }

    /// The edit that makes it install `version`, a shell word.
    fn edit(&self, version: &str) -> (Range<usize>, String) {
        let locked = if self.locked { "" } else { " --locked" };
        let name = self.package.split('@').next().unwrap_or_default();
        match &self.flag {
            Some((_, at)) => (at.clone(), format!("{version}{locked}")),
            None if self.with_others => (self.package_at.clone(), format!("{name}@{version}{locked}")),
            None => (self.package_at.clone(), format!("{name} --version {version}{locked}")),
        }
    }
}

/// Every install of the CLI from crates.io in a workflow. Comments, step names, and `--git`,
/// `--path` and other registries' installs are left out.
fn cli_installs(text: &str) -> Vec<CliInstall<'_>> {
    const COMMAND: &str = "cargo install ";
    text.match_indices(COMMAND)
        .filter_map(|(at, _)| {
            let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
            let before = text[line..at].trim_start();
            let before = before.strip_prefix("- ").unwrap_or(before).trim_start();
            if before.starts_with('#') || before.contains(" #") || before.starts_with("name:") {
                return None;
            }
            let start = at + COMMAND.len();
            let install = cli_install(text, start..command_end(text, start), before)?;
            // Without a version, only what a shell runs counts, not a sentence that names the command.
            (install.requirement().is_some() || starts_command(before)).then_some(install)
        })
        .collect()
}

/// The install in `command`, the part of `text` after `cargo install`.
fn cli_install<'a>(text: &'a str, command: Range<usize>, before: &str) -> Option<CliInstall<'a>> {
    let words: Vec<(&str, Range<usize>)> = text[command.clone()]
        .split_whitespace()
        .take_while(|word| !word.starts_with('#'))
        .filter(|word| *word != "\\")
        .map(|word| shell_word(text, word))
        .collect();
    let elsewhere = ["--git", "--path", "--registry", "--index"];
    if words.iter().any(|(word, _)| elsewhere.iter().any(|flag| word.starts_with(flag))) {
        return None;
    }
    let package = words
        .iter()
        .position(|(word, _)| ["lairport", "lairport-cli"].contains(&word.split('@').next().unwrap_or_default()))?;
    let mut flag = None;
    let mut flag_value = None;
    for (index, (word, at)) in words.iter().enumerate() {
        match word.strip_prefix("--version").or_else(|| word.strip_prefix("--vers")) {
            Some("") => {
                flag_value = Some(index + 1);
                flag = words.get(index + 1).cloned();
            }
            Some(value) if value.starts_with('=') => {
                flag = text[at.clone()].split_once('=').map(|(_, value)| shell_word(text, value));
            }
            _ => {}
        }
    }
    let with_others = words
        .iter()
        .enumerate()
        .any(|(index, (word, _))| index != package && Some(index) != flag_value && !word.starts_with('-'));
    Some(CliInstall {
        package: words[package].0,
        package_at: words[package].1.clone(),
        flag,
        with_others,
        locked: words.iter().any(|(word, _)| *word == "--locked"),
        in_quotes: before.matches('"').count() % 2 == 1,
    })
}

/// The text of the shell word `word` of `text`, and its place with the quotes that are its own. A
/// quote or bracket that closes something from before the word is not part of it.
fn shell_word<'a>(text: &str, word: &'a str) -> (&'a str, Range<usize>) {
    let start = word.as_ptr() as usize - text.as_ptr() as usize;
    let mut own = word;
    while let Some(last) = own.chars().last()
        && ("`),}".contains(last) || ("\"'".contains(last) && own.matches(last).count() % 2 == 1))
    {
        own = &own[..own.len() - 1];
    }
    (own.trim_matches(['"', '\'']), start..start + own.len())
}

/// Where the shell command that goes on at `start` ends: at `&`, `;` or `|`, or at the end of a
/// line that neither ends in `\` nor has a flag on the line below it, as in folded YAML.
fn command_end(text: &str, start: usize) -> usize {
    text[start..]
        .char_indices()
        .map(|(at, character)| (start + at, character))
        .find(|(at, character)| match character {
            '&' | ';' | '|' => true,
            '\n' => {
                let next = text[at + 1..].trim_start_matches([' ', '\t']);
                let has_flag = next.starts_with("--") && !next.starts_with("---");
                !has_flag && !text[..*at].trim_end_matches('\r').ends_with('\\')
            }
            _ => false,
        })
        .map_or(text.len(), |(at, _)| at)
}

/// Whether a command starts after `before`, the text on its line, as after `run:` or `&&`.
fn starts_command(before: &str) -> bool {
    let before = before.strip_prefix("run:").unwrap_or(before).trim().trim_start_matches(['"', '\'']);
    let last = before.split_whitespace().last().unwrap_or_default();
    before.is_empty()
        || ["&&", "||", "then", "do", "else", "sudo", "time"].contains(&last)
        || last.ends_with([';', '('])
        || last.contains('=')
}

/// Whether the command at `at` in a workflow can read the version `lairport sync` records: after
/// the job's checkout, in the folder that wrote to.
fn can_read_record(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let Some(start) = before.rmatch_indices("steps:").map(|(at, _)| at).find(|at| {
        let line = before[..*at].rfind('\n').map_or(0, |newline| newline + 1);
        before[line..*at].trim().is_empty()
    }) else {
        return false;
    };
    // The lines of each step, without comments. A dash further in is a list or text of the step's.
    let mut steps: Vec<Vec<&str>> = Vec::new();
    let mut indent = None;
    for line in before[start..].lines().skip(1).filter(|line| !line.trim_start().starts_with('#')) {
        let text = line.trim_start();
        if text.starts_with('-') && *indent.get_or_insert(line.len() - text.len()) == line.len() - text.len() {
            steps.push(Vec::new());
        }
        if let Some(step) = steps.last_mut() {
            step.push(text);
        }
    }
    let Some((this, earlier)) = steps.split_last() else { return false };
    let is_app_checkout = |step: &Vec<&str>| {
        let has = |key: &str| step.iter().any(|line| line.contains(key));
        has("actions/checkout@") && !has("path:") && !has("repository:")
    };
    let moves = this.iter().any(|line| {
        let mut words = line.split(|c: char| c.is_whitespace() || ";&|()\"'".contains(c));
        words.any(|word| ["cd", "pushd"].contains(&word))
    });
    earlier.iter().any(is_app_checkout) && !moves
}

/// A workflow with each install of the CLI at the version `lairport sync` records, or at `number`
/// where a command can't read the record, as everywhere in a workflow that runs `elsewhere`. A
/// version from an expression is the developer's own.
fn upgrade_workflow(text: &str, number: &Version, elsewhere: bool) -> String {
    let mut updated = text.to_owned();
    for install in cli_installs(text).iter().rev() {
        if install.requirement().is_some_and(|version| version.starts_with('$')) {
            continue;
        }
        let version = if elsewhere || !can_read_record(text, install.package_at.start) {
            if install.version().is_some_and(|found| found >= *number) {
                continue;
            }
            number.to_string()
        } else if install.in_quotes {
            format!("$(cat {VERSION_FILE})")
        } else {
            format!("\"$(cat {VERSION_FILE})\"")
        };
        let (at, new) = install.edit(&version);
        updated.replace_range(at, &new);
    }
    updated
}

/// A name from before Lairport 0.5 in the developer's own code, which Lairport 0.9 removed.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
struct OldName {
    file: String,
    line: usize,
    old: String,
    new: String,
}

/// The characters that start a string in a script.
const JS_QUOTES: &[u8] = b"\"'`";

/// The old names in the server's Rust and the scripts under `resources/js`, as they are after
/// `changes`.
fn old_names(project: &Project, changes: &[Change]) -> Vec<OldName> {
    let read = |dir: &Path, extensions: &[&str]| -> Vec<(String, String)> {
        let walk = ignore::WalkBuilder::new(dir).require_git(false).build();
        let files = walk.flatten().map(ignore::DirEntry::into_path).filter(|path| {
            path.extension().is_some_and(|extension| extensions.iter().any(|wanted| extension == *wanted))
                && !path.components().any(|part| part.as_os_str() == "node_modules")
        });
        files
            .filter_map(|path| {
                let file = ui::relative(&path, &project.root);
                let edited = changes.iter().find_map(|change| match change {
                    Change::Edit(edited, text) if *edited == file => Some(text.clone()),
                    _ => None,
                });
                Some((file, edited.or_else(|| std::fs::read_to_string(&path).ok())?))
            })
            .collect()
    };
    let mut names = Vec::new();
    let mut add = |file: &str, text: &str, found: Vec<(usize, &str)>| {
        names.extend(found.into_iter().map(|(at, old)| OldName {
            file: file.to_owned(),
            line: text[..at].matches('\n').count() + 1,
            old: old.to_owned(),
            new: old.replace("Mobile", "Native").replace("mobile", "native"),
        }));
    };
    let mut server = read(&project.path(&project.server_dir()), &["rs"]);
    for (_, code) in &mut server {
        *code = without_comments(code, b"\"");
    }
    let own_prop = server.iter().any(|(_, code)| shares_own_mobile_prop(code));
    let own_functions: Vec<&str> = server.iter().flat_map(|(_, code)| functions(code)).collect();
    for (file, code) in &server {
        add(file, code, old_rust_names(code, &own_functions));
    }
    for (file, text) in read(&project.path("resources/js"), &["ts", "tsx", "js", "jsx", "vue", "svelte"]) {
        let code = without_comments(&without_html_comments(&text), JS_QUOTES);
        add(&file, &code, old_script_names(&code, own_prop));
    }
    names.sort();
    names.dedup();
    names
}

/// Each identifier in `code` and where it starts.
fn identifiers(code: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_part = |character: char| character.is_alphanumeric() || character == '_' || character == '$';
    code.split(move |character| !is_part(character))
        .filter(|word| !word.is_empty())
        .map(|word| (word.as_ptr() as usize - code.as_ptr() as usize, word))
}

/// The names of the functions `code` defines.
fn functions(code: &str) -> impl Iterator<Item = &str> {
    identifiers(code).zip(identifiers(code).skip(1)).filter(|((_, word), _)| *word == "fn").map(|(_, (_, name))| name)
}

/// The value that Rust shares as the `mobile` prop at `at`: in `props!`, as `mobile => value`,
/// `"mobile" => value` or `mobile` alone, or as `share("mobile", value)` or `with("mobile", value)`.
fn shared_value(code: &str, at: usize) -> Option<&str> {
    let after = &code[at + "mobile".len()..];
    let (key, after) = match code[..at].ends_with('"') {
        true => (at - 1, after.strip_prefix('"')?.trim_start()),
        false => (at, after.trim_start()),
    };
    let open = *open_brackets(code, key, b"\"")?.last()?;
    let call = code[..open].trim_end();
    let value = if !call.ends_with("props!") {
        let shares = key < at && identifiers(call).last().is_some_and(|(_, name)| ["share", "with"].contains(&name));
        after.strip_prefix(',').filter(|_| shares && code[open + 1..key].trim().is_empty())?
    } else if let Some(value) = after.strip_prefix("=>") {
        value
    } else if key == at
        && after.starts_with([',', '}', ')', ']'])
        && code[..at].trim_end().ends_with(['{', '(', '[', ','])
    {
        // The variable of that name.
        code.split_once("let mobile = ").map_or("mobile", |(_, value)| value)
    } else {
        return None;
    };
    let value = value.trim_start();
    Some(value.strip_prefix("lairport::").unwrap_or(value))
}

/// Whether the server shares a `mobile` prop that is not Lairport's, such as a phone number.
fn shares_own_mobile_prop(code: &str) -> bool {
    identifiers(code)
        .filter(|(_, word)| *word == "mobile")
        .filter_map(|(at, _)| shared_value(code, at))
        .any(|value| !value.starts_with("Mobile::") && !value.starts_with("Native::"))
}

/// The old names of the library in a Rust file: under `lairport::`, the methods of
/// `MobileRequest` unless the app has one of that name in `own_functions`, and the `mobile` prop.
fn old_rust_names<'a>(code: &'a str, own_functions: &[&str]) -> Vec<(usize, &'a str)> {
    const NAMES: [&str; 5] = ["Mobile", "mobile", "MobileServiceProvider", "MobileRequest", "MobileConfig"];
    const METHODS: [&str; 3] = ["is_mobile_app", "mobile_platform", "mobile_app_version"];
    let mut found = Vec::new();
    let mut uses_lairport = false;
    for (at, word) in identifiers(code) {
        if word == "mobile"
            && shared_value(code, at)
                .is_some_and(|value| value.starts_with("Mobile::") || value.starts_with("Native::"))
        {
            found.push((at, word));
        }
        if word != "lairport" {
            continue;
        }
        uses_lairport = true;
        let path = at + "lairport::".len();
        let Some(rest) = code.get(path..).filter(|_| code[at..].starts_with("lairport::")) else { continue };
        if rest.starts_with('{') {
            let group = &code[path..closing(code, path, b"\"").unwrap_or(code.len())];
            found.extend(imported(group).filter(|(_, name)| NAMES.contains(name)).map(|(at, name)| (path + at, name)));
        } else if let Some((0, name)) = identifiers(rest).next().filter(|(_, name)| NAMES.contains(name)) {
            found.push((at, &code[at..path + name.len()]));
        }
    }
    if uses_lairport {
        found.extend(identifiers(code).filter(|(at, word)| {
            METHODS.contains(word) && code[..*at].ends_with('.') && !own_functions.contains(word)
        }));
    }
    found
}

/// The names an import list takes from its package: not the new name after `as`, nor one from a
/// path of its own, such as `plugins::mobile`.
fn imported(list: &str) -> impl Iterator<Item = (usize, &str)> {
    identifiers(list).filter(|(at, _)| {
        let before = list[..*at].trim_end();
        !before.ends_with("::") && before.split_whitespace().last() != Some("as")
    })
}

/// The old names in a script: what it imports from `@lairport/core`, and the `mobile` page prop
/// unless the server shares one of its own.
fn old_script_names(code: &str, own_prop: bool) -> Vec<(usize, &str)> {
    const NAMES: [&str; 4] = ["mobile", "useMobile", "Mobile", "MobileProp"];
    let mut found = Vec::new();
    for (at, _) in code.match_indices(CORE_PACKAGE) {
        let before = code[..at].trim_end_matches(['"', '\'']).trim_end();
        let Some(list) = before.strip_suffix("from") else { continue };
        let Some(start) = list.rfind("import").max(list.rfind("export")) else { continue };
        let names = imported(&list[start..]).filter(|(_, name)| NAMES.contains(name));
        found.extend(names.map(|(at, name)| (start + at, name)));
    }
    if !own_prop {
        found.extend(page_prop_reads(code));
    }
    found
}

/// Where a script reads `mobile` from the page's props: those of `usePage()`, `page` or `$page`, or
/// of a variable that holds the page or its props. A component's own `props.mobile` is not one.
fn page_prop_reads(code: &str) -> Vec<(usize, &str)> {
    let (mut pages, mut props) = (Vec::new(), Vec::new());
    let mut found = Vec::new();
    // Twice, as a Vue template can use a variable above the script that names it.
    for _ in 0..2 {
        found.clear();
        for (at, word) in identifiers(code) {
            let before = code[..at].trim_end();
            let is_variable = !before.ends_with('.') || before.ends_with("...");
            let mut end = at + word.len();
            let mut has_props = false;
            if word == "usePage" {
                let Some(call) = call_end(code, end) else { continue };
                end = call;
            } else if is_variable && props.contains(&word) {
                has_props = true;
            } else if !["page", "$page"].contains(&word) && !(is_variable && pages.contains(&word)) {
                continue;
            }
            if !has_props && let Some((at, name)) = member(code, end).filter(|(_, name)| *name == "props") {
                (end, has_props) = (at + name.len(), true);
            }
            if let Some(read) = member(code, end) {
                found.extend(Some(read).filter(|(_, name)| has_props && *name == "mobile"));
                continue;
            }
            let Some(target) = assigned(code, at).filter(|_| !code[end..].trim_start().starts_with('[')) else {
                continue;
            };
            let start = target.as_ptr() as usize - code.as_ptr() as usize;
            let mobile = |pattern: usize| keys(code, pattern).into_iter().filter(|(_, key)| *key == "mobile");
            match (target.starts_with('{'), has_props) {
                (true, true) => found.extend(mobile(start)),
                (false, true) => props.push(target),
                (false, false) => pages.push(target),
                (true, false) => {
                    for (at, key) in keys(code, start).into_iter().filter(|(_, key)| *key == "props") {
                        let after = &code[at + key.len()..];
                        let value = after.trim_start().strip_prefix(':').map(str::trim_start);
                        match value {
                            Some(value) if value.starts_with('{') => {
                                found.extend(mobile(value.as_ptr() as usize - code.as_ptr() as usize));
                            }
                            Some(value) => props.extend(identifiers(value).next().map(|(_, name)| name)),
                            None => props.push(key),
                        }
                    }
                }
            }
        }
    }
    found
}

/// The property read at `at` in a script, such as `props` in `.props`, `?.props` or `!.props`.
fn member(code: &str, at: usize) -> Option<(usize, &str)> {
    let rest = code[at..].trim_start().trim_start_matches('!');
    let rest = rest.strip_prefix("?.").or_else(|| rest.strip_prefix('.'))?.trim_start();
    let (first, name) = identifiers(rest).next()?;
    (first == 0).then_some((rest.as_ptr() as usize - code.as_ptr() as usize, name))
}

/// The end of a call whose function name ends at `at`, past type arguments such as `<PageProps>`.
fn call_end(code: &str, at: usize) -> Option<usize> {
    let mut open = at + code[at..].find(|c: char| !c.is_whitespace())?;
    if code[open..].starts_with('<') {
        let mut depth = 0;
        let (close, _) = code[open..].char_indices().find(|(at, character)| {
            match character {
                '<' => depth += 1,
                '>' if !code[..open + at].ends_with('=') => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        open += close + 1;
        open += code[open..].find(|c: char| !c.is_whitespace())?;
    }
    if code[open..].starts_with('(') { closing(code, open, JS_QUOTES).map(|close| close + 1) } else { None }
}

/// What a `const`, `let` or `var` gives the value at `at`: a name, or a pattern such as `{ props }`.
fn assigned(code: &str, at: usize) -> Option<&str> {
    let before = code[..at].trim_end_matches(|c: char| c == '(' || c.is_whitespace()).strip_suffix('=')?;
    let (at, word) = identifiers(before).filter(|(_, word)| ["const", "let", "var"].contains(word)).last()?;
    let declared = before[at + word.len()..].trim_start();
    let end = match declared.starts_with('{') {
        true => closing(declared, 0, JS_QUOTES)? + 1,
        false => identifiers(declared).next().filter(|(at, _)| *at == 0)?.1.len(),
    };
    let annotation = declared[end..].trim_start();
    (annotation.is_empty() || annotation.starts_with(':')).then_some(&declared[..end])
}

/// The keys that the destructuring pattern at `open` takes, not the names it gives them.
fn keys(code: &str, open: usize) -> Vec<(usize, &str)> {
    let Some(close) = closing(code, open, JS_QUOTES) else { return Vec::new() };
    let pattern = &code[open..close];
    identifiers(pattern)
        .filter(|(at, _)| {
            pattern[..*at].trim_end().ends_with(['{', ','])
                && open_brackets(pattern, *at, JS_QUOTES).is_some_and(|open| open.len() == 1)
        })
        .map(|(at, key)| (open + at, key))
        .collect()
}

/// `text` with the comments of a Vue or Svelte template blanked at the same offsets.
fn without_html_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("<!--") {
        let Some(end) = comment.find("-->").map(|end| end + "-->".len()) else { break };
        out.push_str(before);
        out.push_str("    ");
        out.extend(comment[..end].bytes().map(|byte| if byte == b'\n' { '\n' } else { ' ' }));
        rest = &comment[end..];
    }
    out + rest
}

/// Lists the old names the developer has to change. Returns the exit code: 1 while any is left.
fn list_old_names(names: &[OldName]) -> u8 {
    if names.is_empty() {
        return 0;
    }
    ui::warn("Lairport 0.9 removed these names. Rename them, then run `lairport upgrade` again:");
    for OldName { file, line, old, new } in names {
        ui::err_line(format_args!("  {file}:{line}  `{old}` is now `{new}`"));
    }
    1
}

/// A change `upgrade` makes, as `--dry-run` prints it.
enum Change {
    Move(&'static str, &'static str),
    Edit(String, String),
    Remove(String),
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
    let native = if moves { None } else { Some(native_files(&project)?) };
    let syncs = native.as_ref().is_none_or(|plan| !plan.is_empty());
    let splits = native.is_some_and(|plan| plan.split.is_some());
    let manager = PackageManager::detect(&project.root);
    let raises_core = changes.iter().any(|change| matches!(change, Change::Edit(path, _) if path == "package.json"));
    let installs = raises_core || core_lock_is_behind(&project);

    for pin in &pins {
        ui::warn(format!(
            "Kept `{}` at `{}` in {}, because you ask for that exact version. Set it to `{}` to upgrade it too.",
            pin.name, pin.requirement, pin.file, pin.wanted
        ));
    }
    let mut summary: Vec<String> = changes
        .iter()
        .map(|change| match change {
            Change::Move(old, new) => format!("move {old} to {new}"),
            Change::Edit(path, _) => format!("update {path}"),
            Change::Remove(path) => format!("remove {path}"),
        })
        .collect();
    if splits {
        summary.push(format!("move {NATIVE_DIR} to its own Cargo workspace"));
    }
    let locked = locked_behind(&project, &pins);
    let mut commands: Vec<String> = Vec::new();
    if syncs {
        commands.push("lairport sync".to_owned());
    }
    commands.extend(locked.iter().map(|(name, found)| {
        let mut update = cargo_update(&project, name, found);
        if splits && !is_library(name) {
            update.dir = NATIVE_DIR.to_owned();
        }
        update.display()
    }));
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
    let old_names = old_names(&project, &changes);
    ui::data("old_names", &old_names);
    if args.dry_run {
        let commands = commands.iter().map(|command| format!("run {command}"));
        ui::plan("lairport upgrade would:", &summary.iter().cloned().chain(commands).collect::<Vec<_>>());
    }

    if summary.is_empty() && commands.is_empty() {
        if installs {
            ui::warn(format!(
                "The lock file still has an older {CORE_PACKAGE} than package.json asks for. Run `{}`.",
                manager.install()
            ));
        } else if !old_names.is_empty() {
            // The list below says what is left.
        } else if pins.is_empty() {
            ui::info(format!(
                "This app already uses Lairport {}. For a newer release, run `cargo install lairport` first.",
                cli_version()
            ));
        } else {
            ui::info(format!("The rest of this app already uses Lairport {}.", cli_version()));
        }
        return Ok(list_old_names(&old_names));
    }
    if args.dry_run {
        return Ok(list_old_names(&old_names));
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
        ui::data("files", plan.files(&project));
        if !plan.is_empty() {
            ui::success(plan.updated(&project));
        }
    }
    let held_back = update_cargo_lock(&project, &pins)?;
    repair_lock(&project);
    if installs && !args.no_install {
        install_packages(&project, manager)?;
    }

    let all = pins.is_empty() && !held_back;
    if !all && summary.is_empty() && !syncs && !installs {
        ui::info(format!("The rest of this app already uses Lairport {}.", cli_version()));
        return Ok(list_old_names(&old_names));
    }
    let what = if all { "this app" } else { "the rest of this app" };
    let from = from.map(|from| format!(" from Lairport {from}")).unwrap_or_default();
    let to = if from.is_empty() { "to Lairport" } else { "to" };
    ui::success(format!("Upgraded {what}{from} {to} {}.", cli_version()));

    if !old_names.is_empty() {
        return Ok(list_old_names(&old_names));
    }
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
        // The Xcode and Gradle projects hold the old directory's absolute paths; `dev` and `build`
        // create them again.
        if new == NATIVE_DIR && from.join("gen").exists() {
            refuse_tracked_gen(project, &format!("{old}/gen"))?;
            changes.push(Change::Remove(format!("{NATIVE_DIR}/gen")));
        }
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
    let above = project.root.strip_prefix(repository_root(project)).map_or(0, |inside| inside.components().count());
    let number = cli_version();
    for (path, text) in workflows(project) {
        // The record's path is wrong in a repository above the app, and in a step that runs elsewhere.
        let elsewhere = above > 0 || text.contains("working-directory:");
        let updated = upgrade_workflow(&text, &number, elsewhere);
        if updated != text {
            let path = ui::relative(&path, repository_root(project));
            changes.push(Change::Edit(format!("{}{path}", "../".repeat(above)), updated));
        }
    }
    Ok((changes, pins))
}

/// Stops when Git tracks files in the generated projects, since `upgrade` deletes them and the
/// developer may have changed them, or when Git can't say.
fn refuse_tracked_gen(project: &Project, dir: &str) -> Result<()> {
    if !repository_root(project).join(".git").exists() {
        return Ok(());
    }
    let listed = std::process::Command::new("git").args(["ls-files", "--", dir]).current_dir(&project.root).output();
    let listed = match listed {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        Ok(out) => Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("it gave no reason").to_owned()),
        Err(error) => Err(format!("git did not start: {error}")),
    };
    let listed = listed.map_err(|why| {
        miette!(
            code = "upgrade::git_failed",
            help = "run `git status` to see how to fix it, then run `lairport upgrade` again",
            "`upgrade` deletes {dir}, and Git can't tell whether it tracks files there: {why}"
        )
    })?;
    let Some(first) = listed.lines().next() else { return Ok(()) };
    Err(miette!(
        code = "upgrade::tracked_gen",
        help = format!(
            "move your changes there into a Tauri plugin, run `git rm -r --cached {dir}`, then run `lairport upgrade` again"
        ),
        "Git tracks files in {dir}, such as {first}, and `upgrade` deletes that folder"
    ))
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
                project.write(path, updated)?;
                ui::success(format!("Updated {path}."));
            }
            Change::Remove(path) => match std::fs::remove_dir_all(project.path(path)) {
                Ok(()) => {
                    ui::info(format!("Removed {path}; the next `lairport dev` or `lairport build` creates it again."))
                }
                Err(error) => ui::warn(format!(
                    "Couldn't remove all of {path}: {error}. Delete it before the next `lairport dev` or `lairport build`."
                )),
            },
        }
    }
    Ok(())
}

/// What `lairport sync` would write.
fn native_files(project: &Project) -> Result<sync::Plan> {
    sync::plan(project, &project.config()?, None)
}

/// The crates of Lairport and its plugins that `Cargo.lock` holds below the version this CLI
/// needs, each with the version it has. Pinned ones are left out, as Cargo cannot move them.
fn locked_behind(project: &Project, pins: &[Pin]) -> Vec<(String, Version)> {
    // Updating the library under its name from before 0.6 puts `lairport-laravel` in its place.
    let old = version_in_use(project, OLD_PACKAGE_NAME, "*").map(|found| (OLD_PACKAGE_NAME.to_owned(), found));
    let skews = version_skew(project).into_iter().filter(|skew| {
        skew.found < skew.wanted
            && !locked(project, &skew.name).is_empty()
            && !pins.iter().any(|pin| pin.name == skew.name)
    });
    old.into_iter().chain(skews.map(|skew| (skew.name, skew.found))).collect()
}

/// `cargo <args> <crate_name>`, run in the workspace that depends on the crate. With several
/// versions in `Cargo.lock`, Cargo needs to know which: `<crate_name>@<version>`.
fn cargo(project: &Project, args: &[&str], crate_name: &str, version: &str) -> Process {
    let native = !is_library(crate_name) && project.native_workspace();
    let dir = if native { project.native_dir_name() } else { "" };
    let mut command = Process::new("cargo", "cargo", args, dir);
    let several = locked(project, crate_name).len() > 1;
    command.args.push(if several { format!("{crate_name}@{version}") } else { crate_name.to_owned() });
    command
}

fn cargo_update(project: &Project, crate_name: &str, version: &Version) -> Process {
    cargo(project, &["update", "-p"], crate_name, &version.to_string())
}

/// The `Cargo.lock` a Cargo command works on, relative to the root.
fn lock_name(command: &Process) -> String {
    if command.dir.is_empty() { "Cargo.lock".to_owned() } else { format!("{}/Cargo.lock", command.dir) }
}

/// Runs `cargo update` for each crate that `Cargo.lock` still holds at an older version, and
/// returns whether one stays there.
fn update_cargo_lock(project: &Project, pins: &[Pin]) -> Result<bool> {
    // Read again after each update, which can move other crates too, or leave another old version.
    let mut tried = Vec::new();
    while let Some(behind) = locked_behind(project, pins).into_iter().find(|behind| !tried.contains(behind)) {
        let (name, found) = &behind;
        let update = cargo_update(project, name, found);
        update.run(project).map_err(|error| {
            ui::error(error);
            miette!(
                code = "upgrade::cannot_update",
                help = "fix the error above, then run `lairport upgrade` again",
                "`{}` failed, so {} still has {found}",
                update.display(),
                lock_name(&update)
            )
        })?;
        tried.push(behind);
    }
    let held_back = locked_behind(project, pins);
    for (name, found) in &held_back {
        // Without these flags, Cargo looks only at the root crate, built for this machine.
        let tree = cargo(project, &["tree", "--workspace", "--target", "all", "-i"], name, &found.to_string());
        ui::warn(format!(
            "{} still has {name} {found}, because a requirement holds it back. Run `{}` to see whose.",
            lock_name(&tree),
            tree.display()
        ));
    }
    Ok(!held_back.is_empty())
}

/// The command that takes `Cargo.lock` back to one `laravel-rust` when it holds two, as after a
/// `cargo update` that gave `lairport-laravel` a newer one than the app asks for. `None` when it
/// holds one, or no `lairport-laravel` yet, which Cargo then cannot update.
pub fn lock_repair(project: &Project) -> Option<Process> {
    if project.locked_laravel_rust().len() < 2 {
        return None;
    }
    let locked = project.locked(PACKAGE_NAME);
    let mut versions = locked.iter().map(|(version, _)| version);
    let mut repair = cargo(project, &["update", "-p"], PACKAGE_NAME, versions.next()?);
    repair.args.extend(versions.flat_map(|version| ["-p".to_owned(), format!("{PACKAGE_NAME}@{version}")]));
    Some(repair)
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
            locked.iter().map(|version| format!("`cargo tree --workspace -i laravel-rust@{version}`")).collect();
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
/// one in `package.json`. Each of them records the range beside the name or on the line below, but
/// for Bun's binary one, which has the two in different places.
fn core_lock_is_behind(project: &Project) -> bool {
    let package_json = std::fs::read_to_string(project.path("package.json")).unwrap_or_default();
    let Some(wanted) = core_requirement(&package_json).filter(|wanted| wanted == CORE_VERSION) else { return false };
    let Some(path) = PackageManager::lock_file(&project.root) else { return false };
    let Ok(lock) = std::fs::read(&path) else { return false };
    if path.extension().is_some_and(|extension| extension == "lockb") {
        return !lock.windows(wanted.len()).any(|bytes| bytes == wanted.as_bytes());
    }
    let lock = String::from_utf8_lossy(&lock);
    let lines: Vec<&str> = lock.lines().collect();
    !lines.iter().enumerate().any(|(at, line)| {
        line.split_once(CORE_PACKAGE).is_some_and(|(_, rest)| {
            rest.contains(&wanted) || lines.get(at + 1).is_some_and(|next| next.contains(&wanted))
        })
    })
}

/// `package.json` with `@lairport/core` at this CLI's version when it asks for an older one, and
/// the older exact version it keeps instead, such as `0.9.1`.
fn upgrade_package_json(text: &str) -> (String, Option<String>) {
    let unchanged = (text.to_owned(), None);
    let Some(requirement) = core_requirement(text) else { return unchanged };
    let is_older = match npm_version(&requirement) {
        Some(version) => version < cli_version(),
        // Without a lowest version, as in `<0.11`, it is older when it doesn't allow this one.
        None => {
            let ranges = npm_ranges(&requirement);
            let release = Version { pre: semver::Prerelease::EMPTY, ..cli_version() };
            let allows = |range: &String| VersionReq::parse(range).is_ok_and(|range| range.matches(&release));
            !ranges.is_empty() && !ranges.iter().any(allows)
        }
    };
    if !is_older {
        return unchanged;
    }
    // npm reads a full version without `^` as that one version.
    if Version::parse(requirement.trim().trim_start_matches(['=', 'v', ' '])).is_ok() {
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
        assert!(skews[..3].iter().all(|skew| skew.minor_differs));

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
    fn a_skew_says_what_differs_and_how_to_fix_it() {
        let dir = tempfile::tempdir().unwrap();
        let library = format!("version = \"{}\"", package_version());
        let project = app(dir.path(), &library, CORE_VERSION, &format!("\"{}\"", camera()), &cli_version().to_string());
        let version = |text: &str| Version::parse(text).unwrap();
        let skew = |name: &str, found: &str, wanted: &str| Skew::new(name, version(found), version(wanted));

        let old = skew(PACKAGE_NAME, "0.12.1", "0.14.0");
        assert_eq!(old.sentence(), "lairport-laravel is 0.12, and this CLI is 0.14");
        assert_eq!(
            skew(PACKAGE_NAME, "0.14.0", "0.14.2").sentence(),
            "lairport-laravel is 0.14.0, and this CLI is 0.14.2"
        );
        assert_eq!(
            skew("lairport-camera", "0.1.0", "0.2.0").sentence(),
            "lairport-camera is 0.1, and this CLI needs 0.2"
        );
        assert_eq!(skew_fix(&project, std::slice::from_ref(&old)), "lairport upgrade", "nothing is locked");
        let newer = skew(CORE_PACKAGE, "0.15.0", "0.14.0");
        assert_eq!(skew_fix(&project, &[old, newer]), "cargo install lairport --version 0.15.0 --locked");

        let source = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        let lock = |name: &str| format!("version = 4\n\n[[package]]\nname = \"{name}\"\nversion = \"0.0.1\"\n{source}");
        for name in [PACKAGE_NAME, "lairport-camera"] {
            std::fs::write(dir.path().join("Cargo.lock"), lock(name)).unwrap();
            let [behind] = &version_skew(&project)[..] else { panic!("only {name} is behind") };
            assert_eq!(skew_fix(&project, std::slice::from_ref(behind)), format!("cargo update -p {name}"));
        }
        // A requirement that doesn't allow the wanted version has to change first.
        app(dir.path(), "version = \"0.0.1\"", CORE_VERSION, "\"=0.0.1\"", &cli_version().to_string());
        for name in [PACKAGE_NAME, "lairport-camera"] {
            std::fs::write(dir.path().join("Cargo.lock"), lock(name)).unwrap();
            let skews = version_skew(&project);
            let behind = skews.iter().find(|skew| skew.name == name).unwrap();
            assert_eq!(skew_fix(&project, std::slice::from_ref(behind)), "lairport upgrade", "{name}");
        }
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
        let installed = |line: &str| cli_installs(line).first().and_then(CliInstall::version);
        let version = Some(Version::new(0, 12, 0));
        for line in [
            "run: cargo install lairport --version 0.12.0 --locked",
            "    cargo install --locked --version=\"0.12.0\" lairport-cli && lairport sync --check",
            "- run: cargo install lairport@0.12.0",
        ] {
            assert_eq!(installed(line), version, "{line}");
        }
        for line in [
            "run: cargo install lairport --version \"$(cat apps/native/.lairport-version)\" --locked",
            "run: cargo install lairport --git https://github.com/acme/lairport --version 0.12.0",
            "run: cargo install --path ../lairport lairport --version 0.12.0",
            "run: cargo install lairport --locked",
            "run: cargo install tauri-cli --version 2.0.0",
            "# run: cargo install lairport --version 0.12.0",
        ] {
            assert_eq!(installed(line), None, "{line}");
        }
    }

    #[test]
    fn a_workflow_installs_the_recorded_version() {
        /// The step `text` after the job's checkout.
        fn upgraded(text: &str) -> String {
            let checkout = "steps:\n- uses: actions/checkout@v7\n- if: true\n";
            let updated = upgrade_workflow(&format!("{checkout}{text}"), &Version::new(0, 14, 0), false);
            updated.strip_prefix(checkout).unwrap().to_owned()
        }
        let recorded = "\"$(cat apps/native/.lairport-version)\"";
        for (old, new) in [
            (
                "run: cargo install lairport --version 0.12.0 --locked",
                "run: cargo install lairport --version NEW --locked",
            ),
            ("- run: cargo install lairport", "- run: cargo install lairport --version NEW --locked"),
            ("- run: cargo install lairport-cli@0.12.0", "- run: cargo install lairport-cli --version NEW --locked"),
            (
                "cargo install --locked --version=\"0.12.0\" lairport && lairport sync --check",
                "cargo install --locked --version=NEW lairport && lairport sync --check",
            ),
            (
                "cargo install lairport \\\n    --version '0.12.0' \\\n    --locked\n",
                "cargo install lairport \\\n    --version NEW \\\n    --locked\n",
            ),
            (
                "run: >\n  cargo install lairport\n  --version 0.12.0\n  --locked\n",
                "run: >\n  cargo install lairport\n  --version NEW\n  --locked\n",
            ),
            (
                "command -v lairport || cargo install lairport --locked # the CLI",
                "command -v lairport || cargo install lairport --version NEW --locked # the CLI",
            ),
            ("cargo install --locked cargo-nextest lairport", "cargo install --locked cargo-nextest lairport@NEW"),
            ("run: 'cargo install lairport --version 0.12.0'", "run: 'cargo install lairport --version NEW --locked'"),
        ] {
            let new = new.replace("NEW", recorded);
            assert_eq!(upgraded(old), new);
            assert_eq!(upgraded(&new), new, "a second run changes nothing");
        }
        // A double quote would end the YAML string.
        assert_eq!(
            upgraded("run: \"cargo install lairport --version 0.12.0\""),
            "run: \"cargo install lairport --version $(cat apps/native/.lairport-version) --locked\""
        );
        for own in [
            "cargo install lairport --git https://github.com/acme/lairport --version 0.12.0",
            "cargo install --path ../lairport lairport",
            "cargo install lairport --registry acme",
            "cargo install lairport --version ${{ matrix.lairport }}",
            "cargo install tauri-cli --version 2.0.0",
            "- name: cargo install lairport",
            "# cargo install lairport --version 0.12.0",
            "echo \"Run cargo install lairport first\"",
        ] {
            assert_eq!(upgraded(own), own);
        }
    }

    #[test]
    fn a_step_that_cannot_read_the_record_gets_the_version_number() {
        let checkout = "      - uses: actions/checkout@v7\n";
        let other_job = format!("  test:\n    steps:\n{checkout}  native:\n    steps:\n");
        let own = "      - uses: actions/cache@v5\n        with:\n          path: ~/.cargo\n      # path: app\n";
        let install = |version: &str| format!("cargo install lairport --version {version} --locked\n");
        for (before, reads) in [
            (format!("{other_job}{checkout}{own}      - run: "), true),
            (format!("{other_job}{checkout}      - run: |\n          - text\n          "), true),
            (format!("{other_job}{checkout}      - run: cd /tmp\n      - run: "), true),
            (format!("{other_job}      - run: "), false),
            (format!("{other_job}      # - uses: actions/checkout@v7\n      - run: "), false),
            (format!("{other_job}{checkout}        with:\n          path: app\n      - run: "), false),
            (format!("{other_job}{checkout}        with: {{ repository: acme/ci }}\n      - run: "), false),
            (format!("{other_job}{checkout}      - run: cd /tmp && "), false),
            (format!("{other_job}{checkout}      - run: |\n          cd /tmp\n          "), false),
        ] {
            let new = if reads { "\"$(cat apps/native/.lairport-version)\"" } else { "0.14.0" };
            let updated =
                upgrade_workflow(&format!("{before}{}{checkout}", install("0.12.0")), &Version::new(0, 14, 0), false);
            assert_eq!(updated, format!("{before}{}{checkout}", install(new)));
        }
    }

    #[test]
    fn a_workflow_above_the_app_gets_the_version_number() {
        let number = Version::new(0, 14, 0);
        let line = |version: &str| format!("run: cargo install lairport --version {version} --locked");
        assert_eq!(upgrade_workflow(&line("0.12.0"), &number, true), line("0.14.0"));
        for current in ["0.14.0", "0.14.1", "\"$(cat shop/apps/native/.lairport-version)\""] {
            assert_eq!(upgrade_workflow(&line(current), &number, true), line(current));
        }
    }

    #[test]
    fn old_names_are_the_librarys_and_not_the_apps_own() {
        fn words(found: Vec<(usize, &str)>) -> Vec<&str> {
            found.into_iter().map(|(_, name)| name).collect()
        }
        let rust = "use lairport::{Mobile, MobileRequest as Request, native as mobile, plugins::mobile};\nprops! { mobile => Mobile::from(request) };\nrequest.is_mobile_app();";
        assert_eq!(words(old_rust_names(rust, &[])), ["Mobile", "MobileRequest", "mobile", "is_mobile_app"]);
        assert_eq!(words(old_rust_names("route.middleware(lairport::mobile)", &[])), ["lairport::mobile"]);
        for own in [
            "lairport::mobile_app();",
            "struct MobileConfig;",
            "crate::mobile::Mobile",
            "props! { mobile => user.mobile }",
        ] {
            assert_eq!(words(old_rust_names(own, &[])), [""; 0], "{own}");
        }

        // The app's own trait has a method of that name.
        let own = "use lairport::Native; trait Device { fn is_mobile_app(&self) -> bool; } d.is_mobile_app()";
        let functions: Vec<&str> = functions(own).collect();
        assert_eq!(functions, ["is_mobile_app"]);
        assert_eq!(words(old_rust_names(own, &functions)), [""; 0]);

        let script = "import { useState } from 'react';\nimport {\n  mobile,\n  type MobileProp,\n} from '@lairport/core';\nimport { useMobile } from \"@lairport/core/react\";\npage.props.mobile?.platform";
        assert_eq!(words(old_script_names(script, false)), ["mobile", "MobileProp", "useMobile", "mobile"]);
        assert_eq!(words(old_script_names("const { props } = usePage(); props?.mobile", false)), ["mobile"]);
        for read in [
            "const { mobile } = usePage<any>().props;",
            "const { auth, mobile: phone = {} } = usePage<{ a: () => Map<string, X>; }>()\n  .props;",
            "const { mobile }: PageProps = page.props",
            "let { mobile } = $page.props",
            "const { props: { mobile } } = usePage()",
            "const { props: shared } = usePage(); const { mobile } = shared",
            "const inertia: Page = usePage(); inertia.props!.mobile",
            "<p>{{ shared.mobile }}</p><script setup>const shared = usePage().props</script>",
            "usePage<SharedData>().props?.mobile.platform",
            "event.detail.page.props.mobile",
        ] {
            assert_eq!(words(old_script_names(read, false)), ["mobile"], "{read}");
        }
        for own in [
            "import { useMobile } from '@/hooks/use-mobile';\nimport { native as mobile } from '@lairport/core';",
            "function Menu(props) { return props.mobile }",
            "page.props.mobileMenu",
            "usePage(); menuprops.mobile",
            "usePage(); this.props.mobile ? 1 : 2",
            "wrapper.props.mobile",
            "function Menu(props) { usePage(); return props.mobile }",
            "const { mobile } = usePage().props.auth.user",
            "const user = usePage().props.auth.user; user.mobile",
            "const { user: { mobile }, phone: mobile } = usePage().props",
            "const { mobile } = useForm()",
        ] {
            assert_eq!(words(old_script_names(own, false)), [""; 0], "{own}");
        }
        // The server's own `mobile` prop, such as a phone number.
        for own in [
            "props! { mobile => user.mobile }",
            "props! { \"mobile\" => &user.mobile }",
            "props! { name, mobile }",
            "inertia::share(\"mobile\", user.mobile)",
            "inertia::render(\"A\", props! {}).with(\"mobile\", user.mobile)",
        ] {
            assert!(shares_own_mobile_prop(own), "{own}");
            assert_eq!(words(old_rust_names(own, &[])), [""; 0], "{own}");
        }
        for librarys in [
            "props! { mobile => lairport::Mobile::from(request) }",
            "props! { \"mobile\" => Native::from(request) }",
            "let mobile = Native::from(request); props! { mobile }",
            "inertia::share(\"mobile\", Native::from(request))",
        ] {
            assert!(!shares_own_mobile_prop(librarys), "{librarys}");
            assert!(words(old_rust_names(librarys, &[])).contains(&"mobile"), "{librarys}");
        }
        for other in ["match key { \"mobile\" => 1 }", "props! { phones => [mobile] }", "mobile, name"] {
            assert!(!shares_own_mobile_prop(other), "{other}");
        }
        assert_eq!(words(old_script_names("page.props.mobile", true)), [""; 0]);
    }

    #[test]
    fn an_html_comment_ends_at_its_end_and_not_at_a_link_in_it() {
        let vue = "<!-- See https://acme.com -->\n{{ $page.props.mobile }}";
        let blank = without_comments(&without_html_comments(vue), JS_QUOTES);
        assert_eq!(blank.trim_start(), "{{ $page.props.mobile }}");
        assert_eq!(blank.len(), vue.len());
        assert_eq!(without_html_comments("'<!--' + a"), "'<!--' + a");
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
        for old in [
            "^0.2.1",
            "^0.9.1",
            "~0.12.0",
            "0.8",
            "0.10.x",
            ">=0.7",
            ">=0.9.1 <0.11",
            ">= 0.9.1 < 0.11",
            "^0.9.1 || ^0.10.0",
            "0.9.1 - 0.11",
            "^v0.9.1",
            "<0.11",
        ] {
            assert_eq!(upgrade_package_json(&text(old)), (text(CORE_VERSION), None), "{old}");
        }
        let also_current = format!("^0.9.1 || {CORE_VERSION}");
        for own in
            [CORE_VERSION, &also_current, "^99.0.0", "file:../packages/mobile", "workspace:*", "latest", "*", "<99"]
        {
            assert_eq!(upgrade_package_json(&text(own)), (text(own), None), "{own}");
        }
        for pin in ["0.9.1", "=0.9.1", "v0.9.1"] {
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
    fn only_the_lock_file_in_use_is_read_and_it_can_be_above_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        app(&root, "version = \"0.9\"", CORE_VERSION, "\"0.1.0-alpha.1\"", "0.9.1");
        // The repository, a JavaScript workspace, is the folder above.
        std::fs::remove_dir(root.join(".git")).unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let project = Project::find(&root).unwrap();
        let above = dir.path().join("package-lock.json");
        std::fs::write(&above, "\"@lairport/core\": \"^0.9.1\"").unwrap();
        assert!(core_lock_is_behind(&project));
        std::fs::write(&above, format!("\"@lairport/core\": \"{CORE_VERSION}\"")).unwrap();
        assert!(!core_lock_is_behind(&project));

        std::fs::write(root.join("bun.lockb"), b"\0@lairport/core\0\xff^0.9.1\0").unwrap();
        assert!(core_lock_is_behind(&project));
        std::fs::write(root.join("bun.lockb"), [b"\0@lairport/core\0\xff", CORE_VERSION.as_bytes()].concat()).unwrap();
        assert!(!core_lock_is_behind(&project));
        // Left over from another package manager.
        std::fs::write(root.join("yarn.lock"), "# yarn lockfile v1\n").unwrap();
        assert!(!core_lock_is_behind(&project));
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
