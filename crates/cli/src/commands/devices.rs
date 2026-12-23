//! `lairport devices`: the simulators, emulators, and phones the app can run on, so a coding
//! agent knows what `dev`, `screenshot`, and `verify` will use before it runs them.

use std::process::Command;
use std::sync::Once;
use std::time::Duration;

use miette::Result;
use serde::Serialize;
use serde_json::Value;

use crate::process::{QUERY_LIMIT, found_or_warn, output_within};
use crate::{Platform, android, ios, ui};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    /// `ios`, `android`, or `desktop`.
    pub platform: &'static str,
    /// What `--device` takes besides the name: a simulator's or iPhone's UDID, an adb serial, or an
    /// emulator's AVD name.
    pub id: String,
    pub name: String,
    /// `simulator`, `emulator`, `phone`, or `computer`.
    pub kind: &'static str,
    /// Whether the app can run on it now: `booted` and `connected` are running, `shutdown` and
    /// `available` need starting first. Only [`apple`] has `unpaired` iPhones.
    pub state: &'static str,
    /// Such as `iOS 26.1`, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
}

impl Device {
    pub fn running(&self) -> bool {
        matches!(self.state, "booted" | "connected")
    }

    /// Whether this is an iPhone or iPad rather than a simulator.
    pub fn is_iphone(&self) -> bool {
        self.platform == "ios" && self.kind == "phone"
    }

    /// Whether this is an iPhone that doesn't trust this Mac yet.
    pub fn unpaired(&self) -> bool {
        self.state == "unpaired"
    }

    pub fn platform(&self) -> Platform {
        match self.platform {
            "ios" => Platform::Ios,
            "android" => Platform::Android,
            _ => Platform::Desktop,
        }
    }
}

pub fn run() -> Result<u8> {
    let devices = list();
    ui::data("devices", &devices);
    if ui::json() {
        return Ok(0);
    }
    let width = devices.iter().map(|device| device.name.len()).max().unwrap_or(0).max("NAME".len());
    // Headings only for people: a script reading the list gets the rows alone.
    if !devices.is_empty() && std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        let heading = format!("{:<8} {:<width$}  {:<9}  {:<10}  ID", "PLATFORM", "NAME", "STATE", "TYPE");
        ui::out_line(ui::dim(heading));
    }
    for device in &devices {
        let about = device.os.clone().unwrap_or_else(|| device.kind.to_owned());
        let id = if device.id == device.name { String::new() } else { device.id.clone() };
        ui::out_line(format!("{:<8} {:<width$}  {:<9}  {about:<10}  {id}", device.platform, device.name, device.state));
    }
    if !devices.iter().any(|device| device.running() && device.platform != "desktop") {
        ui::info(
            "No simulator, emulator, or phone is running. Start one, or check pages without one with `lairport verify browser`.",
        );
    }
    Ok(0)
}

/// Every device, running ones first within each platform.
pub fn list() -> Vec<Device> {
    let mut devices = self::ios();
    devices.extend(android_devices());
    devices.push(Device {
        platform: "desktop",
        id: "desktop".into(),
        name: format!("This {}", if cfg!(target_os = "macos") { "Mac" } else { "computer" }),
        kind: "computer",
        state: "available",
        os: Some(crate::desktop_name().to_owned()),
    });
    devices.sort_by_key(|device| (device.platform, !device.running()));
    devices
}

/// The device `screenshot` or `verify` should use on `platform`: the one `wanted` names, or the
/// only running one. With no platform, the only running simulator, emulator, or phone. Neither can
/// use an iPhone, so one is picked only by name, for them to refuse.
pub fn pick(platform: Option<Platform>, wanted: Option<&str>) -> std::result::Result<Device, Vec<Device>> {
    let (iphones, candidates): (Vec<Device>, Vec<Device>) = list()
        .into_iter()
        .filter(|device| platform.map_or(device.platform != "desktop", |platform| device.platform() == platform))
        .partition(Device::is_iphone);
    let matching: Vec<Device> = match wanted {
        Some(wanted) => {
            candidates.iter().filter(|device| device.id == wanted || device.name == wanted).cloned().collect()
        }
        None => candidates.iter().filter(|device| device.running()).cloned().collect(),
    };
    match matching.as_slice() {
        [one] => Ok(one.clone()),
        [] if wanted.is_some() => ios::pick(&iphones, wanted).ok().flatten().ok_or(candidates),
        _ => Err(candidates),
    }
}

/// Connected iPhones and the iOS simulators, on a Mac.
pub fn ios() -> Vec<Device> {
    apple().into_iter().filter(|device| !device.unpaired()).collect()
}

/// Like [`ios`], with the iPhones that aren't paired with this Mac, which Tauri can take too.
pub fn apple() -> Vec<Device> {
    let mut devices = ios::phones();
    devices.extend(simulators());
    devices
}

/// Like [`ios`], with a limit for each of Xcode's lists, and without a warning when it doesn't answer.
pub fn ios_within(limit: Duration) -> Vec<Device> {
    let mut devices = ios::phones_within(limit).unwrap_or_default();
    devices.retain(|device| !device.unpaired());
    devices.extend(simulators_within(limit).unwrap_or_default());
    devices
}

/// iOS simulators from `simctl`, the oldest iOS version first.
fn simulators() -> Vec<Device> {
    static WARNED: Once = Once::new();
    found_or_warn(simulators_within(ios::XCODE_LIMIT), &WARNED, || {
        "Xcode is not answering, so simulators are not listed. Run `xcrun simctl list devices` to see why.".to_owned()
    })
}

fn simulators_within(limit: Duration) -> std::io::Result<Vec<Device>> {
    let Some(xcrun) = ios::xcrun() else { return Ok(Vec::new()) };
    let mut simctl = Command::new(xcrun);
    simctl.args(["simctl", "list", "devices", "available", "--json"]);
    let output = output_within(&mut simctl, limit)?;
    let list: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    let Some(runtimes) = list["devices"].as_object() else { return Ok(Vec::new()) };
    let mut devices: Vec<(Vec<u32>, Device)> = Vec::new();
    for (runtime, simulators) in runtimes {
        // com.apple.CoreSimulator.SimRuntime.iOS-26-1 is iOS 26.1, and iOS-27-2-iPhone19-4, a runtime
        // for one model, is iOS 27.2. watchOS and tvOS are left out.
        let Some(name) = runtime.rsplit('.').next().and_then(|name| name.strip_prefix("iOS-")) else { continue };
        let version: Vec<u32> = name.split('-').map_while(|part| part.parse().ok()).collect();
        let os = version.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
        for simulator in simulators.as_array().into_iter().flatten() {
            let booted = simulator["state"] == "Booted";
            let device = Device {
                platform: "ios",
                id: simulator["udid"].as_str().unwrap_or_default().to_owned(),
                name: simulator["name"].as_str().unwrap_or_default().to_owned(),
                kind: "simulator",
                state: if booted { "booted" } else { "shutdown" },
                os: Some(format!("iOS {os}")),
            };
            devices.push((version.clone(), device));
        }
    }
    // simctl lists the versions in no order.
    devices.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(devices.into_iter().map(|(_, device)| device).collect())
}

/// Connected Android phones and emulators from adb, then the emulators that aren't running.
fn android_devices() -> Vec<Device> {
    let connected = android::devices();
    let mut devices: Vec<Device> = connected
        .iter()
        .map(|device| {
            let emulator = device.serial.starts_with("emulator-");
            Device {
                platform: "android",
                id: device.serial.clone(),
                name: device.name.clone(),
                kind: if emulator { "emulator" } else { "phone" },
                state: "connected",
                os: None,
            }
        })
        .collect();
    let sdk = android::sdk();
    let emulator = sdk
        .as_ref()
        .map(|sdk| sdk.path.join("emulator").join(if cfg!(windows) { "emulator.exe" } else { "emulator" }))
        .filter(|path| path.is_file());
    if let Some(output) =
        emulator.and_then(|emulator| output_within(Command::new(emulator).arg("-list-avds"), QUERY_LIMIT).ok())
    {
        for avd in String::from_utf8_lossy(&output.stdout).lines().map(str::trim) {
            // The emulator prints notices such as "INFO | ..." before the names.
            if avd.is_empty() || avd.contains(' ') || connected.iter().any(|device| device.name == avd) {
                continue;
            }
            devices.push(Device {
                platform: "android",
                id: avd.to_owned(),
                name: avd.to_owned(),
                kind: "emulator",
                state: "available",
                os: None,
            });
        }
    }
    devices
}
