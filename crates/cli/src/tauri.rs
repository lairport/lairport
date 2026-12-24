//! The Tauri CLI. `init` adds it to `package.json` as `@tauri-apps/cli`, which ships prebuilt
//! binaries, so it arrives with the project's `npm install` like the rest of the frontend
//! tooling, pinned per project, with no `cargo install` step. Projects without it fall back to
//! a globally installed `cargo tauri`.

use std::path::{Path, PathBuf};

use miette::{Result, miette};
use semver::Version;
use serde_json::Value;

use crate::process::Process;
use crate::project::Project;

/// The npm package and the version range `init` adds.
pub const PACKAGE: &str = "@tauri-apps/cli";
pub const VERSION: &str = "^2";

/// The Tauri binary in a folder that npm installed into.
const LOCAL_BIN: &str = if cfg!(windows) { "node_modules/.bin/tauri.cmd" } else { "node_modules/.bin/tauri" };

/// The folders that may hold the project's `node_modules` and lock file, nearest first: the project,
/// and the folders around it in the same Git repository, where a JavaScript workspace keeps them.
pub fn js_roots(root: &Path) -> impl Iterator<Item = &Path> {
    let repository = root.ancestors().position(|dir| dir.join(".git").exists()).unwrap_or(0);
    root.ancestors().take(repository + 1)
}

/// The nearest installed Tauri binary, relative to `apps/native`, where every Tauri command runs.
fn local_bin(project: &Project) -> Option<String> {
    let above = js_roots(&project.root).position(|dir| dir.join(LOCAL_BIN).exists())?;
    Some(format!("../../{}{LOCAL_BIN}", "../".repeat(above)))
}

/// Where the project gets the Tauri CLI from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `@tauri-apps/cli` is in `package.json` (installed or not).
    Package,
    /// Not in `package.json`; `cargo tauri` from `cargo install tauri-cli`, if it is installed.
    Cargo,
}

pub fn source(project: &Project) -> Source {
    if declared(project) || local_bin(project).is_some() { Source::Package } else { Source::Cargo }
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

/// Where Cargo keeps the app's intermediate build files, relative to the project root.
pub const BUILD_DIR: &str = "target/mobile-build";

/// `tauri <args>`, run in `apps/native` with the project's binary, or `cargo tauri` without one.
///
/// Laravel Rust's skeleton shares one Cargo `build-dir` between every app on the machine. Tauri's
/// build script writes `TauriActivity.kt` into the app as a side effect, so when Cargo finds it
/// fresh from another app it skips it, and the second app's Android build fails with
/// "Unresolved reference 'TauriActivity'". Each app therefore gets its own build directory,
/// unless `CARGO_BUILD_BUILD_DIR` is already set.
pub fn process(project: &Project, name: &'static str, args: &[&str]) -> Process {
    let mut process = match source(project) {
        Source::Package => {
            let program = local_bin(project).unwrap_or_else(|| format!("../../{LOCAL_BIN}"));
            Process::new(name, &program, args, project.native_dir_name())
        }
        Source::Cargo => {
            let mut process = Process::new(name, "cargo", &["tauri"], project.native_dir_name());
            process.args.extend(args.iter().map(|arg| (*arg).to_owned()));
            process
        }
    };
    if args != ["--version"] && std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
        process.env.push(("CARGO_BUILD_BUILD_DIR".into(), project.path(BUILD_DIR).display().to_string()));
    }
    // The Tauri CLI reads the SDK and NDK only from these variables. `doctor` also finds them in
    // Android Studio's default folder, so pass on what it finds (catalog DOC-01).
    if args.first() == Some(&"android") || args.get(1) == Some(&"android") {
        let sdk = crate::android::sdk();
        if let Some(sdk) = sdk.as_ref().filter(|sdk| !sdk.from_env) {
            process.env.push(("ANDROID_HOME".into(), sdk.path.display().to_string()));
        }
        if std::env::var_os("NDK_HOME").is_none()
            && let Some(ndk) = crate::android::ndk(sdk.as_ref().map(|sdk| sdk.path.as_path()))
        {
            process.env.push(("NDK_HOME".into(), ndk.display().to_string()));
        }
    }
    process
}

/// Gives `process` a build folder of its own for `platform`, such as `target/mobile-build/ios`, so
/// Tauri processes that run at the same time don't wait for each other's build lock.
pub fn apart(process: &mut Process, project: &Project, platform: &str) {
    if let Some((_, dir)) = process.env.iter_mut().find(|(name, _)| name == "CARGO_BUILD_BUILD_DIR") {
        *dir = project.path(&format!("{BUILD_DIR}/{platform}")).display().to_string();
    }
}

/// The build folders that [`process`] and [`apart`] give the app for `platform`.
pub fn build_dirs(project: &Project, platform: &str) -> Vec<PathBuf> {
    match std::env::var("CARGO_BUILD_BUILD_DIR") {
        Ok(dir) => vec![own_build_dir(project, &dir)],
        Err(_) => vec![project.path(BUILD_DIR), project.path(&format!("{BUILD_DIR}/{platform}"))],
    }
}

/// The folder that `dir`, a value of `CARGO_BUILD_BUILD_DIR`, stands for. Cargo fills in templates
/// such as `{cargo-cache-home}`, and a version before 1.91 builds in the target folder instead.
fn own_build_dir(project: &Project, dir: &str) -> PathBuf {
    let metadata = cargo_metadata(project, &[("CARGO_BUILD_BUILD_DIR", dir)]).unwrap_or_default();
    let found = metadata["build_directory"].as_str().or(metadata["target_directory"].as_str());
    // Cargo runs in `apps/native`.
    found.map_or_else(|| project.native_dir().join(dir), PathBuf::from)
}

/// What `cargo metadata` says about the native app, without its dependencies, when Cargo can read
/// it. `env` is added to this machine's environment.
pub fn cargo_metadata(project: &Project, env: &[(&str, &str)]) -> Option<Value> {
    let args = ["metadata", "--no-deps", "--format-version", "1"];
    let mut cargo = Process::new("cargo", "cargo", &args, project.native_dir_name());
    cargo.env.extend(env.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
    serde_json::from_slice(&cargo.command(project).output().ok()?.stdout).ok()
}

/// What `tauri --version` says about the Tauri CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// It ran; the first line of its output, such as `tauri-cli 2.13.0`.
    Version(String),
    /// It is not installed.
    Missing,
    /// It is installed but failed; the end of what it printed.
    Failed(String),
}

/// Runs `tauri --version`, telling a missing CLI apart from one that failed, so a one-off
/// failure (a locked Cargo cache, a broken `node_modules`) is not reported as "not installed".
pub fn probe(project: &Project) -> Probe {
    let tauri = process(project, "tauri", &["--version"]);
    let output = match tauri.command(project).output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Probe::Missing,
        Err(error) => return Probe::Failed(error.to_string()),
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Probe::Version(stdout.lines().next().unwrap_or_default().trim().to_owned());
    }
    // `cargo tauri` without cargo-tauri installed.
    if stderr.contains("no such command") {
        return Probe::Missing;
    }
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" ");
    Probe::Failed(if tail.is_empty() { format!("exited with {}", output.status) } else { tail })
}

/// The major and minor version in what `tauri --version` prints, such as `tauri-cli 2.13.0`.
pub fn cli_version(text: &str) -> Option<(u64, u64)> {
    let version = Version::parse(text.split_whitespace().last()?).ok()?;
    Some((version.major, version.minor))
}

/// Fails with the command that installs the Tauri CLI when it is missing or not version 2, or
/// with what it printed when it is installed but fails.
pub fn ensure(project: &Project) -> Result<()> {
    let manager = PackageManager::detect(&project.root);
    let detail = match probe(project) {
        Probe::Version(text) if cli_version(&text).is_some_and(|(major, _)| major != 2) => {
            return Err(miette!(
                code = "tauri::unsupported_version",
                help = format!("run `{}` in the project's root, then try again", manager.add_dev()),
                "this project's Tauri CLI is `{text}`, and Lairport needs version 2"
            ));
        }
        Probe::Version(_) => return Ok(()),
        Probe::Failed(detail) => detail,
        Probe::Missing => String::new(),
    };
    if !detail.is_empty() {
        return Err(miette!(
            code = "tauri::failed",
            help = format!(
                "run `{}` yourself to see the full output, then try again",
                process(project, "tauri", &["--version"]).display()
            ),
            "the Tauri CLI is installed but `tauri --version` failed: {detail}"
        ));
    }
    Err(match source(project) {
        Source::Package => miette!(
            code = "tauri::not_installed",
            help = format!("run `{}` to install the project's dependencies", manager.install()),
            "{PACKAGE} is in package.json but not installed"
        ),
        Source::Cargo => miette!(
            code = "tauri::not_installed",
            help = format!("add it to the project with `{}`, or run `lairport doctor --fix`", manager.add_dev()),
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
    /// The one whose lock file is nearest in [`js_roots`], or npm without one.
    pub fn detect(root: &Path) -> Self {
        js_roots(root).find_map(Self::locked_in).unwrap_or(Self::Npm)
    }

    /// The one whose lock file is in `dir` itself.
    pub fn locked_in(dir: &Path) -> Option<Self> {
        [Self::Bun, Self::Pnpm, Self::Yarn, Self::Npm].into_iter().find(|manager| manager.lock_in(dir).is_some())
    }

    /// The lock file that [`Self::detect`] goes by, or `None` without one.
    pub fn lock_file(root: &Path) -> Option<PathBuf> {
        js_roots(root).find_map(|dir| Self::locked_in(dir)?.lock_in(dir))
    }

    /// This one's lock file in `dir`. Bun reads its text file before its older binary one.
    fn lock_in(self, dir: &Path) -> Option<PathBuf> {
        let names: &[&str] = match self {
            Self::Npm => &["package-lock.json"],
            Self::Pnpm => &["pnpm-lock.yaml"],
            Self::Yarn => &["yarn.lock"],
            Self::Bun => &["bun.lock", "bun.lockb"],
        };
        names.iter().map(|name| dir.join(name)).find(|path| path.exists())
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

    /// The command that installs what the lock file has on a CI machine with Node 24. Corepack, which
    /// comes with it, runs the app's own Yarn, and the flag for a frozen lock file differs by version.
    pub fn install_in_ci(self) -> &'static str {
        match self {
            Self::Npm => "npm ci",
            Self::Pnpm => "npm install --global pnpm && pnpm install --frozen-lockfile",
            Self::Yarn => "corepack enable && yarn install",
            Self::Bun => "npm install --global bun && bun install --frozen-lockfile",
        }
    }

    /// The command that adds the Tauri CLI to `devDependencies` and installs it.
    pub fn add_dev(self) -> String {
        match self {
            Self::Npm => format!("npm install --save-dev {PACKAGE}@{VERSION}"),
            Self::Bun => format!("bun add --dev {PACKAGE}@{VERSION}"),
            other => format!("{} add --save-dev {PACKAGE}@{VERSION}", other.name()),
        }
    }

    /// The arguments that run `script` from `package.json` with `extra` passed on to it. npm
    /// needs `--` before them; pnpm, Yarn, and Bun pass on whatever follows the script's name.
    pub fn run_args(self, script: &str, extra: &[String]) -> Vec<String> {
        let mut args = vec!["run".to_owned(), script.to_owned()];
        if !extra.is_empty() && self == Self::Npm {
            args.push("--".to_owned());
        }
        args.extend(extra.iter().cloned());
        args
    }
}

/// The device API adapter for Inertia pages, which `init` adds to `dependencies`.
pub const CORE_PACKAGE: &str = "@lairport/core";

/// The `@lairport/core` range `init` and `upgrade` ask for: this CLI's own version and later, as
/// both are released together.
pub const CORE_VERSION: &str = concat!("^", env!("CARGO_PKG_VERSION"));

/// What `init` adds to `package.json`: the table, the package, and its version range.
const ADDED: [(&str, &str, &str); 2] =
    [("dependencies", CORE_PACKAGE, CORE_VERSION), ("devDependencies", PACKAGE, VERSION)];

/// `package.json` with `@lairport/core` in `dependencies` and `@tauri-apps/cli` in
/// `devDependencies`, keeping its key order and indentation, and the packages it added; `None`
/// when it already lists both.
pub fn add_to_package_json(text: &str) -> Result<Option<(String, Vec<&'static str>)>> {
    add_packages(text, &ADDED)
}

/// `package.json` with each `(table, package, version)` added where it isn't listed yet, keeping
/// its key order and indentation, and the packages it added; `None` when it lists them all.
pub fn add_packages<'a>(text: &str, packages: &[(&str, &'a str, &str)]) -> Result<Option<(String, Vec<&'a str>)>> {
    let mut json: Value = serde_json::from_str(text)
        .map_err(|error| miette!(code = "init::invalid_package_json", "package.json is not valid JSON: {error}"))?;
    let object = json
        .as_object_mut()
        .ok_or_else(|| miette!(code = "tauri::invalid_package_json", "package.json must be a JSON object"))?;
    let mut added = Vec::new();
    for &(table, package, version) in packages {
        let listed = ["devDependencies", "dependencies"]
            .iter()
            .any(|table| object.get(*table).and_then(|deps| deps.get(package)).is_some());
        if listed {
            continue;
        }
        let deps = object.entry(table).or_insert_with(|| Value::Object(Default::default()));
        let deps = deps.as_object_mut().ok_or_else(|| {
            miette!(code = "tauri::invalid_package_json", "`{table}` in package.json must be an object")
        })?;
        deps.insert(package.into(), Value::String(version.into()));
        // Keep the dependencies sorted, as npm writes them.
        let mut sorted: Vec<(String, Value)> = std::mem::take(deps).into_iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        deps.extend(sorted);
        added.push(package);
    }
    if added.is_empty() {
        return Ok(None);
    }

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
    Ok(Some((out, added)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_packages_in_order_keeping_the_indentation() {
        let text = "{\n    \"private\": true,\n    \"scripts\": { \"dev\": \"vite\" },\n    \"dependencies\": {\n        \"react\": \"^19.0.0\"\n    },\n    \"devDependencies\": {\n        \"vite\": \"^7.0.0\",\n        \"@inertiajs/react\": \"^2.0.0\"\n    }\n}\n";
        let (updated, added) = add_to_package_json(text).unwrap().unwrap();
        assert_eq!(added, ["@lairport/core", "@tauri-apps/cli"]);
        assert_eq!(
            updated,
            format!(
                "{{\n    \"private\": true,\n    \"scripts\": {{\n        \"dev\": \"vite\"\n    }},\n    \"dependencies\": {{\n        \"@lairport/core\": \"{CORE_VERSION}\",\n        \"react\": \"^19.0.0\"\n    }},\n    \"devDependencies\": {{\n        \"@inertiajs/react\": \"^2.0.0\",\n        \"@tauri-apps/cli\": \"^2\",\n        \"vite\": \"^7.0.0\"\n    }}\n}}\n"
            )
        );
        assert_eq!(add_to_package_json(&updated).unwrap(), None, "adding them again changes nothing");
    }

    #[test]
    fn adds_only_what_is_missing() {
        let text = "{\n  \"devDependencies\": {\n    \"@lairport/core\": \"^0.2.0\"\n  }\n}";
        let (updated, added) = add_to_package_json(text).unwrap().unwrap();
        assert_eq!(added, ["@tauri-apps/cli"], "a package listed in either table counts");
        assert_eq!(
            updated,
            "{\n  \"devDependencies\": {\n    \"@lairport/core\": \"^0.2.0\",\n    \"@tauri-apps/cli\": \"^2\"\n  }\n}\n"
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

    #[test]
    fn the_nearest_lockfile_in_the_repository_counts() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("repo/apps/web");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(dir.path().join("bun.lock"), "").unwrap();
        std::fs::write(dir.path().join("repo/pnpm-lock.yaml"), "").unwrap();
        assert_eq!(PackageManager::detect(&app), PackageManager::Npm, "without .git, only the project counts");
        std::fs::create_dir(dir.path().join("repo/.git")).unwrap();
        assert_eq!(PackageManager::detect(&app), PackageManager::Pnpm);
        std::fs::write(app.join("package-lock.json"), "{}").unwrap();
        assert_eq!(PackageManager::detect(&app), PackageManager::Npm, "the project's own comes first");
        std::fs::remove_file(app.join("package-lock.json")).unwrap();
        std::fs::remove_file(dir.path().join("repo/pnpm-lock.yaml")).unwrap();
        assert_eq!(PackageManager::detect(&app), PackageManager::Npm, "nothing outside the repository counts");
    }

    #[test]
    fn cargo_fills_in_the_template_of_a_build_dir() {
        let root = tempfile::tempdir().unwrap();
        let project = Project { root: root.path().into(), package_name: "acme".into() };
        let native = project.native_dir();
        assert_eq!(own_build_dir(&project, "out"), native.join("out"), "Cargo can't read the app");

        std::fs::create_dir_all(native.join("src")).unwrap();
        std::fs::write(native.join("src/lib.rs"), "").unwrap();
        std::fs::write(native.join("Cargo.toml"), "[package]\nname = \"native\"\n\n[workspace]\n").unwrap();
        let found = own_build_dir(&project, "{workspace-root}/out");
        // Cargo before 1.91 has no build folder.
        let cargo = cargo_metadata(&project, &[]).unwrap();
        if cargo.get("build_directory").is_some() {
            assert!(found.is_absolute() && found.ends_with("apps/native/out"), "{}", found.display());
        } else {
            assert_eq!(Some(&*found), cargo["target_directory"].as_str().map(Path::new));
        }
    }

    #[test]
    fn cli_version_reads_major_and_minor() {
        assert_eq!(cli_version("tauri-cli 2.13.0"), Some((2, 13)));
        assert_eq!(cli_version("tauri-cli 1.6.0"), Some((1, 6)));
        assert_eq!(cli_version("2.0.0-rc.4"), Some((2, 0)));
        assert_eq!(cli_version("tauri-cli dev"), None);
        assert_eq!(cli_version(""), None);
    }
}
