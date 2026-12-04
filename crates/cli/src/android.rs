//! Finding the Android SDK and NDK the way the Tauri CLI does, so `doctor` passes exactly when
//! `cargo tauri android` will work.

use std::path::{Path, PathBuf};

/// Where the SDK is, and whether `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) says so.
pub struct Sdk {
    pub path: PathBuf,
    pub from_env: bool,
}

/// The SDK from `ANDROID_HOME` or `ANDROID_SDK_ROOT`, else Android Studio's default location,
/// such as `~/Android/Sdk` on Linux.
pub fn sdk() -> Option<Sdk> {
    let from_env = std::env::var_os("ANDROID_HOME").or_else(|| std::env::var_os("ANDROID_SDK_ROOT")).map(PathBuf::from);
    match from_env {
        Some(path) if path.is_dir() => Some(Sdk { path, from_env: true }),
        _ => default_sdk().filter(|path| path.is_dir()).map(|path| Sdk { path, from_env: false }),
    }
}

/// Android Studio's default SDK location on this platform.
pub fn default_sdk() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Android/Sdk"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") { home.join("Library/Android/sdk") } else { home.join("Android/Sdk") })
}

/// The NDK from `NDK_HOME`, else the newest one installed in the SDK.
pub fn ndk(sdk: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NDK_HOME").map(PathBuf::from) {
        return path.is_dir().then_some(path);
    }
    let mut installed: Vec<PathBuf> =
        std::fs::read_dir(sdk?.join("ndk")).ok()?.flatten().map(|entry| entry.path()).collect();
    installed.sort();
    installed.pop()
}

/// The SDK's `adb`, which matches its platform tools, else the one on `PATH`.
pub fn adb(sdk: Option<&Path>) -> PathBuf {
    let bundled = sdk.map(|sdk| sdk.join("platform-tools").join(if cfg!(windows) { "adb.exe" } else { "adb" }));
    bundled.filter(|path| path.is_file()).unwrap_or_else(|| PathBuf::from("adb"))
}

/// The command that installs the NDK version Tauri installs, with the SDK's own command-line tools.
pub fn install_ndk_command(sdk: &Path) -> String {
    format!("{} \"ndk;29.0.13846066\"", sdk.join("cmdline-tools/latest/bin/sdkmanager").display())
}
