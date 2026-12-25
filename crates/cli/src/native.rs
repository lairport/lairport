//! Preparing the Xcode and Gradle projects in `apps/native/gen` before `dev` or `build` hands
//! off to Tauri: create them if missing, generate every icon size, and patch them from
//! `lairport.toml`. They are generated and gitignored, so a fresh clone builds the same way. The
//! desktop app has no generated project; it needs only the icon sizes.

use std::path::Path;

use lairport_config::Config;
use miette::{Report, Result, miette};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::artifact::BUILDS_DIR;
use crate::commands::sync;
use crate::process::Process;
use crate::project::{Project, cannot_remove, cannot_write};
use crate::{Platform, tauri, ui};

/// Where an Xcode project goes that is made again. It may hold work of the developer's own.
const REPLACED_DIR: &str = "target/lairport/replaced";

/// The [`Stamp`] in a generated native project.
const STAMP: &str = ".lairport-project.json";

/// What a generated native project was made with. Tauri writes these values only when it makes the
/// project, so another value makes it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    /// The version of the Tauri CLI, such as `2.13.0`.
    tauri: String,
    app_id: String,
    /// `ios.minimum_version`. `sync` writes Android's.
    #[serde(skip_serializing_if = "Option::is_none")]
    minimum: Option<String>,
    /// The SHA-256 of `project.yml` when `xcodegen` last read it for Lairport.
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<String>,
}

impl Stamp {
    fn new(config: &Config, platform: Platform, tauri: Option<String>) -> Self {
        Self {
            tauri: tauri.unwrap_or_default(),
            app_id: config.app.id.clone(),
            minimum: (platform == Platform::Ios).then(|| config.ios.minimum_version.clone()),
            project: None,
        }
    }

    /// The stamp in `dir`; `None` when it has none, or a damaged one.
    fn read(dir: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(dir.join(STAMP)).ok()?).ok()
    }

    fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join(STAMP);
        let json = serde_json::to_string(self).expect("a stamp is plain JSON");
        std::fs::write(&path, json + "\n").map_err(cannot_write(&path))
    }
}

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

/// Why the generated native project must be made again, if it must. `tauri` is the version of the
/// project's Tauri CLI, or `None` when it can't tell.
fn outdated(project: &Project, config: &Config, platform: Platform, tauri: Option<&str>) -> Option<&'static str> {
    let dir = project.native_dir().join(gen_dir(platform)?);
    if !dir.exists() {
        return None;
    }
    if calls_other_tauri(project, platform) {
        return Some("calls another Tauri CLI than this project uses");
    }
    // `app.id` changed since it was made: its MainActivity.kt sits under the old ID, so the patch
    // that keeps pages clear of the system bars would be skipped (catalog SET-08).
    if platform == Platform::Android && !project.native_dir().join(config.android_activity_path()).exists() {
        return Some("was made for another app.id");
    }
    let Some(stamp) = Stamp::read(&dir) else {
        return Some("does not say which Tauri CLI version made it");
    };
    if stamp.app_id != config.app.id {
        return Some("was made for another app.id");
    }
    if tauri.is_some_and(|version| version != stamp.tauri) {
        return Some("was made by another Tauri CLI version");
    }
    if platform == Platform::Ios && stamp.minimum.as_ref() != Some(&config.ios.minimum_version) {
        return Some("was made for another ios.minimum_version");
    }
    None
}

/// The version of the project's Tauri CLI, such as `2.13.0`.
fn tauri_version(project: &Project) -> Option<String> {
    match tauri::probe(project) {
        tauri::Probe::Version(text) => text.split_whitespace().last().map(str::to_owned),
        tauri::Probe::Missing | tauri::Probe::Failed(_) => None,
    }
}

/// Takes the generated project away, so the next `dev` or `build` makes it again. An Xcode project
/// moves to [`REPLACED_DIR`] without its build output, and its new folder is returned: before
/// `[ios.entitlements]`, a change by hand was the only way to add some settings.
pub fn remove(project: &Project, platform: Platform) -> Result<Option<String>> {
    let Some(dir) = gen_dir(platform).map(|dir| project.native_dir().join(dir)) else { return Ok(None) };
    if platform != Platform::Ios {
        std::fs::remove_dir_all(&dir).map_err(cannot_remove(&dir))?;
        return Ok(None);
    }
    for output in ["build", "Externals"].map(|name| dir.join(name)).iter().filter(|output| output.exists()) {
        std::fs::remove_dir_all(output).map_err(cannot_remove(output))?;
    }
    // An earlier one stays: it may be the one with the developer's changes.
    let kept = std::iter::once(format!("{REPLACED_DIR}/apple"))
        .chain((2..).map(|number| format!("{REPLACED_DIR}/apple-{number}")))
        .find(|kept| !project.path(kept).exists())
        .expect("one of the names is free");
    let parent = project.path(REPLACED_DIR);
    std::fs::create_dir_all(&parent).map_err(cannot_write(&parent))?;
    std::fs::rename(&dir, project.path(&kept)).map_err(|error| {
        miette!(
            code = "native::cannot_move",
            help = "move it out of the project yourself, or delete it if you changed nothing in it, then try again",
            "cannot move {} to {kept}: {error}",
            ui::relative(&dir, &project.root)
        )
    })?;
    Ok(Some(kept))
}

/// The command that makes the native project.
fn init(project: &Project, platform: Platform) -> Process {
    tauri::process(project, "init", &[platform.tauri(), "init", "--ci"])
}

/// The commands that write every icon size.
fn icons(project: &Project, config: &Config, platform: Platform) -> Vec<Process> {
    let mut commands = Vec::new();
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

/// Checks the toolchain `platform` needs, makes the native project if it is missing or
/// [`outdated`], and syncs again so it gets `lairport.toml`'s permissions and `icons/icon.png`
/// stays the 1024px source. Returns [`sync::Plan::unpatched`] for Android.
pub fn prepare(project: &Project, config: &Config, platform: Platform) -> Result<Vec<String>> {
    check_toolchain(project, platform)?;
    if let Some(dir) = gen_dir(platform) {
        let dir = project.native_dir().join(dir);
        let tauri = tauri_version(project);
        if let Some(reason) = outdated(project, config, platform, tauri.as_deref()) {
            let builds = match project.path(BUILDS_DIR).exists() {
                true => format!(" Your finished builds stay in {BUILDS_DIR}."),
                false => String::new(),
            };
            let kept = remove(project, platform)?
                .map(|kept| format!(" The old one is in {kept}, with any changes you made."))
                .unwrap_or_default();
            ui::step(format!(
                "{} {reason}. Recreating it; it is generated from {}.{builds}{kept}",
                ui::relative(&dir, &project.root),
                project.config_file()
            ));
        }
        if !dir.exists() {
            init(project, platform).run(project)?;
            Stamp::new(config, platform, tauri).write(&dir)?;
        }
    }
    for command in icons(project, config, platform) {
        command.run(project)?;
    }
    if platform == Platform::Ios {
        flatten_ios_icons(project, config)?;
    }
    let plan = sync::plan(project, config, Some(platform))?;
    sync::write(&plan)?;
    if platform == Platform::Ios && needs_xcodegen(project, config) {
        update_xcode_project(project, config, &xcodegen(project))?;
    }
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
            "if you changed the project yourself, {}. If not, run `cargo install lairport --locked` and `lairport upgrade`, or go back to the Tauri CLI version you used before",
            sync::remake_android(project)
        ),
        "Lairport can't add its lines to the Android project from {tauri}: {}",
        unpatched.join("; ")
    )
}

/// Tauri runs this only when it makes the project, so a file or setting that `sync` adds later
/// isn't in the Xcode project until it runs again.
fn xcodegen(project: &Project) -> Process {
    let mut command =
        Process::new("xcodegen", "xcodegen", &["generate"], &format!("{}/gen/apple", project.native_dir_name()));
    command.quiet = true;
    command
}

/// Whether the Xcode project lacks the privacy manifest, or was made from another `project.yml`
/// than the one `sync` writes.
fn needs_xcodegen(project: &Project, config: &Config) -> bool {
    let apple = project.native_dir().join("gen/apple");
    let has_manifest = std::fs::read_dir(&apple).into_iter().flatten().flatten().any(|entry| {
        std::fs::read_to_string(entry.path().join("project.pbxproj"))
            .is_ok_and(|text| text.contains("PrivacyInfo.xcprivacy"))
    });
    !has_manifest || Stamp::read(&apple).is_none_or(|stamp| stamp.project != project_yml_hash(&apple, config))
}

/// The SHA-256 of `project.yml` with the values of `lairport.toml`, which it has after a sync.
fn project_yml_hash(apple: &Path, config: &Config) -> Option<String> {
    let text = std::fs::read_to_string(apple.join("project.yml")).ok()?;
    let hash = Sha256::digest(config.patch_ios_project(&text));
    Some(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Runs `xcodegen`, records the `project.yml` it read, and syncs again, because it also writes
/// `Info.plist` and the entitlements. The build scripts of plugins write their keys there too, and
/// run again in the next build.
fn update_xcode_project(project: &Project, config: &Config, xcodegen: &Process) -> Result<()> {
    xcodegen.run(project).map_err(|error| {
        miette!(
            code = "native::xcodegen",
            help = "run `brew install xcodegen`, then try again",
            "cannot add the privacy manifest and settings to the Xcode project: {error}"
        )
    })?;
    // Before the stamp, so a failure here runs both again.
    for dir in tauri::build_dirs(project, Platform::Ios.tauri()) {
        forget_plugin_builds(&dir, &project.native_locked_with("tauri-plugin"))?;
    }
    let apple = project.native_dir().join("gen/apple");
    if let Some(stamp) = Stamp::read(&apple) {
        Stamp { project: project_yml_hash(&apple, config), ..stamp }.write(&apple)?;
    }
    sync::write(&sync::plan(project, config, Some(Platform::Ios))?)
}

/// Makes Cargo run the build scripts of `plugins` again for iOS, by removing what it saved of their
/// output in `build_dir`. A plugin's script adds its keys to `Info.plist` and the entitlements, but
/// Cargo doesn't watch those files, so a new Xcode project would stay without the keys.
// Upstream: https://github.com/tauri-apps/plugins-workspace/issues/3596. Remove when tauri-plugin emits
// `rerun-if-changed` for those files.
fn forget_plugin_builds(build_dir: &Path, plugins: &[String]) -> Result<()> {
    let folders = |dir: &Path| {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).filter(|path| path.is_dir()).collect::<Vec<_>>()
    };
    let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let targets = folders(build_dir).into_iter().filter(|dir| name(dir).contains("-apple-ios"));
    for package in targets.flat_map(|target| folders(&target)).flat_map(|profile| folders(&profile.join("build"))) {
        let named = name(&package);
        // Newer Cargo versions write `<crate>/<hash>/run/stdout`, older ones `<crate>-<hash>/output`.
        let outputs = if plugins.contains(&named) {
            folders(&package).iter().map(|unit| unit.join("run/stdout")).collect()
        } else if named.rsplit_once('-').is_some_and(|(plugin, _)| plugins.iter().any(|name| name == plugin)) {
            vec![package.join("output")]
        } else {
            Vec::new()
        };
        for output in outputs.iter().filter(|output| output.exists()) {
            std::fs::remove_file(output).map_err(cannot_remove(output))?;
        }
    }
    Ok(())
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

/// `png` as 8-bit RGBA, the only kind that Tauri compiles into the app; `None` when it already is.
pub fn rgba(png: &[u8]) -> Option<Vec<u8>> {
    // The bit depth and the color type in a PNG's header.
    if png.get(24..26) == Some(&[8, 6]) {
        return None;
    }
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    image.into_rgba8().write_to(&mut out, image::ImageFormat::Png).ok()?;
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
    let made = gen_dir(platform).filter(|dir| project.native_dir().join(dir).exists());
    let reason = made.and_then(|_| outdated(project, config, platform, tauri_version(project).as_deref()));
    if let (Some(reason), Some(dir)) = (reason, made) {
        let dir = format!("{}/{dir}", project.native_dir_name());
        steps.push(match platform {
            Platform::Ios => format!("move {dir}, which {reason}, to {REPLACED_DIR}"),
            _ => format!("remove {dir}, which {reason}"),
        });
    }
    if platform == Platform::Ios && needs_llvm_tools() {
        steps.push("rustup component add llvm-tools".to_owned());
    }
    let makes_project = gen_dir(platform).is_some() && (made.is_none() || reason.is_some());
    if makes_project {
        steps.push(init(project, platform).display());
    }
    steps.extend(icons(project, config, platform).iter().map(Process::display));
    steps.push("lairport sync".to_owned());
    if platform == Platform::Ios && (makes_project || needs_xcodegen(project, config)) {
        steps.push(xcodegen(project).display());
        steps.push("lairport sync".to_owned());
    }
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

#[cfg(test)]
mod project_tests {
    use super::*;

    fn config() -> Config {
        Config::parse(
            r#"
            app = { id = "com.acme.app", name = "Acme" }
            server = { url = "https://acme.com" }
            ios = { minimum_version = "16.4" }
            "#,
            "lairport.toml",
        )
        .unwrap()
    }

    /// An app whose `gen/<platform>` was made with `config` and Tauri CLI 2.13.0.
    fn made(config: &Config, platform: Platform) -> (tempfile::TempDir, Project, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let project = Project { root: root.path().into(), package_name: "acme".into() };
        let dir = project.native_dir().join(gen_dir(platform).unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(project.native_dir().join("Cargo.toml"), "[package]\nname = \"acme-native\"\n").unwrap();
        if platform == Platform::Android {
            let activity = project.native_dir().join(config.android_activity_path());
            std::fs::create_dir_all(activity.parent().unwrap()).unwrap();
            std::fs::write(activity, "").unwrap();
        }
        Stamp::new(config, platform, Some("2.13.0".into())).write(&dir).unwrap();
        (root, project, dir)
    }

    #[test]
    fn a_project_is_outdated_when_a_value_tauri_wrote_changes() {
        let config = config();
        for platform in [Platform::Ios, Platform::Android] {
            let (_root, project, dir) = made(&config, platform);
            let reason = |config: &Config, tauri| outdated(&project, config, platform, tauri);
            assert_eq!(reason(&config, Some("2.13.0")), None);
            assert_eq!(reason(&config, None), None, "a CLI that can't tell its version is no reason");
            assert_eq!(reason(&config, Some("2.14.0")), Some("was made by another Tauri CLI version"));

            let mut other = config.clone();
            other.app.id = "com.acme.notes".into();
            assert_eq!(reason(&other, Some("2.13.0")), Some("was made for another app.id"));

            let mut newer = config.clone();
            newer.ios.minimum_version = "17.0".into();
            let expected = (platform == Platform::Ios).then_some("was made for another ios.minimum_version");
            assert_eq!(reason(&newer, Some("2.13.0")), expected);

            for damage in [Some("{"), None] {
                match damage {
                    Some(text) => std::fs::write(dir.join(STAMP), text).unwrap(),
                    None => std::fs::remove_file(dir.join(STAMP)).unwrap(),
                }
                let expected = Some("does not say which Tauri CLI version made it");
                assert_eq!(reason(&config, Some("2.13.0")), expected);
            }
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(reason(&config, Some("2.13.0")), None, "one that isn't there is not outdated");
        }
    }

    #[test]
    fn each_replaced_xcode_project_is_kept() {
        let config = config();
        let (_root, project, dir) = made(&config, Platform::Ios);
        for (kept, own) in [("target/lairport/replaced/apple", "first"), ("target/lairport/replaced/apple-2", "second")]
        {
            for output in ["build", "Externals"] {
                std::fs::create_dir_all(dir.join(output)).unwrap();
            }
            std::fs::write(dir.join("Own.swift"), own).unwrap();
            assert_eq!(remove(&project, Platform::Ios).unwrap().as_deref(), Some(kept));
            assert!(!dir.exists());
            assert_eq!(std::fs::read_to_string(project.path(kept).join("Own.swift")).unwrap(), own);
            assert!(!project.path(kept).join("build").exists() && !project.path(kept).join("Externals").exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn xcodegen_runs_until_the_project_has_the_manifest_and_settings() {
        use std::os::unix::fs::PermissionsExt;

        let mut config = config();
        let (_root, project, apple) = made(&config, Platform::Ios);
        let app = apple.join("acme_iOS");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(apple.join("acme.xcodeproj")).unwrap();
        std::fs::write(
            apple.join("project.yml"),
            "targets:\n  acme_iOS:\n    settings:\n      base:\n        ENABLE_BITCODE: false\n",
        )
        .unwrap();
        // Like xcodegen, it lists the files in the app's folder and writes Info.plist from project.yml.
        let stub = project.path("xcodegen");
        std::fs::write(
            &stub,
            "#!/bin/sh\nls acme_iOS > acme.xcodeproj/project.pbxproj\necho '<plist version=\"1.0\"><dict/></plist>' > acme_iOS/Info.plist\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut command = xcodegen(&project);
        command.program = stub.display().to_string();
        let sync = |config: &Config| sync::write(&sync::plan(&project, config, Some(Platform::Ios)).unwrap()).unwrap();

        std::fs::write(
            project.path("Cargo.lock"),
            "[[package]]\nname = \"tauri-plugin-ble\"\nversion = \"1.0.0\"\ndependencies = [\"tauri\", \"tauri-plugin 2.8.1\"]\n\n[[package]]\nname = \"ring\"\nversion = \"0.17.0\"\ndependencies = [\"cc\"]\n",
        )
        .unwrap();
        let output = |path: &str| {
            let path = project.path("target/mobile-build").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        };
        let plugins = [
            "aarch64-apple-ios/release/build/tauri-plugin-ble-0a1b/output",
            "ios/aarch64-apple-ios-sim/debug/build/tauri-plugin-ble/0a1b/run/stdout",
        ]
        .map(output);
        let others = [
            "aarch64-apple-ios/release/build/ring-0a1b/output",
            "aarch64-linux-android/debug/build/tauri-plugin-ble-0a1b/output",
        ]
        .map(output);

        sync(&config);
        assert!(needs_xcodegen(&project, &config));
        update_xcode_project(&project, &config, &command).unwrap();
        assert!(plugins.iter().all(|path| !path.exists()), "the build scripts of plugins run again");
        assert!(others.iter().all(|path| path.exists()), "the others don't");
        assert!(!needs_xcodegen(&project, &config));
        let info: serde_json::Value = plist::from_file(app.join("Info.plist")).unwrap();
        assert!(info.get("UISupportedInterfaceOrientations").is_some(), "synced after xcodegen: {info}");
        assert_eq!(outdated(&project, &config, Platform::Ios, Some("2.13.0")), None, "the rest of the stamp stays");

        // A sync of its own doesn't hide the changed project.yml.
        config.ios.ipad = false;
        sync(&config);
        assert!(needs_xcodegen(&project, &config));

        command.program = "/nowhere/xcodegen".into();
        let error = update_xcode_project(&project, &config, &command).unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "native::xcodegen");
        assert!(needs_xcodegen(&project, &config), "the next build tries again");
    }
}
