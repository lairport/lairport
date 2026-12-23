//! iPhones and iPads, and the simulators, through Xcode's `xcrun`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Once;
use std::time::Duration;

use serde_json::Value;

use crate::commands::devices::Device;
use crate::process::{QUERY_LIMIT, found_or_warn, output_within};

/// Xcode's `xcrun`, or `None` off a Mac. `LAIRPORT_XCRUN` names a stand-in for the CLI's own tests.
pub fn xcrun() -> Option<PathBuf> {
    std::env::var_os("LAIRPORT_XCRUN")
        .map(PathBuf::from)
        .or_else(|| cfg!(target_os = "macos").then(|| PathBuf::from("xcrun")))
}

/// How long Xcode's lists may take. devicectl also looks for devices on the network, and the first
/// simctl after a restart waits for the simulators' service to start.
pub const XCODE_LIMIT: Duration = Duration::from_secs(30);

/// The iPhones and iPads this Mac can reach, over a cable or the network, from `devicectl`, the
/// unpaired ones included.
pub fn phones() -> Vec<Device> {
    static WARNED: Once = Once::new();
    found_or_warn(phones_within(XCODE_LIMIT), &WARNED, || {
        "Xcode is not answering, so connected iPhones are not listed. Run `xcrun devicectl list devices` to see why."
            .to_owned()
    })
}

/// Like [`phones`], with another limit, and without a warning when Xcode doesn't answer.
pub fn phones_within(limit: Duration) -> std::io::Result<Vec<Device>> {
    let Some(xcrun) = xcrun() else { return Ok(Vec::new()) };
    // devicectl writes JSON only to a file.
    let file = tempfile::NamedTempFile::new()?;
    let mut devicectl = Command::new(xcrun);
    devicectl.args(["devicectl", "list", "devices", "--json-output"]).arg(file.path());
    output_within(&mut devicectl, limit)?;
    Ok(phones_in(&std::fs::read_to_string(file.path()).unwrap_or_default()))
}

/// The devices in devicectl's JSON. Xcode 27 moved what it says about each one under `properties`.
fn phones_in(json: &str) -> Vec<Device> {
    let list: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let mut phones = Vec::new();
    for device in list["result"]["devices"].as_array().into_iter().flatten() {
        let text = |before: &str, now: &str| {
            let value = device.pointer(before).or_else(|| device.pointer(now));
            value.and_then(Value::as_str).filter(|text| !text.is_empty())
        };
        // `disconnected` only means that no tunnel is open yet, as for a phone just plugged in.
        // Tauri uses such a phone too.
        let reachable =
            text("/connectionProperties/tunnelState", "/properties/connection/state") != Some("unavailable");
        let paired =
            text("/connectionProperties/pairingState", "/properties/connection/pairingState") == Some("paired");
        let ios = text("/hardwareProperties/platform", "/properties/hardware/platform") == Some("iOS");
        // Xcode 27 lists simulators here as well.
        if !reachable || !ios || device["visibilityClass"] == "simulators" {
            continue;
        }
        let name = text("/deviceProperties/name", "/properties/state/name");
        let udid = text("/hardwareProperties/udid", "/properties/hardware/udid");
        let (Some(name), Some(udid)) = (name, udid) else { continue };
        phones.push(Device {
            platform: "ios",
            id: udid.to_owned(),
            name: name.to_owned(),
            kind: "phone",
            // Tauri pairs such a phone itself, so it can take one.
            state: if paired { "connected" } else { "unpaired" },
            os: device["deviceProperties"]["osVersionNumber"].as_str().map(|version| format!("iOS {version}")),
        });
    }
    phones
}

/// The device `--device` names by ID or name, else the only one whose name contains it, or with no
/// `--device`, the only one there is. Letter case and the kind of apostrophe don't matter: iOS
/// writes `Jane’s iPhone`, which is hard to type. `Err` lists the devices it could mean.
pub fn pick(devices: &[Device], wanted: Option<&str>) -> Result<Option<Device>, Vec<Device>> {
    let Some(wanted) = wanted else { return Ok((devices.len() == 1).then(|| devices[0].clone())) };
    if let Some(device) = devices.iter().find(|device| device.id == wanted) {
        return Ok(Some(device.clone()));
    }
    let wanted = plain(wanted);
    let named = |matches: &dyn Fn(&str) -> bool| -> Vec<Device> {
        devices.iter().filter(|device| matches(&plain(&device.name))).cloned().collect()
    };
    let mut found = named(&|name| name == wanted);
    if found.is_empty() {
        found = named(&|name| name.contains(&wanted));
    }
    // Each iOS version has its own simulator of a model, and Tauri takes only the name.
    let one_model = found.iter().all(|device| device.kind == "simulator" && device.name == found[0].name);
    if found.len() > 1 && !one_model {
        return Err(found);
    }
    Ok(found.into_iter().next())
}

/// The connected iPhone Tauri could open the app on instead of `picked`, as it gets only a name. It
/// looks at iPhones before simulators, and takes one whose name has the letters of the wanted name
/// in the same order. Among iPhones, a name that contains the wanted one matches it as well.
pub fn mistaken_for<'a>(picked: &Device, phones: &'a [Device]) -> Option<&'a Device> {
    phones.iter().filter(|phone| phone.id != picked.id).find(|phone| {
        if picked.kind == "phone" {
            return phone.name.contains(&picked.name);
        }
        let name = phone.name.to_lowercase();
        let mut letters = name.chars();
        picked.name.to_lowercase().chars().filter(|c| !c.is_whitespace()).all(|c| letters.any(|letter| letter == c))
    })
}

/// The simulator Tauri would open the app in instead of `picked`, as it gets only a name. Of the
/// simulators whose names contain it, Tauri takes the first by name, then by ID.
pub fn taken_instead<'a>(picked: &Device, simulators: &'a [Device]) -> Option<&'a Device> {
    if picked.is_iphone() {
        return None;
    }
    simulators
        .iter()
        .filter(|simulator| simulator.name.contains(&picked.name))
        .min_by_key(|simulator| (&simulator.name, &simulator.id))
        .filter(|taken| taken.id != picked.id)
}

/// The ID of `app_id`'s process on a booted simulator, or `None` when it doesn't run there.
pub fn app_process(udid: &str, app_id: &str) -> Option<u32> {
    let mut simctl = Command::new(xcrun()?);
    simctl.args(["simctl", "spawn", udid, "launchctl", "list"]);
    let output = output_within(&mut simctl, QUERY_LIMIT).ok()?;
    process_in(&String::from_utf8_lossy(&output.stdout), app_id)
}

/// Each line of `launchctl list` has a process ID, or `-`, an exit status, and a label, which for
/// an app is `UIKitApplication:com.acme.app[4f1c][rb-legacy]`.
fn process_in(list: &str, app_id: &str) -> Option<u32> {
    let label = format!("UIKitApplication:{app_id}[");
    list.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let process = fields.next()?.parse().ok()?;
        fields.nth(1)?.starts_with(&label).then_some(process)
    })
}

fn plain(name: &str) -> String {
    name.replace('\u{2019}', "'").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::{Device, mistaken_for, phones_in, pick, process_in, taken_instead};

    fn device(kind: &'static str, name: &str, id: &str) -> Device {
        Device { platform: "ios", id: id.into(), name: name.into(), kind, state: "connected", os: None }
    }

    /// The name, ID and state of each phone.
    fn seen(json: &str) -> Vec<(String, String, &'static str)> {
        phones_in(json).into_iter().map(|phone| (phone.name, phone.id, phone.state)).collect()
    }

    /// Both files also list an unreachable and a simulated iPhone, and a watch.
    #[test]
    fn phones_are_read_from_both_shapes_of_devicectls_json() {
        let expected = [
            ("Jane\u{2019}s iPhone".to_owned(), "00008110-000A1C2E3F4A801E".to_owned(), "connected"),
            ("Jane's iPad".to_owned(), "00008120-001122334455667E".to_owned(), "connected"),
            ("New iPhone".to_owned(), "00008130-000000000000001E".to_owned(), "unpaired"),
        ];
        assert_eq!(seen(include_str!("../tests/devicectl/xcode-26.json")), expected);
        assert_eq!(seen(include_str!("../tests/devicectl/xcode-27.json")), expected);
        assert!(seen("").is_empty());
        let phone = phones_in(include_str!("../tests/devicectl/xcode-26.json")).remove(0);
        assert_eq!((phone.kind, phone.state, phone.os.as_deref()), ("phone", "connected", Some("iOS 26.1")));
    }

    #[test]
    fn an_apps_process_is_read_from_launchctls_list() {
        let list = "PID\tStatus\tLabel\n\
                    -\t0\tcom.apple.healthd\n\
                    611\t0\tUIKitApplication:com.acme.app.staging[1a2b][rb-legacy]\n\
                    742\t0\tUIKitApplication:com.acme.app[4f1c][rb-legacy]\n\
                    -\t0\tUIKitApplication:com.acme.stopped[9d3e][rb-legacy]\n";
        assert_eq!(process_in(list, "com.acme.app"), Some(742));
        assert_eq!(process_in(list, "com.acme.stopped"), None);
        assert_eq!(process_in(list, "com.acme"), None);
    }

    #[test]
    fn pick_ignores_case_and_the_kind_of_apostrophe() {
        let devices = [
            device("phone", "Meir\u{2019}s iPhone", "00008110-AA"),
            device("simulator", "iPhone 17", "SIM-1"),
            device("simulator", "iPhone 17 Pro", "SIM-2"),
            device("simulator", "iPhone 17 Pro", "SIM-3"),
        ];
        let id = |wanted: &str| pick(&devices, Some(wanted)).map(|device| device.map(|device| device.id));
        assert_eq!(id("meir's iphone"), Ok(Some("00008110-AA".into())));
        assert_eq!(id("MEIR"), Ok(Some("00008110-AA".into())));
        assert_eq!(id("iphone 17"), Ok(Some("SIM-1".into())), "a whole name wins over a part of another");
        assert_eq!(id("17 pro"), Ok(Some("SIM-2".into())), "one model on two iOS versions is one name to Tauri");
        assert_eq!(id("SIM-3"), Ok(Some("SIM-3".into())));
        assert_eq!(id("iPhnoe"), Ok(None));
        assert_eq!(pick(&devices, Some("iphone")).unwrap_err().len(), 4);
        assert!(pick(&devices, None).unwrap().is_none());
        assert_eq!(pick(&devices[..1], None).unwrap().unwrap().id, "00008110-AA");
        // Every new iPhone is called iPhone.
        let twins = [device("phone", "iPhone", "A"), device("phone", "iPhone", "B")];
        assert_eq!(pick(&twins, Some("iPhone")).unwrap_err().len(), 2);
    }

    #[test]
    fn a_name_that_tauri_would_match_to_another_iphone_is_found() {
        let simulator = device("simulator", "iPhone 17", "SIM");
        let phones = |name: &str| [device("phone", name, "PHONE")];
        assert!(mistaken_for(&simulator, &phones("Jane's iPhone 17 Pro")).is_some());
        assert!(mistaken_for(&simulator, &phones("iphone from 2017")).is_some());
        assert!(mistaken_for(&simulator, &phones("Jane's iPhone")).is_none());
        let picked = device("phone", "iPhone", "PICKED");
        assert!(mistaken_for(&picked, &phones("iPhone 2")).is_some());
        assert!(mistaken_for(&picked, &phones("Jane's iPad")).is_none());
        assert!(mistaken_for(&picked, std::slice::from_ref(&picked)).is_none());
    }

    #[test]
    fn tauri_takes_the_simulator_with_the_first_name_and_id() {
        let simulators = [
            device("simulator", "iPhone 17 Pro", "SIM-2"),
            device("simulator", "iPhone 17 Pro", "SIM-1"),
            device("simulator", "iPhone 17", "SIM-3"),
            device("simulator", "Work iPhone 17e", "SIM-4"),
            device("simulator", "iPhone 17e", "SIM-0"),
        ];
        let taken = |at: usize| taken_instead(&simulators[at], &simulators).map(|taken| taken.id.as_str());
        assert_eq!(taken(0), Some("SIM-1"));
        assert_eq!(taken(1), None);
        assert_eq!(taken(4), Some("SIM-4"), "capitals sort first");
        assert_eq!(taken_instead(&device("phone", "iPhone", "PHONE"), &simulators), None);
    }
}
