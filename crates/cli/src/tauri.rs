//! The Tauri CLI. `init` adds it to `package.json` as `@tauri-apps/cli`, which ships prebuilt
//! binaries, so it arrives with the project's `npm install` like the rest of the frontend
//! tooling, pinned per project, with no `cargo install` step. Projects without it fall back to
//! a globally installed `cargo tauri`.

use std::path::Path;
use std::process::Command;

use miette::{Result, miette};
use serde_json::Value;

use crate::process::Process;
use crate::project::{MOBILE_DIR, Project};

/// The npm package and the version range `init` adds.
pub const PACKAGE: &str = "@tauri-apps/cli";
pub const VERSION: &str = "^2";

/// The project's Tauri binary, relative to `apps/mobile`, where every Tauri command runs.
const LOCAL_BIN: &str =
    if cfg!(windows) { "../../node_modules/.bin/tauri.cmd" } else { "../../node_modules/.bin/tauri" };

/// Where the project gets the Tauri CLI from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `@tauri-apps/cli` is in `package.json` (installed or not).
    Package,
    /// Not in `package.json`; `cargo tauri` from `cargo install tauri-cli`, if it is installed.
    Cargo,
}

pub fn source(project: &Project) -> Source {
    if declared(project) || project.mobile_dir().join(LOCAL_BIN).exists() { Source::Package } else { Source::Cargo }
}

/// Whether `package.json` lists `@tauri-apps/cli`.
pub fn declared(project: &Project) -> bool {
    std::fs::read_to_string(project.path("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|json| {
            ["devDependencies", "dependencies"]
                .iter()
                .any(|table| json.get(table).and_then(|deps| deps.get(PACKAGE)).is_some())
        })
}

/// `tauri <args>`, run in `apps/mobile` with the project's binary, or `cargo tauri` without one.
pub fn process(project: &Project, name: &'static str, args: &[&str]) -> Process {
    match source(project) {
        Source::Package => Process::new(name, LOCAL_BIN, args, MOBILE_DIR),
        Source::Cargo => {
            let mut process = Process::new(name, "cargo", &["tauri"], MOBILE_DIR);
            process.args.extend(args.iter().map(|arg| (*arg).to_owned()));
            process
        }
    }
}

/// The first line of `tauri --version`, when it runs.
pub fn version(project: &Project) -> Option<String> {
    let output = process(project, "tauri", &["--version"]).command(project).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).lines().next().map(|line| line.trim().to_owned())
}

/// Fails with the command that installs the Tauri CLI when it cannot run.
pub fn ensure(project: &Project) -> Result<()> {
    if version(project).is_some() {
        return Ok(());
    }
    let manager = PackageManager::detect(&project.root);
    Err(match source(project) {
        Source::Package => miette!(
            code = "tauri::not_installed",
            help = format!("run `{}` to install the project's dependencies", manager.install()),
            "{PACKAGE} is in package.json but not installed"
        ),
        Source::Cargo => miette!(
            code = "tauri::not_installed",
            help = format!("add it to the project with `{}`, or run `laravel-mobile doctor --fix`", manager.add_dev()),
            "the Tauri CLI is not installed"
        ),
    })
}

/// The JavaScript package manager the project uses, from its lockfile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

impl PackageManager {
    pub fn detect(root: &Path) -> Self {
        let has = |file: &str| root.join(file).exists();
        if has("bun.lock") || has("bun.lockb") {
            Self::Bun
        } else if has("pnpm-lock.yaml") {
            Self::Pnpm
        } else if has("yarn.lock") {
            Self::Yarn
        } else {
            Self::Npm
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }

    /// The command that installs everything in `package.json`.
    pub fn install(self) -> String {
        format!("{} install", self.name())
    }

    /// The command that adds the Tauri CLI to `devDependencies` and installs it.
    pub fn add_dev(self) -> String {
        match self {
            Self::Npm => format!("npm install --save-dev {PACKAGE}@{VERSION}"),
            Self::Bun => format!("bun add --dev {PACKAGE}@{VERSION}"),
            other => format!("{} add --save-dev {PACKAGE}@{VERSION}", other.name()),
        }
    }

    /// `install` as a command run in `root`.
    pub fn install_command(self, root: &Path) -> Command {
        let mut command = Command::new(self.name());
        command.arg("install").current_dir(root);
        command
    }
}

/// `package.json` with `@tauri-apps/cli` in `devDependencies`, keeping its key order and
/// indentation, or `None` when it already lists the package.
pub fn add_to_package_json(text: &str) -> Result<Option<String>> {
    let mut json: Value = serde_json::from_str(text)
        .map_err(|error| miette!(code = "init::invalid_package_json", "package.json is not valid JSON: {error}"))?;
    let object = json.as_object_mut().ok_or_else(|| miette!("package.json must be a JSON object"))?;
    let listed = ["devDependencies", "dependencies"]
        .iter()
        .any(|table| object.get(*table).and_then(|deps| deps.get(PACKAGE)).is_some());
    if listed {
        return Ok(None);
    }
    let dev = object.entry("devDependencies").or_insert_with(|| Value::Object(Default::default()));
    let dev = dev.as_object_mut().ok_or_else(|| miette!("`devDependencies` in package.json must be an object"))?;
    dev.insert(PACKAGE.into(), Value::String(VERSION.into()));
    // Keep the dependencies sorted, as npm writes them.
    let mut sorted: Vec<(String, Value)> = std::mem::take(dev).into_iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    dev.extend(sorted);

    let indent: String = text
        .lines()
        .nth(1)
        .map(|line| line.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
        .filter(|indent: &String| !indent.is_empty())
        .unwrap_or_else(|| "  ".into());
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(&json, &mut serializer).expect("JSON values always serialize");
    let mut out = String::from_utf8(out).expect("serde_json writes UTF-8");
    out.push('\n');
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_cli_to_dev_dependencies_in_order_keeping_the_indentation() {
        let text = "{\n    \"private\": true,\n    \"scripts\": { \"dev\": \"vite\" },\n    \"devDependencies\": {\n        \"vite\": \"^7.0.0\",\n        \"@inertiajs/react\": \"^2.0.0\"\n    }\n}\n";
        let updated = add_to_package_json(text).unwrap().unwrap();
        assert_eq!(
            updated,
            "{\n    \"private\": true,\n    \"scripts\": {\n        \"dev\": \"vite\"\n    },\n    \"devDependencies\": {\n        \"@inertiajs/react\": \"^2.0.0\",\n        \"@tauri-apps/cli\": \"^2\",\n        \"vite\": \"^7.0.0\"\n    }\n}\n"
        );
        assert_eq!(add_to_package_json(&updated).unwrap(), None, "adding it again changes nothing");
    }

    #[test]
    fn creates_dev_dependencies_when_there_are_none() {
        let updated = add_to_package_json("{\n  \"private\": true\n}").unwrap().unwrap();
        assert_eq!(
            updated,
            "{\n  \"private\": true,\n  \"devDependencies\": {\n    \"@tauri-apps/cli\": \"^2\"\n  }\n}\n"
        );
    }

    #[test]
    fn the_package_manager_comes_from_the_lockfile() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(PackageManager::detect(dir.path()).add_dev(), "npm install --save-dev @tauri-apps/cli@^2");
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(PackageManager::detect(dir.path()).add_dev(), "pnpm add --save-dev @tauri-apps/cli@^2");
        std::fs::write(dir.path().join("bun.lock"), "").unwrap();
        assert_eq!(PackageManager::detect(dir.path()).install(), "bun install");
    }
}
