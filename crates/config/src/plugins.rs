use crate::{Config, Plugins};

/// An official Tauri plugin that `lairport.toml` can enable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plugin {
    /// The key in `[plugins]`, such as `barcode-scanner`.
    pub key: &'static str,
    /// The crate, such as `tauri-plugin-barcode-scanner`.
    pub crate_name: &'static str,
    /// The Rust expression that builds the plugin.
    pub init: &'static str,
    /// The permissions granted in the capability file. A plugin's `:default` set is used only when
    /// it grants something; haptics and geolocation ship none, and clipboard-manager's is empty, so
    /// those list their commands one by one (checked against tauri-apps/plugins-workspace v2).
    pub permissions: &'static [&'static str],
    /// The npm package of the plugin's JavaScript API.
    pub npm: &'static str,
    /// The `[permissions]` key the plugin needs, if any.
    pub requires: Option<&'static str>,
    /// Whether the plugin also runs in the desktop app. Phone-only plugins, such as haptics, are
    /// left out of desktop builds, and `@lairport/core` does nothing there instead.
    pub desktop: bool,
    /// The Cargo registry the crate comes from, which the app's `.cargo/config.toml` defines.
    /// `None` is crates.io. Paid plugins come from the `lairport` registry.
    pub registry: Option<&'static str>,
    /// Paths in the app's private storage, as `domain:path`, that Android backups leave out
    /// because they only decrypt on this device, such as `sharedpref:secrets.xml`.
    pub backup_excludes: &'static [&'static str],
    /// The crate's version requirement, `2` for the official plugins.
    pub version: &'static str,
    /// The crate's Cargo features `sync` turns on.
    pub features: &'static [&'static str],
    /// The APIs Apple asks a reason for that the plugin uses on iOS, as a category and a reason,
    /// such as `("DiskSpace", "E174.1")`. The app's privacy manifest declares them, because the
    /// plugins link statically and cannot carry a manifest of their own.
    pub required_reasons: &'static [(&'static str, &'static str)],
    /// The check in the generated `src/plugins.rs` that every call from a page passes first, for a
    /// plugin whose own permissions don't limit the paths or servers a page can name.
    pub guard: Option<&'static str>,
}

/// SQLite asks for the type of the file system of every file it opens, through `fstatfs`.
const SQLITE_REASONS: &[(&str, &str)] = &[("DiskSpace", "E174.1")];
const USER_DEFAULTS_REASONS: &[(&str, &str)] = &[("UserDefaults", "CA92.1")];

const fn plugin(
    key: &'static str,
    crate_name: &'static str,
    init: &'static str,
    permissions: &'static [&'static str],
    npm: &'static str,
    requires: Option<&'static str>,
    desktop: bool,
) -> Plugin {
    Plugin {
        key,
        crate_name,
        init,
        permissions,
        npm,
        requires,
        desktop,
        registry: None,
        backup_excludes: &[],
        version: "2",
        features: &[],
        required_reasons: &[],
        guard: None,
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
        registry: Some(PAID_REGISTRY),
        backup_excludes,
        ..plugin(key, crate_name, init, permissions, "@lairport/core", None, false)
    }
}

/// Every plugin, in `[plugins]` key order.
pub const PLUGINS: &[Plugin] = &[
    plugin(
        "barcode-scanner",
        "tauri-plugin-barcode-scanner",
        "tauri_plugin_barcode_scanner::init()",
        &["barcode-scanner:default"],
        "@tauri-apps/plugin-barcode-scanner",
        Some("camera"),
        false,
    ),
    plugin(
        "biometric",
        "tauri-plugin-biometric",
        "tauri_plugin_biometric::init()",
        &["biometric:default"],
        "@tauri-apps/plugin-biometric",
        Some("biometrics"),
        false,
    ),
    Plugin {
        requires: Some("biometrics"),
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "biometric-login",
            "lairport-biometric-login",
            "lairport_biometric_login::init()",
            &["biometric-login:default"],
            &["sharedpref:lairport_biometric_login.xml"],
        )
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.browser`.
    Plugin {
        version: "0.1.0-alpha.2",
        ..plugin(
            "browser",
            "lairport-browser",
            "lairport_browser::init()",
            &["browser:default"],
            "@lairport/core",
            None,
            false,
        )
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.camera` and `native.gallery`.
    // Picking needs no permission, so `[permissions] camera` is checked when a photo is taken, and
    // `save_photos` when one is saved on iOS.
    Plugin {
        version: "0.1.0-alpha.3",
        ..plugin(
            "camera",
            "lairport-camera",
            "lairport_camera::init()",
            &["camera:default"],
            "@lairport/core",
            None,
            false,
        )
    },
    plugin(
        "clipboard-manager",
        "tauri-plugin-clipboard-manager",
        "tauri_plugin_clipboard_manager::init()",
        &["clipboard-manager:allow-read-text", "clipboard-manager:allow-write-text"],
        "@tauri-apps/plugin-clipboard-manager",
        None,
        true,
    ),
    plugin(
        "deep-link",
        "tauri-plugin-deep-link",
        "tauri_plugin_deep_link::init()",
        &["deep-link:default"],
        "@tauri-apps/plugin-deep-link",
        None,
        true,
    ),
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.device`.
    Plugin {
        version: "0.1.0-alpha.1",
        ..plugin(
            "device",
            "lairport-device",
            "lairport_device::init()",
            &["device:default"],
            "@lairport/core",
            None,
            false,
        )
    },
    plugin(
        "dialog",
        "tauri-plugin-dialog",
        "tauri_plugin_dialog::init()",
        &["dialog:default"],
        "@tauri-apps/plugin-dialog",
        None,
        true,
    ),
    plugin(
        "geolocation",
        "tauri-plugin-geolocation",
        "tauri_plugin_geolocation::init()",
        &[
            "geolocation:allow-check-permissions",
            "geolocation:allow-request-permissions",
            "geolocation:allow-get-current-position",
            "geolocation:allow-watch-position",
            "geolocation:allow-clear-watch",
        ],
        "@tauri-apps/plugin-geolocation",
        Some("location"),
        false,
    ),
    plugin(
        "haptics",
        "tauri-plugin-haptics",
        "tauri_plugin_haptics::init()",
        &[
            "haptics:allow-impact-feedback",
            "haptics:allow-notification-feedback",
            "haptics:allow-selection-feedback",
            "haptics:allow-vibrate",
        ],
        "@tauri-apps/plugin-haptics",
        None,
        false,
    ),
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.keyboard`.
    Plugin {
        version: "0.1.0-alpha.2",
        ..plugin(
            "keyboard",
            "lairport-keyboard",
            "lairport_keyboard::init()",
            &["keyboard:default"],
            "@lairport/core",
            None,
            false,
        )
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.media`. iOS keeps it playing in
    // the background through `UIBackgroundModes`, which `info_plist` adds.
    Plugin {
        version: "0.1.0-alpha.1",
        ..plugin("media", "lairport-media", "lairport_media::init()", &["media:default"], "@lairport/core", None, false)
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.microphone`. Every command
    // records, so `[permissions] microphone` is required up front.
    Plugin {
        version: "0.1.0-alpha.1",
        ..plugin(
            "microphone",
            "lairport-microphone",
            "lairport_microphone::init()",
            &["microphone:default"],
            "@lairport/core",
            Some("microphone"),
            false,
        )
    },
    plugin(
        "notification",
        "tauri-plugin-notification",
        "tauri_plugin_notification::init()",
        &["notification:default"],
        "@tauri-apps/plugin-notification",
        Some("notifications"),
        true,
    ),
    // tauri-apps has no push plugin; this one handles FCM on Android and APNs on iOS, and is
    // confirmed on real devices by other Tauri apps. Pages use `native.push`.
    Plugin {
        version: "0.4.6",
        features: &["push-notifications"],
        ..plugin(
            "push-notifications",
            "tauri-plugin-notifications",
            "tauri_plugin_notifications::init()",
            &["notifications:default"],
            "@lairport/core",
            Some("notifications"),
            false,
        )
    },
    paid("oauth", "lairport-oauth", "lairport_oauth::init()", &["oauth:default"], &[]),
    Plugin {
        required_reasons: SQLITE_REASONS,
        ..paid(
            "offline",
            "lairport-offline",
            "lairport_offline::init()",
            &["offline:default"],
            &["root:lairport-outbox"],
        )
    },
    // Pages open links. `opener:default` would also let them show any file in the file manager.
    plugin(
        "opener",
        "tauri-plugin-opener",
        "tauri_plugin_opener::init()",
        &["opener:allow-open-url", "opener:allow-default-urls"],
        "@tauri-apps/plugin-opener",
        None,
        true,
    ),
    plugin("os", "tauri-plugin-os", "tauri_plugin_os::init()", &["os:default"], "@tauri-apps/plugin-os", None, true),
    // The lock asks for Face ID, which needs NSFaceIDUsageDescription.
    Plugin {
        requires: Some("biometrics"),
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "privacy-screen",
            "lairport-privacy-screen",
            "lairport_privacy_screen::init()",
            &["privacy-screen:default"],
            &[],
        )
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.review`.
    Plugin {
        version: "0.1.0-alpha.1",
        ..plugin(
            "review",
            "lairport-review",
            "lairport_review::init()",
            &["review:default"],
            "@lairport/core",
            None,
            false,
        )
    },
    Plugin {
        required_reasons: USER_DEFAULTS_REASONS,
        ..paid(
            "secure-storage",
            "lairport-secure-storage",
            "lairport_secure_storage::init()",
            &["secure-storage:default"],
            &["sharedpref:lairport_secure_storage.xml"],
        )
    },
    // Free, MIT or Apache-2.0, from crates.io. Pages use `native.share`.
    Plugin {
        version: "0.1.0-alpha.2",
        ..plugin("share", "lairport-share", "lairport_share::init()", &["share:default"], "@lairport/core", None, false)
    },
    Plugin {
        required_reasons: SQLITE_REASONS,
        ..paid("sqlite", "lairport-sqlite", "lairport_sqlite::init()", &["sqlite:default"], &[])
    },
    Plugin {
        guard: Some("app_files::store"),
        ..plugin(
            "store",
            "tauri-plugin-store",
            "tauri_plugin_store::Builder::default().build()",
            &["store:default"],
            "@tauri-apps/plugin-store",
            None,
            true,
        )
    },
    // Tauri's upload plugin, which also downloads. Pages use `native.files`.
    Plugin {
        guard: Some("app_files::transfer"),
        ..plugin(
            "transfer",
            "tauri-plugin-upload",
            "tauri_plugin_upload::init()",
            &["upload:default"],
            "@lairport/core",
            None,
            true,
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
            _ => false,
        }
    }
}

/// The plugins every app has, small enough to need no choice: `opener` opens links to other hosts
/// in the browser, and `os` and `dialog` back `native.os` and `native.dialog`.
pub const ALWAYS_ON: &[&str] = &["opener", "os", "dialog"];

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

    /// Whether `plugin` goes in the iOS and Android apps. The push plugin also shows local
    /// notifications there, and shares the `notification` plugin's Android namespace, so with
    /// push on, `notification` is left to the desktop app.
    pub fn on_phones(&self, plugin: &Plugin) -> bool {
        !(plugin.key == "notification" && self.plugins.is_enabled("push-notifications"))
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
            "notifications" => p.notifications,
            _ => false,
        }
    }
}
