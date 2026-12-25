use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Config, CustomPlugin, Plugins, json_schema};

/// A system the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Ios,
    Android,
    Macos,
    Windows,
    Linux,
}

impl Os {
    /// The system's name in `window.__LAIRPORT__.platform`, such as `ios`.
    pub fn name(self) -> &'static str {
        match self {
            Os::Ios => "ios",
            Os::Android => "android",
            Os::Macos => "macos",
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }

    /// The system's name as its maker writes it, for the docs.
    fn title(self) -> &'static str {
        match self {
            Os::Ios => "iOS",
            Os::Android => "Android",
            Os::Macos => "macOS",
            Os::Windows => "Windows",
            Os::Linux => "Linux",
        }
    }

    /// The system's name in the `platforms` of a Tauri capability.
    pub(crate) fn tauri_name(self) -> &'static str {
        match self {
            Os::Ios => "iOS",
            Os::Macos => "macOS",
            Os::Android | Os::Windows | Os::Linux => self.name(),
        }
    }
}

/// The `#[cfg(...)]` of Rust code that only `platforms` run, such as
/// `#[cfg(any(mobile, target_os = "macos"))]`, or `None` when every system runs it.
pub(crate) fn cfg_attribute(platforms: &[Os]) -> Option<String> {
    let on = |os: &Os| platforms.contains(os);
    if EVERYWHERE.iter().all(on) {
        return None;
    }
    let mut parts = Vec::new();
    for (family, name) in [(PHONES, "mobile"), (DESKTOPS, "desktop")] {
        if family.iter().all(on) {
            parts.push(name.to_owned());
        } else {
            parts.extend(family.iter().filter(|os| on(os)).map(|os| format!("target_os = {:?}", os.name())));
        }
    }
    let condition = parts.join(", ");
    Some(if parts.len() == 1 { format!("#[cfg({condition})]") } else { format!("#[cfg(any({condition}))]") })
}

/// The phones.
pub const PHONES: &[Os] = &[Os::Ios, Os::Android];
/// The desktop systems.
pub const DESKTOPS: &[Os] = &[Os::Linux, Os::Macos, Os::Windows];
/// Every system an app runs on.
pub const EVERYWHERE: &[Os] = &[Os::Ios, Os::Android, Os::Macos, Os::Windows, Os::Linux];

/// Who maintains a plugin's crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maintainer {
    /// The Tauri team, in tauri-apps/plugins-workspace.
    Tauri,
    Lairport,
    /// Someone else, by their name on GitHub.
    Community(&'static str),
}

impl Maintainer {
    /// The maintainer as the docs name them.
    fn title(self) -> String {
        match self {
            Maintainer::Tauri => "Tauri".into(),
            Maintainer::Lairport => "Lairport".into(),
            Maintainer::Community(name) => format!("{name} (community)"),
        }
    }
}

/// How far to rely on a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Stable,
    Beta,
    Alpha,
}

/// What a permission's scope allows, which sync fills in from `lairport.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The hosts of the servers whose pages may call native code, on any port, and `network.hosts`.
    Servers,
    /// The `lairport-files` folder in the app's data, and on phones the documents folder.
    Files,
    /// The programs under `[shell.commands]`.
    Commands,
}

/// A plugin that `lairport.toml` can enable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plugin {
    /// The key in `[plugins]`, such as `barcode-scanner`. `transfer` turns on two crates, so two
    /// entries have it.
    pub key: &'static str,
    /// The crate, such as `tauri-plugin-barcode-scanner`.
    pub crate_name: &'static str,
    /// The Rust expression that builds the plugin.
    pub init: &'static str,
    /// The permissions granted in the capability file. A plugin's `:default` set is used only when
    /// it grants something; haptics and geolocation ship none, and clipboard-manager's is empty, so
    /// those list their commands one by one (checked against tauri-apps/plugins-workspace v2).
    pub permissions: &'static [&'static str],
    /// Those of `permissions` that Tauri limits to a scope, such as the servers a page may reach.
    pub scopes: &'static [(&'static str, Scope)],
    /// The npm package of the plugin's JavaScript API, or nothing for a plugin that has none.
    pub npm: &'static str,
    /// The `[permissions]` key the plugin needs, if any.
    pub requires: Option<&'static str>,
    /// The systems the plugin runs on. It is left out of builds for the others, and
    /// `@lairport/core` does nothing there instead. An app may install it on fewer: see
    /// [`Config::platforms_of`].
    pub platforms: &'static [Os],
    /// Who maintains the crate.
    pub maintainer: Maintainer,
    /// How far to rely on the plugin, on the least proven of its `platforms`.
    pub stage: Stage,
    /// The crate's license, as an SPDX expression, or `Proprietary` for a paid plugin.
    pub license: &'static str,
    /// The Cargo registry the crate comes from, which the app's `.cargo/config.toml` defines.
    /// `None` is crates.io. Paid plugins come from the `lairport` registry.
    pub registry: Option<&'static str>,
    /// Paths in the app's private storage, as `domain:path`, that Android backups leave out
    /// because they only decrypt on this device, such as `sharedpref:secrets.xml`.
    pub backup_excludes: &'static [&'static str],
    /// Folders in the app's data folder that iOS backups leave out, because what they hold must not
    /// come back on another phone, such as requests that were sent since.
    pub ios_backup_excludes: &'static [&'static str],
    /// The crate's version requirement. For Tauri's plugins it is the lowest version tested with
    /// Lairport. A pre-release or a community crate is pinned with `=`, so an app never gets a
    /// release that nobody tested.
    pub version: &'static str,
    /// The crate's Cargo features `sync` turns on.
    pub features: &'static [&'static str],
    /// The APIs Apple asks a reason for that the plugin uses on iOS, as a category and a reason,
    /// such as `("DiskSpace", "E174.1")`. The app's privacy manifest declares them, because the
    /// plugins link statically and cannot carry a manifest of their own.
    pub required_reasons: &'static [(&'static str, &'static str)],
    /// The entitlements the plugin adds to the iOS app, each a list, as a key and its values. The App
    /// ID needs the matching capability.
    pub entitlements: &'static [(&'static str, &'static [&'static str])],
    /// The check in the generated `src/plugins.rs` that every call from a page passes first, for a
    /// plugin whose own permissions don't limit the paths or servers a page can name.
    pub guard: Option<&'static str>,
}

/// SQLite asks for the type of the file system of every file it opens, through `fstatfs`.
const SQLITE_REASONS: &[(&str, &str)] = &[("DiskSpace", "E174.1")];
const USER_DEFAULTS_REASONS: &[(&str, &str)] = &[("UserDefaults", "CA92.1")];

/// One of the Tauri team's plugins.
const fn plugin(
    key: &'static str,
    crate_name: &'static str,
    version: &'static str,
    init: &'static str,
    permissions: &'static [&'static str],
    npm: &'static str,
    platforms: &'static [Os],
) -> Plugin {
    Plugin {
        key,
        crate_name,
        init,
        permissions,
        scopes: &[],
        npm,
        requires: None,
        platforms,
        maintainer: Maintainer::Tauri,
        // Stable on Android. Lairport's iOS builds are beta, so nothing is stable there yet.
        stage: Stage::Beta,
        license: "MIT OR Apache-2.0",
        registry: None,
        backup_excludes: &[],
        ios_backup_excludes: &[],
        version,
        features: &[],
        required_reasons: &[],
        entitlements: &[],
        guard: None,
    }
}

/// One of the Tauri team's plugins that Lairport hasn't tested on every system yet. Its JavaScript
/// API is in `@lairport/core`.
const fn alpha(
    key: &'static str,
    crate_name: &'static str,
    version: &'static str,
    init: &'static str,
    permissions: &'static [&'static str],
    platforms: &'static [Os],
) -> Plugin {
    Plugin { stage: Stage::Alpha, ..plugin(key, crate_name, version, init, permissions, "@lairport/core", platforms) }
}

/// One of Lairport's free, phone-only plugins, MIT or Apache-2.0, from crates.io. Its JavaScript
/// API is in `@lairport/core`.
const fn free(
    key: &'static str,
    crate_name: &'static str,
    version: &'static str,
    init: &'static str,
    permissions: &'static [&'static str],
) -> Plugin {
    Plugin {
        maintainer: Maintainer::Lairport,
        stage: Stage::Alpha,
        ..plugin(key, crate_name, version, init, permissions, "@lairport/core", PHONES)
    }
}

/// The Cargo registry paid plugins come from.
pub const PAID_REGISTRY: &str = "lairport";

/// A paid, phone-only plugin, whose JavaScript API is in `@lairport/core`.
const fn paid(
    key: &'static str,
    crate_name: &'static str,
    init: &'static str,
    permissions: &'static [&'static str],
    backup_excludes: &'static [&'static str],
) -> Plugin {
    Plugin {
        maintainer: Maintainer::Lairport,
        stage: Stage::Alpha,
        license: "Proprietary",
        registry: Some(PAID_REGISTRY),
        backup_excludes,
        ..plugin(key, crate_name, "0.2", init, permissions, "@lairport/core", PHONES)
    }
}

/// Every plugin, in `[plugins]` key order.
pub const PLUGINS: &[Plugin] = &[
    // Pages use `native.autostart`.
    alpha(
        "autostart",
        "tauri-plugin-autostart",
        "2.7",
        "tauri_plugin_autostart::Builder::new().build()",
        &["autostart:default"],
        DESKTOPS,
    ),
    Plugin {
        requires: Some("camera"),
        stage: Stage::Alpha,
        ..plugin(
            "barcode-scanner",
            "tauri-plugin-barcode-scanner",
            "2.5.3",
            "tauri_plugin_barcode_scanner::init()",
            &["barcode-scanner:default"],
            "@tauri-apps/plugin-barcode-scanner",
            PHONES,
        )
    },
    Plugin {
        requires: Some("biometrics"),
        ..plugin(
            "biometric",
            "tauri-plugin-biometric",
            "2.5",
            "tauri_plugin_biometric::init()",
            &["biometric:default"],
            "@tauri-apps/plugin-biometric",
            &[Os::Ios, Os::Android, Os::Macos],
        )
    },
    Plugin {
        requires: Some("biometrics"),
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "biometric-login",
            "lairport-biometric-login",
            "lairport_biometric_login::init()",
            &["lairport-biometric-login:default"],
            &["sharedpref:lairport_biometric_login.xml"],
        )
    },
    // Pages use `native.browser`.
    free("browser", "lairport-browser", "=0.2.0-alpha.1", "lairport_browser::init()", &["lairport-browser:default"]),
    // Pages use `native.camera` and `native.gallery`. Picking needs no permission, so
    // `[permissions] camera` is checked when a photo is taken, and `save_photos` when one is saved
    // on iOS.
    Plugin {
        // The path of a photo that the camera app is still taking.
        backup_excludes: &["sharedpref:lairport_camera.xml"],
        ..free("camera", "lairport-camera", "=0.2.0-alpha.1", "lairport_camera::init()", &["lairport-camera:default"])
    },
    // Pages use `native.cli`. The options come from `[[cli.args]]`.
    alpha("cli", "tauri-plugin-cli", "2.5", "tauri_plugin_cli::init()", &["cli:default"], DESKTOPS),
    plugin(
        "clipboard-manager",
        "tauri-plugin-clipboard-manager",
        "2.5",
        "tauri_plugin_clipboard_manager::init()",
        &["clipboard-manager:allow-read-text", "clipboard-manager:allow-write-text"],
        "@tauri-apps/plugin-clipboard-manager",
        EVERYWHERE,
    ),
    plugin(
        "deep-link",
        "tauri-plugin-deep-link",
        "2.6.3",
        "tauri_plugin_deep_link::init()",
        &["deep-link:default"],
        "@tauri-apps/plugin-deep-link",
        EVERYWHERE,
    ),
    // Pages use `native.device`.
    free("device", "lairport-device", "=0.2.0-alpha.1", "lairport_device::init()", &["lairport-device:default"]),
    Plugin {
        stage: Stage::Alpha,
        ..plugin(
            "dialog",
            "tauri-plugin-dialog",
            "2.9",
            "tauri_plugin_dialog::init()",
            &["dialog:default"],
            "@tauri-apps/plugin-dialog",
            EVERYWHERE,
        )
    },
    // Pages use `native.files`. `fs:default` would open the whole data folder, which on Android has the
    // WebView's cookies.
    Plugin {
        scopes: &[
            ("fs:allow-read-file", Scope::Files),
            ("fs:allow-read-text-file", Scope::Files),
            ("fs:allow-write-file", Scope::Files),
            ("fs:allow-write-text-file", Scope::Files),
            ("fs:allow-exists", Scope::Files),
            ("fs:allow-mkdir", Scope::Files),
        ],
        guard: Some("guards::fs"),
        ..alpha(
            "fs",
            "tauri-plugin-fs",
            "2.8",
            "tauri_plugin_fs::init()",
            &[
                "fs:allow-read-file",
                "fs:allow-read-text-file",
                "fs:allow-write-file",
                "fs:allow-write-text-file",
                "fs:allow-exists",
                "fs:allow-mkdir",
                "fs:deny-default",
            ],
            EVERYWHERE,
        )
    },
    Plugin {
        requires: Some("location"),
        ..plugin(
            "geolocation",
            "tauri-plugin-geolocation",
            "2.5",
            "tauri_plugin_geolocation::init()",
            &[
                "geolocation:allow-check-permissions",
                "geolocation:allow-request-permissions",
                "geolocation:allow-get-current-position",
                "geolocation:allow-watch-position",
                "geolocation:allow-clear-watch",
            ],
            "@tauri-apps/plugin-geolocation",
            PHONES,
        )
    },
    // Pages use `native.shortcuts`. `global-shortcut:default` is empty.
    Plugin {
        guard: Some("guards::global_shortcut"),
        ..alpha(
            "global-shortcut",
            "tauri-plugin-global-shortcut",
            "2.4.1",
            "tauri_plugin_global_shortcut::Builder::new().build()",
            &[
                "global-shortcut:allow-register",
                "global-shortcut:allow-unregister",
                "global-shortcut:allow-is-registered",
            ],
            DESKTOPS,
        )
    },
    plugin(
        "haptics",
        "tauri-plugin-haptics",
        "2.4.2",
        "tauri_plugin_haptics::init()",
        &[
            "haptics:allow-impact-feedback",
            "haptics:allow-notification-feedback",
            "haptics:allow-selection-feedback",
            "haptics:allow-vibrate",
        ],
        "@tauri-apps/plugin-haptics",
        PHONES,
    ),
    // Pages use `native.http`.
    Plugin {
        scopes: &[("http:default", Scope::Servers)],
        guard: Some("guards::http"),
        ..alpha("http", "tauri-plugin-http", "2.10", "tauri_plugin_http::init()", &["http:default"], EVERYWHERE)
    },
    // Pages use `native.keyboard`.
    free(
        "keyboard",
        "lairport-keyboard",
        "=0.2.0-alpha.1",
        "lairport_keyboard::init()",
        &["lairport-keyboard:default"],
    ),
    // Pages use `native.log`.
    alpha(
        "log",
        "tauri-plugin-log",
        "2.10",
        "tauri_plugin_log::Builder::new().filter(logged).build()",
        &["log:default"],
        EVERYWHERE,
    ),
    // Pages use `native.media`. iOS keeps it playing in the background through
    // `UIBackgroundModes`, which `info_plist` adds.
    free("media", "lairport-media", "=0.2.0-alpha.1", "lairport_media::init()", &["lairport-media:default"]),
    // Pages use `native.microphone`. Every command records, so `[permissions] microphone` is
    // required up front.
    Plugin {
        requires: Some("microphone"),
        backup_excludes: &["root:lairport-files/recordings/"],
        ..free(
            "microphone",
            "lairport-microphone",
            "=0.2.0-alpha.1",
            "lairport_microphone::init()",
            &["lairport-microphone:default"],
        )
    },
    // Pages use `native.nfc`. `TAG` also reads NDEF tags, and App Store Connect refuses `NDEF` itself.
    Plugin {
        requires: Some("nfc"),
        entitlements: &[("com.apple.developer.nfc.readersession.formats", &["TAG"])],
        ..alpha(
            "nfc",
            "tauri-plugin-nfc",
            "2.4.2",
            "tauri_plugin_nfc::init()",
            &["nfc:default", "nfc:allow-write"],
            PHONES,
        )
    },
    Plugin {
        requires: Some("notifications"),
        ..plugin(
            "notification",
            "tauri-plugin-notification",
            "2.8.1",
            "tauri_plugin_notification::init()",
            &["notification:default"],
            "@tauri-apps/plugin-notification",
            EVERYWHERE,
        )
    },
    // tauri-apps has no push plugin; this one handles FCM on Android and APNs on iOS, and is
    // confirmed on real devices by other Tauri apps. Test a new version on an iPhone and an Android
    // phone before the pin moves. Pages use `native.push`.
    Plugin {
        requires: Some("notifications"),
        maintainer: Maintainer::Community("Choochmeque"),
        stage: Stage::Alpha,
        license: "MIT",
        features: &["push-notifications"],
        ..plugin(
            "push-notifications",
            "tauri-plugin-notifications",
            "=0.4.6",
            "tauri_plugin_notifications::init()",
            &["notifications:default"],
            "@lairport/core",
            PHONES,
        )
    },
    paid(
        "oauth",
        "lairport-oauth",
        "lairport_oauth::init()",
        &["lairport-oauth:default"],
        &["sharedpref:lairport_oauth.xml"],
    ),
    Plugin {
        stage: Stage::Beta,
        required_reasons: SQLITE_REASONS,
        ios_backup_excludes: &["lairport-outbox"],
        ..paid(
            "offline",
            "lairport-offline",
            "lairport_offline::init()",
            &["lairport-offline:default"],
            &["root:lairport-outbox"],
        )
    },
    // Pages open links. `opener:default` would also let them show any file in the file manager.
    plugin(
        "opener",
        "tauri-plugin-opener",
        "2.7.3",
        "tauri_plugin_opener::init()",
        &["opener:allow-open-url", "opener:allow-default-urls"],
        "@tauri-apps/plugin-opener",
        EVERYWHERE,
    ),
    plugin(
        "os",
        "tauri-plugin-os",
        "2.4",
        "tauri_plugin_os::init()",
        &["os:default"],
        "@tauri-apps/plugin-os",
        EVERYWHERE,
    ),
    // It keeps the scope of `fs`, so it has to come after it. Pages call nothing.
    Plugin {
        npm: "",
        ..alpha(
            "persisted-scope",
            "tauri-plugin-persisted-scope",
            "2.5",
            "tauri_plugin_persisted_scope::init()",
            &[],
            DESKTOPS,
        )
    },
    // Pages use `native.window`.
    alpha(
        "positioner",
        "tauri-plugin-positioner",
        "2.4",
        "tauri_plugin_positioner::init()",
        &["positioner:allow-move-window"],
        DESKTOPS,
    ),
    // The lock asks for Face ID, which needs NSFaceIDUsageDescription.
    Plugin {
        requires: Some("biometrics"),
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "privacy-screen",
            "lairport-privacy-screen",
            "lairport_privacy_screen::init()",
            &["lairport-privacy-screen:default"],
            &[],
        )
    },
    // Pages use `native.process`.
    alpha("process", "tauri-plugin-process", "2.4", "tauri_plugin_process::init()", &["process:default"], DESKTOPS),
    // Pages use `native.review`.
    free("review", "lairport-review", "=0.2.0-alpha.1", "lairport_review::init()", &["lairport-review:default"]),
    Plugin {
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "secure-storage",
            "lairport-secure-storage",
            "lairport_secure_storage::init()",
            &["lairport-secure-storage:default"],
            &["sharedpref:lairport_secure_storage.xml"],
        )
    },
    // Pages use `native.share`.
    free("share", "lairport-share", "=0.2.0-alpha.1", "lairport_share::init()", &["lairport-share:default"]),
    // Pages use `native.shell`. On phones the plugin has only `open`, which `opener` replaces.
    Plugin {
        scopes: &[("shell:allow-execute", Scope::Commands)],
        guard: Some("guards::shell"),
        ..alpha("shell", "tauri-plugin-shell", "2.6", "tauri_plugin_shell::init()", &["shell:allow-execute"], DESKTOPS)
    },
    // Pages use `native.sql`. The drivers for MySQL and Postgres would put a password in the page.
    Plugin {
        features: &["sqlite"],
        required_reasons: SQLITE_REASONS,
        guard: Some("guards::sql"),
        ..alpha(
            "sql",
            "tauri-plugin-sql",
            "2.7",
            "tauri_plugin_sql::Builder::new().build()",
            &["sql:default", "sql:allow-execute"],
            EVERYWHERE,
        )
    },
    Plugin {
        stage: Stage::Beta,
        required_reasons: SQLITE_REASONS,
        ..paid("sqlite", "lairport-sqlite", "lairport_sqlite::init()", &["lairport-sqlite:default"], &[])
    },
    Plugin {
        guard: Some("app_files::store"),
        ..plugin(
            "store",
            "tauri-plugin-store",
            "2.5.1",
            "tauri_plugin_store::Builder::default().build()",
            &["store:default"],
            "@tauri-apps/plugin-store",
            EVERYWHERE,
        )
    },
    // Pages use `native.vault`.
    Plugin {
        guard: Some("guards::stronghold"),
        ..alpha(
            "stronghold",
            "tauri-plugin-stronghold",
            "2.4",
            "tauri_plugin_stronghold::Builder::new(vaults::key).build()",
            &[
                "stronghold:allow-initialize",
                "stronghold:allow-load-client",
                "stronghold:allow-create-client",
                "stronghold:allow-get-store-record",
                "stronghold:allow-save-store-record",
                "stronghold:allow-remove-store-record",
                "stronghold:allow-save",
            ],
            EVERYWHERE,
        )
    },
    // Tauri's upload plugin, which also downloads. Sites with an `@lairport/core` from before 0.14 call it.
    Plugin {
        stage: Stage::Alpha,
        guard: Some("app_files::transfer"),
        ..plugin(
            "transfer",
            "tauri-plugin-upload",
            "2.5",
            "tauri_plugin_upload::init()",
            &["upload:default"],
            "@lairport/core",
            EVERYWHERE,
        )
    },
    // Pages use `native.files`. Its rules limit the files it opens, so it needs no guard.
    Plugin {
        maintainer: Maintainer::Lairport,
        // The app can download them again, and a large one would fill the user's backup.
        backup_excludes: &["external:Documents/"],
        ..alpha(
            "transfer",
            "lairport-transfer",
            "=0.1.0-alpha.1",
            "lairport_transfer::with_rules(app_files::rules())",
            &["lairport-transfer:default"],
            EVERYWHERE,
        )
    },
    // Pages use `native.updates`.
    Plugin {
        guard: Some("guards::updater"),
        ..alpha(
            "updater",
            "tauri-plugin-updater",
            "2.14",
            "tauri_plugin_updater::Builder::new().build()",
            &["updater:allow-check", "updater:allow-download-and-install"],
            DESKTOPS,
        )
    },
    // Pages use `native.websocket`.
    Plugin {
        guard: Some("guards::websocket"),
        ..alpha(
            "websocket",
            "tauri-plugin-websocket",
            "2.5.1",
            "tauri_plugin_websocket::init()",
            &["websocket:default"],
            EVERYWHERE,
        )
    },
];

impl Plugins {
    fn is_enabled(&self, key: &str) -> bool {
        match key {
            "barcode-scanner" => self.barcode_scanner,
            "biometric" => self.biometric,
            "biometric-login" => self.biometric_login,
            "browser" => self.browser,
            "camera" => self.camera,
            "clipboard-manager" => self.clipboard_manager,
            "deep-link" => self.deep_link,
            "device" => self.device,
            "dialog" => self.dialog,
            "geolocation" => self.geolocation,
            "haptics" => self.haptics,
            "keyboard" => self.keyboard,
            "media" => self.media,
            "microphone" => self.microphone,
            "notification" => self.notification,
            "push-notifications" => self.push_notifications,
            "oauth" => self.oauth,
            "offline" => self.offline,
            "opener" => self.opener,
            "os" => self.os,
            "privacy-screen" => self.privacy_screen,
            "review" => self.review,
            "store" => self.store,
            "secure-storage" => self.secure_storage,
            "share" => self.share,
            "sqlite" => self.sqlite,
            "transfer" => self.transfer,
            "autostart" => self.autostart,
            "cli" => self.cli,
            "fs" => self.fs,
            "global-shortcut" => self.global_shortcut,
            "http" => self.http,
            "log" => self.log,
            "nfc" => self.nfc,
            "persisted-scope" => self.persisted_scope,
            "positioner" => self.positioner,
            "process" => self.process,
            "shell" => self.shell,
            "sql" => self.sql,
            "stronghold" => self.stronghold,
            "updater" => self.updater,
            "websocket" => self.websocket,
            _ => false,
        }
    }
}

/// The plugins every app has, small enough to need no choice: `opener` opens links to other hosts
/// in the browser, and `os` and `dialog` back `native.os` and `native.dialog`.
pub const ALWAYS_ON: &[&str] = &["opener", "os", "dialog"];

/// The crates of the plugins that every desktop app also has. They have no key, and pages can't
/// call them.
pub const ALWAYS_ON_DESKTOP: &[&str] = &["tauri-plugin-single-instance", "tauri-plugin-window-state"];

/// Lairport's own plugins that were in 0.13, under another name.
const RENAMED: &[&str] = &[
    "biometric-login",
    "browser",
    "camera",
    "device",
    "keyboard",
    "media",
    "microphone",
    "oauth",
    "offline",
    "privacy-screen",
    "review",
    "secure-storage",
    "share",
    "sqlite",
];

impl Config {
    /// The plugins the app installs: those set in `[plugins]`, plus `deep-link` when
    /// `[deep_links]` is set, and those in [`ALWAYS_ON`].
    pub fn enabled_plugins(&self) -> Vec<&'static Plugin> {
        PLUGINS
            .iter()
            .filter(|plugin| {
                self.plugins.is_enabled(plugin.key)
                    || (plugin.key == "deep-link" && !self.deep_links.is_empty())
                    || ALWAYS_ON.contains(&plugin.key)
            })
            .collect()
    }

    /// The keys of the plugins that Tauri knew by their key before 0.14, and knows as
    /// `lairport-<key>` since.
    pub(crate) fn renamed_plugins(&self) -> Vec<&'static str> {
        self.enabled_plugins().iter().map(|plugin| plugin.key).filter(|key| RENAMED.contains(key)).collect()
    }

    /// The systems this app installs `plugin` on. The push plugin also shows local notifications on
    /// phones, and shares the `notification` plugin's Android namespace, so with push on,
    /// `notification` is left to the desktop app.
    pub fn platforms_of(&self, plugin: &Plugin) -> &'static [Os] {
        if plugin.key == "notification" && self.plugins.is_enabled("push-notifications") {
            return DESKTOPS;
        }
        plugin.platforms
    }

    /// The plugins under `[plugins.custom]` that `os` has, with their names.
    pub fn custom_plugins_on(&self, os: Os) -> Vec<(&str, &CustomPlugin)> {
        self.custom_plugins().filter(|(_, plugin)| plugin.platforms.contains(&os)).collect()
    }

    pub(crate) fn custom_plugins(&self) -> impl Iterator<Item = (&str, &CustomPlugin)> {
        self.plugins.custom.iter().map(|(name, plugin)| (name.as_str(), plugin))
    }

    /// The keys of the plugins the app has on `platform`, such as `ios` or `linux`, and the names of
    /// its custom ones, as it reports them to its pages.
    pub fn installed_plugins(&self, platform: &str) -> Vec<&str> {
        let mut keys: Vec<&str> = self
            .enabled_plugins()
            .into_iter()
            .filter(|plugin| self.platforms_of(plugin).iter().any(|os| os.name() == platform))
            .map(|plugin| plugin.key)
            .chain(
                self.custom_plugins()
                    .filter(|(_, plugin)| plugin.platforms.iter().any(|os| os.name() == platform))
                    .map(|(name, _)| name),
            )
            .collect();
        keys.dedup();
        keys
    }

    /// Whether the `[permissions]` key is set.
    pub(crate) fn has_permission(&self, key: &str) -> bool {
        let p = &self.permissions;
        match key {
            "camera" => p.camera.is_some(),
            "microphone" => p.microphone.is_some(),
            "photos" => p.photos.is_some(),
            "save_photos" => p.save_photos.is_some(),
            "location" => p.location.is_some(),
            "contacts" => p.contacts.is_some(),
            "biometrics" => p.biometrics.is_some(),
            "nfc" => p.nfc.is_some(),
            "notifications" => p.notifications,
            _ => false,
        }
    }
}

/// The plugin reference in `docs/reference/plugins.md`: a Markdown table with a row for each key of
/// `[plugins]`, from [`PLUGINS`] and the descriptions in the JSON Schema.
pub fn plugins_reference() -> String {
    let schema = json_schema();
    let descriptions = &schema["$defs"]["Plugins"]["properties"];
    let mut page = String::from(
        "<!-- Generated from the plugin registry in crates/config/src/plugins.rs. Do not edit. -->\n\n\
         # Plugins\n\n\
         Set a plugin's key to `true` under `[plugins]` in `lairport.toml` to add it to your app.\n\n\
         | Key | Provides | Maintained by | Stage | License | Platforms |\n\
         | --- | --- | --- | --- | --- | --- |\n",
    );
    // `transfer` has two crates, and one row.
    for crates in PLUGINS.chunk_by(|one, next| one.key == next.key) {
        let plugin = &crates[0];
        let description = descriptions[plugin.key]["description"].as_str().unwrap_or_default();
        let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
        // The stage has its own column.
        let provides = description.trim_end_matches(" Alpha.");
        let maintainers: Vec<String> = crates.iter().map(|plugin| plugin.maintainer.title()).collect();
        let platforms: Vec<&str> =
            EVERYWHERE.iter().filter(|os| plugin.platforms.contains(os)).map(|os| os.title()).collect();
        page.push_str(&format!(
            "| `{}` | {provides} | {} | {:?} | {} | {} |\n",
            plugin.key,
            maintainers.join(" and "),
            plugin.stage,
            plugin.license,
            platforms.join(", "),
        ));
    }
    page
}

impl CustomPlugin {
    /// The name of the plugin's crate in `Cargo.toml`: `crate`, or `tauri-plugin-<name>`. `None`
    /// when the entry has no `version`, `path` or `git` to get a crate from.
    pub fn package(&self, name: &str) -> Option<String> {
        self.has_source().then(|| self.crate_name.clone().unwrap_or_else(|| format!("tauri-plugin-{name}")))
    }

    /// The Rust expression that builds the plugin: `init`, or the crate's own `init()`. `None` when
    /// the entry only adds permissions or settings.
    pub fn init_code(&self, name: &str) -> Option<String> {
        let init = self.init.as_ref().map(|init| init.trim().to_owned());
        init.or_else(|| Some(format!("{}::init()", self.package(name)?.replace('-', "_"))))
    }

    /// The name whose settings the plugin reads: the entry's own, except when Lairport's plugin has
    /// it as its key, so that no entry can. Then the crate says it, such as `tauri-plugin-camera`.
    pub(crate) fn tauri_name<'a>(&self, name: &'a str) -> &'a str {
        let own = self.crate_name.as_ref().map(|own| own.replace('_', "-"));
        let own = own.as_deref().and_then(|own| own.strip_prefix("tauri-plugin-"));
        PLUGINS.iter().find(|known| Some(known.key) == own).map_or(name, |known| known.key)
    }

    fn has_source(&self) -> bool {
        self.version.is_some() || self.path.is_some() || self.git.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cfg_names_whole_families_and_single_systems() {
        let cfg = |platforms: &[Os]| cfg_attribute(platforms).unwrap_or_default();
        assert_eq!(cfg(EVERYWHERE), "");
        assert_eq!(cfg(PHONES), "#[cfg(mobile)]");
        assert_eq!(cfg(DESKTOPS), "#[cfg(desktop)]");
        assert_eq!(cfg(&[Os::Ios]), r#"#[cfg(target_os = "ios")]"#);
        assert_eq!(cfg(&[Os::Ios, Os::Android, Os::Macos]), r#"#[cfg(any(mobile, target_os = "macos"))]"#);
        assert_eq!(cfg(&[Os::Android, Os::Windows]), r#"#[cfg(any(target_os = "android", target_os = "windows"))]"#);
    }
}
