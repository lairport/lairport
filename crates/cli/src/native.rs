//! Preparing the Xcode and Gradle projects in `apps/mobile/gen` before `dev` or `build` hands
//! off to Tauri: create them if missing, generate every icon size, and patch them from
//! `mobile.toml`. They are generated and gitignored, so a fresh clone builds the same way.

use laravel_mobile_config::MobileConfig;
use miette::{Result, miette};

use crate::commands::sync;
use crate::process::Process;
use crate::project::{MOBILE_DIR, Project};
use crate::{Platform, tauri, ui};

/// The generated native project, relative to `apps/mobile`.
pub fn gen_dir(platform: Platform) -> &'static str {
    match platform {
        Platform::Ios => "gen/apple",
        Platform::Android => "gen/android",
    }
}

/// Whether the generated Android project calls a different Tauri CLI than this project uses,
/// such as one made with `cargo tauri` before `@tauri-apps/cli` was added. Gradle runs the CLI
/// named in `BuildTask.kt`, so it fails where only the other one is installed, as on CI.
pub fn calls_other_tauri(project: &Project, platform: Platform) -> bool {
    if platform != Platform::Android {
        return false;
    }
    let task = project.mobile_dir().join(gen_dir(platform)).join("buildSrc/src/main/kotlin/BuildTask.kt");
    let Ok(source) = std::fs::read_to_string(task) else { return false };
    let Some(executable) = source.split("val executable = \"\"\"").nth(1).and_then(|rest| rest.split("\"\"\"").next())
    else {
        return false;
    };
    (executable == "cargo") != (tauri::source(project) == tauri::Source::Cargo)
}

/// The commands `prepare` runs, in order.
pub fn steps(project: &Project, config: &MobileConfig, platform: Platform) -> Vec<Process> {
    let mut steps = Vec::new();
    if !project.mobile_dir().join(gen_dir(platform)).exists() || calls_other_tauri(project, platform) {
        steps.push(tauri::process(project, "init", &[platform.tauri(), "init", "--ci"]));
    }
    let icon = project.path(&config.icon.source);
    if icon.exists() {
        let icon = icon.display().to_string();
        // With `gen/` present, `tauri icon` also fills the Xcode and Gradle icon sets.
        let mut step = tauri::process(project, "icon", &["icon", &icon, "--output", "icons"]);
        // It also writes desktop and other-platform icons, one line each; show its output only on failure.
        step.quiet = true;
        steps.push(step);
    }
    steps
}

/// Checks the toolchain `platform` needs, runs [`steps`], and syncs again so the new native
/// project gets `mobile.toml`'s permissions and `icons/icon.png` stays the 1024px source.
pub fn prepare(project: &Project, config: &MobileConfig, platform: Platform) -> Result<()> {
    check_toolchain(project, platform)?;
    if calls_other_tauri(project, platform) {
        let dir = project.mobile_dir().join(gen_dir(platform));
        ui::step(format!(
            "{} calls another Tauri CLI than this project uses. Recreating it; it is generated from mobile.toml.",
            ui::relative(&dir, &project.root)
        ));
        std::fs::remove_dir_all(&dir).map_err(|error| miette!("cannot remove {}: {error}", dir.display()))?;
    }
    for step in steps(project, config, platform) {
        step.run(project)?;
    }
    let plan = sync::plan(project, config)?;
    sync::write(&plan)?;
    Ok(())
}

fn check_toolchain(project: &Project, platform: Platform) -> Result<()> {
    if platform == Platform::Ios && !cfg!(target_os = "macos") {
        return Err(miette!(
            code = "native::needs_macos",
            help = "preview on any phone from this machine with `laravel-mobile dev`; native iOS builds need macOS with Xcode",
            "iOS apps can only be built on a Mac"
        ));
    }
    tauri::ensure(project)?;
    if platform == Platform::Android
        && std::env::var_os("ANDROID_HOME").is_none()
        && std::env::var_os("ANDROID_SDK_ROOT").is_none()
    {
        return Err(miette!(
            code = "native::no_android_sdk",
            help = "run `laravel-mobile doctor --platform android` for setup steps",
            "ANDROID_HOME is not set, so the Android SDK cannot be found"
        ));
    }
    Ok(())
}

/// Prints the prepare steps for `--dry-run`.
pub fn print_steps(project: &Project, config: &MobileConfig, platform: Platform) {
    if calls_other_tauri(project, platform) {
        eprintln!("  remove {MOBILE_DIR}/{}, which calls another Tauri CLI", gen_dir(platform));
    }
    for step in steps(project, config, platform) {
        eprintln!("  {}", step.display());
    }
    eprintln!("  {}", ui::dim("laravel-mobile sync"));
}
