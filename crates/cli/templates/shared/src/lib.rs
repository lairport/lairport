//! Rust shared by your server and your native app, so both describe the same thing the same way.
//! To use it from the server, add `shared = { path = "crates/shared" }` under `[dependencies]` in
//! the root `Cargo.toml`; from the app, `shared = { path = "../../crates/shared" }` in
//! `apps/native/Cargo.toml`. Then `use shared::...`. It also compiles for iOS and Android, so keep
//! server-only crates such as `laravel-rust` out of it.
//!
//! An installed app keeps the copy it was built with, so add new fields as `Option`.
//!
//! Put something here once two places need it, such as a label the server sends to every page:
//!
//! ```
//! pub fn severity_label(severity: u8) -> &'static str {
//!     match severity {
//!         0..=3 => "Mild",
//!         4..=6 => "Moderate",
//!         _ => "Severe",
//!     }
//! }
//! ```
