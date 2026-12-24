//! Preparing the Xcode and Gradle projects in `apps/native/gen` before `dev` or `build` hands
//! off to Tauri: create them if missing, generate every icon size, and patch them from
//! `lairport.toml`. They are generated and gitignored, so a fresh clone builds the same way. The
//! desktop app has no generated project; it needs only the icon sizes.

use lairport_config::Config;
use miette::{Report, Result, miette};

use crate::artifact::BUILDS_DIR;
use crate::commands::sync;
use crate::process::Process;
use crate::project::Project;
use crate::{Platform, tauri, ui};

/// The generated native project, relative to `apps/native`. The desktop app has none.
pub fn gen_dir(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Ios => Some("gen/apple"),
        Platform::Android => Some("gen/android"),
        Platform::Desktop => None,
    }
}

/// Whether the generated Android project calls a different Tauri CLI than this project uses,
/// such as one made with `cargo tauri` before `@tauri-apps/cli` was added. Gradle runs the CLI
/// named in `BuildTask.kt`, so it fails where only the other one is installed, as on CI.
pub fn calls_other_tauri(project: &Project, platform: Platform) -> bool {
    if platform != Platform::Android {
        return false;
    }
    let task = project.native_dir().join("gen/android/buildSrc/src/main/kotlin/BuildTask.kt");
    let Ok(source) = std::fs::read_to_string(task) else { return false };
    let Some(executable) = source.split("val executable = \"\"\"").nth(1).and_then(|rest| rest.split("\"\"\"").next())
    else {
        return false;
    };
    (executable == "cargo") != (tauri::source(project) == tauri::Source::Cargo)
}

/// Whether the generated Android project has the `MainActivity.kt` of another `app.id` than
/// `config`'s, such as a profile's.
pub fn made_for_another_app(project: &Project, config: &Config) -> bool {
    let dir = project.native_dir();
    !dir.join(config.android_activity_path()).exists()
        && sync::files_under(&dir.join("gen/android/app/src/main/java"))
            .iter()
            .any(|path| path.file_name().is_some_and(|name| name == "MainActivity.kt"))
}

/// Why the generated native project must be made again, if it must.
fn outdated(project: &Project, config: &Config, platform: Platform) -> Option<&'static str> {
    if calls_other_tauri(project, platform) {
        return Some("calls another Tauri CLI than this project uses");
    }
    // `app.id` changed since it was made: its MainActivity.kt sits under the old ID, so the patch
    // that keeps pages clear of the system bars would be skipped (catalog SET-08).
    if platform == Platform::Android
        && project.native_dir().join("gen/android").exists()
        && !project.native_dir().join(config.android_activity_path()).exists()
    {
        return Some("was made for another app.id");
    }
    None
}

/// The commands `prepare` runs, in order.
fn commands(project: &Project, config: &Config, platform: Platform) -> Vec<Process> {
    let mut commands = Vec::new();
    if let Some(dir) = gen_dir(platform)
        && (!project.native_dir().join(dir).exists() || outdated(project, config, platform).is_some())
    {
        commands.push(tauri::process(project, "init", &[platform.tauri(), "init", "--ci"]));
    }
    let icon = project.path(&config.icon.source);
    if icon.exists() {
        let icon = icon.display().to_string();
        // With `gen/` present, `tauri icon` also fills the Xcode and Gradle icon sets. It always
        // writes the desktop sizes, which tauri.conf.json lists for the desktop app.
        let mut step = tauri::process(project, "icon", &["icon", &icon, "--output", "icons"]);
        // It also writes desktop and other-platform icons, one line each; show its output only on failure.
        step.quiet = true;
        commands.push(step);
        // Linux menus use 256 and 512 px icons, which `tauri icon` writes only when asked.
        if platform == Platform::Desktop {
            let sizes = ["icon", &icon, "--output", "icons", "--png", "256", "--png", "512"];
            let mut step = tauri::process(project, "icon", &sizes);
            step.quiet = true;
            commands.push(step);
        }
    }
    commands
}

/// Checks the toolchain `platform` needs, runs [`commands`], and syncs again so the new native
/// project gets `lairport.toml`'s permissions and `icons/icon.png` stays the 1024px source.
/// Returns [`sync::Plan::unpatched`] for Android.
pub fn prepare(project: &Project, config: &Config, platform: Platform) -> Result<Vec<String>> {
    check_toolchain(project, platform)?;
    if let Some(reason) = outdated(project, config, platform)
        && let Some(dir) = gen_dir(platform)
    {
        let dir = project.native_dir().join(dir);
        let kept = match project.path(BUILDS_DIR).exists() {
            true => format!(" Your finished builds stay in {BUILDS_DIR}."),
            false => String::new(),
        };
        ui::step(format!(
            "{} {reason}. Recreating it; it is generated from {}.{kept}",
            ui::relative(&dir, &project.root),
            project.config_file()
        ));
        std::fs::remove_dir_all(&dir)
            .map_err(|error| miette!(code = "native::cannot_remove", "cannot remove {}: {error}", dir.display()))?;
    }
    for command in commands(project, config, platform) {
        command.run(project)?;
    }
    if platform == Platform::Ios {
        flatten_ios_icons(project, config)?;
    }
    let plan = sync::plan(project, config, Some(platform))?;
    sync::write(&plan)?;
    Ok(if platform == Platform::Android { plan.unpatched } else { Vec::new() })
}

/// Why a build stops when [`prepare`] found no place for some of Lairport's lines in the Android
/// project: the app would start without what they do, such as staying clear of the system bars.
pub fn template_changed(project: &Project, unpatched: &[String]) -> Report {
    let tauri = match tauri::probe(project) {
        tauri::Probe::Version(version) => version,
        tauri::Probe::Missing | tauri::Probe::Failed(_) => "the Tauri CLI".to_owned(),
    };
    miette!(
        code = "native::template_changed",
        help = format!(
            "if you changed the project yourself, {}. If not, run `cargo install lairport` and `lairport upgrade`, or go back to the Tauri CLI version you used before",
            sync::remake_android(project)
        ),
        "Lairport can't add its lines to the Android project from {tauri}: {}",
        unpatched.join("; ")
    )
}

/// The App Store refuses an app icon with an alpha channel, which `tauri icon` keeps from a
/// transparent source. Each icon in the Xcode icon set is saved without one, its transparent
/// parts filled with `splash.background`, the color the launch screen already shows.
fn flatten_ios_icons(project: &Project, config: &Config) -> Result<()> {
    let dir = project.native_dir().join("gen/apple/Assets.xcassets/AppIcon.appiconset");
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(()) };
    let background = rgb(&config.splash.background);
    for path in
        entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ext| ext == "png"))
    {
        let png = std::fs::read(&path)
            .map_err(|error| miette!(code = "native::cannot_read", "cannot read {}: {error}", path.display()))?;
        if let Some(flat) = flatten(&png, background) {
            std::fs::write(&path, flat)
                .map_err(|error| miette!(code = "native::cannot_write", "cannot write {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

/// `png` without its alpha channel, laid over `background`; `None` when it has no alpha channel.
fn flatten(png: &[u8], background: [u8; 3]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    if !image.color().has_alpha() {
        return None;
    }
    let rgba = image.into_rgba8();
    let flat = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let mix = |front: u8, back: u8| {
            ((u16::from(front) * u16::from(a) + u16::from(back) * (255 - u16::from(a))) / 255) as u8
        };
        image::Rgb([mix(r, background[0]), mix(g, background[1]), mix(b, background[2])])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    flat.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// A validated `#RRGGBB` color from lairport.toml.
fn rgb(hex: &str) -> [u8; 3] {
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2).unwrap_or("ff"), 16).unwrap_or(255);
    [channel(1), channel(3), channel(5)]
}

fn check_toolchain(project: &Project, platform: Platform) -> Result<()> {
    if platform == Platform::Ios && !cfg!(target_os = "macos") {
        return Err(miette!(
            code = "native::needs_macos",
            help =
                "preview on any phone from this machine with `lairport dev`; native iOS builds need macOS with Xcode",
            "iOS apps can only be built on a Mac"
        ));
    }
    tauri::ensure(project)?;
    if platform == Platform::Desktop
        && let Some(missing) = crate::desktop::missing()
    {
        return Err(miette!(
            code = "native::desktop_prerequisites",
            help = match &missing.fix {
                Some(fix) => format!("install it with `{fix}`; `lairport doctor desktop` checks again"),
                None => missing.hint.clone(),
            },
            "the {} app needs {}, which is not installed",
            platform.name(),
            missing.what
        ));
    }
    if platform == Platform::Ios && needs_llvm_tools() {
        ui::step("Adding rustup's llvm-tools, which Xcode 27 needs to link the app's Swift plugins.");
        let added = std::process::Command::new("rustup")
            .args(["component", "add", "llvm-tools"])
            .status()
            .is_ok_and(|status| status.success());
        if !added || needs_llvm_tools() {
            return Err(miette!(
                code = "native::no_llvm_tools",
                help = "run `rustup component add llvm-tools`; `lairport doctor ios` checks again",
                "Xcode 27 cannot link the app's Swift plugins without rustup's llvm-tools, which is not installed"
            ));
        }
    }
    if platform == Platform::Android && crate::android::sdk().is_none() {
        return Err(miette!(
            code = "native::no_android_sdk",
            help = "install it with Android Studio, or set ANDROID_HOME to where it is; `lairport doctor android` lists every step",
            "the Android SDK is not installed, or ANDROID_HOME does not point to it"
        ));
    }
    Ok(())
}

/// Whether this Mac's Xcode needs rustup's llvm-tools and the toolchain lacks it. Xcode 27 hides
/// the `@_cdecl` entry points of the app's Swift plugins from Rust, and swift-rs restores them with
/// llvm-objcopy; without it, the build only warns, and linking fails later with "Undefined
/// symbols: _init_plugin_…".
// Upstream: https://github.com/Brendonovich/swift-rs/issues/83. Remove when swift-rs links with
// Xcode 27 without llvm-tools.
pub fn needs_llvm_tools() -> bool {
    let output = |program: &str, args: &[&str]| {
        let output = std::process::Command::new(program).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let xcode_major = output("xcodebuild", &["-version"])
        .and_then(|v| v.trim_start_matches("Xcode ").split(['.', '\n']).next()?.trim().parse::<u32>().ok());
    if !cfg!(target_os = "macos") || xcode_major.is_none_or(|major| major < 27) {
        return false;
    }
    let objcopy = output("rustc", &["--print", "sysroot"]).map(|sysroot| {
        std::path::Path::new(&sysroot)
            .join(format!("lib/rustlib/{}-apple-darwin/bin/llvm-objcopy", std::env::consts::ARCH))
    });
    !objcopy.is_some_and(|path| path.exists())
}

/// What [`prepare`] would do, for `--dry-run`.
pub fn steps(project: &Project, config: &Config, platform: Platform) -> Vec<String> {
    let mut steps = Vec::new();
    if let (Some(reason), Some(dir)) = (outdated(project, config, platform), gen_dir(platform)) {
        steps.push(format!("remove {}/{dir}, which {reason}", project.native_dir_name()));
    }
    if platform == Platform::Ios && needs_llvm_tools() {
        steps.push("rustup component add llvm-tools".to_owned());
    }
    steps.extend(commands(project, config, platform).iter().map(Process::display));
    steps.push("lairport sync".to_owned());
    steps
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    #[test]
    fn app_store_icons_lose_their_alpha_over_the_splash_color() {
        let mut icon = image::RgbaImage::new(2, 1);
        icon.put_pixel(0, 0, image::Rgba([200, 10, 10, 255]));
        icon.put_pixel(1, 0, image::Rgba([0, 0, 0, 0]));
        let mut png = std::io::Cursor::new(Vec::new());
        icon.write_to(&mut png, image::ImageFormat::Png).unwrap();

        let flat = image::load_from_memory(&flatten(png.get_ref(), rgb("#0A84FF")).unwrap()).unwrap();
        assert!(!flat.color().has_alpha());
        let flat = flat.into_rgb8();
        assert_eq!(flat.get_pixel(0, 0).0, [200, 10, 10], "opaque pixels keep their color");
        assert_eq!(flat.get_pixel(1, 0).0, [10, 132, 255], "transparent ones take the splash color");

        let opaque = flatten(png.get_ref(), [0, 0, 0]).unwrap();
        assert_eq!(flatten(&opaque, [0, 0, 0]), None, "an icon without alpha is left alone");
    }
}
