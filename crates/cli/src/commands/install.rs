//! `lairport install`: adds an optional feature to the app. `init` offers the same list.

use std::path::Path;

use clap::ValueEnum;
use lairport_config::{FILE_NAME, MobileConfig, OFFLINE_PAGE_PATH};
use miette::{IntoDiagnostic, Result};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use crate::InstallArgs;
use crate::commands::sync::{self, OWN_OFFLINE_PAGE};
use crate::paid;
use crate::project::Project;
use crate::ui;

/// A feature `install` adds. Paid features are named after their `[plugins]` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Feature {
    /// A native tab bar with Home and Settings tabs.
    Tabs,
    /// Your own copy of the offline page, at resources/mobile/offline.html, to edit.
    OfflinePage,
    /// Push notifications through Firebase and APNs, with `mobile.push`.
    PushNotifications,
    /// Paid: sign people back in with Face ID or a fingerprint.
    BiometricLogin,
    /// Paid: keep tokens in the iOS Keychain and Android Keystore.
    SecureStorage,
    /// Paid: forms that wait for a connection and send once the phone is back online.
    Offline,
    /// Paid: a SQLite database on the phone.
    Sqlite,
    /// Paid: hide the app in the app switcher, and lock it after time away.
    PrivacyScreen,
    /// Paid: sign in with Auth0, Cognito, Entra ID, or another OAuth provider in the system browser.
    Oauth,
}

impl Feature {
    /// The feature's name on the command line, such as `biometric-login`.
    pub fn name(self) -> String {
        self.to_possible_value().expect("no skipped features").get_name().to_owned()
    }

    /// The one-line description `init` shows next to the name.
    pub fn about(self) -> String {
        self.to_possible_value().and_then(|value| value.get_help().map(|help| help.to_string())).unwrap_or_default()
    }

    /// Whether the feature is a paid plugin, whose `[plugins]` key is its name.
    fn paid(self) -> bool {
        !matches!(self, Feature::Tabs | Feature::OfflinePage | Feature::PushNotifications)
    }
}

/// The reason iOS shows before Face ID unlocks a login, when `[permissions] biometrics` has none.
const BIOMETRICS_REASON: &str = "Sign you back in with Face ID.";

/// The reason iOS shows before Face ID unlocks a locked app, when `[permissions] biometrics` has none.
const UNLOCK_REASON: &str = "Unlock the app with Face ID.";

/// Files a feature adds, relative to the project root. A file the app already has is kept.
const STUBS: &[(Feature, &str, &[u8])] = &[];

pub fn run(cwd: &Path, args: InstallArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    add(&project, args.feature)?;
    Ok(0)
}

/// Adds `feature` to the project's `mobile.toml` and files, then regenerates the native files.
pub fn add(project: &Project, feature: Feature) -> Result<()> {
    let source = project.config_source()?;
    // Check mobile.toml first, so its own problems aren't blamed on the feature.
    let config = MobileConfig::parse(&source, FILE_NAME)?;
    let mut document: DocumentMut = source.parse().into_diagnostic()?;
    let name = feature.name();

    let added = match feature {
        Feature::Tabs => add_tabs(&mut document),
        Feature::OfflinePage => {
            let path = project.path(OWN_OFFLINE_PAGE);
            if path.exists() {
                false
            } else {
                let page = config
                    .generated_files(&[])
                    .into_iter()
                    .find(|file| file.path == OFFLINE_PAGE_PATH)
                    .expect("sync generates the offline page");
                std::fs::create_dir_all(path.parent().expect("a folder")).into_diagnostic()?;
                std::fs::write(&path, page.contents).into_diagnostic()?;
                true
            }
        }
        Feature::BiometricLogin => add_plugin(&mut document, &name, Some(("biometrics", value(BIOMETRICS_REASON)))),
        Feature::PrivacyScreen => add_plugin(&mut document, &name, Some(("biometrics", value(UNLOCK_REASON)))),
        Feature::PushNotifications => add_plugin(&mut document, &name, Some(("notifications", value(true)))),
        _ => add_plugin(&mut document, &name, None),
    };
    let mut stubs = Vec::new();
    for (_, path, contents) in STUBS.iter().filter(|(owner, ..)| *owner == feature) {
        let full = project.path(path);
        if !full.exists() {
            std::fs::create_dir_all(full.parent().expect("a folder")).into_diagnostic()?;
            std::fs::write(&full, contents).into_diagnostic()?;
            stubs.push(*path);
        }
    }

    if !added && stubs.is_empty() {
        ui::info(format!("This app already has {name}."));
        return Ok(());
    }
    let updated = document.to_string();
    if updated != source {
        MobileConfig::parse(&updated, FILE_NAME)?;
        std::fs::write(project.path(FILE_NAME), &updated).into_diagnostic()?;
    }
    let config = project.config()?;
    sync::write(&sync::plan(project, &config)?)?;

    match feature {
        Feature::Tabs => ui::success(format!(
            "Added a Home and a Settings tab to {FILE_NAME}. Point each tab's `path` at a page your app has."
        )),
        Feature::OfflinePage => ui::success(format!(
            "Copied the offline page to {OWN_OFFLINE_PAGE}. Edit it there; `sync` bundles it in the app."
        )),
        _ => ui::success(format!("Added `{name} = true` to [plugins] in {FILE_NAME}.")),
    }
    if feature == Feature::PushNotifications && !project.path(sync::GOOGLE_SERVICES).exists() {
        ui::info(format!(
            "Download google-services.json from your Firebase project's Android app and save it as {}, then call `mobile.push.register()` after login.",
            sync::GOOGLE_SERVICES
        ));
    }
    if feature == Feature::Offline {
        ui::info(
            "So a resent form never runs twice, add `middleware.web(|web| { web.append(lairport::idempotent); })` to src/app.rs.",
        );
    }
    for path in stubs {
        ui::success(format!("Created {path}."));
    }
    if feature.paid() {
        paid::notice(&name);
    }
    Ok(())
}

/// Two tabs, when `mobile.toml` has none.
fn add_tabs(document: &mut DocumentMut) -> bool {
    if document.contains_key("tabs") {
        return false;
    }
    let mut tabs = ArrayOfTables::new();
    for (title, path, icon) in [("Home", "/dashboard", "home"), ("Settings", "/settings", "settings")] {
        let mut tab = Table::new();
        tab.insert("title", value(title));
        tab.insert("path", value(path));
        tab.insert("icon", value(icon));
        tabs.push(tab);
    }
    document.insert("tabs", Item::ArrayOfTables(tabs));
    true
}

/// `[plugins] key = true`, and the `[permissions]` entry the plugin needs when there is none.
fn add_plugin(document: &mut DocumentMut, key: &str, permission: Option<(&str, Item)>) -> bool {
    let plugins = document.entry("plugins").or_insert(Item::Table(Table::new()));
    if plugins.get(key).and_then(Item::as_bool) == Some(true) {
        return false;
    }
    plugins[key] = value(true);
    if let Some((name, item)) = permission {
        let permissions = document.entry("permissions").or_insert(Item::Table(Table::new()));
        if permissions.get(name).is_none() {
            permissions[name] = item;
        }
    }
    true
}
