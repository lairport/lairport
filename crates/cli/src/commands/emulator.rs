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

/// The `sdkmanager` package of the newest installed system image for this computer, such as
/// `system-images;android-35;google_apis;x86_64`. Google APIs images come first, as they have
/// the WebView updates and Play services push needs.
pub fn newest_image(sdk: &Path) -> Option<String> {
    let mut images: Vec<(u32, bool, String)> = Vec::new();
    for level in std::fs::read_dir(sdk.join("system-images")).into_iter().flatten().flatten() {
        let level_name = level.file_name().to_string_lossy().into_owned();
        let Some(api) = level_name.strip_prefix("android-").and_then(|n| n.parse::<u32>().ok()) else { continue };
        for tag in std::fs::read_dir(level.path()).into_iter().flatten().flatten() {
            let tag_name = tag.file_name().to_string_lossy().into_owned();
            if tag.path().join(host_abi()).is_dir() {
                let google = tag_name.starts_with("google_apis");
                images.push((api, google, format!("system-images;{level_name};{tag_name};{}", host_abi())));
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
            help = "install the Android SDK, then run `lairport doctor --platform android`",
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
            "the Android SDK has no {} system image to run an emulator on",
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
            help = "run `lairport doctor --platform android` to check the SDK",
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
    #[test]
    fn the_newest_google_apis_image_for_this_computer_is_picked() {
        let sdk = tempfile::tempdir().unwrap();
        let abi = super::host_abi();
        for path in [
            format!("system-images/android-34/google_apis/{abi}"),
            format!("system-images/android-35/default/{abi}"),
            format!("system-images/android-35/google_apis/{abi}"),
            "system-images/android-36/google_apis/mips".to_owned(),
        ] {
            std::fs::create_dir_all(sdk.path().join(path)).unwrap();
        }
        assert_eq!(
            super::newest_image(sdk.path()).as_deref(),
            Some(format!("system-images;android-35;google_apis;{abi}").as_str())
        );
    }
}
