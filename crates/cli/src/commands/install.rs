//! `lairport install`: adds optional features to the app. `init` offers the same list.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::ValueEnum;
use lairport_config::{Config, OFFLINE_PAGE_PATH, PLUGINS};
use miette::Result;
use serde::Serialize;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use crate::InstallArgs;
use crate::commands::starter_kit;
use crate::commands::sync::{self, OWN_OFFLINE_PAGE};
use crate::paid;
use crate::project::{NATIVE_DIR, Project, cannot_write, minor_version};
use crate::{source, split, tauri, ui, updater};

/// A feature `install` adds. Plugins are named after their `[plugins]` key. The order is the
/// library's: grouped as `install` lists them, paid plugins last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Feature {
    /// A native tab bar with Home and Settings tabs.
    Tabs,
    /// A native header with each page's title and a back button.
    Header,
    /// Your own copy of the offline page, at resources/native/offline.html, to edit.
    OfflinePage,
    /// SwiftUI and Compose screens for the pages you choose, drawn from the same props.
    NativeScreens,
    /// Push notifications through Firebase and APNs, with `native.push`.
    PushNotifications,
    /// Local notifications your page shows at once, with `native.notifications`.
    Notification,
    /// Photos, videos, and the photo library, with `native.camera` and `native.gallery`.
    Camera,
    /// QR and barcode scanning with the camera, with `native.scanner`.
    BarcodeScanner,
    /// Recording from the microphone, with pause, resume, and a level meter, with `native.microphone`.
    Microphone,
    /// Face ID, Touch ID, and fingerprint prompts, with `native.biometrics`.
    Biometric,
    /// The system share sheet for text, links, and files, with `native.share`.
    Share,
    /// Web pages in an in-app browser over the app, with `native.browser`.
    Browser,
    /// Read and write the clipboard, with `native.clipboard`.
    ClipboardManager,
    /// Downloads and uploads with progress, with `native.files`.
    Transfer,
    /// The store's review prompt, with `native.review`.
    Review,
    /// Vibration and haptic feedback, with `native.haptics`.
    Haptics,
    /// The device's location, with `native.location`.
    Geolocation,
    /// Keyboard events and the iOS accessory bar, with `native.keyboard`.
    Keyboard,
    /// An install ID, the model, the battery, the flashlight, and the app's settings, with `native.device`.
    Device,
    /// A key-value store on the device, with `native.storage`.
    Store,
    /// Audio that keeps playing in the background and on the lock screen, with `native.media`.
    Media,
    /// A log file on the device for what your pages and the app report, with `native.log`.
    Log,
    /// Files in the app's own folder, and on the desktop those the user picks, with `native.files`.
    Fs,
    /// Local SQLite databases, with `native.sql`.
    Sql,
    /// Encrypted files of small values, opened with a password, with `native.vault`.
    Stronghold,
    /// Reading and writing NFC tags on phones, with `native.nfc`.
    Nfc,
    /// Requests the app sends itself, past the browser's cross-origin rules, with `native.http`.
    Http,
    /// WebSocket connections the app opens itself, with `native.websocket`.
    Websocket,
    /// Opening the app when the user signs in to their computer, with `native.autostart`.
    Autostart,
    /// Command line options you name under [[cli.args]], with `native.cli`.
    Cli,
    /// Keyboard shortcuts that work while another app is in front, with `native.shortcuts`.
    GlobalShortcut,
    /// Files the user picked stay open to `fs` after the app restarts.
    PersistedScope,
    /// Moving the window to a corner, an edge, or the center, with `native.window`.
    Positioner,
    /// Quitting and restarting the app, with `native.process`.
    Process,
    /// Programs you name under [shell.commands], with `native.shell`.
    Shell,
    /// Updates from your own server, signed with a key this makes, with `native.updates`.
    Updater,
    /// Paid: sign people back in with Face ID or a fingerprint.
    BiometricLogin,
    /// Paid: hide the app in the app switcher, and lock it after time away.
    PrivacyScreen,
    /// Paid: sign in with Auth0, Cognito, Entra ID, or another OAuth provider in the system browser.
    Oauth,
    /// Paid: keep tokens in the iOS Keychain and Android Keystore.
    SecureStorage,
    /// Paid: a SQLite database on the phone.
    Sqlite,
    /// Paid: forms that wait for a connection and send once the phone is back online.
    Offline,
    // Every app has these now; they still parse, so older scripts keep working.
    #[value(hide = true)]
    Dialog,
    #[value(hide = true)]
    Opener,
    #[value(hide = true)]
    Os,
}

/// The features `init` offers in a terminal: the ones most apps want. `--with` takes any feature.
pub const COMMON: &[Feature] =
    &[Feature::Tabs, Feature::Header, Feature::PushNotifications, Feature::Camera, Feature::Share, Feature::Biometric];

impl Feature {
    /// The feature's name on the command line, such as `biometric-login`.
    pub fn name(self) -> String {
        self.to_possible_value().expect("no skipped features").get_name().to_owned()
    }

    /// The one-line description `init` shows next to the name.
    pub fn about(self) -> String {
        self.to_possible_value().and_then(|value| value.get_help().map(|help| help.to_string())).unwrap_or_default()
    }

    /// The heading `install` lists the feature under.
    fn group(self) -> &'static str {
        match self {
            Feature::Tabs | Feature::Header | Feature::OfflinePage | Feature::NativeScreens => "Navigation",
            Feature::PushNotifications | Feature::Notification => "Notifications",
            Feature::Camera | Feature::BarcodeScanner | Feature::Microphone => "Camera and microphone",
            Feature::Biometric => "Sign-in",
            Feature::Share | Feature::Browser | Feature::ClipboardManager | Feature::Transfer | Feature::Review => {
                "Sharing and links"
            }
            Feature::Haptics
            | Feature::Geolocation
            | Feature::Keyboard
            | Feature::Device
            | Feature::Store
            | Feature::Media
            | Feature::Log
            | Feature::Fs
            | Feature::Sql
            | Feature::Stronghold
            | Feature::Nfc => "Device",
            Feature::Http | Feature::Websocket => "Network",
            Feature::Autostart
            | Feature::Cli
            | Feature::GlobalShortcut
            | Feature::PersistedScope
            | Feature::Positioner
            | Feature::Process
            | Feature::Shell
            | Feature::Updater => "Desktop",
            Feature::BiometricLogin
            | Feature::PrivacyScreen
            | Feature::Oauth
            | Feature::SecureStorage
            | Feature::Sqlite
            | Feature::Offline => "Paid, with a Starter or Pro plan",
            Feature::Dialog | Feature::Opener | Feature::Os => "Included in every app",
        }
    }

    /// The `[permissions]` entries the feature's plugin needs, for those `lairport.toml` lacks.
    fn permissions(self) -> Vec<(&'static str, Item)> {
        match self {
            Feature::BiometricLogin => vec![("biometrics", value("Sign you back in with Face ID."))],
            Feature::PrivacyScreen => vec![("biometrics", value("Unlock the app with Face ID."))],
            Feature::Biometric => vec![("biometrics", value("Confirm it's you with Face ID."))],
            Feature::BarcodeScanner => vec![("camera", value("Scan barcodes and QR codes."))],
            Feature::Camera => vec![
                ("camera", value("Take photos and videos.")),
                ("save_photos", value("Save photos and videos to your library.")),
            ],
            Feature::Microphone => vec![("microphone", value("Record audio."))],
            Feature::Geolocation => vec![("location", value("Show where you are."))],
            Feature::Nfc => vec![("nfc", value("Scan NFC tags."))],
            Feature::PushNotifications | Feature::Notification => vec![("notifications", value(true))],
            _ => Vec::new(),
        }
    }
}

/// What installing one feature changed, for `--json`.
#[derive(Debug, Serialize)]
struct Installed {
    feature: String,
    /// False when the app already had it.
    added: bool,
    /// The `lairport.toml` changes, such as `[plugins] haptics = true`.
    changes: Vec<String>,
    /// Files created, relative to the project root.
    files: Vec<String>,
}

pub fn run(cwd: &Path, args: InstallArgs) -> Result<u8> {
    let mut features = args.features;
    if features.is_empty() {
        list();
        return Ok(0);
    }
    let project = Project::find(cwd)?;
    features.dedup();
    let (_, config) = read(&project, &features)?;
    let installed = config.enabled_plugins();
    let mut paid = paid_plugins(&features);
    paid.retain(|key| !installed.iter().any(|plugin| plugin.key == *key));
    paid::check_plan(&paid)?;
    install(&project, &features, args.dry_run)?;
    if features.contains(&Feature::Updater) && !args.dry_run {
        let why =
            format!("build the installers and the update files, after you back up {}", updater::shown(&config.app.id));
        ui::next_steps(&[("lairport build desktop", &why)]);
    }
    Ok(0)
}

/// Stands for the public key of the updater until the new `lairport.toml` is checked.
const NEW_PUBLIC_KEY: &str = "written-by-lairport-install-updater";

/// `lairport.toml`, and its settings, without the problems that `features` fix: the updater's missing
/// key gets a stand-in.
fn read(project: &Project, features: &[Feature]) -> Result<(DocumentMut, Config)> {
    let mut document = project.document()?;
    let key = document.get("updater").and_then(|updater| updater.get("public_key"));
    if features.contains(&Feature::Updater)
        && key.is_none_or(|key| key.as_str().is_some_and(|key| key.trim().is_empty()))
    {
        // Anything but a table is a problem for `Config::parse` to report.
        if let Some(updater) = document.entry("updater").or_insert(Item::Table(Table::new())).as_table_like_mut() {
            updater.insert("public_key", value(NEW_PUBLIC_KEY));
        }
    }
    let mut config = Config::parse(&document.to_string(), project.config_file())?;
    // For the offline page to edit, and so a broken file stops before the first write.
    config.translations = sync::translations(project)?;
    Ok((document, config))
}

/// The `[plugins]` keys of the paid plugins among `features`.
pub fn paid_plugins(features: &[Feature]) -> Vec<&'static str> {
    PLUGINS
        .iter()
        .filter(|plugin| plugin.registry.is_some() && features.iter().any(|feature| feature.name() == plugin.key))
        .map(|plugin| plugin.key)
        .collect()
}

/// Prints the library, grouped, with the command that adds each feature.
fn list() {
    let shown: Vec<Feature> = Feature::value_variants()
        .iter()
        .copied()
        .filter(|feature| feature.to_possible_value().is_some_and(|value| !value.is_hide_set()))
        .collect();
    ui::data(
        "features",
        shown
            .iter()
            .map(|feature| serde_json::json!({ "name": feature.name(), "group": feature.group(), "description": feature.about() }))
            .collect::<Vec<_>>(),
    );
    let width = shown.iter().map(|feature| feature.name().len()).max().unwrap_or(0);
    let mut group = "";
    for feature in &shown {
        if feature.group() != group {
            group = feature.group();
            ui::err_line("");
            ui::heading(group);
        }
        ui::err_line(format_args!(
            "  {}  {}",
            ui::cyan(format!("{:<width$}", feature.name())),
            ui::dim(feature.about())
        ));
    }
    ui::next_steps(&[("lairport install <feature>...", "add one or more, such as `lairport install tabs camera`")]);
}

/// Adds `feature` to the project's `lairport.toml` and files, then regenerates the native files.
pub fn add(project: &Project, feature: Feature) -> Result<()> {
    // `init --no-install` leaves out the Tauri CLI, which makes the updater's key.
    if feature == Feature::Updater && tauri::ensure(project).is_err() {
        ui::warn(format!(
            "The updater isn't added yet, because the Tauri CLI makes its key. Run `{}`, then `lairport install updater`.",
            tauri::PackageManager::detect(&project.root).install()
        ));
        return Ok(());
    }
    install(project, &[feature], false)
}

/// Adds every feature to `lairport.toml` and its files, checks the result once, then regenerates
/// the native files once. With `dry_run`, only says what would change.
fn install(project: &Project, features: &[Feature], dry_run: bool) -> Result<()> {
    let source = project.config_source()?;
    // Check lairport.toml first, so its own problems aren't blamed on a feature.
    let (mut document, config) = read(project, features)?;
    let needs_key = config.updater.public_key.as_deref() == Some(NEW_PUBLIC_KEY);
    let saved_key = if needs_key { updater::public_key(&config.app.id)? } else { None };

    let mut results = Vec::new();
    let config_file = project.config_file();
    let mut files: Vec<(String, String)> = Vec::new();
    let own_offline_page = project.resource(OWN_OFFLINE_PAGE);
    let has_database = project.laravel_features().iter().any(|feature| feature.starts_with("database"));
    for &feature in features {
        let name = feature.name();
        let mut changes = Vec::new();
        let mut created = Vec::new();
        match feature {
            Feature::Tabs => {
                if let Some(tabs) = add_tabs(&mut document, &suggested_tabs(project)) {
                    changes.push(format!("[[tabs]] {tabs}"));
                }
            }
            Feature::Header => {
                if !document.contains_key("header") {
                    document.insert("header", Item::Table(Table::new()));
                    changes.push("[header]".to_owned());
                }
            }
            Feature::OfflinePage => {
                if !project.path(&own_offline_page).exists() {
                    let page = config
                        .generated_files(&[])
                        .into_iter()
                        .find(|file| file.path == OFFLINE_PAGE_PATH)
                        .expect("sync generates the offline page");
                    files.push((own_offline_page.clone(), page.contents));
                    created.push(own_offline_page.clone());
                }
            }
            Feature::NativeScreens => {
                for (path, contents) in starter_kit::screen_registries() {
                    let path = format!("{}/{path}", project.native_dir_name());
                    if !project.path(&path).exists() {
                        files.push((path.clone(), contents));
                        created.push(path);
                    }
                }
            }
            _ => changes.extend(add_plugin(&mut document, &name, feature.permissions())),
        }
        if feature == Feature::PushNotifications && has_database {
            for (path, contents) in push_server_files(project) {
                created.push(path.clone());
                files.push((path, contents));
            }
        }
        if feature == Feature::PersistedScope && !changes.is_empty() {
            changes.extend(add_plugin(&mut document, "fs", Vec::new()));
        }
        if feature == Feature::Updater && needs_key {
            changes.push("[updater] public_key".to_owned());
        }
        if feature == Feature::Oauth {
            changes.extend(add_scheme(&mut document, &config.app.id));
        }
        let added = !changes.is_empty() || !created.is_empty();
        results.push((feature, Installed { feature: name, added, changes, files: created }));
    }

    let mut updated = document.to_string();
    // The stub's commented examples, once a live table replaces them.
    for (feature, example) in [(Feature::Tabs, TABS_EXAMPLE), (Feature::Header, HEADER_EXAMPLE)] {
        if results.iter().any(|(added, installed)| *added == feature && installed.added) {
            updated = updated.replacen(example, "", 1);
            while updated.contains("\n\n\n") {
                updated = updated.replace("\n\n\n", "\n\n");
            }
        }
    }
    // Every problem the features leave in lairport.toml, before anything is written.
    let new_config = Config::parse(&updated, project.config_file())?;
    ui::data("features", results.iter().map(|(_, installed)| installed).collect::<Vec<_>>());
    ui::data("dry_run", dry_run);

    if dry_run {
        let mut steps = Vec::new();
        for (_, installed) in &results {
            if !installed.added {
                steps.push(format!("skip {}: this app already has it", installed.feature));
            }
            steps.extend(installed.changes.iter().map(|change| format!("update {config_file}: {change}")));
            steps.extend(installed.files.iter().map(|file| format!("create {file}")));
        }
        if !has_database
            && results.iter().any(|(feature, installed)| *feature == Feature::PushNotifications && installed.added)
        {
            steps.push("skip the server files for push: this app has no database feature".to_owned());
        }
        if needs_key && saved_key.is_none() {
            let key = updater::shown(&config.app.id);
            steps.push(format!("create {key}, the private key that signs your updates, and {key}.pub"));
        }
        if results.iter().any(|(_, installed)| installed.added) {
            steps.push("run lairport sync".to_owned());
            if split::due(project, &new_config) {
                steps.push(format!("move {NATIVE_DIR} to its own Cargo workspace"));
            }
        }
        ui::plan("lairport install would:", &steps);
        return Ok(());
    }

    project.require_current_cli()?;
    let makes_key = needs_key && saved_key.is_none();
    if needs_key {
        let key = match saved_key {
            Some(key) => key,
            None => updater::make_key(project, &config.app.id)?,
        };
        updated = updated.replacen(NEW_PUBLIC_KEY, &key, 1);
    }
    for (path, contents) in &files {
        let full = project.path(path);
        let dir = full.parent().expect("a folder");
        std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
        project.write(path, contents)?;
    }
    if updated != source {
        project.write(project.config_file(), &updated)?;
    }
    if results.iter().any(|(_, installed)| installed.added) {
        let config = project.config()?;
        sync::write(&sync::plan(project, &config, None)?)?;
    }

    if features.contains(&Feature::Updater) && !updater::has_private_key(&config.app.id)? {
        ui::info(format!(
            "The private key of `updater.public_key` isn't on this machine. Before you build the desktop app here, copy {} from the machine that has it.",
            updater::shown(&config.app.id)
        ));
    }
    for (feature, installed) in &results {
        let name = &installed.feature;
        if !installed.added {
            ui::info(format!("This app already has {name}."));
            continue;
        }
        match feature {
            Feature::Tabs => {
                let tabs =
                    installed.changes.first().map(|change| change.trim_start_matches("[[tabs]] ")).unwrap_or_default();
                ui::success(if suggested_tabs(project).len() >= 2 {
                    format!("Added tabs from your routes to {config_file}: {tabs}. Change or reorder them there.")
                } else {
                    format!(
                        "Added {tabs} to {config_file}, since your routes don't name two pages for tabs. Point each tab's `path` at a page your app has."
                    )
                })
            }
            Feature::Header => ui::success(format!(
                "Added [header] to {config_file}. It shows each page's <title> and a back button; add [[menu]] items for its menu."
            )),
            Feature::OfflinePage => ui::success(format!(
                "Copied the offline page to {own_offline_page}. Edit it there; `sync` bundles it in the app."
            )),
            Feature::NativeScreens => {
                ui::success(format!("Added {}.", installed.files.join(" and ")));
                ui::info(format!(
                    "Register a screen in each for a page's Inertia component, such as `\"Receipts/Show\"`, then add a rule to {config_file}:\n\n    [[rules]]\n    patterns = [\"^/receipts/[^/]+$\"]\n    presentation = \"native\"\n"
                ));
            }
            _ if installed.changes.iter().any(|change| change.starts_with("[plugins]")) => {
                ui::success(format!("Added `{name} = true` to [plugins] in {config_file}."))
            }
            _ => {}
        }
        if *feature == Feature::PersistedScope && installed.changes.len() > 1 {
            ui::success(format!("Added `fs = true` too, which `{name}` needs."));
        }
        if *feature == Feature::Updater && needs_key {
            let key = updater::shown(&config.app.id);
            if makes_key {
                ui::success(format!("Created the key that signs your updates in {key}, readable only by you."));
                ui::warn(format!(
                    "Back up {key} somewhere safe. Installed apps take only updates signed with it, so losing it ends their updates."
                ));
            } else {
                ui::success(format!("Added the public key of {key} to [updater] in {config_file}."));
            }
        }
        for change in installed.changes.iter().filter(|change| change.starts_with("[deep_links]")) {
            ui::success(format!(
                "Added {change} to {config_file}. Register `{}://lairport/oauth` as the redirect URL with your provider.",
                config.app.id.to_lowercase()
            ));
        }
        let google_services = project.resource(sync::GOOGLE_SERVICES);
        if *feature == Feature::PushNotifications {
            if !installed.files.is_empty() {
                ui::success(format!("Created {}.", installed.files.join(", ")));
                ui::info(push_server_lines(project));
            } else if !has_database {
                ui::warn(
                    "Lairport wrote no server files for push, because this app has no database feature. Add one to `laravel-rust` in Cargo.toml, such as `database-sqlite`, and run `lairport install push-notifications` again. To keep the phones elsewhere, call `native.push.register()` after login and send its token to your server.",
                );
            }
            if !project.path(&google_services).exists() {
                ui::info(format!(
                    "Download google-services.json from your Firebase project's Android app and save it as {google_services}.",
                ));
            }
        }
        if *feature == Feature::Offline {
            ui::info(
                "So a resent form never runs twice, add `middleware.web(|web| { web.append(lairport::idempotent); })` to src/app.rs.",
            );
        }
    }
    let added: Vec<&str> = results
        .iter()
        .filter(|(_, installed)| installed.added)
        .map(|(_, installed)| installed.feature.as_ref())
        .collect();
    paid::notice(project, &added);
    Ok(())
}

/// The stub's commented `[[tabs]]` example, which `install tabs` removes.
const TABS_EXAMPLE: &str = "# A native tab bar needs 2 to 5 tabs.\n# [[tabs]]\n# title = \"Home\"\n# path = \"/\"\n# icon = \"home\"\n#\n# [[tabs]]\n# title = \"Settings\"\n# path = \"/settings\"\n# icon = \"settings\"\n\n";
/// The stub's commented `[header]` example, which `install header` removes.
const HEADER_EXAMPLE: &str = "# A native header with each page's title and a back button.\n# [header]\n";

/// A tab: its title, path, and built-in icon.
type SuggestedTab = (String, String, &'static str);

/// Tabs when `lairport.toml` has none: the suggested ones, or with fewer than two, Home on `/`
/// and Settings. Returns them as the change to report, such as "Lists /{household}/lists".
fn add_tabs(document: &mut DocumentMut, suggested: &[SuggestedTab]) -> Option<String> {
    if document.contains_key("tabs") {
        return None;
    }
    let fallback =
        [("Home".to_owned(), "/".to_owned(), "home"), ("Settings".to_owned(), "/settings".to_owned(), "settings")];
    let chosen: Vec<SuggestedTab> = match suggested.len() {
        0 => fallback.to_vec(),
        1 => [fallback[0].clone(), suggested[0].clone()].to_vec(),
        _ => suggested.to_vec(),
    };
    let mut tabs = ArrayOfTables::new();
    for (title, path, icon) in &chosen {
        let mut tab = Table::new();
        tab.insert("title", value(title.as_str()));
        tab.insert("path", value(path.as_str()));
        tab.insert("icon", value(*icon));
        tabs.push(tab);
    }
    document.insert("tabs", Item::ArrayOfTables(tabs));
    Some(chosen.iter().map(|(title, path, _)| format!("{title} {path}")).collect::<Vec<_>>().join(", "))
}

/// Up to four tabs from the app's GET routes in `src/routes`: one per section, skipping the
/// welcome page, auth pages, create and edit forms, and pages for one record. A section's tab
/// opens its own path when that is a route, such as `/settings` for `/settings/profile`.
fn suggested_tabs(project: &Project) -> Vec<SuggestedTab> {
    let Ok(entries) = std::fs::read_dir(project.path(&project.server_path("src/routes"))) else { return Vec::new() };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    // api.rs routes live under /api, and channels.rs holds broadcast channels, not pages.
    files.retain(|path| path.file_stem().is_none_or(|stem| stem != "api" && stem != "channels"));
    // web.rs first, as it holds the pages.
    files.sort_by_key(|path| (path.file_stem().is_none_or(|stem| stem != "web"), path.clone()));
    let mut routes: Vec<String> = Vec::new();
    for source in files.iter().filter_map(|path| std::fs::read_to_string(path).ok()) {
        let source = source::without_comments(&source, b"\"");
        let mut found: Vec<(usize, String)> = [".get(\"", ".redirect(\"", ".inertia(\"", ".view(\""]
            .iter()
            .flat_map(|call| {
                source.match_indices(call).filter_map(|(at, _)| {
                    let rest = &source[at + call.len()..];
                    Some((at, rest.split('"').next()?.to_owned()))
                })
            })
            .collect();
        found.extend(
            source
                .match_indices("resource!(")
                .filter_map(|(at, call)| Some((at, resource_index(&source[at + call.len()..])?))),
        );
        found.sort();
        routes.extend(found.into_iter().filter(|(_, path)| path.starts_with('/')).filter_map(|(at, path)| {
            let prefix = group_prefix(&source, at)?;
            Some(if path == "/" && !prefix.is_empty() { prefix } else { prefix + &path })
        }));
    }

    const SKIP: [&str; 11] = [
        "login",
        "register",
        "logout",
        "forgot-password",
        "reset-password",
        "verify-email",
        "confirm-password",
        "two-factor",
        "api",
        ".well-known",
        "up",
    ];
    let mut tabs: Vec<SuggestedTab> = Vec::new();
    for path in &routes {
        let segments: Vec<&str> = path.split('/').filter(|segment| !segment.is_empty()).collect();
        let parameter = |segment: &&str| segment.starts_with('{');
        let Some(at) = segments.iter().position(|segment| !parameter(segment)) else { continue };
        let section = segments[at];
        // "Home", as phone apps name their first tab, for a dashboard.
        let title = if ["dashboard", "home"].contains(&section) { "Home".to_owned() } else { title_case(section) };
        if segments.iter().any(|segment| SKIP.contains(segment))
            || segments.last().is_some_and(parameter)
            || segments.iter().any(|segment| ["create", "edit"].contains(segment))
            || tabs.iter().any(|(other, _, _)| *other == title)
        {
            continue;
        }
        let base = format!("/{}", segments[..=at].join("/"));
        let path = if routes.contains(&base) { base } else { path.clone() };
        tabs.push((title, path, icon_for(section)));
        if tabs.len() == 4 {
            break;
        }
    }
    tabs
}

/// What the groups around the route at `at` put before its path, such as `/admin` inside
/// `route.prefix("/admin").group(|route| { ... })`. `None` when a prefix isn't written as text there.
fn group_prefix(code: &str, at: usize) -> Option<String> {
    let mut prefix = String::new();
    let mut from = 0;
    for open in source::open_brackets(code, at, b"\"")? {
        let statement = code[from..open].rsplit(';').next().unwrap_or_default();
        if statement.ends_with(".group") {
            for given in statement.split(".prefix(").skip(1) {
                let part = given.trim_start().strip_prefix('"')?.split('"').next()?.trim_matches('/');
                if !part.is_empty() {
                    prefix = format!("{prefix}/{part}");
                }
            }
        }
        from = open + 1;
    }
    Some(prefix)
}

/// The list page of a `resource!(notes)`, `/notes`, from the text after its `(`. `None` without an
/// `index` action, and for a nested resource, whose list belongs to one record.
fn resource_index(call: &str) -> Option<String> {
    let statement = &call[..call.find(';').unwrap_or(call.len())];
    let (module, options) = statement.split_once(')')?;
    let (module, listed) = match module.split_once("::{") {
        Some((module, actions)) => {
            (module, actions.trim_end_matches('}').split(',').any(|name| name.trim() == "index"))
        }
        None => (module, true),
    };
    let left_out = options
        .split_once(".except(")
        .is_some_and(|(_, actions)| actions.split(')').next().is_some_and(|actions| actions.contains("Index")));
    // laravel-rust names a resource after its path below `handlers`, with dashes.
    let name = module.rsplit_once("handlers::").map_or(module, |(_, name)| name).trim();
    let name = ["crate::", "self::", "super::"].iter().fold(name, |name, root| name.trim_start_matches(root));
    let single = options.contains(".single()");
    (listed && !left_out && !single && !name.contains("::")).then(|| format!("/{}", name.replace('_', "-")))
}

fn title_case(segment: &str) -> String {
    segment
        .split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The built-in icon that suits a section's name, such as `user` for `profile`.
fn icon_for(section: &str) -> &'static str {
    const ICONS: &[(&[&str], &str)] = &[
        (&["dashboard", "home", "overview"], "home"),
        (&["settings", "preferences"], "settings"),
        (&["profile", "account", "user", "users", "me"], "user"),
        (&["list", "lists", "tasks", "todos", "items"], "list"),
        (&["notes", "inbox", "mail"], "inbox"),
        (&["calendar", "events", "schedule"], "calendar"),
        (&["notifications", "alerts"], "bell"),
        (&["chat", "chats", "messages"], "chat"),
        (&["cart", "orders", "shop", "store"], "cart"),
        (&["reports", "stats", "analytics"], "chart"),
        (&["expenses", "budget", "payments", "money", "transactions", "bills"], "money"),
        (&["wallet", "accounts", "cards"], "wallet"),
        (&["search", "explore"], "search"),
        (&["favorites", "likes"], "heart"),
        (&["map", "places", "locations"], "map"),
        (&["photos", "camera", "gallery"], "camera"),
        (&["bookmarks", "saved"], "bookmark"),
    ];
    ICONS.iter().find(|(names, _)| names.contains(&section)).map_or("folder", |(_, icon)| icon)
}

/// The server side of push, as the paths and contents of the files the app lacks: the `devices`
/// table, its model, the handler that saves a phone, and the listener that deletes a gone one.
fn push_server_files(project: &Project) -> Vec<(String, String)> {
    let user_id = user_id_type(project);
    let mut migration = include_str!("../../templates/push/database/migrations/create_devices_table.rs").to_owned();
    let mut model = include_str!("../../templates/push/src/models/device.rs").to_owned();
    let mut handler = include_str!("../../templates/push/src/http/handlers/devices.rs").to_owned();
    let listener = include_str!("../../templates/push/src/listeners/forget_gone_device.rs").to_owned();
    match user_id.as_str() {
        "Uuid" | "Ulid" => {
            migration = migration.replace("foreign_id(", &format!("foreign_{}(", user_id.to_lowercase()));
            model = model
                .replace("user_id: i64", &format!("user_id: {user_id}"))
                .replace("use laravel::time", &format!("use laravel::str::{user_id};\nuse laravel::time"));
        }
        integer => {
            migration = migration.replace("foreign_id(\"user_id\")", &user_id_column(project));
            model = model.replace("i64", integer);
        }
    }
    // `one_of` takes an array from laravel-rust 0.4 on.
    if project.laravel_rust_version().and_then(|version| minor_version(&version)).is_some_and(|v| v < (0, 4)) {
        handler = handler.replace("one_of([\"android\", \"ios\"])", "one_of(\"android\", \"ios\")");
    }

    let migrations = project.server_path("database/migrations");
    let has_table = std::fs::read_dir(project.path(&migrations)).is_ok_and(|entries| {
        entries.flatten().any(|entry| entry.file_name().to_string_lossy().ends_with("_create_devices_table.rs"))
    });
    let mut files = Vec::new();
    if !has_table {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        files.push((format!("{migrations}/{}_create_devices_table.rs", migration_time(now)), migration));
    }
    for (path, contents) in [
        ("src/models/device.rs", model),
        ("src/http/handlers/devices.rs", handler),
        ("src/listeners/forget_gone_device.rs", listener),
    ] {
        let path = project.server_path(path);
        if !project.path(&path).exists() {
            files.push((path, contents));
        }
    }
    files
}

/// The type of the app's `User.id`: an integer, `Uuid`, or `Ulid`. `i64`, as in a new app, when the
/// model has another type or isn't found.
fn user_id_type(project: &Project) -> String {
    const TYPES: [&str; 6] = ["i64", "u64", "i32", "u32", "Uuid", "Ulid"];
    let source = std::fs::read_to_string(project.path(&project.server_path("src/models/user.rs"))).unwrap_or_default();
    source
        .split_once("struct User {")
        .and_then(|(_, fields)| fields.lines().find_map(|line| line.trim().strip_prefix("pub id: ")))
        .and_then(|id| id.trim_end_matches(',').rsplit("::").next())
        .filter(|id| TYPES.contains(id))
        .unwrap_or("i64")
        .to_owned()
}

/// The column for a `user_id`, of the size and sign that the app's migration gives `users.id`:
/// MySQL refuses a foreign key between two integer types. The model doesn't tell, since an `i32` can
/// read the big integer of `table.id()`, which is what a table without a migration is taken to have.
fn user_id_column(project: &Project) -> String {
    let entries = std::fs::read_dir(project.path(&project.server_path("database/migrations")));
    let mut migrations: Vec<_> = entries.into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    migrations.sort();
    let kind = migrations.iter().find_map(|path| {
        let code = source::without_comments(&std::fs::read_to_string(path).ok()?, b"\"");
        let open = code.find("create(\"users\"")? + "create".len();
        let table = &code[open..source::closing(&code, open, b"\"")?];
        table.split(';').find_map(|column| {
            let (method, modifiers) = column.split_once("(\"id\")")?;
            let method = method.rsplit('.').next()?.trim();
            let size = method.strip_suffix("increments").or_else(|| method.strip_suffix("integer"))?;
            let unsigned = method.ends_with("increments") || modifiers.contains(".unsigned()");
            Some((size.to_owned(), unsigned))
        })
    });
    match kind {
        Some((size, unsigned)) if size != "big_" || !unsigned => {
            format!("{size}integer(\"user_id\"){}", if unsigned { ".unsigned()" } else { "" })
        }
        _ => "foreign_id(\"user_id\")".to_owned(),
    }
}

/// Seconds since 1970 as the time in a migration's name, in UTC: `2026_12_04_160000`.
fn migration_time(seconds: u64) -> String {
    let leap = |year: u64| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let (mut days, time) = (seconds / 86400, seconds % 86400);
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 1;
    for length in [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!("{year}_{month:02}_{:02}_{:02}{:02}{:02}", days + 1, time / 3600, time / 60 % 60, time % 60)
}

/// The lines that connect [`push_server_files`] to the app's own files, for the developer to add.
fn push_server_lines(project: &Project) -> String {
    let lines = [
        ("src/models/mod.rs", "", "mod device;\npub use device::Device;"),
        ("src/http/handlers/mod.rs", "", "pub mod devices;"),
        ("src/listeners/mod.rs", "", "mod forget_gone_device;"),
        ("src/routes/web.rs", "", "use crate::http::handlers::devices;"),
        ("src/routes/web.rs", ", with the routes that need a login", "route.post(\"/devices\", devices::store);"),
        (
            "src/models/user.rs",
            "",
            "use lairport::push::{self, Push};\nuse laravel::model::HasMany;\nuse laravel::notification::Receives;\n\nuse crate::models::Device;",
        ),
        ("src/models/user.rs", ", as the last field of User", "#[has_many]\npub devices: HasMany<Device>,"),
        (
            "src/models/user.rs",
            ", below User",
            r#"impl Receives<Push> for User {
    fn route(&self) -> Option<Vec<push::Device>> {
        let devices = self.devices.iter().filter_map(|device| {
            Some(push::Device::new(&device.token, device.platform.parse().ok()?))
        });
        Some(devices.collect())
    }
}"#,
        ),
    ];
    let mut text = "Add these lines to your own files:\n".to_owned();
    for (path, place, code) in lines {
        text.push_str(&format!("\n    // {}{place}\n", project.server_path(path)));
        for line in code.lines() {
            text.push_str(if line.is_empty() { "" } else { "    " });
            text.push_str(line);
            text.push('\n');
        }
    }
    text.push_str(
        "\nThen run `laravel migrate`, and call `native.push.registerWith('/devices')` in your pages after login. Load a user's phones before you send to them, with `user.load(User::devices).await?`. When a user logs out, delete the phone's token, with `Device::query().filter(Device::token.eq(&token)).delete().await?`, so their notifications stop there.",
    );
    text
}

/// `[plugins] key = true`, and the `[permissions]` entries the plugin needs that are missing.
/// Returns the changes made.
fn add_plugin(document: &mut DocumentMut, key: &str, permissions: Vec<(&str, Item)>) -> Vec<String> {
    let plugins = document.entry("plugins").or_insert(Item::Table(Table::new()));
    if plugins.get(key).and_then(Item::as_bool) == Some(true) {
        return Vec::new();
    }
    plugins[key] = value(true);
    let mut changes = vec![format!("[plugins] {key} = true")];
    for (name, item) in permissions {
        let table = document.entry("permissions").or_insert(Item::Table(Table::new()));
        if table.get(name).is_none() {
            changes.push(format!("[permissions] {name} = {}", item.to_string().trim()));
            table[name] = item;
        }
    }
    changes
}

/// `[deep_links] schemes = ["<app id>"]` when the app has no scheme, so an OAuth provider can send
/// people back to `<app id>://lairport/oauth`. A reverse-DNS scheme is the one RFC 8252 asks
/// native apps to use, and no other app has it.
fn add_scheme(document: &mut DocumentMut, app_id: &str) -> Option<String> {
    let links = document.entry("deep_links").or_insert(Item::Table(Table::new()));
    let has_scheme = links.get("schemes").and_then(Item::as_array).is_some_and(|schemes| !schemes.is_empty());
    if has_scheme {
        return None;
    }
    let scheme = app_id.to_lowercase();
    links["schemes"] = value(Array::from_iter([scheme.as_str()]));
    Some(format!("[deep_links] schemes = [\"{scheme}\"]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plugin_can_be_installed() {
        // `[deep_links]` turns on deep-link by itself, and every app has the always-on plugins.
        let automatic = |key: &str| key == "deep-link" || lairport_config::ALWAYS_ON.contains(&key);
        for plugin in lairport_config::PLUGINS.iter().filter(|plugin| !automatic(plugin.key)) {
            assert!(Feature::from_str(plugin.key, false).is_ok(), "`lairport install {}` is missing", plugin.key);
        }
    }

    #[test]
    fn a_migration_is_named_after_its_time_in_utc() {
        for (seconds, name) in [
            (0, "1970_01_01_000000"),
            (951_827_696, "2000_02_29_123456"),
            (1_735_689_599, "2024_12_31_235959"),
            (1_772_323_200, "2026_03_01_000000"),
        ] {
            assert_eq!(migration_time(seconds), name);
        }
    }

    #[test]
    fn a_resource_has_a_tab_for_its_list() {
        for (call, page) in [
            ("notes);", Some("/notes")),
            ("notes).middleware_for([Action::Store, Action::Index], limit);", Some("/notes")),
            ("crate::http::handlers::blog_posts::{index, show});", Some("/blog-posts")),
            ("super::notes).except([Action::Show]);", Some("/notes")),
            ("notes::{show, edit});", None),
            ("notes).except([Action::Index, Action::Show]);", None),
            ("photos::comments);", None),
            ("profile::{show, edit}).single();", None),
        ] {
            assert_eq!(resource_index(call).as_deref(), page, "{call}");
        }
    }

    #[test]
    fn oauth_gets_the_app_id_as_its_scheme_unless_the_app_has_one() {
        let mut document: DocumentMut = "[app]\nid = \"com.AcmeCorp.app\"\n".parse().unwrap();
        assert_eq!(
            add_scheme(&mut document, "com.AcmeCorp.app").as_deref(),
            Some("[deep_links] schemes = [\"com.acmecorp.app\"]")
        );
        assert_eq!(add_scheme(&mut document, "com.AcmeCorp.app"), None);

        let mut document: DocumentMut = "[deep_links]\nschemes = [\"acme\"]\n".parse().unwrap();
        assert_eq!(add_scheme(&mut document, "com.acmecorp.app"), None);
        assert!(document.to_string().contains("[\"acme\"]"));
    }
}
