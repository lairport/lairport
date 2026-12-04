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

/// A phone or emulator connected over adb and ready to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The adb serial, such as `ZY22J64W7V` or `emulator-5554`.
    pub serial: String,
    /// The name Tauri knows it by: a phone's model or an emulator's AVD name. Tauri matches
    /// `--device` against this and opens Android Studio when nothing matches, so a serial copied
    /// from `adb devices` must be translated.
    pub name: String,
}

/// The SDK's adb, or the one on `PATH`.
pub fn adb_path() -> PathBuf {
    adb(sdk().as_ref().map(|sdk| sdk.path.as_path()))
}

/// Every device `adb devices` lists as ready, or none when adb is missing.
pub fn devices() -> Vec<Device> {
    let adb = adb_path();
    let run = |args: &[&str]| {
        let output = std::process::Command::new(&adb).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let Some(list) = run(&["devices"]) else { return Vec::new() };
    list.lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let serial = words.next()?;
            (words.next() == Some("device")).then_some(serial)
        })
        .map(|serial| {
            let name = if serial.starts_with("emulator-") {
                run(&["-s", serial, "emu", "avd", "name"])
            } else {
                run(&["-s", serial, "shell", "getprop", "ro.product.model"])
            };
            let name = name.as_deref().and_then(|name| name.lines().next()).map(str::trim).unwrap_or_default();
            Device {
                serial: serial.to_owned(),
                name: if name.is_empty() { serial.to_owned() } else { name.to_owned() },
            }
        })
        .collect()
}

/// The build of `app_id` installed on a device.
#[derive(Debug, PartialEq, Eq)]
pub struct Installed {
    pub version_code: u64,
    /// Debug builds are debuggable and signed with the debug key; release builds are neither, so
    /// a dev build cannot replace one.
    pub debuggable: bool,
}

/// What `app_id` the device has installed, if anything.
pub fn installed(serial: &str, app_id: &str) -> Option<Installed> {
    let output = std::process::Command::new(adb_path())
        .args(["-s", serial, "shell", "dumpsys", "package", app_id])
        .output()
        .ok()?;
    parse_installed(&String::from_utf8_lossy(&output.stdout), app_id)
}

fn parse_installed(dumpsys: &str, app_id: &str) -> Option<Installed> {
    let package = dumpsys.split(&format!("Package [{app_id}]")).nth(1)?;
    let version_code =
        package.split("versionCode=").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let flags = package.split("pkgFlags=[").nth(1)?.split(']').next()?;
    Some(Installed { version_code, debuggable: flags.split_whitespace().any(|flag| flag == "DEBUGGABLE") })
}

/// The device `dev android` should use: the one `--device` names by serial or name, or the only
/// one connected.
pub fn pick(devices: &[Device], wanted: Option<&str>) -> Option<Device> {
    match wanted {
        Some(wanted) => devices.iter().find(|d| d.serial == wanted || d.name == wanted).cloned(),
        None if devices.len() == 1 => devices.first().cloned(),
        None => None,
    }
}

/// Where emulators are found and how many there are.
pub struct Avds {
    pub dir: PathBuf,
    pub count: usize,
    /// Emulators that exist under `$XDG_CONFIG_HOME/.android/avd` but are invisible to the
    /// emulator and Tauri, which look in `ANDROID_AVD_HOME`, `ANDROID_USER_HOME/avd`, or
    /// `~/.android/avd`. `avdmanager` writes there when `XDG_CONFIG_HOME` is set.
    pub hidden: Option<(PathBuf, usize)>,
}

/// The emulators the Android emulator, and so `tauri android dev`, will list.
pub fn avds() -> Option<Avds> {
    let count = |dir: &Path| {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries.flatten().filter(|entry| entry.path().extension().is_some_and(|ext| ext == "ini")).count()
            })
            .unwrap_or(0)
    };
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let dir = std::env::var_os("ANDROID_AVD_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("ANDROID_USER_HOME").map(|dir| PathBuf::from(dir).join("avd")))
        .unwrap_or_else(|| home.join(".android/avd"));
    let hidden = std::env::var_os("XDG_CONFIG_HOME")
        .map(|xdg| PathBuf::from(xdg).join(".android/avd"))
        .filter(|xdg| *xdg != dir)
        .map(|xdg| {
            let n = count(&xdg);
            (xdg, n)
        })
        .filter(|(_, n)| *n > 0);
    Some(Avds { count: count(&dir), dir, hidden })
}

#[cfg(test)]
mod tests {
    use super::{Installed, parse_installed};

    #[test]
    fn reads_the_installed_build_from_dumpsys() {
        let dumpsys = "Activity Resolver Table:\n  Non-Data Actions:\nPackages:\n  Package [com.example.acme] (5f3c2a1):\n    versionCode=50 minSdk=24 targetSdk=36\n    versionName=1.0.0\n    flags=[ HAS_CODE ALLOW_CLEAR_USER_DATA ALLOW_BACKUP ]\n    pkgFlags=[ HAS_CODE ALLOW_CLEAR_USER_DATA ALLOW_BACKUP ]\n";
        assert_eq!(
            parse_installed(dumpsys, "com.example.acme"),
            Some(Installed { version_code: 50, debuggable: false })
        );
        let debug = dumpsys.replace("pkgFlags=[ HAS_CODE", "pkgFlags=[ DEBUGGABLE HAS_CODE").replace("=50", "=1");
        assert_eq!(parse_installed(&debug, "com.example.acme"), Some(Installed { version_code: 1, debuggable: true }));
        assert_eq!(parse_installed(dumpsys, "com.example.other"), None);
        assert_eq!(parse_installed("Unable to find package: com.example.acme\n", "com.example.acme"), None);
    }
}
