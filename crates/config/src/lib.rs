//! The `mobile.toml` schema for laravel-rust-mobile: its types, validation with errors that point
//! at the offending line, the JSON Schema, and the native files generated from it.
//!
//! ```
//! let config = laravel_mobile_config::MobileConfig::parse(
//!     r#"
//!     [app]
//!     name = "Acme"
//!     id = "com.acme.app"
//!
//!     [server]
//!     url = "https://acme.com"
//!     "#,
//!     "mobile.toml",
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
    ANDROID_GOOGLE_SERVICES, ANDROID_GRADLE, ANDROID_MANIFEST, ANDROID_NOTIFICATION_ICON, ANDROID_ROOT_GRADLE,
    ANDROID_SIGNING_ENV, ANDROID_STRINGS, GeneratedFile, MAIN_WINDOW, OFFLINE_PAGE_PATH,
};
pub use plugins::{PLUGINS, Plugin};
pub use properties::parse_properties;
pub use schema::*;

/// The name of the config file at the project root.
pub const FILE_NAME: &str = "mobile.toml";

/// The JSON Schema of `mobile.toml`, for editor completion through Taplo or Even Better TOML.
pub fn json_schema() -> serde_json::Value {
    schemars::schema_for!(MobileConfig).to_value()
}
