//! Preparing the Xcode and Gradle projects in `apps/mobile/gen` before `dev` or `build` hands
//! off to Tauri: create them if missing, generate every icon size, and patch them from
//! `mobile.toml`. They are generated and gitignored, so a fresh clone builds the same way.

use std::process::Command;

use laravel_mobile_config::MobileConfig;
use miette::{Result, miette};

use crate::commands::sync;
use crate::process::Process;
use crate::project::{MOBILE_DIR, Project};
use crate::{Platform, ui};

/// The generated native project, relative to `apps/mobile`.
pub fn gen_dir(platform: Platform) -> &'static str {
    match platform {
        Platform::Ios => "gen/apple",
        Platform::Android => "gen/android",
    }
}

/// The commands `prepare` runs, in order.
pub fn steps(project: &Project, config: &MobileConfig, platform: Platform) -> Vec<Process> {
    let mut steps = Vec::new();
    if !project.mobile_dir().join(gen_dir(platform)).exists() {
        steps.push(Process::new("init", "cargo", &["tauri", platform.tauri(), "init", "--ci"], MOBILE_DIR));
    }
    let icon = project.path(&config.icon.source);
    if icon.exists() {
        let icon = icon.display().to_string();
        // With `gen/` present, `cargo tauri icon` also fills the Xcode and Gradle icon sets.
        let mut step = Process::new("icon", "cargo", &["tauri", "icon", &icon, "--output", "icons"], MOBILE_DIR);
        // It also writes desktop and other-platform icons, one line each; show its output only on failure.
        step.quiet = true;
        steps.push(step);
    }
    steps
}

/// Checks the toolchain `platform` needs, runs [`steps`], and syncs again so the new native
/// project gets `mobile.toml`'s permissions and `icons/icon.png` stays the 1024px source.
pub fn prepare(project: &Project, config: &MobileConfig, platform: Platform) -> Result<()> {
    check_toolchain(platform)?;
    for step in steps(project, config, platform) {
        step.run(project)?;
    }
    let plan = sync::plan(project, config)?;
    sync::write(&plan)?;
    Ok(())
}

fn check_toolchain(platform: Platform) -> Result<()> {
    if platform == Platform::Ios && !cfg!(target_os = "macos") {
        return Err(miette!(
            code = "native::needs_macos",
            help = "preview on any phone from this machine with `laravel-mobile dev`; native iOS builds need macOS with Xcode",
            "iOS apps can only be built on a Mac"
        ));
    }
    let tauri = Command::new("cargo").args(["tauri", "--version"]).output();
    if !tauri.is_ok_and(|output| output.status.success()) {
        return Err(miette!(
            code = "native::no_tauri_cli",
            help = "install it with `cargo install tauri-cli --version '^2' --locked`, or run `laravel-mobile doctor --fix`",
            "the Tauri CLI is not installed"
        ));
    }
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
    for step in steps(project, config, platform) {
        eprintln!("  {}", step.display());
    }
    eprintln!("  {}", ui::dim("laravel-mobile sync"));
}
