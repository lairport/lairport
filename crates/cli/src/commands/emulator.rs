//! `lairport emulator create`: an Android emulator made with the SDK's own `avdmanager`, in the
//! folder `doctor` and `dev` look in. It installs nothing: a missing image is a `sdkmanager` line.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use miette::{Result, miette};

use crate::process::output_within;
use crate::project::cannot_write;
use crate::{android, ui};

/// The ABI emulators run fast on this computer.
fn host_abi() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64-v8a" } else { "x86_64" }
}

/// The phone system images with Google APIs, some with 16 KB memory pages.
const GOOGLE_TAGS: [&str; 4] =
    ["google_apis", "google_apis_playstore", "google_apis_ps16k", "google_apis_playstore_ps16k"];

/// The phone system image without Google APIs.
const PLAIN_TAG: &str = "default";

/// The API level of a system image folder, such as `(36, 1)` for `android-36.1`. Previews, such as
/// `android-Baklava`, and extension levels, such as `android-35-ext15`, have none.
fn api_level(folder: &str) -> Option<(u32, u32)> {
    let level = folder.strip_prefix("android-")?;
    let (major, minor) = level.split_once('.').unwrap_or((level, "0"));
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The `sdkmanager` package of the newest installed phone system image for this computer, such as
/// `system-images;android-35;google_apis;x86_64`. Any Google APIs image comes before one without
/// them, as they have the WebView updates and Play services push needs.
pub fn newest_image(sdk: &Path) -> Option<String> {
    let mut images: Vec<(bool, (u32, u32), String)> = Vec::new();
    for level in std::fs::read_dir(sdk.join("system-images")).into_iter().flatten().flatten() {
        let level_name = level.file_name().to_string_lossy().into_owned();
        let Some(api) = api_level(&level_name) else { continue };
        for tag in std::fs::read_dir(level.path()).into_iter().flatten().flatten() {
            let tag_name = tag.file_name().to_string_lossy().into_owned();
            let google = GOOGLE_TAGS.contains(&tag_name.as_str());
            if (google || tag_name == PLAIN_TAG) && tag.path().join(host_abi()).is_dir() {
                images.push((google, api, format!("system-images;{level_name};{tag_name};{}", host_abi())));
            }
        }
    }
    images.sort();
    images.pop().map(|(_, _, package)| package)
}

/// The `sdkmanager` line that adds an image `create` can use.
pub fn install_image_command(sdk: &Path) -> String {
    format!(
        "\"{}\" \"system-images;android-35;google_apis;{}\" \"emulator\"",
        android::sdkmanager(sdk).display(),
        host_abi()
    )
}

fn avdmanager(sdk: &Path) -> PathBuf {
    sdk.join("cmdline-tools/latest/bin").join(if cfg!(windows) { "avdmanager.bat" } else { "avdmanager" })
}

pub fn create(name: &str) -> Result<u8> {
    let Some(sdk) = android::sdk() else {
        return Err(miette!(
            code = "emulator::no_sdk",
            help = "install the Android SDK, then run `lairport doctor android`",
            "the Android SDK isn't installed"
        ));
    };
    let tool = avdmanager(&sdk.path);
    if !tool.is_file() {
        return Err(miette!(
            code = "emulator::no_avdmanager",
            help = "install the SDK's Command-line Tools in Android Studio's SDK Manager (SDK Tools)",
            "the Android SDK has no avdmanager at {}",
            tool.display()
        ));
    }
    let Some(image) = newest_image(&sdk.path) else {
        return Err(miette!(
            code = "emulator::no_system_image",
            help = format!("add one with `{}`, then run this again", install_image_command(&sdk.path)),
            "the Android SDK has no {} phone system image to run an emulator on",
            host_abi()
        ));
    };
    let home =
        android::avd_home().ok_or_else(|| miette!(code = "emulator::no_home", "cannot find your home folder"))?;
    if android::avd_names().iter().any(|avd| avd == name) {
        return Err(miette!(
            code = "emulator::exists",
            help = format!("start it with `lairport dev android --device {name}`, or pass another name"),
            "an emulator called {name} already exists in {}",
            home.display()
        ));
    }
    if image.split(';').nth(2) == Some(PLAIN_TAG) {
        ui::warn(format!(
            "{image} has no Google APIs, so you can't test push notifications on this emulator. For an image that has them, run `{}`, then create another emulator.",
            install_image_command(&sdk.path)
        ));
    }
    std::fs::create_dir_all(&home).map_err(cannot_write(&home))?;
    ui::step(format!("Creating the {name} emulator from {image}..."));
    let mut avdmanager = Command::new(&tool);
    avdmanager
        .args(["create", "avd", "--name", name, "--package", &image, "--device", "pixel_9"])
        .arg("--path")
        .arg(home.join(format!("{name}.avd")))
        .env("ANDROID_AVD_HOME", &home);
    let failed = |why: &str| {
        miette!(
            code = "emulator::create_failed",
            help = "run `lairport doctor android` to check the SDK",
            "avdmanager couldn't create {name}: {why}"
        )
    };
    let output =
        output_within(&mut avdmanager, Duration::from_secs(120)).map_err(|error| failed(&error.to_string()))?;
    if !output.status.success() {
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim()));
    }
    // 4 GB, as the WebView and a dev build are slow in the default 2 GB.
    let config = home.join(format!("{name}.avd/config.ini"));
    if let Ok(text) = std::fs::read_to_string(&config) {
        let mut lines: Vec<String> =
            text.lines().filter(|line| !line.starts_with("hw.ramSize")).map(str::to_owned).collect();
        lines.push("hw.ramSize=4096".to_owned());
        std::fs::write(&config, lines.join("\n") + "\n").map_err(cannot_write(&config))?;
    }
    ui::success(format!("Created the {name} emulator in {}.", home.display()));
    ui::next_steps(&[("lairport dev android --device emulator", "start it, then build and open the app on it")]);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{api_level, host_abi, newest_image};

    /// The image picked from these `<level>/<tag>` folders for this computer, in the same form.
    fn picked(images: &[&str]) -> Option<String> {
        let sdk = tempfile::tempdir().unwrap();
        for image in images {
            std::fs::create_dir_all(sdk.path().join("system-images").join(image).join(host_abi())).unwrap();
        }
        // Another computer's image never counts.
        std::fs::create_dir_all(sdk.path().join("system-images/android-99/google_apis/mips")).unwrap();
        newest_image(sdk.path()).map(|package| {
            let parts: Vec<&str> = package.split(';').collect();
            assert_eq!((parts[0], parts[3]), ("system-images", host_abi()));
            format!("{}/{}", parts[1], parts[2])
        })
    }

    #[test]
    fn the_newest_google_apis_image_for_this_computer_is_picked() {
        let pick = |images: &[&str], want: &str| assert_eq!(picked(images).as_deref(), Some(want), "{images:?}");
        pick(&["android-34/google_apis", "android-35/default", "android-35/google_apis"], "android-35/google_apis");
        pick(&["android-36/default", "android-36/android-tv", "android-35/google_apis"], "android-35/google_apis");
        pick(
            &["android-35/google_apis", "android-36/google_apis_playstore_ps16k"],
            "android-36/google_apis_playstore_ps16k",
        );
        pick(&["android-36/default", "android-36/android-wear"], "android-36/default");
        assert_eq!(picked(&["android-36/android-tv", "android-36/google_atd"]), None);
    }

    #[test]
    fn minor_api_levels_count() {
        assert_eq!(
            picked(&["android-36.1/google_apis", "android-36/google_apis"]).unwrap(),
            "android-36.1/google_apis"
        );
        assert_eq!(picked(&["android-36.1/google_apis"]).unwrap(), "android-36.1/google_apis");
        assert_eq!(api_level("android-36"), Some((36, 0)));
        assert_eq!(api_level("android-Baklava"), None);
        assert_eq!(api_level("android-35-ext15"), None);
    }
}
