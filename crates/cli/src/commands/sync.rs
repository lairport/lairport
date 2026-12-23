//! `lairport sync`: writes the native files in `apps/native` from `lairport.toml`.

use std::ops::Range;
use std::path::{Path, PathBuf};

use lairport_config::{
    ANDROID_GOOGLE_SERVICES, ANDROID_GRADLE, ANDROID_GRADLE_PROPERTIES, ANDROID_MANIFEST, ANDROID_ROOT_GRADLE,
    ANDROID_SCREENS_DIR, ANDROID_STRINGS, Config, IOS_SCREENS_DIR, NativeScreens, OFFLINE_PAGE_PATH, PLUGINS, Plugin,
};
use miette::{Result, miette};
use semver::Version;
use toml_edit::{DocumentMut, Item, Table, value};

use crate::commands::upgrade;
use crate::paid;
use crate::project::{
    NATIVE_DIR, Project, VERSION_FILE, cannot_write, cli_version, lowest_version, refuse_older_cli,
    skips_version_check, write_atomic,
};
use crate::{Platform, SyncArgs, native, signals, skill, source, split, ui};

/// The Cargo target table that holds the plugin crates that only build for phones.
pub const MOBILE_TARGET: &str = r#"cfg(any(target_os = "android", target_os = "ios"))"#;

/// The Cargo target table that holds the crates only the desktop app uses.
pub const DESKTOP_TARGET: &str = r#"cfg(not(any(target_os = "android", target_os = "ios")))"#;

/// The plugin that keeps the desktop app to one window, which `src/plugins.rs` registers first.
const SINGLE_INSTANCE: &str = "tauri-plugin-single-instance";

/// The app's Firebase config for push notifications on Android, in `resources/native`.
pub const GOOGLE_SERVICES: &str = "google-services.json";

/// The app's own Android notification icon, white on transparent, in `resources/native`.
pub const OWN_NOTIFICATION_ICON: &str = "notification-icon.png";

/// Files for the Android app's `assets` folder, in `resources/native`, such as the
/// `adi-registration.properties` Google's developer verification asks for.
pub const ANDROID_ASSETS: &str = "android/assets";

/// Where `sync` copies them in the Android project.
const ANDROID_ASSETS_TARGET: &str = "gen/android/app/src/main/assets";

/// The names `sync` copied there last time, outside the folder Gradle packs.
const ANDROID_ASSETS_RECORD: &str = "gen/android/app/lairport-assets.txt";

/// The app's own offline page, in `resources/native`.
pub const OWN_OFFLINE_PAGE: &str = "offline.html";

/// What Vite's dev server refuses to serve. A list of your own replaces Vite's, so the first six
/// repeat its defaults. The starter kit's `vite.config.ts` has the same list.
pub const VITE_DENY: [&str; 14] = [
    ".env",
    ".env.*",
    "*.{crt,pem,key,p12,pfx,cer,der}",
    ".npmrc",
    ".yarnrc.yml",
    "**/.git/**",
    "*.rs",
    "Cargo.{toml,lock}",
    "lairport.toml",
    "*.{sqlite,sqlite3,db}{,-wal,-shm,-journal}",
    "*.{jks,keystore,p8,mobileprovision}",
    "google-services.json",
    "GoogleService-Info.plist",
    "**/storage/{app,logs,framework}/**",
];

/// The characters that start a string in JavaScript.
const JS_QUOTES: &[u8] = b"'\"`";

/// Every file under `dir`, in its folders too; none when it doesn't exist.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => files_under(&entry.path()),
            Ok(kind) if kind.is_file() => vec![entry.path()],
            _ => Vec::new(),
        })
        .collect()
}

/// The files that differ from what `lairport.toml` generates.
pub struct Plan {
    pub writes: Vec<(PathBuf, Vec<u8>)>,
    /// Files `sync` wrote earlier that the app no longer needs. Each removal comes with a write,
    /// such as the record of copied assets, so a plan with removals is never empty.
    pub removals: Vec<PathBuf>,
    /// What the plan changes in the app's plugin crates, which `write` prints.
    pub changes: Vec<String>,
    pub warnings: Vec<String>,
    /// The app, when this plan moves `apps/native` to its own Cargo workspace.
    pub split: Option<Project>,
    /// The older version that made the files, when this plan moves the app to this CLI's.
    pub moved_from: Option<Version>,
}

impl Plan {
    /// Names the files a command wrote before its own work. Not all come from `lairport.toml`: the
    /// agent skills come from this CLI, and replace a developer's edits.
    pub fn updated(&self, project: &Project) -> String {
        let files: Vec<String> = self.writes.iter().map(|(path, _)| ui::relative(path, &project.root)).collect();
        let count = if files.len() == 1 { "1 file".to_owned() } else { format!("{} files", files.len()) };
        format!("Updated {count}: {}.", files.join(", "))
    }
}

/// What `sync` would write. A variable that only the Android app needs stops the plan when
/// `platform` is Android, and is a warning otherwise.
pub fn plan(project: &Project, config: &Config, platform: Option<Platform>) -> Result<Plan> {
    plan_from(project, config, platform, project.recorded_version()?)
}

/// The plan for an app whose files come from the `recorded` version. Some files name the version
/// that made them. Without another change, a patch release leaves them as they are.
fn plan_from(
    project: &Project,
    config: &Config,
    platform: Option<Platform>,
    recorded: Option<Version>,
) -> Result<Plan> {
    if let Some(made_by) = recorded.as_ref().filter(|made_by| **made_by != cli_version() && same_minor(made_by)) {
        let config = Config { made_by: made_by.to_string(), ..config.clone() };
        let plan = plan_files(project, &config, platform, recorded.clone())?;
        if plan.writes.is_empty() {
            return Ok(plan);
        }
    }
    plan_files(project, config, platform, recorded)
}

/// Whether `made_by` has the same minor version as this CLI.
fn same_minor(made_by: &Version) -> bool {
    let version = cli_version();
    (made_by.major, made_by.minor) == (version.major, version.minor)
}

/// The plan that makes every file with `config`, and names its `made_by` version in them.
fn plan_files(
    project: &Project,
    config: &Config,
    platform: Option<Platform>,
    recorded: Option<Version>,
) -> Result<Plan> {
    if let Some(recorded) = &recorded {
        refuse_older_cli(recorded)?;
    }
    let dir = project.native_dir();
    // The app's own screens, for `presentation = "native"` pages, are compiled in when it has them.
    let mut config = config.clone();
    config.native_screens = NativeScreens {
        ios: dir.join(IOS_SCREENS_DIR).join("Screens.swift").is_file(),
        android: dir.join(ANDROID_SCREENS_DIR).join("Screens.kt").is_file(),
    };
    let config = &config;
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).map_err(|_| {
        miette!(
            code = "project::no_native_app",
            help = "run `lairport init` to create it",
            "{} has no {}/Cargo.toml",
            project.root.display(),
            project.native_dir_name()
        )
    })?;

    let commands = app_commands(&dir.join("src"));
    // The app's own offline page, when it has one, replaces the generated one.
    let own_offline_page = std::fs::read_to_string(project.path(&project.resource(OWN_OFFLINE_PAGE)))
        .ok()
        .map(|page| config.own_offline_page(&page).into_bytes());
    let mut files: Vec<(PathBuf, Vec<u8>)> = config
        .generated_files(&commands)
        .into_iter()
        .map(|file| match &own_offline_page {
            Some(page) if file.path == OFFLINE_PAGE_PATH => (dir.join(file.path), page.clone()),
            _ => (dir.join(file.path), file.contents.into_bytes()),
        })
        .collect();
    let plugins_rs = std::fs::read_to_string(dir.join("src/plugins.rs")).unwrap_or_default();
    let Manifest { mut text, mut changes, mut warnings } = update_manifest(&text, config, &plugins_rs)?;
    let mut removals = Vec::new();
    let split = split::plan(project, config, &text)?.map(|split| {
        text = split.manifest;
        files.extend(split.writes);
        removals.extend(split.removals);
        changes.extend(split.changes);
        project.clone()
    });
    files.push((manifest, text.into_bytes()));
    if paid::registry(config).is_some() {
        warnings.extend(split::warning(project));
    }

    // The Android project exists only after `cargo tauri android init`; patch it when it does.
    let manifest = dir.join(ANDROID_MANIFEST);
    if let Ok(current) = std::fs::read_to_string(&manifest) {
        match with_android_variables(project, config) {
            Ok(filled) => files.push((manifest, filled.patch_android_manifest(&current).into_bytes())),
            Err(error) if platform == Some(Platform::Android) => return Err(error),
            Err(error) => {
                let fix = error.help().map(|help| help.to_string()).unwrap_or_default();
                warnings.push(format!("{error}. The Android app won't build until you {fix}."));
            }
        }
        files.extend(
            config
                .android_backup_rules()
                .into_iter()
                .chain([config.android_debug_manifest(), config.android_proguard_rules()])
                .map(|file| (dir.join(file.path), file.contents.into_bytes())),
        );
    }
    let strings = dir.join(ANDROID_STRINGS);
    if let Ok(current) = std::fs::read_to_string(&strings) {
        files.push((strings, config.patch_android_strings(&current).into_bytes()));
    }
    let activity = dir.join(config.android_activity_path());
    if let Ok(current) = std::fs::read_to_string(&activity) {
        files.push((activity, config.patch_android_activity(&current).into_bytes()));
        files.push((dir.join(config.android_plugin_path()), config.android_plugin().into_bytes()));
        files.push((dir.join(config.android_screens_path()), config.android_screens().into_bytes()));
        files.extend(
            config.android_tab_icons().into_iter().map(|file| (dir.join(file.path), file.contents.into_bytes())),
        );
    }
    let gradle = dir.join(ANDROID_GRADLE);
    if let Ok(current) = std::fs::read_to_string(&gradle) {
        files.push((gradle, config.patch_android_gradle(&current).into_bytes()));
    }
    let properties = dir.join(ANDROID_GRADLE_PROPERTIES);
    if let Ok(current) = std::fs::read_to_string(&properties) {
        files.push((properties, config.patch_gradle_properties(&current).into_bytes()));
    }
    let root_gradle = dir.join(ANDROID_ROOT_GRADLE);
    if let Ok(current) = std::fs::read_to_string(&root_gradle) {
        files.push((root_gradle, config.patch_android_root_gradle(&current).into_bytes()));
    }
    // The iOS project names its entitlements after the app: gen/apple/<name>_iOS/<name>_iOS.entitlements.
    for entry in std::fs::read_dir(dir.join("gen/apple")).into_iter().flatten().flatten() {
        let folder = entry.path();
        let Some(name) = folder.file_name().and_then(|name| name.to_str()).filter(|name| name.ends_with("_iOS")) else {
            continue;
        };
        let path = folder.join(format!("{name}.entitlements"));
        if let Ok(current) = std::fs::read_to_string(&path) {
            files.push((path, config.patch_ios_entitlements(&current).into_bytes()));
        }
    }

    if let Some((name, current)) = vite_config(project) {
        // Gradle writes HTML reports under apps/native/gen, and Vite reloads the page on any HTML change.
        let ignored = ignore_native_in_vite(&current, project.native_dir_name()).unwrap_or(current);
        let updated = deny_project_files_in_vite(&ignored).unwrap_or(ignored);
        files.push((project.path(name), updated.into_bytes()));
    }

    // Copied as they are into the Android project, which Gradle packs into the APK and AAB. A
    // record of what was copied lets a file deleted from the folder leave the build too.
    if dir.join("gen/android/app").is_dir() {
        let source = project.path(&project.resource(ANDROID_ASSETS));
        let target = dir.join(ANDROID_ASSETS_TARGET);
        let copied: Vec<(String, Vec<u8>)> = files_under(&source)
            .into_iter()
            .filter_map(|path| {
                let name = path.strip_prefix(&source).ok()?.to_string_lossy().replace('\\', "/");
                Some((name, std::fs::read(&path).ok()?))
            })
            .collect();
        let record = dir.join(ANDROID_ASSETS_RECORD);
        let mut names: Vec<&str> = copied.iter().map(|(name, _)| name.as_str()).collect();
        names.sort();
        let previous = std::fs::read_to_string(&record).unwrap_or_default();
        removals.extend(
            previous
                .lines()
                .filter(|name| !name.is_empty() && !names.contains(name))
                .map(|name| target.join(name))
                .filter(|path| path.exists()),
        );
        if !names.is_empty() || !previous.is_empty() {
            let text = names.iter().map(|name| format!("{name}\n")).collect::<String>();
            files.push((record, text.into_bytes()));
        }
        files.extend(copied.into_iter().map(|(name, bytes)| (target.join(name), bytes)));
    }

    if config.push_notifications() {
        let google_services = project.resource(GOOGLE_SERVICES);
        match std::fs::read_to_string(project.path(&google_services)) {
            Ok(firebase) => {
                if !firebase.contains(&format!("\"{}\"", config.app.id)) {
                    warnings.push(format!(
                        "{google_services} has no Android app with the package name `{}`. Add one with that name in your Firebase project's settings, then download the file again.",
                        config.app.id
                    ));
                }
                if dir.join("gen/android/app").is_dir() {
                    files.push((dir.join(ANDROID_GOOGLE_SERVICES), firebase.into_bytes()));
                }
            }
            Err(_) => warnings.push(format!(
                "Push notifications need your Firebase project's google-services.json at {google_services} to work on Android. The app builds without it; `native.push.register()` fails until it is there."
            )),
        }
    }
    warnings.extend(config.material_icon_warnings());
    let icon = std::fs::read(project.path(&config.icon.source));
    match &icon {
        Ok(icon) => files.push((dir.join("icons/icon.png"), icon.clone())),
        Err(_) => warnings
            .push(format!("icon.source `{}` does not exist. Add a square 1024×1024 PNG there.", config.icon.source)),
    }
    if config.android_notification_plugin().is_some() && dir.join("gen/android/app").is_dir() {
        // An app's own white-on-transparent notification icon replaces the one drawn from its icon.
        let own_icon = project.resource(OWN_NOTIFICATION_ICON);
        let source = std::fs::read(project.path(&own_icon)).or(icon);
        match source.ok().and_then(|source| crate::android::notification_icons(&source)) {
            Some(icons) => files.extend(icons.into_iter().map(|(path, png)| (dir.join(path), png))),
            None => warnings.push(format!(
                "Android notifications show a plain circle, because the app icon has no mark to draw them with. Add a white-on-transparent PNG at {own_icon}."
            )),
        }
    }

    files.extend(paid::configure(project, config, split.is_some() || project.native_workspace())?);
    files.extend(skill::files().into_iter().map(|(path, text)| (project.path(&path), text.to_vec())));

    // `build` and `dev` make it again, so the values of two apps never mix in one Gradle project.
    if native::made_for_another_app(project, config) {
        let gradle_project = dir.join("gen/android");
        files.retain(|(path, _)| !path.starts_with(&gradle_project));
        removals.retain(|path| !path.starts_with(&gradle_project));
    }

    let mut writes: Vec<_> = files.into_iter().filter(|(path, contents)| !up_to_date(path, contents)).collect();

    // A patch release that changes no file leaves the record alone, so teammates on the patch
    // before it can go on.
    let version = cli_version();
    let same_minor = recorded.as_ref().is_some_and(same_minor);
    let mut moved_from = None;
    if !skips_version_check() && recorded.as_ref() != Some(&version) && !(same_minor && writes.is_empty()) {
        writes.push((project.path(VERSION_FILE), format!("{version}\n").into_bytes()));
        moved_from = recorded;
    }
    Ok(Plan { writes, removals, changes, warnings, split, moved_from })
}

/// `config` with the variables of `android.meta_data` filled in from the environment and `.env`.
pub fn with_android_variables(project: &Project, config: &Config) -> Result<Config> {
    let dotenv = project.env();
    let mut filled = config.clone();
    let missing = filled.fill_env(|name| std::env::var(name).ok().or_else(|| dotenv.get(name).cloned()));
    if missing.is_empty() {
        return Ok(filled);
    }
    let names = missing.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    let lines = missing.iter().map(|name| format!("{name}=")).collect::<Vec<_>>().join(" and ");
    Err(miette!(
        code = "env::missing",
        help = format!("add `{lines}` to .env, or set it in the environment"),
        "`android.meta_data` in {} uses {names}, which {} not set",
        project.config_file(),
        if missing.len() == 1 { "is" } else { "are" }
    ))
}

/// Whether `path` already holds `contents`. Git for Windows checks text files out with CRLF line
/// endings, so a file that differs only in those is up to date too.
fn up_to_date(path: &Path, contents: &[u8]) -> bool {
    let Ok(current) = std::fs::read(path) else { return false };
    current == contents || String::from_utf8_lossy(&current).replace("\r\n", "\n").as_bytes() == contents
}

/// The commands the app registers with `tauri::generate_handler![...]` in the `.rs` files under
/// `src`, by the name pages invoke them with: `commands::check_amount` is `check_amount`. The
/// files `sync` writes, such as `plugins.rs`, register their own plugins' commands, not the app's.
fn app_commands(src: &Path) -> Vec<String> {
    let mut commands = Vec::new();
    let mut dirs = vec![src.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && let Ok(text) = std::fs::read_to_string(&path)
                && !text.starts_with("// @generated by `lairport sync`")
            {
                commands.extend(handler_commands(&text));
            }
        }
    }
    commands.sort();
    commands.dedup();
    commands
}

fn handler_commands(text: &str) -> Vec<String> {
    let code = crate::source::without_comments(text, b"\"");
    let mut commands = Vec::new();
    for (at, _) in code.match_indices("generate_handler!") {
        let after = at + "generate_handler!".len();
        let open = after + (code[after..].len() - code[after..].trim_start().len());
        if !matches!(code.as_bytes().get(open), Some(b'[' | b'(' | b'{')) {
            continue;
        }
        let Some(close) = crate::source::closing(&code, open, b"\"") else { continue };
        commands.extend(
            code[open + 1..close]
                .split(',')
                // A command may carry attributes, such as `#[cfg(desktop)] open_window`.
                .filter_map(|item| item.split_whitespace().last())
                .map(|item| item.rsplit("::").next().unwrap_or_default())
                .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
                .map(str::to_owned),
        );
    }
    commands
}

pub fn write(plan: &Plan) -> Result<()> {
    // An interrupted profile build puts these files back once they are all written.
    let held = signals::hold();
    write_files(plan)?;
    drop(held);
    for change in &plan.changes {
        ui::info(change);
    }
    if let Some(project) = &plan.split {
        split::finish(project);
    }
    if let Some(from) = &plan.moved_from {
        ui::info(format!(
            "This app moved from Lairport {from} to {}. Run `lairport upgrade` to move its packages too.",
            cli_version()
        ));
    }
    Ok(())
}

fn write_files(plan: &Plan) -> Result<()> {
    for path in &plan.removals {
        std::fs::remove_file(path)
            .map_err(|error| miette!(code = "sync::cannot_write", "cannot remove {}: {error}", path.display()))?;
    }
    for (path, contents) in &plan.writes {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
        }
        write_atomic(path, contents)
            .map_err(|error| miette!(code = "sync::cannot_write", "cannot write {}: {error}", path.display()))?;
    }
    Ok(())
}

/// Puts back the files outside `gen/` that a build with a profile writes, and gives `gen/`
/// lairport.toml's own values, once it is dropped or an interrupt ends the command. So the
/// profile's app ID and server are never committed by accident, nor built from Android Studio.
pub struct Restore(Option<signals::Cleanup>);

/// A file as it was before the build.
struct Kept {
    path: PathBuf,
    /// `None` when there was no such file.
    before: Option<Vec<u8>>,
    /// What `sync` writes there. `None` for a file that Cargo or the Tauri CLI writes too.
    written: Option<Vec<u8>>,
}

impl Restore {
    /// Keeps the files `plan`, the first of the build, is about to change.
    pub fn new(project: &Project, plan: &Plan) -> Result<Self> {
        let dir = project.native_dir();
        // `tauri icon` writes its own size over the source icon, and Cargo updates the lock files.
        let mut paths = vec![dir.join("icons/icon.png"), project.server_lock(), dir.join("Cargo.lock")];
        paths.extend(plan.removals.iter().cloned());
        let mut files: Vec<(PathBuf, Option<Vec<u8>>)> = paths.into_iter().map(|path| (path, None)).collect();
        for (path, contents) in &plan.writes {
            if !files.iter().any(|(known, _)| known == path) {
                files.push((path.clone(), Some(contents.clone())));
            }
        }
        let kept = files
            .into_iter()
            .filter(|(path, _)| !path.starts_with(dir.join("gen")))
            .map(|(path, written)| {
                let before = match std::fs::read(&path) {
                    Ok(bytes) => Some(bytes),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => {
                        return Err(miette!(
                            code = "sync::cannot_read",
                            help = "make the file readable for your user, then build again",
                            "cannot read {}, which a build with a profile changes and puts back: {error}",
                            path.display()
                        ));
                    }
                };
                Ok(Kept { path, before, written })
            })
            .collect::<Result<Vec<_>>>()?;
        let project = project.clone();
        Ok(Self(Some(signals::on_exit(move || put_back(&kept, &project))?)))
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        if let Some(cleanup) = self.0.take() {
            cleanup.run();
        }
    }
}

fn put_back(files: &[Kept], project: &Project) {
    let (mut restored, mut warnings) = (false, Vec::new());
    for Kept { path, before, written } in files {
        let now = std::fs::read(path).ok();
        if now == *before {
            continue;
        }
        let file = ui::relative(path, &project.root);
        if written.is_some() && now != *written {
            warnings.push(format!(
                "{file} changed during the build, so it keeps that change and the profile's values. Run `lairport sync` to give it lairport.toml's own values."
            ));
            continue;
        }
        let result = match before {
            Some(bytes) => {
                path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| write_atomic(path, bytes))
            }
            None => std::fs::remove_file(path).inspect(|()| {
                // The folder too, when it was made for this file. One with other files in it stays.
                let _ = path.parent().map(std::fs::remove_dir);
            }),
        };
        match result {
            Ok(()) => restored = true,
            Err(error) => warnings.push(format!(
                "Could not put {file} back, so it still has the profile's build in it: {error}. Run `lairport sync` before you commit."
            )),
        }
    }
    let other_app = sync_gen(project).unwrap_or_else(|error| {
        warnings.push(format!(
            "Could not take the profile's values out of {NATIVE_DIR}/gen: {error}. Run `lairport sync` before you build from it."
        ));
        false
    });
    // Last, because a message to a closed terminal panics.
    if restored {
        ui::info("Put the native files back to lairport.toml's own values.");
    }
    if other_app {
        ui::info(format!(
            "{NATIVE_DIR}/gen/android still holds the profile's app, which has another app.id. The next `lairport build android` or `lairport dev android` makes it again."
        ));
    }
    for warning in warnings {
        ui::warn(warning);
    }
}

/// Gives the native projects in `gen/` lairport.toml's own values. Returns whether the Android one
/// is another app's, which stays as it is.
fn sync_gen(project: &Project) -> Result<bool> {
    let config = project.config()?;
    let mut plan = plan(project, &config, None)?;
    let dir = project.native_dir().join("gen");
    plan.writes.retain(|(path, _)| path.starts_with(&dir));
    plan.removals.retain(|path| path.starts_with(&dir));
    write_files(&plan)?;
    Ok(native::made_for_another_app(project, &config))
}

/// The app's `apps/native/Cargo.toml` as `sync` writes it, and what to tell the developer.
pub struct Manifest {
    pub text: String,
    /// A sentence for each plugin crate raised or removed.
    pub changes: Vec<String>,
    pub warnings: Vec<String>,
}

/// Whether the `src/plugins.rs` text registers `plugin` itself, which means `sync` added its crate.
fn registers(plugins_rs: &str, plugin: &Plugin) -> bool {
    let path = crate_path(plugin);
    // A plugin with guarded paths is built on the line before `.plugin(`.
    let builds = |line: &str| line.contains(".plugin(") || line.contains("let plugin = ");
    let mut above = "";
    plugins_rs.lines().any(|line| {
        // `sync` puts this attribute only on a custom plugin, whose `init` is the developer's code.
        let custom = std::mem::replace(&mut above, line).trim() == "#[rustfmt::skip]";
        !custom && builds(line) && line.contains(&path)
    })
}

/// Whether a plugin under `[plugins.custom]` is built with the crate of `plugin`.
fn custom_uses(config: &Config, plugin: &Plugin) -> bool {
    let path = crate_path(plugin);
    config.plugins.custom.iter().any(|(name, custom)| custom.init_code(name).is_some_and(|init| init.contains(&path)))
}

/// How Rust code names a plugin's crate, such as `tauri_plugin_store::`.
fn crate_path(plugin: &Plugin) -> String {
    format!("{}::", plugin.crate_name.replace('-', "_"))
}

/// Adds the enabled plugin crates to `apps/native/Cargo.toml`, raises those older than this CLI
/// needs, and removes disabled ones, keeping the rest of the file. `plugins_rs` is the app's
/// `src/plugins.rs` before this sync: a disabled plugin's crate it doesn't register, or that a
/// custom plugin uses, is the developer's own, and stays.
pub fn update_manifest(text: &str, config: &Config, plugins_rs: &str) -> Result<Manifest> {
    let mut doc: DocumentMut = text.parse().map_err(|error| {
        miette!(code = "sync::invalid_cargo_toml", "the native app's Cargo.toml is not valid TOML: {error}")
    })?;
    let enabled: Vec<&str> = config.enabled_plugins().iter().map(|plugin| plugin.crate_name).collect();

    // `generate_context!` calls serde_json when tauri.conf.json has plugin settings. Apps made
    // before the template listed it get it here.
    let needs_json = !config.deep_links.is_empty();
    let regular = doc.entry("dependencies").or_insert(Item::Table(Table::new()));
    if let Some(regular) = regular.as_table_mut()
        && needs_json
        && !regular.contains_key("serde_json")
    {
        regular.insert("serde_json", value("1"));
    }

    // build.rs links ios/LairportPlugin.swift with tauri-utils. Apps made before it get it here.
    let build = doc.entry("build-dependencies").or_insert(Item::Table(Table::new()));
    if let Some(build) = build.as_table_mut()
        && !build.contains_key("tauri-utils")
    {
        let mut utils = toml_edit::InlineTable::new();
        utils.insert("version", "2".into());
        utils.insert("features", toml_edit::Array::from_iter(["build-2"]).into());
        build.insert("tauri-utils", value(utils));
    }

    // Plugins that also run on the desktop go in [dependencies], phone-only ones in the phone
    // table, and desktop-only ones in the desktop table. A plugin moves between them with its
    // version and features, as apps made before the desktop app had every plugin in the phone
    // table.
    let table = |plugin: &Plugin| match (config.on_phones(plugin), plugin.desktop) {
        (true, true) => None,
        (true, false) => Some(MOBILE_TARGET),
        (false, _) => Some(DESKTOP_TARGET),
    };
    let is_enabled = |plugin: &Plugin| enabled.contains(&plugin.crate_name);
    let (managed, own): (Vec<&Plugin>, Vec<&Plugin>) = PLUGINS
        .iter()
        .partition(|plugin| is_enabled(plugin) || (registers(plugins_rs, plugin) && !custom_uses(config, plugin)));
    let (mut changes, mut warnings) = (Vec::new(), Vec::new());
    let mut moving: Vec<(&str, Item)> = Vec::new();
    for plugin in &managed {
        for elsewhere in [None, Some(MOBILE_TARGET), Some(DESKTOP_TARGET)] {
            if elsewhere == table(plugin) {
                continue;
            }
            let deps = match elsewhere {
                None => regular_dependencies(&mut doc)?,
                Some(target) => target_dependencies(&mut doc, target)?,
            };
            if let Some(item) = deps.remove(plugin.crate_name) {
                moving.push((plugin.crate_name, item));
            }
        }
    }
    for plugin in &managed {
        let name = plugin.crate_name;
        let deps = match table(plugin) {
            None => regular_dependencies(&mut doc)?,
            Some(target) => target_dependencies(&mut doc, target)?,
        };
        let moved = moving.iter().position(|(moved, _)| *moved == name).map(|at| moving.remove(at).1);
        if !is_enabled(plugin) {
            if deps.remove(name).or(moved).is_some() {
                changes.push(format!(
                    "Removed `{name}` from {NATIVE_DIR}/Cargo.toml, because `{}` is off in lairport.toml.",
                    plugin.key
                ));
            }
            continue;
        }
        let item = deps.entry(name).or_insert_with(|| moved.unwrap_or_else(|| dependency(plugin)));
        let wanted = wanted_version(plugin);
        if let Some(old) = raise(item, wanted) {
            changes.push(if lowest_version(&old) == lowest_version(wanted) {
                format!("Pinned `{name}` to {wanted} in {NATIVE_DIR}/Cargo.toml, the version this Lairport works with.")
            } else {
                format!("Raised `{name}` from {old} to {wanted} in {NATIVE_DIR}/Cargo.toml.")
            });
        }
    }
    for plugin in own {
        if plugin_item(&doc, plugin.crate_name).is_some() && !custom_uses(config, plugin) {
            warnings.push(format!(
                "{NATIVE_DIR}/Cargo.toml has `{}`, which you added. To use it from pages, run `lairport install {}`.",
                plugin.crate_name, plugin.key
            ));
        }
    }

    // With deep links, the second launch a link starts hands the link to the open window.
    let deep_links = enabled.contains(&"tauri-plugin-deep-link");
    let desktop = target_dependencies(&mut doc, DESKTOP_TARGET)?;
    let current = desktop.get(SINGLE_INSTANCE);
    let has_deep_links = current
        .and_then(|item| item.get("features"))
        .and_then(Item::as_array)
        .is_some_and(|features| features.iter().any(|feature| feature.as_str() == Some("deep-link")));
    if current.is_none() || has_deep_links != deep_links {
        let version = current
            .and_then(|item| item.as_str().or_else(|| item.get("version").and_then(Item::as_str)))
            .unwrap_or("2")
            .to_owned();
        let item = if deep_links {
            let mut table = toml_edit::InlineTable::new();
            table.insert("version", version.as_str().into());
            table.insert("features", toml_edit::Array::from_iter(["deep-link"]).into());
            value(table)
        } else {
            value(version)
        };
        desktop.insert(SINGLE_INSTANCE, item);
    }
    Ok(Manifest { text: doc.to_string(), changes, warnings })
}

/// The version of a plugin's crate this CLI's generated files need, as a Cargo requirement.
pub fn wanted_version(plugin: &Plugin) -> &'static str {
    if plugin.registry.is_some() { paid::VERSION } else { plugin.version }
}

/// Raises a dependency that allows a version below `wanted`, a `=` pin included, and returns the
/// requirement it had. When `wanted` is a `=` pin, a range that starts at its version becomes that
/// pin, so Cargo takes no later release. A `path`, `git` or `workspace` dependency is the developer's own.
pub fn raise(item: &mut Item, wanted: &str) -> Option<String> {
    requirement(item)?;
    let version = if item.is_str() { item } else { item.as_table_like_mut()?.get_mut("version")? };
    let old = version.as_str()?.to_owned();
    let (lowest, wanted_lowest) = (lowest_version(&old)?, lowest_version(wanted)?);
    let opens_pin = wanted.starts_with('=') && !old.trim_start().starts_with('=');
    if lowest > wanted_lowest || (lowest == wanted_lowest && !opens_pin) {
        return None;
    }
    let version = version.as_value_mut()?;
    let decor = version.decor().clone();
    *version = wanted.into();
    *version.decor_mut() = decor;
    Some(old)
}

/// The version a dependency asks a registry for, or `None` for a `path`, `git` or `workspace` one.
pub fn requirement(item: &Item) -> Option<&str> {
    let Some(table) = item.as_table_like() else { return item.as_str() };
    if ["path", "git", "workspace"].iter().any(|key| table.contains_key(key)) {
        return None;
    }
    table.get("version")?.as_str()
}

/// A plugin's dependency in the native app's `Cargo.toml`, in whichever table it is.
pub fn plugin_item<'a>(doc: &'a DocumentMut, crate_name: &str) -> Option<&'a Item> {
    let target = |cfg| doc.get("target")?.get(cfg)?.get("dependencies");
    [doc.get("dependencies"), target(MOBILE_TARGET), target(DESKTOP_TARGET)]
        .into_iter()
        .flatten()
        .find_map(|dependencies| dependencies.get(crate_name))
}

/// A plugin's dependency: `"2"` from crates.io, or a paid plugin's version from its registry.
fn dependency(plugin: &Plugin) -> Item {
    if let Some(registry) = plugin.registry {
        return paid::dependency(registry);
    }
    if plugin.features.is_empty() {
        return value(plugin.version);
    }
    let mut table = toml_edit::InlineTable::new();
    table.insert("version", plugin.version.into());
    table.insert("features", toml_edit::Array::from_iter(plugin.features.iter().copied()).into());
    value(table)
}

/// `[dependencies]`.
fn regular_dependencies(doc: &mut DocumentMut) -> Result<&mut Table> {
    doc.entry("dependencies").or_insert(Item::Table(Table::new())).as_table_mut().ok_or_else(|| {
        miette!(code = "sync::invalid_cargo_toml", "`dependencies` in the native app's Cargo.toml must be a table")
    })
}

/// `[target.'<cfg>'.dependencies]`.
fn target_dependencies<'a>(doc: &'a mut DocumentMut, cfg: &str) -> Result<&'a mut Table> {
    let invalid = |what: &str| {
        miette!(code = "sync::invalid_cargo_toml", "`{what}` in the native app's Cargo.toml must be a table")
    };
    let target = doc.entry("target").or_insert(implicit_table()).as_table_mut().ok_or_else(|| invalid("target"))?;
    let table = target.entry(cfg).or_insert(implicit_table()).as_table_mut().ok_or_else(|| invalid(cfg))?;
    table
        .entry("dependencies")
        .or_insert(Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| invalid("dependencies"))
}

/// Adds the native app's directory `dir`, such as `apps/native`, to each ignore list a
/// `laravel new --rust` app's Vite config has, so native builds never reload the page and Vite+'s
/// formatter and linter never rewrite the files `sync` generates there: the watcher's `ignored`
/// and Vite+'s `ignorePatterns` for `fmt` and `lint`. Lists that already name `dir` are left
/// alone; `None` when nothing changes.
fn ignore_native_in_vite(text: &str, dir: &str) -> Option<String> {
    let glob = format!("'**/{dir}/**'");
    let code = source::without_comments(text, JS_QUOTES);
    let mut out = String::with_capacity(text.len() + 64);
    let mut from = 0;
    let mut search = 0;
    while let Some(open) = ["ignored: [", "ignorePatterns: ["]
        .iter()
        .filter_map(|key| code[search..].find(key).map(|at| search + at + key.len() - 1))
        .min()
    {
        let Some(close) = source::closing(&code, open, JS_QUOTES) else { break };
        let list = &text[open + 1..close];
        out.push_str(&text[from..=open]);
        if list.contains(dir) {
            out.push_str(list);
        } else {
            // Keep the list's style: one line or several, with or without a trailing comma. A
            // comment after the last item stays after the new one.
            let items = &list[..code[open + 1..close].trim_end().len()];
            let space = &list[items.len()..];
            let entry = match items.chars().last() {
                None => glob.clone(),
                Some(',') => format!(" {glob},"),
                _ => format!(", {glob}"),
            };
            out.push_str(&format!("{items}{entry}{space}"));
        }
        from = close;
        search = close;
    }
    out.push_str(&text[from..]);
    (out != text).then_some(out)
}

/// The name and text of the app's Vite config, when it has one.
pub fn vite_config(project: &Project) -> Option<(&'static str, String)> {
    ["vite.config.ts", "vite.config.mts", "vite.config.js", "vite.config.mjs"]
        .into_iter()
        .find_map(|name| Some((name, std::fs::read_to_string(project.path(name)).ok()?)))
}

/// Adds [`VITE_DENY`] to the `server` options of a Vite config, because `lairport dev` serves Vite
/// to the whole network. `None` when `server` has `fs` options of its own, or isn't written out
/// in the config.
pub fn deny_project_files_in_vite(text: &str) -> Option<String> {
    let code = source::without_comments(text, JS_QUOTES);
    let (open, close) = vite_server(&code)?;
    if !properties(&code, "fs", open..close).is_empty() {
        return None;
    }
    let line = &text[text[..open].rfind('\n').map_or(0, |at| at + 1)..open];
    let indent = &line[..line.len() - line.trim_start().len()];
    let step = code
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start().len()])
        .find(|space| !space.is_empty())
        .unwrap_or("    ");
    let entries: String = VITE_DENY.iter().map(|glob| format!("{indent}{step}{step}{step}'{glob}',\n")).collect();
    // First in `server`, so options you spread into it still win.
    let mut added = format!(
        "\n{indent}{step}fs: {{
{indent}{step}{step}// `lairport dev` serves Vite to your network, so keep server files and keys out of it.
{indent}{step}{step}// Your list replaces Vite's own, so the first six entries repeat Vite's.
{indent}{step}{step}deny: [\n{entries}{indent}{step}{step}],
{indent}{step}}},"
    );
    let rest = &text[open + 1..close];
    if rest.trim().is_empty() {
        added.push_str(&format!("\n{indent}"));
    } else if rest.contains('\n') {
        // What follows the brace on its line, such as a comment, moves to a line of its own.
        if !rest[..rest.find('\n').unwrap_or(0)].trim().is_empty() {
            added.push_str(&format!("\n{indent}{step}"));
            added.push_str(rest.trim_start());
        } else {
            added.push_str(rest);
        }
    } else {
        // Without the comments, which may come after the last comma.
        let options = code[open + 1..close].trim();
        let comma = if options.is_empty() || options.ends_with(',') { "" } else { "," };
        added.push_str(&format!("\n{indent}{step}{}{comma}\n{indent}", rest.trim()));
    }
    if text.contains("\r\n") {
        added = added.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    Some(format!("{}{added}{}", &text[..=open], &text[close..]))
}

/// Whether a Vite config's `server.fs.deny` list names Rust files.
pub fn vite_denies_rust(text: &str) -> bool {
    let code = source::without_comments(text, JS_QUOTES);
    let Some((open, close)) = vite_server(&code) else { return false };
    let lists = properties(&code, "fs", open..close)
        .into_iter()
        .filter_map(|at| value_brackets(&code, at, '{'))
        .flat_map(|(open, close)| {
            properties(&code, "deny", open..close)
                .into_iter()
                .filter_map(|at| value_brackets(&code, at, '['))
                .collect::<Vec<_>>()
        });
    lists.into_iter().any(|(open, close)| {
        code[open..close].split(['\'', '"', '`']).any(|glob| {
            glob.ends_with("*.rs")
                || glob
                    .rsplit_once("*.{")
                    .and_then(|(_, group)| group.strip_suffix('}'))
                    .is_some_and(|group| group.split(',').any(|extension| extension.trim() == "rs"))
        })
    })
}

/// The brackets around a Vite config's own `server` options, not those of a plugin or of
/// Vitest's `test`. `None` when there are none, or several to choose from. `code` has no comments.
fn vite_server(code: &str) -> Option<(usize, usize)> {
    // `test: {`, unlike the `} : {` between two configs.
    let is_property = |open: usize| {
        let name = code[..open].trim_end().strip_suffix(':').map(str::trim_end);
        name.is_some_and(|name| !name.ends_with(['}', ')']))
    };
    let own = |at: &usize| {
        source::open_brackets(code, *at, JS_QUOTES)
            .is_some_and(|brackets| brackets.iter().all(|&open| !code[open..].starts_with('[') && !is_property(open)))
    };
    let found: Vec<usize> = properties(code, "server", 0..code.len()).into_iter().filter(own).collect();
    let [at] = found[..] else { return None };
    value_brackets(code, at, '{')
}

/// The offsets in `range` of each property called `name`, with or without quotes, or shorthand.
fn properties(code: &str, name: &str, range: Range<usize>) -> Vec<usize> {
    const QUOTES: [char; 2] = ['\'', '"'];
    code[range.clone()]
        .match_indices(name)
        .map(|(at, _)| range.start + at)
        .filter_map(|at| {
            let start = if code[..at].ends_with(QUOTES) { at - 1 } else { at };
            let after = code[at + name.len()..].trim_start_matches(QUOTES).trim_start();
            (code[..start].trim_end().ends_with(['{', ','])
                && after.starts_with([':', ',', '}'])
                && source::open_brackets(code, start, JS_QUOTES).is_some())
            .then_some(start)
        })
        .collect()
}

/// The brackets around the value of the property at `at`, when it opens with `bracket`. `None` for
/// a shorthand, whose value is elsewhere.
fn value_brackets(code: &str, at: usize, bracket: char) -> Option<(usize, usize)> {
    let name = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '"');
    let value = code[at..].trim_start_matches(name).trim_start().strip_prefix(':')?;
    let open = code.len() - value.trim_start().len();
    let close = code[open..].starts_with(bracket).then(|| source::closing(code, open, JS_QUOTES))??;
    Some((open, close))
}

fn implicit_table() -> Item {
    let mut table = Table::new();
    table.set_implicit(true);
    Item::Table(table)
}

pub fn run(cwd: &Path, args: SyncArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    // Only `sync` writes a damaged record again, so here it counts as none.
    let recorded = project.recorded_version().unwrap_or_default();
    let plan = plan_from(&project, &config, None, recorded)?;
    for warning in &plan.warnings {
        ui::warn(warning);
    }
    if native::made_for_another_app(&project, &config) {
        ui::warn(format!(
            "{NATIVE_DIR}/gen/android was made for another app.id, so it stays as it is. The next `lairport build android` or `lairport dev android` makes it again."
        ));
    }
    let stale_lock = split::stale_lock(&project);
    let written = plan.writes.iter().map(|(path, _)| path).chain(&stale_lock);
    let files: Vec<String> = written.map(|path| ui::relative(path, &project.root)).collect();
    ui::data(if args.check { "out_of_date" } else { "files" }, &files);

    if args.check {
        if let Some(repair) = upgrade::lock_repair(&project) {
            ui::warn(format!(
                "Cargo.lock has laravel-rust {}, so the server won't compile. Run `{}`.",
                project.locked_laravel_rust().join(" and "),
                repair.display()
            ));
        }
        if files.is_empty() {
            ui::success("Native files are up to date.");
            return Ok(0);
        }
        ui::warn(match files.len() {
            1 => "1 generated file is out of date:".to_owned(),
            n => format!("{n} generated files are out of date:"),
        });
        for file in &files {
            eprintln!("    {file}");
        }
        if stale_lock.is_some() {
            eprintln!(
                "  Your server's Cargo.lock still lists crates that only the native app uses, so `cargo build --locked` fails."
            );
        }
        if plan.split.is_some() {
            eprintln!(
                "  {NATIVE_DIR} moves to its own Cargo workspace, so your server builds without the Lairport registry."
            );
        }
        eprintln!("  Run {} to update them.", ui::cyan("lairport sync"));
        return Ok(1);
    }

    write(&plan)?;
    skill::remove_old_files(&project);
    if stale_lock.is_some() && split::prune_lock(&project) {
        ui::success("Took the crates that only the native app uses out of your server's Cargo.lock.");
    }
    if files.is_empty() {
        ui::success("Native files are already up to date.");
    }
    for (path, _) in &plan.writes {
        ui::step(format!("Wrote {}.", ui::relative(path, &project.root)));
    }
    upgrade::repair_lock(&project);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use toml_edit::{DocumentMut, Item};

    use super::{
        DESKTOP_TARGET, MOBILE_TARGET, VITE_DENY, deny_project_files_in_vite, handler_commands, ignore_native_in_vite,
        plugin_item, regular_dependencies, target_dependencies, update_manifest, vite_denies_rust, wanted_version,
    };

    /// An app's config with `plugins` in its `[plugins]` table.
    fn config(plugins: &str) -> lairport_config::Config {
        let toml = format!(
            "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n[permissions]\ncamera = \"Scans receipts.\"\nnotifications = true\n[plugins]\n{plugins}"
        );
        lairport_config::Config::parse(&toml, "lairport.toml").unwrap()
    }

    /// The version this CLI wants of the plugin with this `[plugins]` key.
    fn wanted(key: &str) -> &'static str {
        wanted_version(lairport_config::PLUGINS.iter().find(|plugin| plugin.key == key).unwrap())
    }

    #[test]
    fn an_older_plugin_requirement_is_raised() {
        let config = config("camera = true\nsecure-storage = true\npush-notifications = true\n");
        let start = format!(
            "[target.'{MOBILE_TARGET}'.dependencies]\nlairport-camera = \"0.1.0-alpha.1\" # Photos.\ntauri-plugin-notifications = {{ version = \"0.4.0\", default-features = false, features = [\"mine\"] }}\n\n[target.'{MOBILE_TARGET}'.dependencies.lairport-secure-storage]\nversion = \"0.1\"\nregistry = \"lairport\"\n"
        );
        let manifest = update_manifest(&start, &config, "").unwrap();
        let (camera, push, storage) = (wanted("camera"), wanted("push-notifications"), wanted("secure-storage"));
        assert!(manifest.text.contains(&format!("lairport-camera = \"{camera}\" # Photos.\n")), "{}", manifest.text);
        let line = format!("{{ version = \"{push}\", default-features = false, features = [\"mine\"] }}");
        assert!(manifest.text.contains(&line), "{}", manifest.text);
        let table = format!("version = \"{storage}\"\nregistry = \"lairport\"\n");
        assert!(manifest.text.contains(&table), "{}", manifest.text);
        let raised = format!("Raised `lairport-camera` from 0.1.0-alpha.1 to {camera} in apps/native/Cargo.toml.");
        assert!(manifest.changes.contains(&raised), "{:?}", manifest.changes);
        assert_eq!(manifest.changes.len(), 3, "{:?}", manifest.changes);

        let again = update_manifest(&manifest.text, &config, "").unwrap();
        assert_eq!((again.text, again.changes.len()), (manifest.text, 0));
    }

    #[test]
    fn a_pin_is_raised_too() {
        let config = config("camera = true\n");
        let start = format!("[target.'{MOBILE_TARGET}'.dependencies]\nlairport-camera = \"=0.1.0-alpha.1\"\n");
        let manifest = update_manifest(&start, &config, "").unwrap().text;
        assert!(manifest.contains(&format!("lairport-camera = \"{}\"", wanted("camera"))), "{manifest}");
        // A version is never lowered.
        let newer = start.replace("=0.1.0-alpha.1", "=9.0.0");
        assert!(update_manifest(&newer, &config, "").unwrap().text.contains("lairport-camera = \"=9.0.0\""));
    }

    #[test]
    fn an_open_range_becomes_the_pin() {
        let config = config("camera = true\n");
        let pin = wanted("camera");
        let open = pin.strip_prefix('=').expect("camera is pinned");
        for range in [open.to_owned(), format!("^{open}"), format!(">={open}, <1")] {
            let start = format!("[target.'{MOBILE_TARGET}'.dependencies]\nlairport-camera = \"{range}\" # Photos.\n");
            let manifest = update_manifest(&start, &config, "").unwrap();
            assert!(manifest.text.contains(&format!("lairport-camera = \"{pin}\" # Photos.")), "{}", manifest.text);
            let pinned = format!(
                "Pinned `lairport-camera` to {pin} in apps/native/Cargo.toml, the version this Lairport works with."
            );
            assert_eq!(manifest.changes, [pinned]);
            assert!(update_manifest(&manifest.text, &config, "").unwrap().changes.is_empty());
        }
    }

    #[test]
    fn a_git_plugin_is_left_alone() {
        let config = config("camera = true\n");
        for own in [
            "{ git = \"https://github.com/acme/camera\", version = \"0.1.0-alpha.1\" }",
            "{ path = \"../camera\", version = \"0.1.0-alpha.1\" }",
            "{ workspace = true }",
        ] {
            let line = format!("lairport-camera = {own}\n");
            let start = format!("[target.'{MOBILE_TARGET}'.dependencies]\n{line}");
            let manifest = update_manifest(&start, &config, "").unwrap();
            assert!(manifest.text.contains(&line), "{}", manifest.text);
            assert!(manifest.changes.is_empty(), "{:?}", manifest.changes);
        }
    }

    #[test]
    fn a_plugin_crate_added_by_hand_is_kept() {
        let off = config("store = false\n");
        // In the phone table, where `sync` would not put it.
        let start = format!("[target.'{MOBILE_TARGET}'.dependencies]\ntauri-plugin-store = \"2.1\"\n");
        let kept = update_manifest(&start, &off, &off.plugins_rs()).unwrap();
        assert!(kept.text.contains(&start), "{}", kept.text);
        assert!(kept.changes.is_empty(), "{:?}", kept.changes);
        assert_eq!(
            kept.warnings,
            [
                "apps/native/Cargo.toml has `tauri-plugin-store`, which you added. To use it from pages, run `lairport install store`."
            ]
        );

        // `sync` registered this one, so turning it off removes it, whichever table it is in.
        let on = config("store = true\n");
        let removed = update_manifest(&start, &off, &on.plugins_rs()).unwrap();
        let doc: DocumentMut = removed.text.parse().unwrap();
        assert!(plugin_item(&doc, "tauri-plugin-store").is_none(), "{}", removed.text);
        assert_eq!(
            removed.changes,
            ["Removed `tauri-plugin-store` from apps/native/Cargo.toml, because `store` is off in lairport.toml."]
        );
        assert!(removed.warnings.is_empty(), "{:?}", removed.warnings);
    }

    #[test]
    fn app_commands_are_named_as_pages_invoke_them() {
        let lib = "builder\n    .invoke_handler(tauri::generate_handler![\n        check_amount,\n        commands::export_csv,\n    ])";
        assert_eq!(handler_commands(lib), ["check_amount", "export_csv"]);
        assert_eq!(handler_commands("tauri::generate_handler!(greet)"), ["greet"]);
        assert!(handler_commands("plugins::register(tauri::Builder::default())").is_empty());
        // Commented-out commands are not registered; attributes don't hide a command.
        assert_eq!(
            handler_commands(
                "generate_handler![\n    // old_command,\n    #[cfg(desktop)] open_window,\n    greet,\n]"
            ),
            ["open_window", "greet"]
        );
    }

    #[test]
    fn paid_plugins_come_from_their_registry() {
        let toml = "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n[plugins]\nsecure-storage = true\nhaptics = true\n";
        let config = lairport_config::Config::parse(toml, "lairport.toml").unwrap();
        let manifest = update_manifest("[dependencies]\ntauri = \"2\"\n", &config, "").unwrap().text;
        assert!(
            manifest.contains("lairport-secure-storage = { version = \"0.2\", registry = \"lairport\" }"),
            "{manifest}"
        );
        assert!(manifest.contains("tauri-plugin-haptics = \"2"), "{manifest}");
        assert_eq!(update_manifest(&manifest, &config, "").unwrap().text, manifest);
    }

    #[test]
    fn with_push_on_the_notification_plugin_is_left_to_the_desktop() {
        // Both plugins declare the Android namespace app.tauri.notification, so Gradle refuses both.
        let toml = "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n[plugins]\nnotification = true\npush-notifications = true\n[permissions]\nnotifications = true\n";
        let config = lairport_config::Config::parse(toml, "lairport.toml").unwrap();
        let start = "[dependencies]\ntauri = \"2\"\ntauri-plugin-notification = \"2.99\"\n";
        let manifest = update_manifest(start, &config, "").unwrap().text;
        let mut doc: DocumentMut = manifest.parse().unwrap();
        assert!(regular_dependencies(&mut doc).unwrap().get("tauri-plugin-notification").is_none(), "{manifest}");
        assert!(target_dependencies(&mut doc, MOBILE_TARGET).unwrap().contains_key("tauri-plugin-notifications"));
        let desktop = target_dependencies(&mut doc, DESKTOP_TARGET).unwrap();
        assert_eq!(desktop.get("tauri-plugin-notification").and_then(Item::as_str), Some("2.99"), "keeps the version");
        assert_eq!(update_manifest(&manifest, &config, "").unwrap().text, manifest);

        let plugins = config.plugins_rs();
        assert!(
            plugins
                .contains("    #[cfg(desktop)]\n    let builder = builder.plugin(tauri_plugin_notification::init());")
        );
        let phones = config.capability("mobile", &[]).to_string();
        assert!(!phones.contains("\"notification:default\""), "{phones}");
        assert!(phones.contains("\"notifications:default\""), "{phones}");
    }

    #[test]
    fn vite_ignores_the_native_app_in_any_list_style() {
        // The line `laravel new --rust` writes.
        assert_eq!(
            ignore_native_in_vite("watch: { ignored: ['**/storage/**', '**/target/**'] },", "apps/native").unwrap(),
            "watch: { ignored: ['**/storage/**', '**/target/**', '**/apps/native/**'] },"
        );
        assert_eq!(
            ignore_native_in_vite("ignored: [\n    '**/storage/**',\n],", "apps/native").unwrap(),
            "ignored: [\n    '**/storage/**', '**/apps/native/**',\n],"
        );
        assert_eq!(ignore_native_in_vite("ignored: []", "apps/native").unwrap(), "ignored: ['**/apps/native/**']");
        // Already ignored, or no list to add to: left alone, so sync stays idempotent.
        let once = ignore_native_in_vite("ignored: ['**/target/**']", "apps/native").unwrap();
        assert_eq!(ignore_native_in_vite(&once, "apps/native"), None);
        assert_eq!(ignore_native_in_vite("server: { host: 'localhost' }", "apps/native"), None);
        // A list in a comment is left alone, and a RegExp's brackets don't end the list early.
        assert_eq!(ignore_native_in_vite("// ignored: [] is the default\nserver: {}", "apps/native"), None);
        assert_eq!(
            ignore_native_in_vite("ignored: [/[a-z]+\\.log/]", "apps/native").unwrap(),
            "ignored: [/[a-z]+\\.log/, '**/apps/native/**']"
        );
    }

    #[test]
    fn vite_denies_project_files_when_the_config_has_no_fs_options() {
        // The shape `laravel new --rust` writes.
        let config = "export default defineConfig({
    plugins: [laravel({ input: 'resources/js/app.tsx' })],
    server: {
        host: 'localhost',
    },
});
";
        let updated = deny_project_files_in_vite(config).unwrap();
        let entries: String = VITE_DENY.iter().map(|glob| format!("                '{glob}',\n")).collect();
        assert_eq!(
            updated,
            format!(
                "export default defineConfig({{
    plugins: [laravel({{ input: 'resources/js/app.tsx' }})],
    server: {{
        fs: {{
            // `lairport dev` serves Vite to your network, so keep server files and keys out of it.
            // Your list replaces Vite's own, so the first six entries repeat Vite's.
            deny: [
{entries}            ],
        }},
        host: 'localhost',
    }},
}});
"
            )
        );
        assert!(vite_denies_rust(&updated) && !vite_denies_rust(config));
        assert_eq!(deny_project_files_in_vite(&updated), None);

        let one_line = deny_project_files_in_vite("defineConfig({\n  server: { host: true },\n})").unwrap();
        assert!(one_line.ends_with("      ],\n    },\n    host: true,\n  },\n})"), "{one_line}");
        let empty = deny_project_files_in_vite("defineConfig({\n  server: {},\n})").unwrap();
        assert!(empty.ends_with("      ],\n    },\n  },\n})"), "{empty}");
        let comment = deny_project_files_in_vite("defineConfig({\n  server: { // LAN\n    port: 1,\n  },\n})").unwrap();
        assert!(comment.ends_with("    },\n    // LAN\n    port: 1,\n  },\n})"), "{comment}");
        for (server, expected) in [
            ("{ host: true, /* LAN */ }", "    host: true, /* LAN */\n"),
            ("{ host: true /* LAN */ }", "    host: true /* LAN */,\n"),
            ("{ /* none */ }", "    /* none */\n"),
        ] {
            let updated = deny_project_files_in_vite(&format!("defineConfig({{\n  server: {server},\n}})")).unwrap();
            assert!(updated.ends_with(&format!("      ],\n    }},\n{expected}  }},\n}})")), "{updated}");
        }
        let windows = deny_project_files_in_vite(&config.replace('\n', "\r\n")).unwrap();
        assert_eq!(windows, updated.replace('\n', "\r\n"));

        // `fs` elsewhere is Node's module or another package's option.
        for other in
            ["resolve: { alias: { fs: 'memfs' } }, server: {}", "server: { https: { key: fs.readFileSync('k') } }"]
        {
            assert!(deny_project_files_in_vite(&format!("defineConfig({{ {other} }})")).is_some(), "{other}");
        }
    }

    #[test]
    fn vite_denies_the_same_files_as_the_starter_kit() {
        let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../starter-kit/vite.config.ts");
        let kit = std::fs::read_to_string(kit).unwrap();
        let (_, list) = kit.split_once("deny: [").unwrap();
        let (list, _) = list.split_once(']').unwrap();
        let globs: Vec<&str> =
            list.lines().filter_map(|line| line.trim().strip_prefix('\'')?.strip_suffix("',")).collect();
        assert_eq!(globs, VITE_DENY);
    }

    #[test]
    fn vite_keeps_fs_options_of_your_own() {
        for fs in ["fs: { allow: ['..'] }", "fs: options", "fs", "'fs': {}", "host: true, fs: { deny: ['.env'] }"] {
            let config = format!("defineConfig({{ server: {{ {fs} }} }})");
            assert_eq!(deny_project_files_in_vite(&config), None, "{fs}");
            assert!(!vite_denies_rust(&config), "{fs}");
        }
        for (deny, expected) in
            [("'**/*.rs'", true), ("\"*.{toml,rs}\"", true), ("'*.{css,scss}'", false), ("/* '*.rs' */ '.env'", false)]
        {
            let config = format!("defineConfig({{ server: {{ fs: {{ deny: [{deny}] }} }} }})");
            assert_eq!(vite_denies_rust(&config), expected, "{deny}");
        }
        assert!(!vite_denies_rust("defineConfig({ server, build: { fs: { deny: ['*.rs'] } } })"));
        // Files the watcher skips are still served.
        assert!(!vite_denies_rust("defineConfig({ server: { watch: { ignored: ['**/*.rs'] } } })"));
    }

    #[test]
    fn vite_configs_of_an_unknown_shape_are_left_alone() {
        for config in [
            "",
            "export default defineConfig({ plugins: [] })",
            "export default defineConfig({ server })",
            "export default defineConfig({ server, build: { sourcemap: true } })",
            "export default defineConfig({ server: options })",
            "export default defineConfig({ server: options, build: {} })",
            "// server: {}\nexport default defineConfig({})",
            "export default defineConfig({ test: { server: { deps: {} } } })",
            "export default defineConfig({ plugins: [tool({ server: {} })] })",
            "export default dev ? { server: {} } : { server: { port: 1 } }",
            "export default defineConfig({ server: { host: true",
        ] {
            assert_eq!(deny_project_files_in_vite(config), None, "{config}");
        }
        assert!(deny_project_files_in_vite("defineConfig(({ mode }) => { return { server: {} } })").is_some());
    }

    #[test]
    fn vite_plus_formatting_and_linting_skip_the_generated_files() {
        // A formatter rewriting tauri.conf.json makes `sync --check` fail in CI.
        let config = "lint: { ignorePatterns: ['public/**'] },\nfmt: { ignorePatterns: ['**/*.md'] },\nserver: { watch: { ignored: ['**/target/**', '**/apps/native/**'] } },";
        let updated = ignore_native_in_vite(config, "apps/native").unwrap();
        assert_eq!(updated.matches("'**/apps/native/**'").count(), 3, "{updated}");
        assert!(updated.contains("fmt: { ignorePatterns: ['**/*.md', '**/apps/native/**'] }"), "{updated}");
        assert_eq!(ignore_native_in_vite(&updated, "apps/native"), None);

        for (list, expected) in [
            ("['a', /* b */]", "['a', '**/apps/native/**', /* b */]"),
            ("[\n  'a', // b\n]", "[\n  'a', '**/apps/native/**', // b\n]"),
            ("[/* none */]", "['**/apps/native/**'/* none */]"),
        ] {
            let updated = ignore_native_in_vite(&format!("ignored: {list}"), "apps/native").unwrap();
            assert_eq!(updated, format!("ignored: {expected}"));
        }
    }
}
