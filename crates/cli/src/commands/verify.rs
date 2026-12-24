//! `lairport verify`: opens the app, visits its pages, and checks and screenshots each one, so a
//! coding agent can see its work end to end. The runner is a Node script that ships in the CLI
//! (the files in `verify`), the same driver the screenshot check in
//! tests/visual uses.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use clap::ValueEnum;
use miette::{Result, miette};
use serde_json::{Value, json};

use crate::commands::devices::{self, Device};
use crate::commands::sync;
use crate::process::read_lines;
use crate::project::{Project, cannot_remove, cannot_write};
use crate::tauri::PackageManager;
use crate::{Platform, VerifyArgs, android, ios, signals, ui};

const RUNNER: &str = include_str!("../../verify/verify.mjs");
const NAVIGATION: &str = include_str!("../../verify/navigation.mjs");
const DRIVER: &str = include_str!("../../verify/driver.js");

/// Where the screenshots go without `--output`.
pub const OUTPUT: &str = "target/lairport/verify";

/// Marks a folder of screenshots as `verify`'s own, which the next run replaces.
const MARKER: &str = ".lairport-verify";

/// The variable `--password` reads, and the only way the password reaches the runner.
const PASSWORD: &str = "LAIRPORT_VERIFY_PASSWORD";

/// Where `verify` opens the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Target {
    Ios,
    Android,
    /// The desktop app on this computer.
    Desktop,
    /// Chrome at a phone's size, with touch and the app's user agent, for machines without a
    /// simulator or emulator. Pages get the room the Android header and tab bar leave them, and
    /// screenshots show a stand-in for both. Native plugins aren't there.
    Browser,
}

impl Target {
    pub fn platform(self) -> Option<Platform> {
        match self {
            Self::Ios => Some(Platform::Ios),
            Self::Android => Some(Platform::Android),
            Self::Desktop => Some(Platform::Desktop),
            Self::Browser => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Desktop => "desktop",
            Self::Browser => "browser",
        }
    }
}

pub fn run(cwd: &Path, args: VerifyArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let plan = sync::plan(&project, &config, None)?;
    sync::write(&plan)?;
    if !plan.is_empty() {
        ui::success(plan.updated(&project));
    }
    let runner = project.path("target/lairport/verify-runner");
    let settings_file = runner.join("settings.json");
    // Lairport 0.13 and older wrote the --login password here, and an interrupt left it behind.
    std::fs::remove_file(&settings_file).ok();
    check_node()?;

    let (target, device) = pick(&args)?;
    let out = project.root.join(&args.output).join(target.name());
    // The default folder is always verify's own. An interrupted 0.13 run left files there and no marker.
    if project.root.join(&args.output) != project.path(OUTPUT) {
        check_output(&out, &project.root)?;
    }
    let chrome = match target {
        Target::Browser => Some(chrome().ok_or_else(|| {
            miette!(
                code = "verify::no_chrome",
                help = "install Google Chrome or Chromium, or set CHROME_PATH to one",
                "`verify browser` needs Chrome or Chromium, and none was found"
            )
        })?),
        _ => None,
    };
    if target == Target::Browser && args.target.is_none() {
        ui::info("No simulator, emulator, or phone is running, so verify opens the pages in Chrome at a phone's size.");
    }

    let mut paths = args.paths.clone();
    if paths.is_empty() {
        paths.push(config.server.start_path.clone());
        paths.extend(config.tabs.iter().map(|tab| tab.path.clone()));
        paths.extend(config.menu.iter().map(|item| item.path.clone()));
    }
    let mut seen = Vec::new();
    paths.retain(|path| {
        !seen.contains(path) && {
            seen.push(path.clone());
            true
        }
    });

    if out.exists() {
        std::fs::remove_dir_all(&out).map_err(cannot_remove(&out))?;
    }
    std::fs::create_dir_all(&out).map_err(cannot_write(&out))?;
    let marker = out.join(MARKER);
    std::fs::write(&marker, "`lairport verify` wrote this folder, and its next run replaces it.\n")
        .map_err(cannot_write(&marker))?;
    std::fs::create_dir_all(&runner).map_err(cannot_write(&runner))?;
    for (name, contents) in [("verify.mjs", RUNNER), ("navigation.mjs", NAVIGATION), ("driver.js", DRIVER)] {
        let file = runner.join(name);
        std::fs::write(&file, contents).map_err(cannot_write(&file))?;
    }
    let stopped = |error: std::io::Error| {
        miette!(
            code = "verify::runner_failed",
            help = "check that `node --version` works in this terminal, then run this command again",
            "cannot run the verify runner: {error}"
        )
    };
    let platform = if target == Target::Ios { "ios" } else { "android" };
    let scripts = project.npm_scripts();
    let manager = PackageManager::detect(&project.root);
    let settings = json!({
        "root": project.root,
        "out": out,
        "port": args.port,
        "target": target.name(),
        "device": device,
        "lairport": std::env::current_exe().map_err(stopped)?,
        "adb": android::adb_path(),
        "xcrun": ios::xcrun(),
        "chrome": chrome,
        "paths": paths,
        "dark": args.dark,
        "bare": args.bare,
        "nativeChrome": config.chrome_preview(),
        "rules": config.path_configuration()["rules"],
        "login": args.login.as_ref().map(|email| json!({ "email": email })),
        "loginPath": args.login_path,
        "startPath": config.server.start_path,
        "appName": config.app.name,
        "packageManager": manager.name(),
        "hasBuildScript": scripts.iter().any(|s| s == "build"),
        "userAgent": format!(
            "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36 {}",
            // Chrome draws none of a page's header buttons, so the page keeps its own.
            config.user_agent_marker(platform).replace("; actions", "")
        ),
    });
    let _settings = signals::finally({
        let settings_file = settings_file.clone();
        move || drop(std::fs::remove_file(settings_file))
    })?;
    std::fs::write(&settings_file, settings.to_string()).map_err(cannot_write(&settings_file))?;

    let mut command = Command::new("node");
    command
        .arg(runner.join("verify.mjs"))
        .arg(&settings_file)
        .current_dir(&project.root)
        .env_remove(PASSWORD)
        .stdout(Stdio::piped());
    if let (Some(_), Some(password)) = (&args.login, &args.password) {
        command.env(PASSWORD, password);
    }
    // Registered before the runner starts, and locked while it does, so an interrupt can't miss it.
    let node = Arc::new(Mutex::new(None));
    let _stop = signals::on_exit({
        let node = node.clone();
        move || lock(&node).as_mut().into_iter().for_each(stop)
    })?;
    let stdout = {
        let mut node = lock(&node);
        node.insert(command.spawn().map_err(stopped)?).stdout.take().expect("piped")
    };
    read_lines(stdout, |line| {
        let event: Value = serde_json::from_str(&line).unwrap_or_else(|_| json!({ "event": "info", "message": line }));
        let message = event["message"].as_str().unwrap_or_default();
        match (event["event"].as_str(), event["status"].as_str()) {
            (Some("step"), _) => ui::step(message),
            (Some("page"), Some("pass")) => ui::success(format!("{message} passed.")),
            (Some("page"), Some("warn")) => ui::warn(format!("{message} works, with warnings.")),
            (Some("page"), _) => ui::error(format!("{message} failed.")),
            (Some("warn"), _) => ui::warn(message),
            (Some("fail"), _) => ui::error(message),
            _ => ui::info(message),
        }
        true
    });
    let status = lock(&node).as_mut().expect("started above").wait().map_err(stopped)?;
    let results: Value = std::fs::read_to_string(out.join("results.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| {
            miette!(
                code = "verify::runner_failed",
                help = "run it again; if it keeps failing, the output above says why",
                "the verify runner stopped without results ({status})"
            )
        })?;
    report(&results, &project.root);
    Ok(u8::from(results["ok"] != true))
}

fn lock(node: &Mutex<Option<Child>>) -> MutexGuard<'_, Option<Child>> {
    node.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Passes an interrupt on to the runner, and waits while it stops the server, the app, and Chrome,
/// which lead process groups of their own. It gives them 15 seconds.
fn stop(node: &mut Child) {
    // On Windows, Ctrl+C has already reached the runner through the console.
    #[cfg(unix)]
    // SAFETY: the runner is not waited for yet, so its ID is its own.
    unsafe {
        libc::kill(node.id() as i32, libc::SIGTERM);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while matches!(node.try_wait(), Ok(None)) {
        if Instant::now() > deadline {
            let _ = node.kill();
            let _ = node.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Fails unless `out` can be replaced: it's missing, empty, or from an earlier run. Before
/// 0.14, a run left results.json and no marker.
fn check_output(out: &Path, root: &Path) -> Result<()> {
    let empty = || std::fs::read_dir(out).is_ok_and(|mut files| files.next().is_none());
    if !out.exists() || empty() || out.join(MARKER).exists() || out.join("results.json").exists() {
        return Ok(());
    }
    let shown = ui::relative(out, root);
    Err(miette!(
        code = "verify::output_not_empty",
        help = "leave --output out to use target/lairport/verify, pass another folder, or move this one away",
        "verify replaces {shown}, which holds files it didn't write"
    ))
}

/// Prints each page's problems and screenshot, then the outcome.
fn report(results: &Value, root: &Path) {
    let empty = Vec::new();
    let pages = results["pages"].as_array().unwrap_or(&empty);
    for key in ["target", "device", "url", "out", "pages", "problems", "logs"] {
        ui::data(key, &results[key]);
    }
    ui::err_line("");
    for page in pages {
        let dark = if page["dark"] == true { " (dark)" } else { "" };
        let landed = page["landed"].as_str().unwrap_or("nothing");
        let title = page["title"]
            .as_str()
            .filter(|title| !title.is_empty())
            .map(|title| format!(", \"{title}\""))
            .unwrap_or_default();
        ui::heading(format!(
            "{}{dark}  {}",
            page["path"].as_str().unwrap_or_default(),
            ui::dim(format!("{landed}{title}"))
        ));
        for problem in page["problems"].as_array().unwrap_or(&empty) {
            let message = problem["message"].as_str().unwrap_or_default();
            match problem["level"].as_str() {
                Some("fail") => ui::error(message),
                Some("info") => ui::info(message),
                _ => ui::warn(message),
            }
        }
        let dialogs = page["dialogs"].as_array().unwrap_or(&empty).iter().map(|dialog| &dialog["screenshot"]);
        for file in std::iter::once(&page["screenshot"]).chain(dialogs).filter_map(Value::as_str) {
            ui::err_line(format_args!("  {}", ui::dim(ui::relative(Path::new(file), root))));
        }
    }
    let failed = pages
        .iter()
        .filter(|page| {
            page["problems"].as_array().is_some_and(|problems| problems.iter().any(|p| p["level"] == "fail"))
        })
        .count();
    let out = ui::relative(Path::new(results["out"].as_str().unwrap_or_default()), root);
    ui::err_line("");
    if results["ok"] == true {
        ui::success(format!(
            "Checked {} on {}. Screenshots and logs are in {out}.",
            count(pages.len(), "page"),
            where_(results)
        ));
    } else if pages.is_empty() {
        ui::error(format!("Verify couldn't check any page. The logs in {out} say why."));
    } else if failed == 0 {
        // Every page passed, so the failure is one of the run's own, such as logging in.
        let problem = results["problems"]
            .as_array()
            .and_then(|problems| problems.iter().find(|p| p["level"] == "fail"))
            .and_then(|p| p["message"].as_str())
            .unwrap_or("a step before the pages failed");
        ui::error(format!("Verify failed: {problem} Screenshots and logs are in {out}."));
    } else {
        ui::error(format!(
            "{} of {} failed on {}. Screenshots and logs are in {out}.",
            failed,
            count(pages.len(), "page"),
            where_(results)
        ));
    }
}

fn where_(results: &Value) -> String {
    match results["device"]["name"].as_str() {
        Some(name) => name.to_owned(),
        None => "Chrome at a phone's size".to_owned(),
    }
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// The target and device: the ones asked for, else the only running simulator, emulator, or
/// phone, else the browser.
fn pick(args: &VerifyArgs) -> Result<(Target, Option<Device>)> {
    if args.target == Some(Target::Browser) {
        return Ok((Target::Browser, None));
    }
    if args.target == Some(Target::Desktop) {
        let desktop = devices::list().into_iter().find(|device| device.platform == "desktop");
        return Ok((Target::Desktop, desktop));
    }
    let platform = args.target.and_then(Target::platform);
    match devices::pick(platform, args.device.as_deref()) {
        Ok(device) if device.is_iphone() => Err(miette!(
            code = "verify::needs_simulator",
            help = "start one with `lairport dev ios --device simulator`, then run `lairport verify ios`, or run `lairport verify browser` to check the pages in Chrome",
            "{} is not a simulator, and on iOS verify opens the app only in a simulator",
            device.name
        )),
        Ok(device) => {
            let target = if device.platform() == Platform::Ios { Target::Ios } else { Target::Android };
            Ok((target, Some(device)))
        }
        Err(candidates)
            if args.target.is_none() && args.device.is_none() && !candidates.iter().any(Device::running) =>
        {
            Ok((Target::Browser, None))
        }
        Err(candidates) => {
            let running: Vec<String> = candidates
                .iter()
                .filter(|device| device.running())
                .map(|device| format!("{} ({})", device.name, device.id))
                .collect();
            Err(match (&args.device, running.len()) {
                (Some(wanted), _) => miette!(
                    code = "verify::unknown_device",
                    help = "run `lairport devices` to list them, and pass a running one's name or ID",
                    "no running simulator, emulator, or phone is called `{wanted}`"
                ),
                (None, 0) => miette!(
                    code = "verify::no_device",
                    help = "boot a simulator or start an emulator (`lairport devices` lists them), or run `lairport verify browser` to check the pages in Chrome",
                    "no {} simulator, emulator, or phone is running",
                    platform.map_or("", Platform::name)
                ),
                (None, _) => miette!(
                    code = "verify::several_devices",
                    help = "pass the one to use with --device",
                    "{} devices are running: {}",
                    running.len(),
                    running.join(", ")
                ),
            })
        }
    }
}

/// The runner needs Node 22 or newer, which Laravel Rust needs too.
fn check_node() -> Result<()> {
    let version = Command::new("node").arg("--version").output().ok().filter(|output| output.status.success());
    let major = version.as_ref().and_then(|output| {
        String::from_utf8_lossy(&output.stdout).trim().trim_start_matches('v').split('.').next()?.parse::<u32>().ok()
    });
    match major {
        Some(major) if major >= 22 => Ok(()),
        _ => Err(miette!(
            code = "verify::no_node",
            help = "install Node 22 or 24 from https://nodejs.org",
            "verify runs on Node 22 or newer, which this machine doesn't have"
        )),
    }
}

/// Chrome or Chromium: CHROME_PATH, then the usual places on each OS, then browsers that test
/// tools such as agent-browser and Playwright download.
fn chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CHROME_PATH").map(PathBuf::from).filter(|path| path.is_file()) {
        return Some(path);
    }
    let on_path = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome", "msedge"];
    let paths =
        std::env::var_os("PATH").map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>()).unwrap_or_default();
    for name in on_path {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        if let Some(found) = paths.iter().map(|dir| dir.join(&file)).find(|path| path.is_file()) {
            return Some(found);
        }
    }
    let mut known: Vec<PathBuf> = vec![
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
        "/Applications/Chromium.app/Contents/MacOS/Chromium".into(),
    ];
    for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(variable).map(PathBuf::from) {
            known.push(dir.join("Google/Chrome/Application/chrome.exe"));
            known.push(dir.join("Microsoft/Edge/Application/msedge.exe"));
        }
    }
    if let Some(home) = std::env::home_dir() {
        for (dir, file) in [(".agent-browser/browsers", "chrome"), (".cache/ms-playwright", "chrome-linux/chrome")] {
            let mut found: Vec<PathBuf> = std::fs::read_dir(home.join(dir))
                .map(|entries| entries.flatten().map(|entry| entry.path().join(file)).collect())
                .unwrap_or_default();
            found.sort();
            known.extend(found.into_iter().rev());
        }
    }
    known.into_iter().find(|path| path.is_file())
}
