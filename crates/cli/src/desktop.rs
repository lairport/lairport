//! What the desktop app needs from this computer, beyond Rust and Node: the system WebView and
//! the libraries Tauri links against. `doctor` reports them and `dev` and `build` stop early
//! without them.

use std::process::Command;

/// A missing piece and how to get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// What is missing, such as `WebKitGTK 4.1`.
    pub what: String,
    /// The command that installs it, when there is one.
    pub fix: Option<String>,
    /// What to do otherwise, such as a download link.
    pub hint: String,
}

/// What the desktop app needs and this computer lacks, if anything.
pub fn missing() -> Option<Missing> {
    if cfg!(target_os = "linux") {
        missing_on_linux()
    } else if cfg!(target_os = "macos") {
        missing_on_macos()
    } else if cfg!(windows) {
        missing_on_windows()
    } else {
        None
    }
}

/// A short description of what the desktop app runs on, such as `WebKitGTK 2.50.6`.
pub fn webview() -> Option<String> {
    if cfg!(target_os = "linux") {
        pkg_config_version("webkit2gtk-4.1").map(|version| format!("WebKitGTK {version}"))
    } else if cfg!(target_os = "macos") {
        Some("WKWebView".into())
    } else if cfg!(windows) {
        webview2_version().map(|version| format!("WebView2 {version}"))
    } else {
        None
    }
}

fn missing_on_linux() -> Option<Missing> {
    let webkit = pkg_config_version("webkit2gtk-4.1").is_some();
    // Tauri's menus link against libxdo, which ships no pkg-config file.
    let xdo = ["/usr/include/xdo.h", "/usr/local/include/xdo.h"].iter().any(|path| std::path::Path::new(path).exists());
    let what = match (webkit, xdo) {
        (true, true) => return None,
        (false, true) => "WebKitGTK 4.1",
        (true, false) => "libxdo",
        (false, false) => "WebKitGTK 4.1 and libxdo",
    };
    let fix = linux_install_command();
    Some(Missing {
        what: what.into(),
        hint: match fix {
            Some(_) => "the desktop app on Linux needs the system WebView and its build files".into(),
            None => {
                "install the packages for your distribution from https://v2.tauri.app/start/prerequisites/#linux".into()
            }
        },
        fix,
    })
}

/// The command that installs Tauri's Linux prerequisites with this distribution's package manager.
fn linux_install_command() -> Option<String> {
    let has = |program: &str| Command::new(program).arg("--version").output().is_ok();
    if has("apt-get") {
        Some("sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev".into())
    } else if has("dnf") {
        Some("sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel libxdo-devel gcc gcc-c++ make".into())
    } else if has("pacman") {
        Some("sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool".into())
    } else if has("zypper") {
        Some("sudo zypper install -y webkit2gtk3-devel libopenssl-devel curl wget file libappindicator3-1 librsvg-devel xdotool-devel".into())
    } else {
        None
    }
}

fn missing_on_macos() -> Option<Missing> {
    let tools = Command::new("xcode-select").arg("-p").output().is_ok_and(|output| output.status.success());
    (!tools).then(|| Missing {
        what: "the Xcode Command Line Tools".into(),
        fix: Some("xcode-select --install".into()),
        hint: "the desktop app on macOS is compiled with Apple's tools".into(),
    })
}

fn missing_on_windows() -> Option<Missing> {
    webview2_version().is_none().then(|| Missing {
        what: "the Microsoft Edge WebView2 Runtime".into(),
        fix: None,
        hint: "Windows 10 and 11 include it; otherwise install the Evergreen Runtime from https://developer.microsoft.com/microsoft-edge/webview2/".into(),
    })
}

fn pkg_config_version(package: &str) -> Option<String> {
    let output = Command::new("pkg-config").args(["--modversion", package]).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The installed WebView2 Runtime's version, from the registry keys Microsoft documents.
fn webview2_version() -> Option<String> {
    const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [
        format!(r"HKLM\SOFTWARE\WOW6432Node\{CLIENT}"),
        format!(r"HKLM\SOFTWARE\{CLIENT}"),
        format!(r"HKCU\Software\{CLIENT}"),
    ]
    .iter()
    .find_map(|key| {
        let output = Command::new("reg").args(["query", key, "/v", "pv"]).output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let version = text.lines().find(|line| line.contains("REG_SZ"))?.split_whitespace().last()?.to_owned();
        (output.status.success() && version != "0.0.0.0").then_some(version)
    })
}
