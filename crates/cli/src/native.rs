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

/// Why the generated native project must be made again, if it must.
fn outdated(project: &Project, config: &MobileConfig, platform: Platform) -> Option<&'static str> {
    if calls_other_tauri(project, platform) {
        return Some("calls another Tauri CLI than this project uses");
    }
    // `app.id` changed since it was made: its MainActivity.kt sits under the old ID, so the patch
    // that keeps pages clear of the system bars would be skipped (catalog SET-08).
    let dir = project.mobile_dir().join(gen_dir(platform));
    if platform == Platform::Android
        && dir.exists()
        && !project.mobile_dir().join(config.android_activity_path()).exists()
    {
        return Some("was made for another app.id");
    }
    None
}

/// The commands `prepare` runs, in order.
pub fn steps(project: &Project, config: &MobileConfig, platform: Platform) -> Vec<Process> {
    let mut steps = Vec::new();
    if !project.mobile_dir().join(gen_dir(platform)).exists() || outdated(project, config, platform).is_some() {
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
    if let Some(reason) = outdated(project, config, platform) {
        let dir = project.mobile_dir().join(gen_dir(platform));
        ui::step(format!(
            "{} {reason}. Recreating it; it is generated from mobile.toml.",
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
    if platform == Platform::Android && crate::android::sdk().is_none() {
        return Err(miette!(
            code = "native::no_android_sdk",
            help = "install it with Android Studio, or set ANDROID_HOME to where it is; `laravel-mobile doctor --platform android` lists every step",
            "the Android SDK is not installed, or ANDROID_HOME does not point to it"
        ));
    }
    Ok(())
}

/// Prints the prepare steps for `--dry-run`.
pub fn print_steps(project: &Project, config: &MobileConfig, platform: Platform) {
    if let Some(reason) = outdated(project, config, platform) {
        eprintln!("  remove {MOBILE_DIR}/{}, which {reason}", gen_dir(platform));
    }
    for step in steps(project, config, platform) {
        eprintln!("  {}", step.display());
    }
    eprintln!("  {}", ui::dim("laravel-mobile sync"));
}
