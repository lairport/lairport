//! The `lairport.toml` schema for lairport: its types, validation with errors that point
//! at the offending line, the JSON Schema, and the native files generated from it.
//!
//! ```
//! let config = lairport_config::Config::parse(
//!     r#"
//!     [app]
//!     name = "Acme"
//!     id = "com.acme.app"
//!
//!     [server]
//!     url = "https://acme.com"
//!     "#,
//!     "lairport.toml",
//! )
//! .unwrap();
//! assert_eq!(config.app.version, "1.0.0");
//! ```

// The rules of the app's own files plugin, which `generate` copies into every app. They are compiled
// here only for their tests, and formatted as in the app.
#[cfg(test)]
#[rustfmt::skip]
mod app_files;
mod diagnostic;
mod generate;
mod icons;
mod parse;
mod plugins;
mod properties;
mod schema;
mod screens;
mod validate;

pub use diagnostic::{ConfigError, Issue};
pub use generate::{
    ANDROID_GOOGLE_SERVICES, ANDROID_GRADLE, ANDROID_GRADLE_PROPERTIES, ANDROID_MANIFEST, ANDROID_NOTIFICATION_ICON,
    ANDROID_ROOT_GRADLE, ANDROID_SIGNING_ENV, ANDROID_STRINGS, GeneratedFile, MAIN_WINDOW, OFFLINE_PAGE_PATH,
};
pub use plugins::{ALWAYS_ON, DESKTOPS, EVERYWHERE, Maintainer, Os, PHONES, PLUGINS, Plugin, Stage};
pub use properties::parse_properties;
pub use schema::*;
pub use screens::{ANDROID_SCREENS_DIR, IOS_SCREENS_DIR};
pub use validate::app_id_problem;

/// The name of the config file at the project root.
pub const FILE_NAME: &str = "lairport.toml";

/// The config file's name before 0.5. Only `lairport upgrade` reads it, to rename it.
pub const LEGACY_FILE_NAME: &str = "mobile.toml";

/// The default `app.icon`.
pub const DEFAULT_ICON: &str = "resources/native/icon.png";

/// The JSON Schema of `lairport.toml`, for editor completion through Taplo or Even Better TOML.
pub fn json_schema() -> serde_json::Value {
    schemars::schema_for!(Config).to_value()
}
