//! Finding the Android SDK and NDK the way the Tauri CLI does, so `doctor` passes exactly when
//! `cargo tauri android` will work.

use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError};
use std::time::Duration;

use crate::process::{QUERY_LIMIT, found_or_warn, output_within, shell_quote, stop};
use crate::signals::{self, Finally};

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
    let home = std::env::home_dir()?;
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

/// `JAVA_HOME`, the JDK Gradle uses when it is set.
pub fn java_home() -> Option<PathBuf> {
    std::env::var_os("JAVA_HOME").filter(|home| !home.is_empty()).map(PathBuf::from)
}

/// The `java` Gradle runs: `$JAVA_HOME/bin/java`, else the one on `PATH`.
pub fn java() -> PathBuf {
    jdk_program("java")
}

/// The JDK's `keytool`, from the same JDK as [`java`].
pub fn keytool() -> PathBuf {
    jdk_program("keytool")
}

fn jdk_program(name: &str) -> PathBuf {
    java_home()
        .map(|home| home.join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| name.into())
}

/// The command that installs the NDK version Tauri installs, with the SDK's own command-line tools.
pub fn install_ndk_command(sdk: &Path) -> String {
    format!("\"{}\" \"ndk;29.0.13846066\"", sdkmanager(sdk).display())
}

/// The SDK's command-line `sdkmanager`, a batch file on Windows.
pub fn sdkmanager(sdk: &Path) -> std::path::PathBuf {
    sdk.join("cmdline-tools/latest/bin").join(if cfg!(windows) { "sdkmanager.bat" } else { "sdkmanager" })
}

/// A phone or emulator connected over adb and ready to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The adb serial, such as `ZY22J64W7V` or `emulator-5554`.
    pub serial: String,
    /// A phone's model, such as `A069P`, or an emulator's AVD name.
    pub name: String,
}

/// The SDK's adb, or the one on `PATH`.
pub fn adb_path() -> PathBuf {
    adb(sdk().as_ref().map(|sdk| sdk.path.as_path()))
}

/// Runs adb and returns its output. A stuck adb server or phone never answers, so it gets a limit.
fn run_adb(args: &[&str]) -> std::io::Result<Output> {
    run_adb_within(args, QUERY_LIMIT)
}

fn run_adb_within(args: &[&str], limit: Duration) -> std::io::Result<Output> {
    output_within(std::process::Command::new(adb_path()).args(args), limit)
}

/// Every device `adb devices` lists as ready, or none when adb is missing or not answering.
pub fn devices() -> Vec<Device> {
    static WARNED: Once = Once::new();
    found_or_warn(devices_within(QUERY_LIMIT), &WARNED, || {
        let adb = shell_quote(&adb_path().display().to_string());
        format!("adb is not answering. Run `{adb} kill-server`, then try again.")
    })
}

/// Like [`devices`], with a limit for each adb call, and without a warning when adb doesn't answer.
pub fn devices_within(limit: Duration) -> std::io::Result<Vec<Device>> {
    let list = run_adb_within(&["devices"], limit)?;
    let text = |output: std::io::Result<Output>| {
        let output = output.ok().filter(|output| output.status.success())?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let Some(list) = text(Ok(list)) else { return Ok(Vec::new()) };
    let devices = list
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let serial = words.next()?;
            (words.next() == Some("device")).then_some(serial)
        })
        .map(|serial| {
            let name = if serial.starts_with("emulator-") {
                run_adb_within(&["-s", serial, "emu", "avd", "name"], limit)
            } else {
                run_adb_within(&["-s", serial, "shell", "getprop", "ro.product.model"], limit)
            };
            let name = text(name);
            let name = name.as_deref().and_then(|name| name.lines().next()).map(str::trim).unwrap_or_default();
            Device {
                serial: serial.to_owned(),
                name: if name.is_empty() { serial.to_owned() } else { name.to_owned() },
            }
        })
        .collect();
    Ok(devices)
}

/// The name Tauri gives `device`, which `tauri android dev [DEVICE]` fuzzy-matches against: an
/// emulator's AVD name, or for a phone whatever follows the first `name: ` in `dumpsys
/// bluetooth_manager`, else its model (cargo-mobile2's `device_name`). On some phones that is a
/// media player's `<>`, so pass it only when several devices are connected; with one, Tauri uses
/// it without matching.
pub fn tauri_name(device: &Device) -> String {
    if device.serial.starts_with("emulator-") {
        return device.name.clone();
    }
    run_adb(&["-s", &device.serial, "shell", "dumpsys", "bluetooth_manager"])
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| bluetooth_name(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_else(|| device.name.clone())
}

/// What cargo-mobile2's `\bname: (?P<name>.*)` captures in `dumpsys bluetooth_manager`: the rest
/// of the line after the first case-sensitive `name: ` that starts a word.
fn bluetooth_name(dumpsys: &str) -> Option<String> {
    dumpsys.lines().find_map(|line| {
        line.match_indices("name: ")
            .find(|(at, _)| line[..*at].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_')))
            .map(|(at, found)| line[at + found.len()..].to_owned())
    })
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
    let output = run_adb(&["-s", serial, "shell", "dumpsys", "package", app_id]).ok()?;
    parse_installed(&String::from_utf8_lossy(&output.stdout), app_id)
}

fn parse_installed(dumpsys: &str, app_id: &str) -> Option<Installed> {
    let package = dumpsys.split(&format!("Package [{app_id}]")).nth(1)?;
    let version_code =
        package.split("versionCode=").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let flags = package.split("pkgFlags=[").nth(1)?.split(']').next()?;
    Some(Installed { version_code, debuggable: flags.split_whitespace().any(|flag| flag == "DEBUGGABLE") })
}

/// The device `dev android` should use: the one `--device` names by serial or name, else the only
/// one whose name contains it, ignoring case, or with no `--device`, the only one connected. `Err`
/// lists the devices it could mean when several match.
pub fn pick(devices: &[Device], wanted: Option<&str>) -> Result<Option<Device>, Vec<Device>> {
    let Some(wanted) = wanted else { return Ok((devices.len() == 1).then(|| devices[0].clone())) };
    if let Some(exact) = devices.iter().find(|d| d.serial == wanted || d.name == wanted) {
        return Ok(Some(exact.clone()));
    }
    let lower = wanted.to_lowercase();
    let partial: Vec<Device> = devices.iter().filter(|d| d.name.to_lowercase().contains(&lower)).cloned().collect();
    match partial.len() {
        0 => Ok(None),
        1 => Ok(partial.into_iter().next()),
        _ => Err(partial),
    }
}

/// Whether `--device` asks for any emulator or simulator rather than a named one.
pub fn any_emulator(wanted: Option<&str>) -> bool {
    matches!(wanted, Some("emulator" | "simulator"))
}

/// The folder emulators are kept in: `ANDROID_AVD_HOME`, else the emulator's own default, unless
/// that has none and `$XDG_CONFIG_HOME/.android/avd` has some, where `avdmanager` puts them when
/// `XDG_CONFIG_HOME` is set. lairport starts emulators with `ANDROID_AVD_HOME` set to it.
pub fn avd_home() -> Option<PathBuf> {
    let avds = avds()?;
    Some(match avds.hidden {
        Some((xdg, _)) if avds.count == 0 && std::env::var_os("ANDROID_AVD_HOME").is_none() => xdg,
        _ => avds.dir,
    })
}

/// The emulators in [`avd_home`], by AVD name.
pub fn avd_names() -> Vec<String> {
    let Some(home) = avd_home() else { return Vec::new() };
    let mut names: Vec<String> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".ini").map(str::to_owned))
        .collect();
    names.sort();
    names
}

/// The SDK's `emulator` program.
pub fn emulator_path() -> Option<PathBuf> {
    let sdk = sdk()?;
    let path = sdk.path.join("emulator").join(if cfg!(windows) { "emulator.exe" } else { "emulator" });
    path.is_file().then_some(path)
}

/// An emulator lairport started, which it stops again when dropped, as `dev` ends, or when an
/// interrupt ends the command.
pub struct StartedEmulator {
    pub serial: String,
    _stop: Finally,
}

/// Starts the `avd` emulator and waits until Android has booted, so the app can install.
pub fn start_emulator(avd: &str) -> miette::Result<StartedEmulator> {
    let Some(emulator) = emulator_path() else {
        return Err(miette::miette!(
            code = "emulator::not_installed",
            help = "install the Android Emulator in Android Studio's SDK Manager, or run `lairport doctor android`",
            "the Android SDK has no emulator"
        ));
    };
    let before: Vec<String> = devices().into_iter().map(|device| device.serial).collect();
    let mut command = std::process::Command::new(emulator);
    command.args(["-avd", avd]).stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    if let Some(home) = avd_home() {
        command.env("ANDROID_AVD_HOME", home);
    }
    // Its own process group, so Ctrl+C reaches dev, which then stops it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child = command.spawn().map_err(|error| {
        miette::miette!(code = "emulator::cannot_start", "cannot start the {avd} emulator: {error}")
    })?;
    let child = Arc::new(Mutex::new(child));
    let known_serial = Arc::new(OnceLock::<String>::new());
    let stop = signals::finally({
        let (child, serial) = (child.clone(), known_serial.clone());
        move || {
            // Its console saves its state. Until adb knows it, or when adb fails, only a signal does.
            let asked = serial.get().is_some_and(|serial| {
                run_adb(&["-s", serial, "emu", "kill"]).is_ok_and(|output| output.status.success())
            });
            if !asked {
                stop([&mut *child.lock().unwrap_or_else(PoisonError::into_inner)]);
            }
        }
    })?;
    let started = std::time::Instant::now();
    let read = |args: &[&str]| {
        let output = run_adb(args).ok()?;
        Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    while started.elapsed() < std::time::Duration::from_secs(240) {
        let exited = child.lock().unwrap_or_else(PoisonError::into_inner).try_wait();
        if let Ok(Some(status)) = exited {
            return Err(miette::miette!(
                code = "emulator::exited",
                help = format!("run `{} -avd {avd}` to see why", emulator_path().unwrap_or_default().display()),
                "the {avd} emulator stopped while starting ({status})"
            ));
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        if known_serial.get().is_none()
            && let Some(serial) = devices()
                .into_iter()
                .map(|device| device.serial)
                .find(|serial| serial.starts_with("emulator-") && !before.contains(serial))
        {
            let _ = known_serial.set(serial);
        }
        if let Some(serial) = known_serial.get()
            && read(&["-s", serial, "shell", "getprop", "sys.boot_completed"]).as_deref() == Some("1")
        {
            return Ok(StartedEmulator { serial: serial.clone(), _stop: stop });
        }
    }
    Err(miette::miette!(
        code = "emulator::boot_timeout",
        help = "start it once by hand to see what it waits for, or create a fresh one with `lairport emulator create`",
        "the {avd} emulator didn't finish booting within 4 minutes"
    ))
}

/// When `app_id` was last installed on the device, from `dumpsys package`.
pub fn last_installed(serial: &str, app_id: &str) -> Option<String> {
    let output = run_adb(&["-s", serial, "shell", "dumpsys", "package", app_id]).ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let package = text.split(&format!("Package [{app_id}]")).nth(1)?;
    Some(package.split("lastUpdateTime=").nth(1)?.lines().next()?.trim().to_owned())
}

/// Whether `app_id` is running on the device.
pub fn app_running(serial: &str, app_id: &str) -> bool {
    run_adb(&["-s", serial, "shell", "pidof", app_id])
        .is_ok_and(|output| !String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

/// The device's ports that `adb reverse` maps to this machine, such as `tcp:8000`, or `None` when
/// the device is not connected.
pub fn reversed(serial: &str) -> Option<Vec<String>> {
    let output = run_adb(&["-s", serial, "reverse", "--list"]).ok().filter(|output| output.status.success())?;
    Some(parse_reversed(&String::from_utf8_lossy(&output.stdout)))
}

/// Each line names the connection, the device's port, and this machine's.
fn parse_reversed(list: &str) -> Vec<String> {
    list.lines().filter_map(|line| line.split_whitespace().nth(1)).map(str::to_owned).collect()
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
    let home = std::env::home_dir()?;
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

/// The sizes of a 24dp notification icon at each screen density.
const NOTIFICATION_ICON_SIZES: [(&str, u32); 5] =
    [("mdpi", 24), ("hdpi", 36), ("xhdpi", 48), ("xxhdpi", 72), ("xxxhdpi", 96)];

/// Android's notification small icon, at each density under `res/`: the icon's mark in white on
/// transparent, since Android draws only the small icon's shape. The mark is what differs from the
/// icon's corner colour, or what is opaque when that corner is transparent. `None` when the icon is
/// one flat colour and has no mark to draw.
pub fn notification_icons(icon: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let icon = image::load_from_memory_with_format(icon, image::ImageFormat::Png).ok()?.into_rgba8();
    let background = *icon.get_pixel(0, 0);
    let mark = image::GrayImage::from_fn(icon.width(), icon.height(), |x, y| {
        let pixel = icon.get_pixel(x, y);
        if background[3] < 128 {
            return image::Luma([pixel[3]]);
        }
        let difference = (0..3).map(|channel| pixel[channel].abs_diff(background[channel])).max().unwrap_or(0);
        // Anti-aliased edges fade in rather than turning into a hard step.
        let strength = (u32::from(difference.saturating_sub(24)) * 255 / 72).min(255) * u32::from(pixel[3]) / 255;
        image::Luma([strength as u8])
    });

    // Crop to the mark, then leave Android's 2dp of padding on each side of the 24dp icon.
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in mark.enumerate_pixels() {
        if pixel[0] > 0 {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
    }
    if left > right {
        return None;
    }
    let (width, height) = (right - left + 1, bottom - top + 1);
    let side = width.max(height) * 24 / 20;
    // Transparent white, so resizing blends edges into white rather than grey.
    let mut square = image::RgbaImage::from_pixel(side, side, image::Rgba([255, 255, 255, 0]));
    for (x, y, pixel) in mark.enumerate_pixels() {
        if (left..=right).contains(&x) && (top..=bottom).contains(&y) {
            let (to_x, to_y) = (x - left + (side - width) / 2, y - top + (side - height) / 2);
            square.put_pixel(to_x, to_y, image::Rgba([255, 255, 255, pixel[0]]));
        }
    }

    NOTIFICATION_ICON_SIZES
        .iter()
        .map(|(density, size)| {
            let resized = image::imageops::resize(&square, *size, *size, image::imageops::FilterType::Lanczos3);
            let mut png = Vec::new();
            resized.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
            let path = format!(
                "gen/android/app/src/main/res/drawable-{density}/{}.png",
                lairport_config::ANDROID_NOTIFICATION_ICON
            );
            Some((path, png))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bluetooth_name_is_what_cargo_mobile_takes_from_dumpsys() {
        // From a Nothing Phone (4a) Pro: the adapter's `Name:` is capitalized, so the first match
        // is a media player's.
        let dumpsys = "Bluetooth Status\n  Name:          Nothing Phone (4a) Pro\n    Player name: <>\n";
        assert_eq!(super::bluetooth_name(dumpsys).as_deref(), Some("<>"));
        assert_eq!(super::bluetooth_name("  name: Pixel 9 Pro\n  name: other\n").as_deref(), Some("Pixel 9 Pro"));
        assert_eq!(super::bluetooth_name("rename: x\n  Name: Pixel\n"), None, "`name: ` must start a word");
    }

    use super::{Installed, notification_icons, parse_installed, parse_reversed};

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

    #[test]
    fn reads_the_devices_ports_from_the_reverse_list() {
        // A phone, then an emulator.
        assert_eq!(parse_reversed("UsbFfs tcp:8000 tcp:8000\nUsbFfs tcp:6001 tcp:6002\n\n"), ["tcp:8000", "tcp:6001"]);
        assert_eq!(parse_reversed("host-19 tcp:5173 tcp:5173\n"), ["tcp:5173"]);
        assert!(parse_reversed("\n").is_empty());
    }

    #[test]
    fn the_notification_icon_is_the_icons_mark_in_white() {
        let icons = notification_icons(include_bytes!("../templates/icon.png")).unwrap();
        let paths: Vec<&str> = icons.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(paths[0], "gen/android/app/src/main/res/drawable-mdpi/ic_notification.png");
        assert_eq!(paths.len(), 5);

        let largest = image::load_from_memory(&icons[4].1).unwrap().into_rgba8();
        assert_eq!(largest.dimensions(), (96, 96));
        // The red background is gone and the white letters stay, filling the 20dp inside the padding.
        assert_eq!(largest.get_pixel(0, 0)[3], 0);
        assert!(largest.pixels().all(|pixel| pixel[3] == 0 || pixel.0[..3] == [255, 255, 255]));
        let drawn: Vec<u32> =
            largest.enumerate_pixels().filter(|(_, _, pixel)| pixel[3] >= 128).map(|(x, _, _)| x).collect();
        let width = drawn.iter().max().unwrap() - drawn.iter().min().unwrap() + 1;
        assert!((76..=82).contains(&width), "the mark is {width} pixels wide");
        assert!(largest.pixels().any(|pixel| pixel[3] == 255));
    }

    #[test]
    fn a_flat_icon_has_no_notification_icon() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(64, 64, image::Rgba([245, 48, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(notification_icons(&png).is_none());
    }
}
