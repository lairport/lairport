//! `lairport screenshot`: saves what a simulator, emulator, or phone shows right now, such as the
//! app while `lairport dev android` runs, so a coding agent can look at it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use miette::{Result, miette};

use crate::commands::devices::{self, Device};
use crate::process::output_within;
use crate::project::cannot_write;
use crate::{Platform, ScreenshotArgs, android, ios, ui};

pub fn run(cwd: &Path, args: ScreenshotArgs) -> Result<u8> {
    if args.platform == Some(Platform::Desktop) {
        return Err(miette!(
            code = "screenshot::desktop",
            help = "run `lairport verify desktop`, which opens the desktop app and screenshots its window",
            "screenshot captures a simulator, emulator, or phone, not this computer's screen"
        ));
    }
    let device =
        devices::pick(args.platform, args.device.as_deref()).map_err(|candidates| no_device(&args, &candidates))?;
    if device.is_iphone() {
        return Err(needs_simulator(&device));
    }
    let file = match args.output {
        Some(file) => cwd.join(file),
        None => {
            let seconds =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
            let root = crate::project::Project::find(cwd).map_or_else(|_| cwd.to_path_buf(), |project| project.root);
            root.join(format!("target/lairport/screenshots/{}-{seconds}.png", device.platform))
        }
    };
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
    }
    capture(&device, &file)?;
    ui::data("path", file.display().to_string());
    ui::data("device", &device);
    ui::success(format!("Saved a screenshot of {} to {}.", device.name, file.display()));
    if !ui::json() {
        ui::out_line(file.display());
    }
    Ok(0)
}

/// Writes the device's screen to `file` as a PNG.
pub fn capture(device: &Device, file: &PathBuf) -> Result<()> {
    let failed = |why: &str| {
        miette!(
            code = "screenshot::failed",
            help = "check that the device is unlocked and still running with `lairport devices`",
            "couldn't take a screenshot of {}: {why}",
            device.name
        )
    };
    let mut command = match device.platform() {
        Platform::Android => {
            let mut adb = Command::new(android::adb_path());
            adb.args(["-s", &device.id, "exec-out", "screencap", "-p"]);
            adb
        }
        _ => {
            let mut simctl = Command::new(ios::xcrun().unwrap_or_else(|| "xcrun".into()));
            simctl.args(["simctl", "io", &device.id, "screenshot", "--type=png"]).arg(file);
            simctl
        }
    };
    let output = output_within(&mut command, Duration::from_secs(30)).map_err(|error| failed(&error.to_string()))?;
    if device.platform() == Platform::Android && output.status.success() && output.stdout.starts_with(b"\x89PNG") {
        std::fs::write(file, &output.stdout).map_err(cannot_write(file))?;
    }
    if !output.status.success() || !file.exists() {
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(())
}

fn needs_simulator(iphone: &Device) -> miette::Report {
    miette!(
        code = "screenshot::needs_simulator",
        help = "start one with `lairport dev ios --device simulator`, then run `lairport screenshot ios`, or press the side button and volume up on the iPhone",
        "{} is not a simulator, and on iOS screenshot captures only a simulator",
        iphone.name
    )
}

fn no_device(args: &ScreenshotArgs, candidates: &[Device]) -> miette::Report {
    let running: Vec<String> = candidates
        .iter()
        .filter(|device| device.running())
        .map(|device| format!("{} ({})", device.name, device.id))
        .collect();
    if args.device.is_none()
        && running.is_empty()
        && args.platform != Some(Platform::Android)
        && let Some(iphone) = devices::ios().iter().find(|device| device.is_iphone())
    {
        return needs_simulator(iphone);
    }
    match (&args.device, running.as_slice()) {
        (Some(wanted), _) => miette!(
            code = "screenshot::unknown_device",
            help = "run `lairport devices` to list them, and pass a running one's name or ID",
            "no simulator, emulator, or phone is called `{wanted}`"
        ),
        (None, []) => miette!(
            code = "screenshot::no_device",
            help = "start a simulator or emulator, or run `lairport dev ios` or `lairport dev android`, which starts one; without one, `lairport verify browser` screenshots your pages",
            "no simulator, emulator, or phone is running"
        ),
        (None, several) => miette!(
            code = "screenshot::several_devices",
            help = format!(
                "pass the one to capture with --device, such as `--device {}`",
                candidates.iter().find(|device| device.running()).map_or("", |device| device.id.as_str())
            ),
            "{} devices are running: {}",
            several.len(),
            several.join(", ")
        ),
    }
}
