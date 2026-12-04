//! Finding the Laravel Rust project and reading its files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use laravel_mobile_config::{FILE_NAME, MobileConfig};
use miette::{Result, miette};
use toml_edit::DocumentMut;

/// The directory of the Tauri shell, relative to the project root.
pub const MOBILE_DIR: &str = "apps/mobile";
/// The directory of the crate shared by the server and the app, relative to the project root.
pub const SHARED_DIR: &str = "crates/shared";

/// The command that sets `APP_KEY`, as Laravel Rust's own error message names it.
pub const KEY_GENERATE: &str = "cargo run -- key:generate";

/// Where a running `dev` writes its process ID, next to the build it holds.
const DEV_PID_DIR: &str = "target/mobile-build";

/// Removes the `dev` marker when dropped.
pub struct DevMarker(PathBuf);

impl Drop for DevMarker {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A Laravel Rust application: the directory whose `Cargo.toml` depends on `laravel-rust`.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    /// The `[package] name` in the root `Cargo.toml`.
    pub package_name: String,
}

impl Project {
    /// Finds the project that contains `cwd`, walking up past other crates such as `apps/mobile`.
    pub fn find(cwd: &Path) -> Result<Self> {
        for dir in cwd.ancestors() {
            let manifest = dir.join("Cargo.toml");
            let Ok(text) = std::fs::read_to_string(&manifest) else { continue };
            let Ok(doc) = text.parse::<DocumentMut>() else { continue };
            if depends_on_laravel(&doc) {
                let package_name = doc
                    .get("package")
                    .and_then(|package| package.get("name"))
                    .and_then(|name| name.as_str())
                    .unwrap_or("app")
                    .to_owned();
                return Ok(Self { root: dir.to_path_buf(), package_name });
            }
        }
        Err(miette!(
            code = "project::not_found",
            help = "run this inside a Laravel Rust app, or create one with `laravel new my-app --rust`",
            "{} is not inside a Laravel Rust project (no Cargo.toml that depends on `laravel-rust`)",
            cwd.display()
        ))
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    pub fn mobile_dir(&self) -> PathBuf {
        self.path(MOBILE_DIR)
    }

    /// Reads and validates `mobile.toml`.
    pub fn config(&self) -> Result<MobileConfig> {
        let source = self.config_source()?;
        Ok(MobileConfig::parse(&source, FILE_NAME)?)
    }

    pub fn config_source(&self) -> Result<String> {
        let path = self.path(FILE_NAME);
        std::fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                miette!(
                    code = "project::no_mobile_toml",
                    help = "run `laravel-mobile init` to add a mobile app to this project",
                    "{} has no {FILE_NAME}",
                    self.root.display()
                )
            } else {
                miette!("cannot read {}: {error}", path.display())
            }
        })
    }

    /// The variables in `.env`, or none when it does not exist.
    pub fn env(&self) -> HashMap<String, String> {
        dotenvy::from_path_iter(self.path(".env")).map(|vars| vars.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Whether the app has no encryption key, so every request fails until `key:generate` runs.
    pub fn app_key_missing(&self) -> bool {
        let set = |value: Option<&str>| value.is_some_and(|key| !key.trim().is_empty());
        !set(self.env().get("APP_KEY").map(String::as_str)) && !set(std::env::var("APP_KEY").ok().as_deref())
    }

    /// The names of the scripts in `package.json`.
    pub fn npm_scripts(&self) -> Vec<String> {
        self.npm_script_commands().into_iter().map(|(name, _)| name).collect()
    }

    /// The scripts in `package.json`, as name and command.
    pub fn npm_script_commands(&self) -> Vec<(String, String)> {
        std::fs::read_to_string(self.path("package.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|json| {
                let scripts = json.get("scripts")?.as_object()?;
                Some(
                    scripts
                        .iter()
                        .map(|(name, command)| (name.clone(), command.as_str().unwrap_or("").to_owned()))
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    /// Records that `dev` runs the native app until the guard drops. Tauri's dev loop holds Cargo's
    /// build lock the whole time, so a `build` alongside it would wait forever.
    pub fn mark_dev_running(&self, platform: &str) -> DevMarker {
        let path = self.path(&format!("{DEV_PID_DIR}/laravel-mobile-dev-{platform}.pid"));
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, std::process::id().to_string());
        DevMarker(path)
    }

    /// The process ID of a `dev` that runs the native app on this platform, if one is alive.
    pub fn running_dev(&self, platform: &str) -> Option<u32> {
        let file = self.path(&format!("{DEV_PID_DIR}/laravel-mobile-dev-{platform}.pid"));
        let pid: u32 = std::fs::read_to_string(file).ok()?.trim().parse().ok()?;
        #[cfg(unix)]
        // SAFETY: signal 0 only checks that the process exists.
        let alive = unsafe { libc::kill(pid as i32, 0) } == 0;
        #[cfg(not(unix))]
        let alive = true;
        alive.then_some(pid)
    }

    /// The features the root `Cargo.toml` turns on for `laravel-rust`.
    pub fn laravel_features(&self) -> Vec<String> {
        std::fs::read_to_string(self.path("Cargo.toml"))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|doc| {
                let features = doc.get("dependencies")?.get("laravel-rust")?.get("features")?.as_array()?;
                Some(features.iter().filter_map(|feature| feature.as_str().map(str::to_owned)).collect())
            })
            .unwrap_or_default()
    }

    /// The members of `[workspace]` in the root `Cargo.toml`.
    pub fn workspace_members(&self) -> Vec<String> {
        std::fs::read_to_string(self.path("Cargo.toml"))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|doc| {
                let members = doc.get("workspace")?.get("members")?.as_array()?;
                Some(members.iter().filter_map(|member| member.as_str().map(str::to_owned)).collect())
            })
            .unwrap_or_default()
    }
}

fn depends_on_laravel(doc: &DocumentMut) -> bool {
    let tables = [doc.get("dependencies"), doc.get("workspace").and_then(|workspace| workspace.get("dependencies"))];
    tables.into_iter().flatten().filter_map(|deps| deps.as_table_like()).any(|deps| {
        deps.iter().any(|(name, dep)| {
            name == "laravel-rust"
                || dep.as_table_like().and_then(|dep| dep.get("package")).and_then(|p| p.as_str())
                    == Some("laravel-rust")
        })
    })
}
