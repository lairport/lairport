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

mod diagnostic;
mod generate;
mod icons;
mod parse;
mod plugins;
mod properties;
mod schema;
mod validate;

pub use diagnostic::{ConfigError, Issue};
pub use generate::{
    ANDROID_GOOGLE_SERVICES, ANDROID_GRADLE, ANDROID_GRADLE_PROPERTIES, ANDROID_MANIFEST, ANDROID_NOTIFICATION_ICON,
    ANDROID_ROOT_GRADLE, ANDROID_SIGNING_ENV, ANDROID_STRINGS, GeneratedFile, MAIN_WINDOW, OFFLINE_PAGE_PATH,
};
pub use plugins::{ALWAYS_ON, PLUGINS, Plugin};
pub use properties::parse_properties;
pub use schema::*;

/// The name of the config file at the project root.
pub const FILE_NAME: &str = "lairport.toml";

/// The config file's name before 0.5. Still read, with a warning to run `lairport upgrade`,
/// when an app has no `lairport.toml`.
pub const LEGACY_FILE_NAME: &str = "mobile.toml";

/// The default `app.icon`.
pub const DEFAULT_ICON: &str = "resources/native/icon.png";

#[deprecated(since = "0.4.0", note = "renamed to `lairport_config::Config`")]
pub type MobileConfig = Config;

/// The JSON Schema of `lairport.toml`, for editor completion through Taplo or Even Better TOML.
pub fn json_schema() -> serde_json::Value {
    schemars::schema_for!(Config).to_value()
}
