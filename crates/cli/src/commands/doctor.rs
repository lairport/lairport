//! `laravel-mobile doctor`: checks that this machine can build and run the app, and says how to
//! fix each problem.

use std::path::Path;
use std::process::Command;

use miette::{IntoDiagnostic, Result};
use serde::Serialize;

use crate::project::{MOBILE_DIR, Project, SHARED_DIR};
use crate::tauri::{self, PackageManager, Probe, Source};
use crate::{DoctorArgs, Platform, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    /// The group the check belongs to, such as `Project`, `Rust`, `iOS`.
    pub group: &'static str,
    pub name: String,
    pub status: Status,
    /// What was found, such as a version or the problem.
    pub detail: String,
    /// The shell command that fixes a failed check, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// What to do when there is no command, such as a download link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Check {
    fn new(group: &'static str, name: impl Into<String>, status: Status, detail: impl Into<String>) -> Self {
        Self { group, name: name.into(), status, detail: detail.into(), fix: None, hint: None }
    }
    fn ok(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Ok, detail)
    }
    fn fail(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Fail, detail)
    }
    fn warn(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Warn, detail)
    }
    fn fix(mut self, command: impl Into<String>) -> Self {
        self.fix = Some(command.into());
        self
    }
    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// The first line of `program args` when it exits successfully.
fn version(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = if output.stdout.is_empty() { output.stderr } else { output.stdout };
    String::from_utf8_lossy(&text).lines().find(|line| !line.trim().is_empty()).map(|line| line.trim().to_owned())
}

fn project_checks(cwd: &Path) -> Vec<Check> {
    const G: &str = "Project";
    let project = match Project::find(cwd) {
        Ok(project) => project,
        Err(error) => {
            return vec![
                Check::fail(G, "Laravel Rust project", error.to_string())
                    .hint("run doctor inside a Laravel Rust app, or create one with `laravel new my-app --rust`"),
            ];
        }
    };
    let mut checks = vec![Check::ok(G, "Laravel Rust project", project.root.display().to_string())];

    match project.config() {
        Ok(_) => checks.push(Check::ok(G, "mobile.toml", "valid")),
        Err(error) if project.config_source().is_err() => {
            checks.push(Check::fail(G, "mobile.toml", error.to_string()).fix("laravel-mobile init"));
            return checks;
        }
        Err(error) => {
            checks.push(Check::fail(G, "mobile.toml", error.to_string()).fix("laravel-mobile config check"));
        }
    }

    let members = project.workspace_members();
    let missing: Vec<&str> = [MOBILE_DIR, SHARED_DIR].into_iter().filter(|m| !members.iter().any(|x| x == m)).collect();
    if missing.is_empty() && project.mobile_dir().join("Cargo.toml").exists() {
        checks.push(Check::ok(G, "Cargo workspace", format!("{MOBILE_DIR} and {SHARED_DIR} are members")));
    } else if missing.is_empty() {
        checks.push(
            Check::fail(G, "Cargo workspace", format!("{MOBILE_DIR}/Cargo.toml is missing"))
                .fix("laravel-mobile init --force"),
        );
    } else {
        checks.push(
            Check::fail(G, "Cargo workspace", format!("[workspace] members lacks {}", missing.join(" and ")))
                .hint(format!("add {} to `[workspace] members` in Cargo.toml", missing.join(", "))),
        );
    }

    if let Ok(config) = project.config()
        && project.mobile_dir().join("Cargo.toml").exists()
    {
        match crate::commands::sync::plan(&project, &config) {
            Ok(plan) if plan.writes.is_empty() => {
                checks.push(Check::ok(G, "Native files", "up to date with mobile.toml"))
            }
            Ok(plan) => {
                let names: Vec<String> =
                    plan.writes.iter().map(|(path, _)| crate::ui::relative(path, &project.mobile_dir())).collect();
                let detail = match names.as_slice() {
                    [one] => format!("{one} is out of date with mobile.toml"),
                    many => format!("{} are out of date with mobile.toml", many.join(", ")),
                };
                checks.push(Check::warn(G, "Native files", detail).fix("laravel-mobile sync"));
            }
            Err(error) => checks.push(Check::fail(G, "Native files", error.to_string())),
        }
    }

    let scripts = project.npm_scripts();
    let missing: Vec<&str> =
        ["dev:server", "dev:queue", "dev:vite"].into_iter().filter(|s| !scripts.iter().any(|x| x == s)).collect();
    if missing.is_empty() {
        checks.push(Check::ok(G, "package.json scripts", "dev:server, dev:queue, dev:vite"));
    } else {
        checks.push(
            Check::warn(G, "package.json scripts", format!("missing {}", missing.join(", ")))
                .hint("`laravel-mobile dev` runs these scripts; copy them from a fresh `laravel new --rust` app"),
        );
    }
    if !project.path(".env").exists() {
        checks.push(
            Check::fail(G, "APP_KEY", ".env is missing")
                .fix(format!("cp .env.example .env && {}", crate::project::KEY_GENERATE)),
        );
    } else if project.app_key_missing() {
        checks.push(
            Check::fail(G, "APP_KEY", "empty, so every page fails with a 500 error").fix(crate::project::KEY_GENERATE),
        );
    } else {
        checks.push(Check::ok(G, "APP_KEY", "set"));
    }
    let manager = PackageManager::detect(&project.root);
    if !project.path("node_modules").exists() {
        checks.push(Check::warn(G, "node_modules", "not installed").fix(manager.install()));
    }
    checks.push(tauri_check(&project, manager));
    if let Some(check) = build_dir_check(&project) {
        checks.push(check);
    }
    checks
}

/// Above this, the mobile build folder gets a warning with a fix that empties it.
const BUILD_DIR_WARN_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// The size of `target/mobile-build`, where Tauri builds each app apart from Laravel Rust's
/// shared build folder. Nothing else cleans it up, so doctor says how big it is.
fn build_dir_check(project: &Project) -> Option<Check> {
    const G: &str = "Project";
    let dir = project.path(tauri::BUILD_DIR);
    if !dir.is_dir() {
        return None;
    }
    let bytes = dir_size(&dir);
    let size = format!("{:.1} GB", bytes as f64 / 1e9);
    let check = if bytes > BUILD_DIR_WARN_BYTES {
        Check::warn(G, "Mobile build folder", format!("{size} in {}", tauri::BUILD_DIR))
            .fix(format!("rm -rf {}", tauri::BUILD_DIR))
            .hint("the next mobile build recompiles from scratch, which takes a few minutes")
    } else {
        Check::ok(G, "Mobile build folder", format!("{size} in {}", tauri::BUILD_DIR))
    };
    Some(check)
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// The Tauri CLI belongs in `package.json`, so `npm install` brings the same version to every
/// machine and CI. A global `cargo tauri` still works, with a warning to pin it in the project.
fn tauri_check(project: &Project, manager: PackageManager) -> Check {
    const G: &str = "Project";
    const NAME: &str = "Tauri CLI";
    match (tauri::source(project), tauri::probe(project)) {
        (_, Probe::Version(v))
            if !(v.contains(" 2.") || v.split_whitespace().last().is_some_and(|v| v.starts_with('2'))) =>
        {
            Check::fail(G, NAME, format!("{v}; Tauri v2 is required")).fix(manager.add_dev())
        }
        (_, Probe::Failed(detail)) => {
            Check::fail(G, NAME, format!("installed, but `tauri --version` failed: {detail}"))
                .hint("run it yourself to see the full output, then run doctor again")
        }
        (Source::Package, Probe::Version(v)) => Check::ok(G, NAME, format!("{v} ({})", tauri::PACKAGE)),
        (Source::Package, Probe::Missing) => {
            Check::fail(G, NAME, format!("{} is in package.json but not installed", tauri::PACKAGE))
                .fix(manager.install())
        }
        (Source::Cargo, Probe::Version(v)) => {
            Check::warn(G, NAME, format!("{v} from cargo install, not in package.json")).fix(manager.add_dev()).hint(
                format!(
                    "with {} in package.json, teammates and CI get the same version from `{}`",
                    tauri::PACKAGE,
                    manager.install()
                ),
            )
        }
        (Source::Cargo, Probe::Missing) => Check::fail(G, NAME, "not installed").fix(manager.add_dev()),
    }
}

fn rust_checks(platform: Option<Platform>) -> Vec<Check> {
    const G: &str = "Rust";
    let mut checks = Vec::new();
    match version("rustc", &["--version"]) {
        Some(v) => checks.push(Check::ok(G, "rustc", v)),
        None => {
            checks.push(Check::fail(G, "rustc", "not found").hint("install Rust from https://rustup.rs"));
            return checks;
        }
    }
    // Targets added with rustup only exist in rustup's toolchains. A system rustc earlier on
    // PATH, such as a distribution's rust package, has no standard library for phones, and
    // builds fail with "can't find crate for `std`".
    if let (Some(sysroot), Some(_)) = (version("rustc", &["--print", "sysroot"]), version("rustup", &["--version"])) {
        let rustup_home = std::env::var_os("RUSTUP_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".rustup")));
        let from_rustup = rustup_home.is_some_and(|home| Path::new(&sysroot).starts_with(home.join("toolchains")));
        if !from_rustup {
            let cargo_bin = std::env::var_os("CARGO_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cargo")))
                .map(|home| home.join("bin").display().to_string())
                .unwrap_or_else(|| "~/.cargo/bin".into());
            checks.push(
                Check::fail(G, "rustc", format!("{sysroot} is not a rustup toolchain, so it has no phone targets"))
                    .hint(format!(
                        "put {cargo_bin} before other directories on PATH, or uninstall the system Rust package"
                    )),
            );
        }
    }

    let installed = version("rustup", &["target", "list", "--installed"]).map(|_| {
        Command::new("rustup")
            .args(["target", "list", "--installed"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect::<Vec<_>>())
            .unwrap_or_default()
    });
    let wanted: Vec<(&str, &[&str])> = [
        (Platform::Ios, &["aarch64-apple-ios", "aarch64-apple-ios-sim"][..]),
        (
            Platform::Android,
            &["aarch64-linux-android", "armv7-linux-androideabi", "i686-linux-android", "x86_64-linux-android"][..],
        ),
    ]
    .into_iter()
    .filter(|(p, _)| platform.is_none_or(|want| want == *p) && (*p != Platform::Ios || cfg!(target_os = "macos")))
    .map(|(p, targets)| (p.name(), targets))
    .collect();
    for (name, targets) in wanted {
        let label = format!("{name} targets");
        match &installed {
            None => checks.push(
                Check::warn(G, label, "rustup not found; cannot check targets")
                    .hint("install Rust with https://rustup.rs"),
            ),
            Some(installed) => {
                let missing: Vec<&str> =
                    targets.iter().copied().filter(|t| !installed.iter().any(|i| i == t)).collect();
                if missing.is_empty() {
                    checks.push(Check::ok(G, label, targets.join(", ")));
                } else {
                    checks.push(
                        Check::fail(G, label, format!("missing {}", missing.join(", ")))
                            .fix(format!("rustup target add {}", missing.join(" "))),
                    );
                }
            }
        }
    }
    checks
}

fn node_checks() -> Vec<Check> {
    const G: &str = "Node";
    match version("node", &["--version"]) {
        Some(v) => {
            let major: u32 = v.trim_start_matches('v').split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
            if major >= 22 {
                vec![Check::ok(G, "node", v)]
            } else {
                vec![
                    Check::fail(G, "node", format!("{v}; Laravel Rust needs Node 22.18 or newer"))
                        .hint("install Node 22 or 24 from https://nodejs.org"),
                ]
            }
        }
        None => vec![Check::fail(G, "node", "not found").hint("install Node 22 or 24 from https://nodejs.org")],
    }
}

fn ios_checks() -> Vec<Check> {
    const G: &str = "iOS";
    if !cfg!(target_os = "macos") {
        return vec![Check::warn(G, "Xcode", "iOS builds need a Mac").hint(
            "use `laravel-mobile dev` to preview on a phone from this machine; native iOS builds need macOS with Xcode",
        )];
    }
    let mut checks = Vec::new();
    match version("xcodebuild", &["-version"]) {
        Some(v) => checks.push(Check::ok(G, "Xcode", v)),
        None => checks.push(
            Check::fail(G, "Xcode", "not installed or not selected")
                .hint("install Xcode from the App Store, then run `sudo xcode-select -s /Applications/Xcode.app`"),
        ),
    }
    match version("xcrun", &["simctl", "help"]) {
        Some(_) => checks.push(Check::ok(G, "Simulator", "simctl available")),
        None => checks.push(Check::fail(G, "Simulator", "simctl not found").fix("xcode-select --install")),
    }
    match version("pod", &["--version"]) {
        Some(v) => checks.push(Check::ok(G, "CocoaPods", v)),
        None => checks.push(Check::fail(G, "CocoaPods", "not installed").fix("brew install cocoapods")),
    }
    checks
}

fn android_checks() -> Vec<Check> {
    const G: &str = "Android";
    let mut checks = Vec::new();
    match version("java", &["-version"]) {
        Some(v) => checks.push(Check::ok(G, "JDK", v)),
        None => checks.push(
            Check::fail(G, "JDK", "not found")
                .hint("install JDK 17, such as the one bundled with Android Studio, and set JAVA_HOME"),
        ),
    }
    let sdk = crate::android::sdk();
    match &sdk {
        Some(sdk) if sdk.from_env => checks.push(Check::ok(G, "Android SDK", sdk.path.display().to_string())),
        Some(sdk) => checks.push(Check::ok(
            G,
            "Android SDK",
            format!("{} (found at Android Studio's default location)", sdk.path.display()),
        )),
        None => {
            let default = crate::android::default_sdk().map_or("~/Android/Sdk".into(), |p| p.display().to_string());
            checks.push(Check::fail(G, "Android SDK", "not found").hint(format!(
                "install it with Android Studio or the command-line tools at {default}, or set ANDROID_HOME to where it is"
            )))
        }
    }
    let sdk_path = sdk.as_ref().map(|sdk| sdk.path.as_path());
    match crate::android::ndk(sdk_path) {
        Some(path) => checks.push(Check::ok(G, "Android NDK", path.display().to_string())),
        None if std::env::var_os("NDK_HOME").is_some() => checks.push(
            Check::fail(G, "Android NDK", "NDK_HOME does not point to a directory")
                .hint("point NDK_HOME at an installed NDK, or unset it to use the newest NDK in the SDK"),
        ),
        None => {
            let check = Check::fail(G, "Android NDK", "not installed in the SDK");
            checks.push(match sdk_path {
                Some(sdk) if sdk.join("cmdline-tools/latest/bin/sdkmanager").exists() => {
                    check.fix(crate::android::install_ndk_command(sdk))
                }
                _ => check.hint("install it in Android Studio's SDK Manager (SDK Tools, then NDK)"),
            });
        }
    }
    let adb = crate::android::adb(sdk_path);
    match version(&adb.display().to_string(), &["version"]) {
        Some(v) => checks.push(Check::ok(G, "adb", format!("{v} ({})", adb.display()))),
        None => checks.push(
            Check::warn(G, "adb", "not found")
                .hint("install the SDK's platform tools to launch on emulators and devices"),
        ),
    }
    if let Some(avds) = crate::android::avds() {
        let plural = |n: usize| if n == 1 { "1 emulator".to_owned() } else { format!("{n} emulators") };
        match avds.hidden {
            Some((xdg, n)) if avds.count == 0 => checks.push(
                Check::warn(G, "Emulators", format!("{} in {}, where the emulator does not look", plural(n), xdg.display()))
                    .hint(format!(
                        "add `export ANDROID_AVD_HOME={}` to your shell profile; avdmanager put them there because XDG_CONFIG_HOME is set",
                        xdg.display()
                    )),
            ),
            _ if avds.count > 0 => checks.push(Check::ok(G, "Emulators", format!("{} ({})", plural(avds.count), avds.dir.display()))),
            _ => checks.push(
                Check::warn(G, "Emulators", "none")
                    .hint("create one in Android Studio's Device Manager, or connect a phone with USB debugging on"),
            ),
        }
    }
    checks
}

pub fn checks(cwd: &Path, platform: Option<Platform>) -> Vec<Check> {
    let mut checks = project_checks(cwd);
    checks.extend(rust_checks(platform));
    checks.extend(node_checks());
    if platform.is_none_or(|p| p == Platform::Ios) {
        checks.extend(ios_checks());
    }
    if platform.is_none_or(|p| p == Platform::Android) {
        checks.extend(android_checks());
    }
    checks
}

fn print(checks: &[Check]) {
    let mut group = "";
    for check in checks {
        if check.group != group {
            group = check.group;
            eprintln!();
            ui::heading(group);
        }
        let line = format!("{}  {}", check.name, ui::dim(&check.detail));
        match check.status {
            Status::Ok => ui::success(line),
            Status::Warn => ui::warn(line),
            Status::Fail => ui::error(line),
        }
        if check.status != Status::Ok {
            if let Some(fix) = &check.fix {
                eprintln!("    fix: {}", ui::cyan(fix));
            }
            if let Some(hint) = &check.hint {
                eprintln!("    {}", ui::dim(hint));
            }
        }
    }
}

pub fn run(cwd: &Path, args: DoctorArgs) -> Result<u8> {
    let mut results = checks(cwd, args.platform);

    if args.fix && !args.json {
        let mut fixes: Vec<String> = Vec::new();
        for fix in results.iter().filter(|c| c.status != Status::Ok).filter_map(|c| c.fix.clone()) {
            if !fixes.contains(&fix) {
                fixes.push(fix);
            }
        }
        // npm and Cargo fixes run at the project root, wherever doctor was started.
        let root = Project::find(cwd).map(|project| project.root).unwrap_or_else(|_| cwd.to_path_buf());
        for fix in fixes {
            if !args.yes && ui::interactive() {
                let go = cliclack::confirm(format!("Run `{fix}`?")).initial_value(true).interact().into_diagnostic()?;
                if !go {
                    continue;
                }
            }
            ui::step(format!("Running {}...", ui::cyan(&fix)));
            let status = fix_command(&root, &fix).status();
            match status {
                Ok(s) if s.success() => ui::success(format!("Fixed with `{fix}`.")),
                Ok(_) => ui::warn(format!("`{fix}` failed. Its output above says why.")),
                Err(error) => ui::warn(format!("Could not run `{fix}`: {error}.")),
            }
        }
        results = checks(cwd, args.platform);
    }

    let failed = results.iter().filter(|c| c.status == Status::Fail).count();
    let warned = results.iter().filter(|c| c.status == Status::Warn).count();
    if args.json {
        let out = serde_json::json!({ "ok": failed == 0, "checks": results });
        println!("{}", serde_json::to_string_pretty(&out).into_diagnostic()?);
    } else {
        print(&results);
        eprintln!();
        if failed == 0 {
            ui::success(format!(
                "No problems found{}.",
                if warned > 0 { format!(" ({})", count(warned, "warning")) } else { String::new() }
            ));
        } else {
            ui::error(format!("{} failed, {}.", count(failed, "check"), count(warned, "warning")));
        }
        // --fix runs the fix of every failure and warning that has one.
        let fixable = results.iter().filter(|c| c.status != Status::Ok && c.fix.is_some()).count();
        if fixable > 0 && !args.fix {
            eprintln!("  Run {} to fix {}.", ui::cyan("laravel-mobile doctor --fix"), count(fixable, "problem"));
        }
    }
    Ok(u8::from(failed > 0))
}

/// `1 check`, `2 checks`.
fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// The fix as a process: `laravel-mobile …` fixes rerun this binary, others run through the shell.
fn fix_command(cwd: &Path, fix: &str) -> Command {
    let mut command = match fix.strip_prefix("laravel-mobile ") {
        Some(rest) => {
            let mut c = Command::new(std::env::current_exe().unwrap_or_else(|_| "laravel-mobile".into()));
            c.args(rest.split_whitespace());
            c
        }
        None => {
            let mut c = Command::new("sh");
            c.args(["-c", fix]);
            c
        }
    };
    command.current_dir(cwd);
    command
}
