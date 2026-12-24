//! `lairport dev`: runs the app's server, queue worker, and Vite, plus the Tauri dev loop or a QR
//! code, and stops them all together. They serve on the LAN only when a phone needs it, and on
//! 127.0.0.1 for the desktop, a phone over USB, an emulator, a simulator, or a tunnel.

use std::cell::Cell;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use lairport_config::{Config, DESKTOPS, Os};
use miette::{Result, miette};
use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};
use serde_json::json;

use crate::android::{self, Device};
use crate::commands::{devices, sync};
use crate::http::agent_waiting;
use crate::process::{Cause, Log, Process, QUERY_LIMIT, output_within, read_lines, shell_quote, stop};
use crate::project::{
    DevMarker, DevState, KEY_GENERATE, Project, cannot_write, host, local_url, on_this_machine, refuse_credentials,
    write_atomic,
};
use crate::tauri::{self, BUILD_DIR, PackageManager, Probe};
use crate::tunnel::{Provider, Tunnel};
use crate::{DevArgs, Platform, ios, signals, ui};

/// Where phones reach this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub host: String,
    pub port: u16,
    pub vite_port: u16,
    /// The Android device reached over USB with `adb reverse`, which maps the phone's own
    /// `127.0.0.1` ports to this machine. It works on Wi-Fi that isolates devices, and the page
    /// is a secure context, so camera and microphone streams work as in release builds.
    pub usb: Option<Device>,
    /// The Android device the app opens on, over USB or the network.
    pub android: Option<Device>,
    /// The local Reverb server, when `.env` broadcasts through one.
    pub reverb: Option<Reverb>,
    /// The network interface `host` was picked from, when `dev.host` is `auto`.
    pub interface: Option<String>,
    /// The tunnel's public address, which pages load from instead, with `--tunnel`.
    pub public_url: Option<String>,
}

/// A Reverb server on this machine, from `BROADCAST_CONNECTION=reverb` with a local `REVERB_HOST`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reverb {
    /// The port pages connect to: `REVERB_PORT`, which Vite passes to Echo.
    pub port: u16,
    /// The port the server listens on: `REVERB_SERVER_PORT`.
    pub server_port: u16,
    /// Whether dev starts it: not with `--no-server`.
    pub started: bool,
}

/// The loopback address pages load from over USB. Not `localhost`, which may resolve to `::1`
/// where Vite listens only on IPv4, or the other way round.
const LOOPBACK: &str = "127.0.0.1";

impl Endpoints {
    pub fn app_url(&self) -> String {
        if let Some(url) = &self.public_url {
            return url.clone();
        }
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        format!("http://{host}:{}", self.port)
    }

    /// Whether only this machine reaches the servers. A tunnel and `adb reverse` connect from it.
    fn private(&self) -> bool {
        self.public_url.is_some() || [LOOPBACK, "localhost", "::1"].contains(&self.host.as_str())
    }

    /// Whether a phone loads the app over plain http from this machine's address on the network.
    fn http_over_network(&self) -> bool {
        let url = self.app_url();
        url.starts_with("http://") && !on_this_machine(&url)
    }

    /// The address the servers listen on: only this machine's own, unless a device reaches them
    /// over the network.
    fn bind_host(&self) -> &'static str {
        if self.private() { LOOPBACK } else { "0.0.0.0" }
    }
}

/// The device `--device` names for each phone platform.
#[derive(Debug, Default)]
pub struct Wanted {
    ios: Option<String>,
    android: Option<String>,
}

/// Gives each `--device` to its platform. With both iOS and Android, that is the one with a device
/// of that name.
fn wanted_devices(args: &DevArgs) -> Result<Wanted> {
    let phones: Vec<Platform> = args.platforms.iter().copied().filter(|platform| platform.is_phone()).collect();
    let mut wanted = Wanted::default();
    if args.device.is_empty() {
        return Ok(wanted);
    }
    if phones.is_empty() {
        return Err(miette!(
            code = "dev::device_for_phones",
            help = "the desktop app opens on this computer; drop --device",
            "--device picks a phone, simulator, or emulator"
        ));
    }
    if let ([platform], [device]) = (phones.as_slice(), args.device.as_slice()) {
        match platform {
            Platform::Ios => wanted.ios = Some(device.clone()),
            _ => wanted.android = Some(device.clone()),
        }
        return Ok(wanted);
    }
    let too_many = |what: String| {
        miette!(
            code = "dev::too_many_devices",
            help = "pass --device once for each platform, such as `lairport dev ios android --device simulator --device emulator`",
            "{what}"
        )
    };
    if args.device.len() > phones.len() {
        let names: Vec<&str> = phones.iter().map(|platform| platform.name()).collect();
        return Err(too_many(format!("--device is given {} times for {}", args.device.len(), names.join(" and "))));
    }

    let (connected, avds, apple) = (android::devices(), android::avd_names(), devices::apple());
    let mut either = Vec::new();
    for device in &args.device {
        let on_android = device == "emulator"
            || (device != "simulator"
                && (avds.contains(device) || !matches!(android::pick(&connected, Some(device)), Ok(None))));
        // Without Xcode there is no list to look in. The error for that comes later, and says so.
        let on_ios = device == "simulator"
            || (device != "emulator"
                && match ios::xcrun() {
                    Some(_) => !matches!(ios::pick(&apple, Some(device)), Ok(None)),
                    None => !on_android,
                });
        let place = match (on_ios, on_android) {
            (true, true) => {
                either.push(device);
                continue;
            }
            (true, false) => &mut wanted.ios,
            (false, true) => &mut wanted.android,
            (false, false) => {
                return Err(miette!(
                    code = "dev::unknown_device",
                    help = "run `lairport devices` to see the names you can pass",
                    "no phone, simulator, or emulator is called `{device}`"
                ));
            }
        };
        if let Some(other) = place.replace(device.clone()) {
            let platform = if on_ios { Platform::Ios } else { Platform::Android };
            return Err(too_many(format!("`{other}` and `{device}` are both for {}", platform.name())));
        }
    }
    for device in either {
        match (&wanted.ios, &wanted.android) {
            (Some(_), None) => wanted.android = Some(device.clone()),
            (None, Some(_)) => wanted.ios = Some(device.clone()),
            _ => {
                return Err(miette!(
                    code = "dev::ambiguous_device",
                    help = "pass more of the name, or the ID that `lairport devices` shows",
                    "`{device}` matches a device for iOS and one for Android"
                ));
            }
        }
    }
    Ok(wanted)
}

/// The host, ports, and processes for a `dev` run. Pure apart from reading `.env` and the LAN
/// address, so `--dry-run` and the tests see exactly what runs. `public_url` is the tunnel's
/// address with `--tunnel`, and `ios` the device `dev ios` opens the app on.
fn plan(
    project: &Project,
    config: &Config,
    args: &DevArgs,
    wanted_devices: &Wanted,
    public_url: Option<&str>,
    ios: Option<&devices::Device>,
) -> Result<(Endpoints, Vec<Process>)> {
    let env = project.env();
    // A connected Android phone or emulator is reached over USB unless --host says otherwise. With
    // --tunnel, pages come through the tunnel, and USB still carries Reverb.
    let on_android = args.platforms.contains(&Platform::Android);
    let devices = if on_android { android::devices() } else { Vec::new() };
    let wanted = wanted_devices.android.as_deref().filter(|wanted| !android::any_emulator(Some(wanted)));
    let device = android::pick(&devices, wanted).map_err(|matches| {
        let list: Vec<String> = matches.iter().map(named).collect();
        miette!(
            code = "dev::ambiguous_device",
            help = format!("pass more of the name, or the serial, such as `--device {}`", matches[0].serial),
            "`{}` matches {} devices: {}",
            wanted.unwrap_or_default(),
            matches.len(),
            list.join(", ")
        )
    })?;
    // Tauri asks which device to use when it cannot tell, and `dev` cannot answer: its output
    // is piped, so the prompt repeats forever. Choose here, or say how to.
    // An emulator that isn't running yet is started by `run`, before the plan.
    let stopped_emulator = wanted.is_some_and(|wanted| android::avd_names().iter().any(|avd| avd == wanted));
    if on_android
        && device.is_none()
        && ((wanted.is_some() && !stopped_emulator) || (wanted.is_none() && devices.len() > 1))
    {
        let list: Vec<String> = devices.iter().map(named).collect();
        let example = devices.first().map_or("emulator".to_owned(), |device| shell_quote(&device.name));
        return Err(match wanted {
            Some(wanted) => miette!(
                code = "dev::unknown_device",
                help = if devices.is_empty() {
                    "connect it with USB debugging on, or pass `--device emulator` to start an emulator".to_owned()
                } else {
                    format!(
                        "pass one of them, such as `--device {example}`, or `--device emulator` to start an emulator"
                    )
                },
                "no connected device is called `{wanted}`; connected: {}",
                if list.is_empty() { "none".to_owned() } else { list.join(", ") }
            ),
            None => miette!(
                code = "dev::several_devices",
                help = format!("pass the one to use, such as `--device {example}`"),
                "{} Android devices are connected: {}",
                devices.len(),
                list.join(", ")
            ),
        });
    }
    // adb's own error for these comes after the whole build and doesn't say what to do (catalog DEV-16).
    if let Some(device) = &device
        && let Some(installed) = android::installed(&device.serial, &config.app.id)
        && (!installed.debuggable || installed.version_code > u64::from(config.app.build))
    {
        let (what, code) = if installed.debuggable {
            ("a newer build", "dev::newer_build_installed")
        } else {
            ("a release build", "dev::release_installed")
        };
        return Err(miette!(
            code = code,
            help = format!(
                "uninstall it with `{} -s {} uninstall {}`, which also deletes the app's data on the device",
                android::adb_path().display(),
                device.serial,
                config.app.id
            ),
            "{} has {what} of {} installed (build {}), which a dev build (build {}) cannot replace",
            device.name,
            config.app.name,
            installed.version_code,
            config.app.build
        ));
    }
    let tauri_devices = Wanted {
        ios: wanted_devices.ios.clone(),
        android: tauri_device(&devices, device.as_ref(), wanted_devices.android.as_deref())?,
    };
    // The iOS simulator shares this machine's network, and 127.0.0.1 keeps pages a secure context,
    // which camera and clipboard APIs need, and working without Wi-Fi.
    let on_this_machine = |platform: &Platform| match platform {
        Platform::Ios => ios.is_some_and(|device| !device.is_iphone()),
        Platform::Android => device.is_some(),
        Platform::Desktop => true,
    };
    // Every app loads one APP_URL, so a single phone on the network moves them all there.
    let private = !args.platforms.is_empty() && args.platforms.iter().all(on_this_machine);
    let (host, interface) = match args.host.as_deref().unwrap_or(&config.dev.host) {
        _ if public_url.is_some() || (private && args.host.is_none()) => (LOOPBACK.to_owned(), None),
        "auto" => {
            let (interface, address) = lan_address()?;
            (address.to_string(), Some(interface))
        }
        host => (host.to_owned(), None),
    };
    let usb = device.clone().filter(|_| args.host.is_none() && host == LOOPBACK);
    let port = server_port(&env, config, args)?;
    let reverb = reverb(project, &env, args.no_server)?;
    let public_url = public_url.map(str::to_owned);
    let endpoints =
        Endpoints { host, port, vite_port: config.dev.vite_port, usb, android: device, reverb, interface, public_url };
    let url = endpoints.app_url();

    let mut processes = Vec::new();
    if !args.no_server {
        let scripts = project.npm_scripts();
        // dev:queue is optional: an app without queued jobs may have removed it.
        for script in ["dev:server", "dev:vite"] {
            if !scripts.iter().any(|s| s == script) {
                return Err(miette!(
                    code = "dev::missing_script",
                    help = format!(
                        "lairport dev runs the dev:server and dev:vite scripts from a `laravel new --rust` app; add them back to package.json, or pass --no-server and run your server yourself with SERVER_HOST={}",
                        endpoints.bind_host()
                    ),
                    "package.json has no `{script}` script"
                ));
            }
        }
        let manager = PackageManager::detect(&project.root);
        let mut server_env = vec![
            ("SERVER_HOST".to_owned(), endpoints.bind_host().to_owned()),
            ("SERVER_PORT".to_owned(), port.to_string()),
            ("APP_URL".to_owned(), url.clone()),
        ];
        // laravel-rust 0.3 closes connections idle for 75 seconds, while a tunnel keeps them for
        // longer (cloudflared 90), so the tunnel would send a request down a closed connection.
        if endpoints.public_url.is_some() {
            server_env.push(("SERVER_IDLE_TIMEOUT".to_owned(), "0".to_owned()));
        }
        let npm = |name, script: &str, extra: Vec<String>, env: Vec<(String, String)>, color| Process {
            name,
            program: manager.name().into(),
            args: manager.run_args(script, &extra),
            env,
            unset: Vec::new(),
            dir: String::new(),
            color,
            quiet: false,
        };
        processes.push(npm("server", "dev:server", vec![], server_env.clone(), AnsiColors::Blue));
        if scripts.iter().any(|s| s == "dev:queue") {
            processes.push(npm("queue", "dev:queue", vec![], server_env.clone(), AnsiColors::Green));
        }
        // Whatever else the app's own `npm run dev` starts, such as a scheduler, runs here too.
        let reverb_started = endpoints.reverb.as_ref().is_some_and(|reverb| reverb.started);
        let ours = |script: &str| {
            ["dev:server", "dev:queue", "dev:vite"].contains(&script) || (reverb_started && script == "dev:reverb")
        };
        // One of them may run a Reverb that dev doesn't count as local, which would listen on every
        // interface. One that pages reach over the network keeps the address it has.
        let mut script_env = server_env.clone();
        if !reverb_on_network(&env) {
            script_env.insert(0, ("REVERB_SERVER_HOST".to_owned(), endpoints.bind_host().to_owned()));
        }
        for script in dev_scripts(project).into_iter().filter(|script| !ours(script)) {
            let name: &'static str = Box::leak(script.trim_start_matches("dev:").to_owned().into_boxed_str());
            processes.push(npm(name, &script, vec![], script_env.clone(), AnsiColors::BrightBlue));
        }
        let mut vite_env = vec![("APP_URL".to_owned(), url.clone())];
        if let Some(reverb) = endpoints.reverb.as_ref().filter(|reverb| reverb.started) {
            let port = reverb.server_port.to_string();
            let mut process = match scripts.iter().any(|s| s == "dev:reverb") {
                true => {
                    let host = ("REVERB_SERVER_HOST".to_owned(), endpoints.bind_host().to_owned());
                    npm("reverb", "dev:reverb", vec![], vec![host], AnsiColors::Cyan)
                }
                false => {
                    let start = ["reverb:start", "--host", endpoints.bind_host(), "--port", &port];
                    let mut args = project.server_command(&start);
                    args.insert(1, "--quiet".to_owned());
                    Process::new("reverb", "cargo", &args.iter().map(String::as_str).collect::<Vec<_>>(), "")
                }
            };
            process.color = AnsiColors::Cyan;
            processes.push(process);
            if endpoints.public_url.is_some() && endpoints.usb.is_none() {
                ui::warn(
                    "Reverb runs on this machine, which a phone reaches through the tunnel only for pages. Connect it over USB for live updates.",
                );
            }
            // Vite lets variables already in its environment win over `.env`, so Echo connects to
            // this machine at the address the phone uses rather than `localhost`, which is the phone.
            vite_env.push(("VITE_REVERB_HOST".to_owned(), endpoints.host.clone()));
        }
        // A tunnel reaches one port, the server's, so assets are built into public/build, which the
        // server serves, and rebuilt on each save instead of served by Vite's dev server.
        if endpoints.public_url.is_some() {
            processes.push(npm("vite", "build", vec!["--watch".into()], vite_env, AnsiColors::Magenta));
            return Ok(finish(project, config, args, endpoints, processes, tauri_devices));
        }
        // laravel-vite-plugin writes this host into public/hot, so pages load scripts and HMR from
        // an address the phone can reach. It also allows APP_URL as a CORS origin.
        processes.push(npm(
            "vite",
            "dev:vite",
            vec![
                "--host".into(),
                endpoints.host.clone(),
                "--port".into(),
                endpoints.vite_port.to_string(),
                "--strictPort".into(),
            ],
            vite_env,
            AnsiColors::Magenta,
        ));
    }

    Ok(finish(project, config, args, endpoints, processes, tauri_devices))
}

/// Adds the Tauri dev loop for each platform, which opens the app at `endpoints`.
fn finish(
    project: &Project,
    config: &Config,
    args: &DevArgs,
    endpoints: Endpoints,
    mut processes: Vec<Process>,
    mut tauri_devices: Wanted,
) -> (Endpoints, Vec<Process>) {
    let url = endpoints.app_url();
    for &platform in &args.platforms {
        // Point the app at this machine and let the LAN origin call native code, without writing
        // either into tauri.conf.json. The window opens the LAN URL itself rather than through
        // `devUrl`: Tauri serves a localhost or IP `devUrl` through its own protocol on phones,
        // and Android's WebView and WKWebView drop Set-Cookie on those responses, so sessions
        // and CSRF tokens never stuck and every form POST failed its CSRF check.
        let origin = [format!("{url}/*")];
        let (os, built) = match platform {
            Platform::Ios => (Os::Ios, config.ios_tauri_config()),
            Platform::Android => (Os::Android, config.tauri_config()),
            Platform::Desktop => (desktop_os(), config.desktop_tauri_config(desktop_os().name())),
        };
        let mut capabilities = config.tauri_config()["app"]["security"]["capabilities"].take();
        // Only the system it builds: Tauri refuses a permission of a plugin that isn't in the app.
        capabilities.as_array_mut().expect("a list of names").extend(config.capabilities("dev", &origin, &[os]));
        // Tauri merges `--config` after tauri.<os>.conf.json and replaces the whole list of windows,
        // so this starts from the window a build has.
        let mut window = built["app"]["windows"][0].clone();
        window["url"] = json!(format!("{url}{}", config.server.start_path));
        let mut overrides = json!({
            "app": {
                "windows": [window],
                "security": { "capabilities": capabilities },
            },
        });
        // The Tauri CLI opens the desktop app only once `devUrl` answers. The desktop WebView loads
        // it directly, without the phones' protocol and its dropped cookies.
        if platform == Platform::Desktop {
            overrides["build"] = json!({ "devUrl": url });
        }
        if platform == Platform::Ios && endpoints.http_over_network() {
            overrides["bundle"] = json!({ "iOS": { "infoPlist": dev_info_plist(project) } });
        }
        let mut tauri = tauri::process(project, platform.tauri(), &platform.tauri_args("dev"));
        if args.platforms.len() > 1 {
            tauri::apart(&mut tauri, project, platform.tauri());
        }
        tauri.args.extend(match platform {
            Platform::Ios => tauri_devices.ios.take(),
            Platform::Android => tauri_devices.android.take(),
            Platform::Desktop => None,
        });
        tauri.args.extend(["--config".to_owned(), overrides.to_string()]);
        tauri.color = AnsiColors::Yellow;
        processes.push(tauri);
    }
    (endpoints, processes)
}

/// The system the desktop app is built for: this computer's.
fn desktop_os() -> Os {
    DESKTOPS.iter().copied().find(|os| os.name() == std::env::consts::OS).unwrap_or(Os::Linux)
}

/// The `Info.plist` entries an iPhone needs to load the app from this computer, which Tauri merges
/// into the Xcode project's. `sync` takes them out again after `dev`.
fn dev_info_plist(project: &Project) -> PathBuf {
    project.path(BUILD_DIR).join("dev-ios.plist")
}

/// Stops when the app's Tauri doesn't know `bundle.iOS.infoPlist`: its CLI and its build script
/// refuse a setting they don't know. A missing CLI is reported later, with how to install it.
fn require_info_plist_support(project: &Project) -> Result<()> {
    if let Probe::Version(text) = tauri::probe(project)
        && tauri::cli_version(&text).is_some_and(|version| version < (2, 9))
    {
        return Err(miette!(
            code = "dev::old_tauri",
            help = format!(
                "run `{}`, then `cargo update -p tauri-utils` in {}",
                PackageManager::detect(&project.root).add_dev(),
                project.native_dir_name()
            ),
            "`lairport dev ios` over your network needs Tauri CLI 2.9 or later; this app has {}",
            text.split_whitespace().last().unwrap_or_default()
        ));
    }
    let old = |version: &String| semver::Version::parse(version).is_ok_and(|v| (v.major, v.minor) < (2, 8));
    if let Some(version) = project.native_locked("tauri-utils").into_iter().map(|(version, _)| version).find(old) {
        return Err(miette!(
            code = "dev::old_tauri",
            help = format!("run `cargo update -p tauri-utils` in {}", project.native_dir_name()),
            "`lairport dev ios` over your network needs tauri-utils 2.8 or later; this app has {version}"
        ));
    }
    Ok(())
}

/// The `dev:*` scripts the app's `dev` script runs, such as `concurrently "npm run dev:server" …`,
/// in order and without repeats.
fn dev_scripts(project: &Project) -> Vec<String> {
    let commands = project.npm_script_commands();
    let Some((_, dev)) = commands.iter().find(|(name, _)| name == "dev") else { return Vec::new() };
    let words: Vec<&str> =
        dev.split(|c: char| c.is_whitespace() || c == '"' || c == '\'').filter(|w| !w.is_empty()).collect();
    let mut scripts: Vec<String> = Vec::new();
    for pair in words.windows(2) {
        if pair[0] == "run"
            && pair[1].starts_with("dev:")
            && commands.iter().any(|(name, _)| name == pair[1])
            && !scripts.iter().any(|s| s == pair[1])
        {
            scripts.push(pair[1].to_owned());
        }
    }
    scripts
}

/// The Reverb server `.env` broadcasts through, when it runs on this machine. A remote one, such
/// as Laravel Cloud's, needs nothing from dev.
fn reverb(project: &Project, env: &HashMap<String, String>, no_server: bool) -> Result<Option<Reverb>> {
    let var = |key: &str| std::env::var(key).ok().or_else(|| env.get(key).cloned());
    if var("BROADCAST_CONNECTION").as_deref() != Some("reverb") {
        return Ok(None);
    }
    if !matches!(var("REVERB_HOST").as_deref(), None | Some("" | "localhost" | "127.0.0.1" | "0.0.0.0")) {
        return Ok(None);
    }
    let port = |key: &str| match var(key).filter(|text| !text.is_empty()) {
        None => Ok(8080),
        Some(text) => text.parse::<u16>().map_err(|_| {
            miette!(
                code = "dev::invalid_port",
                help = format!("set {key} in .env to a port number such as 8080"),
                "{key} in .env is `{text}`, not a port"
            )
        }),
    };
    let reverb = Reverb { port: port("REVERB_PORT")?, server_port: port("REVERB_SERVER_PORT")?, started: !no_server };
    // With --no-server, the developer runs Reverb themselves, so only forward its port.
    if !no_server && !project.laravel_features().iter().any(|feature| feature == "reverb") {
        ui::warn(format!(
            "BROADCAST_CONNECTION is reverb, but laravel-rust is missing its `reverb` feature, so dev won't start Reverb on port {}. Add \"reverb\" to its features in Cargo.toml.",
            reverb.server_port
        ));
        return Ok(None);
    }
    Ok(Some(reverb))
}

/// Whether `REVERB_HOST` is an address or `.local` name on the network, where pages connect to it.
fn reverb_on_network(env: &HashMap<String, String>) -> bool {
    let reverb = std::env::var("REVERB_HOST").ok().or_else(|| env.get("REVERB_HOST").cloned()).unwrap_or_default();
    host(&reverb).is_some_and(|(name, address)| match address {
        Some(address) => !address.is_loopback() && !address.is_unspecified(),
        None => name.ends_with(".local"),
    })
}

/// Whether the app trusts a proxy's `X-Forwarded-Proto`. A tunnel forwards https from this
/// machine, and Laravel Rust drops those headers from proxies it doesn't trust.
fn trusts_proxies(project: &Project) -> bool {
    std::fs::read_to_string(project.path(&project.server_path("src/app.rs")))
        .map_or(true, |app| crate::source::without_comments(&app, b"\"").contains("trust_proxies"))
}

/// The phone's server, Vite, and Reverb ports and this machine's for each, as adb writes them,
/// such as `tcp:8000`.
fn usb_ports(endpoints: &Endpoints) -> Vec<(String, String)> {
    let reverb = endpoints.reverb.as_ref().map(|reverb| (reverb.port, reverb.server_port));
    [(endpoints.port, endpoints.port), (endpoints.vite_port, endpoints.vite_port)]
        .into_iter()
        .chain(reverb)
        .map(|(phone, here)| (format!("tcp:{phone}"), format!("tcp:{here}")))
        .collect()
}

/// The `adb reverse` commands that map each of [`usb_ports`] to this machine.
fn reverse(endpoints: &Endpoints, remove: bool) -> Vec<Process> {
    let Some(device) = &endpoints.usb else { return Vec::new() };
    let adb = android::adb_path().display().to_string();
    usb_ports(endpoints)
        .into_iter()
        .map(|(phone, here)| {
            let args: Vec<&str> = if remove {
                vec!["-s", &device.serial, "reverse", "--remove", &phone]
            } else {
                vec!["-s", &device.serial, "reverse", &phone, &here]
            };
            Process::new("adb", &adb, &args, "")
        })
        .collect()
}

/// Runs one of the [`reverse`] commands, which adb answers at once unless it is stuck.
fn set_forward(project: &Project, forward: &Process) -> Result<()> {
    let why = match output_within(&mut forward.command(project), QUERY_LIMIT) {
        Ok(output) if output.status.success() => return Ok(()),
        Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        Err(error) => error.to_string(),
    };
    Err(miette!(
        code = "dev::usb_forward_failed",
        help = format!(
            "reconnect the phone, run `{} kill-server`, then run this command again; or pass --host with this machine's address to use Wi-Fi",
            shell_quote(&forward.program)
        ),
        "cannot forward the phone's ports over USB with `{}`: {why}",
        forward.display()
    ))
}

/// Sets the forwards again when the phone lost them, as it does when its cable is unplugged, and
/// says when it goes away and comes back. Dropping the returned [`signals::Finally`] ends this.
fn watch_usb(project: &Project, endpoints: &Endpoints) -> Result<Option<signals::Finally>> {
    let Some(device) = endpoints.usb.clone() else { return Ok(None) };
    let phone_ports = usb_ports(endpoints).into_iter().map(|(phone, _)| phone);
    let mut forwards: Vec<(String, Command)> =
        phone_ports.zip(reverse(endpoints, false).iter().map(|forward| forward.command(project))).collect();
    let (stop, stopped) = mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let mut away = false;
        while stopped.recv_timeout(Duration::from_secs(3)) == Err(mpsc::RecvTimeoutError::Timeout) {
            let Some(set) = android::reversed(&device.serial) else {
                if !away {
                    ui::warn(format!("{} disconnected. Reconnect it to go on.", device.name));
                }
                away = true;
                continue;
            };
            let mut missing = forwards.iter_mut().filter(|(phone, _)| !set.contains(phone)).peekable();
            if !away && missing.peek().is_none() {
                continue;
            }
            // Not `Process::run`: it registers a cleanup, which would wait forever for the one that
            // joins this thread. A forward that fails is tried again in the next round.
            if missing.all(|(_, forward)| output_within(forward, QUERY_LIMIT).is_ok_and(|out| out.status.success())) {
                ui::info(format!("The ports of {} are forwarded again.", device.name));
                away = false;
            }
        }
    });
    signals::finally(move || {
        drop(stop);
        let _ = thread.join();
    })
    .map(Some)
}

/// This machine's address on the network a phone is likely on, and its interface.
fn lan_address() -> Result<(String, IpAddr)> {
    let interfaces = local_ip_address::list_afinet_netifas().unwrap_or_default();
    pick_lan_address(&interfaces).ok_or_else(|| {
        miette!(
            code = "dev::no_lan_address",
            help = "connect to Wi-Fi or Ethernet, or pass --host with an address your phone can reach",
            "cannot find this machine's LAN address"
        )
    })
}

/// The best IPv4 address for phones: a private address on a physical interface (Wi-Fi or
/// Ethernet) over one on a container bridge, VPN, or VM network, which phones cannot reach.
/// Loopback and link-local addresses are never picked.
fn pick_lan_address(interfaces: &[(String, IpAddr)]) -> Option<(String, IpAddr)> {
    const VIRTUAL: [&str; 22] = [
        "docker",
        "br-",
        "veth",
        "virbr",
        "vboxnet",
        "vmnet",
        "cfeth",
        "cni",
        "flannel",
        "podman",
        "lxc",
        "lxd",
        "tun",
        "tap",
        "utun",
        "wg",
        "tailscale",
        "zt",
        "awdl",
        "llw",
        "bridge",
        "anpi",
    ];
    interfaces
        .iter()
        .filter_map(|(name, address)| match address {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() => {
                Some((name, v4, address))
            }
            _ => None,
        })
        .enumerate()
        // max_by_key keeps the last of equals, so the index breaks ties towards the first listed.
        .max_by_key(|(index, (name, v4, _))| {
            let physical = !VIRTUAL.iter().any(|prefix| name.to_lowercase().starts_with(prefix));
            (physical, v4.is_private(), std::cmp::Reverse(*index))
        })
        .map(|(_, (name, _, address))| (name.clone(), *address))
}

/// The server's port: `--port`, else `[dev] port`, else `SERVER_PORT` in `.env`, else 8000.
fn server_port(env: &std::collections::HashMap<String, String>, config: &Config, args: &DevArgs) -> Result<u16> {
    Ok(match (args.port, config.dev.port, env.get("SERVER_PORT")) {
        (Some(port), _, _) | (None, Some(port), _) => port,
        (None, None, Some(text)) => text.parse().map_err(|_| {
            miette!(
                code = "dev::invalid_port",
                help = "set SERVER_PORT in .env to a port number such as 8000",
                "SERVER_PORT in .env is `{text}`, not a port"
            )
        })?,
        (None, None, None) => 8000,
    })
}

/// The addresses `localhost` can mean. A server on one of them has the port, even where macOS still
/// lets another program listen on `0.0.0.0`.
const LOCALHOST: [IpAddr; 2] = [IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST)];

/// What to do about a `lairport dev` that already serves this app on `port`, for another platform.
fn beside(project: &Project, platforms: &[Platform], port: u16) -> Option<String> {
    let running = |platform: &str| project.dev_serving(platform, port);
    let all = [Platform::Ios, Platform::Android, Platform::Desktop];
    let (others, pids): (Vec<Platform>, Vec<u32>) = all
        .into_iter()
        .filter(|platform| !platforms.contains(platform))
        .filter_map(|platform| Some((platform, running(platform.tauri())?)))
        .unzip();
    let pid = pids.first().copied().or_else(|| running("web").filter(|_| !platforms.is_empty()))?;
    if platforms.is_empty() {
        return Some(format!(
            "lairport dev (process {pid}) already runs this app. Stop it, or add --no-server to use its server"
        ));
    }
    let together = all.into_iter().filter(|platform| platforms.contains(platform) || others.contains(platform));
    let names: Vec<&str> = together.map(Platform::tauri).collect();
    Some(format!(
        "lairport dev (process {pid}) already runs this app. Stop it and run `lairport dev {}`, or add --no-server to \
         use its server",
        names.join(" ")
    ))
}

/// Fails when a program answers on `port` at one of `addresses`, or `0.0.0.0` can't have it. The
/// help is `beside`, when another `dev` of this app has the port.
fn ensure_free(port: u16, addresses: &[IpAddr], what: &str, flag: &str, beside: Option<&str>) -> Result<()> {
    let answers = |address: &IpAddr| {
        TcpStream::connect_timeout(&SocketAddr::new(*address, port), Duration::from_millis(200)).is_ok()
    };
    if !addresses.iter().any(answers) && TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok() {
        return Ok(());
    }
    let help = match (beside, port_owner(port)) {
        (Some(beside), _) => beside.to_owned(),
        (None, Some(owner)) => {
            format!("stop {owner}, which listens on {port}, or choose another port with {flag}")
        }
        (None, None) => {
            format!("stop whatever is listening on {port} (such as `laravel dev`), or choose another port with {flag}")
        }
    };
    Err(miette!(code = "dev::port_in_use", help = help, "port {port} for the {what} is already in use"))
}

pub fn run(cwd: &Path, args: DevArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let (mut names, mut repeated) = (Vec::new(), None);
    for name in args.platforms.iter().map(|platform| platform.tauri()) {
        match names.contains(&name) {
            true => repeated = Some(name),
            false => names.push(name),
        }
    }
    if let Some(name) = repeated {
        return Err(miette!(
            code = "dev::repeated_platform",
            help = format!("run `lairport dev {}`", names.join(" ")),
            "`{name}` is given more than once"
        ));
    }
    let mut wanted = wanted_devices(&args)?;
    // Your own tunnel's lasting address, unless --tunnel asks for a quick one this time or --host
    // names the address to serve on: a flag for this run beats a saved setting.
    let saved = project.development_url(&config)?;
    let own = match (&args.url, saved) {
        _ if args.tunnel.is_some() => None,
        (Some(url), _) => Some(own_tunnel(url, "--url")?),
        (None, Some((url, _))) if args.host.is_some() => {
            ui::info(format!("Serving on --host, so dev doesn't use your tunnel at {url} this time."));
            None
        }
        (None, Some((url, from))) => Some(own_tunnel(&url, from)?),
        (None, None) => None,
    };
    // Checked before an emulator starts, which can take minutes, so a busy port fails at once.
    // The marker is there for every run but a dry one.
    let marker = if args.dry_run {
        None
    } else {
        project.require_current_cli()?;
        stop_orphans(&project);
        let mut marker = project.mark_dev_running(if names.is_empty() { &["web"] } else { &names })?;
        if !args.no_server {
            let beside = |port| beside(&project, &args.platforms, port);
            let port = server_port(&project.env(), &config, &args)?;
            ensure_free(port, &LOCALHOST, "Laravel Rust server", "--port", beside(port).as_deref())?;
            let mut ports = vec![port];
            if args.tunnel.is_none() && own.is_none() {
                // Another project's Vite on `::1` only gets a warning, below.
                ensure_free(
                    config.dev.vite_port,
                    &LOCALHOST[..1],
                    "Vite dev server",
                    &format!("dev.vite_port in {}", project.config_file()),
                    beside(config.dev.vite_port).as_deref(),
                )?;
                ports.push(config.dev.vite_port);
            }
            marker.serve(ports);
        }
        Some(marker)
    };
    // The emulator or simulator a dry run would start.
    let mut steps = Vec::new();
    // Started before the plan, so it is connected when dev picks a device, and stopped when dev
    // ends, on Ctrl+C too.
    let _emulator = match args.platforms.contains(&Platform::Android) {
        true => start_emulator(&config, &mut wanted.android, args.dry_run, &mut steps)?,
        false => None,
    };
    let ios = match args.platforms.contains(&Platform::Ios) {
        true => pick_ios_device(&mut wanted.ios, args.dry_run, &mut steps)?,
        false => None,
    };
    // The tunnel opens first: its address is the APP_URL the server, Vite, and the app use.
    let tunnel = match (args.tunnel, &marker) {
        (Some(provider), Some(marker)) => {
            let provider = crate::tunnel::pick(provider)?;
            let port = plan(&project, &config, &args, &wanted, Some("https://tunnel"), ios.as_ref())?.0.port;
            ui::step(format!(
                "Opening a tunnel to port {port} with {}...",
                ui::cyan(format!("{provider:?}").to_lowercase())
            ));
            Some(crate::tunnel::open(provider, port, marker)?)
        }
        _ => None,
    };
    let public_url = match (&tunnel, args.tunnel, &own) {
        (Some(tunnel), ..) => Some(tunnel.url.as_str()),
        (None, Some(_), _) => Some("https://<tunnel address>"),
        (None, None, own) => own.as_deref(),
    };
    let (endpoints, processes) = plan(&project, &config, &args, &wanted, public_url, ios.as_ref())?;
    let ios_over_network = args.platforms.contains(&Platform::Ios) && endpoints.http_over_network();
    if ios_over_network {
        require_info_plist_support(&project)?;
    }
    let url = endpoints.app_url();
    let open = match config.server.start_path.as_str() {
        "/" => url.clone(),
        path => format!("{url}{path}"),
    };

    let Some(marker) = &marker else {
        if let Some(provider) = args.tunnel {
            let program = provider.or_else(|| crate::tunnel::pick(None).ok()).map(Provider::program);
            steps.push(format!(
                "open a tunnel to port {} with {}",
                endpoints.port,
                program.unwrap_or("cloudflared or Expose")
            ));
        }
        // Every run syncs the native files; `native::steps` lists it for a platform.
        if args.platforms.is_empty() {
            steps.push("lairport sync".to_owned());
        }
        for &platform in &args.platforms {
            steps.extend(crate::native::steps(&project, &config, platform));
        }
        steps.extend(reverse(&endpoints, false).iter().chain(&processes).map(Process::display));
        ui::plan("lairport dev would run:", &steps);
        ui::data("app_url", &open);
        ui::err_line(format_args!("  App URL: {open}"));
        return Ok(0);
    };

    let android = args.platforms.iter().copied().find(|platform| *platform == Platform::Android);
    let plan = sync::plan(&project, &config, android)?;
    sync::write(&plan)?;
    if !plan.is_empty() {
        ui::success(plan.updated(&project));
    }
    for &platform in &args.platforms {
        sync::warn_unpatched(&project, &crate::native::prepare(&project, &config, platform)?);
    }
    if ios_over_network {
        let path = dev_info_plist(&project);
        std::fs::create_dir_all(project.path(BUILD_DIR)).map_err(cannot_write(&path))?;
        write_atomic(&path, config.dev_info_plist()).map_err(cannot_write(&path))?;
    }
    if !args.no_server {
        if endpoints.public_url.is_none()
            && let Some(owner) = ipv6_listener(endpoints.vite_port)
        {
            ui::warn(format!(
                "{owner} also listens on port {port}. This app's Vite uses {}:{port}, so open that rather than `localhost:{port}` in this computer's browser, or stop the other one.",
                endpoints.host,
                port = endpoints.vite_port
            ));
        }
        if let Some(reverb) = endpoints.reverb.as_ref().filter(|reverb| reverb.started) {
            ensure_free(reverb.server_port, &LOCALHOST, "Reverb server", "REVERB_SERVER_PORT in .env", None)?;
        }
    }

    if let Some(own) = &own {
        ui::info(format!("Using your tunnel at {own}, which must forward to port {}.", endpoints.port));
    }
    if endpoints.public_url.is_some() {
        // A hot file left by an earlier Vite dev server would send pages to it instead of the build.
        let _ = std::fs::remove_file(project.path("public/hot"));
        if !trusts_proxies(&project) {
            ui::warn(format!(
                "{} trusts no proxies, so redirects through the tunnel go to http, which the app and browsers block, and forms fail. \
                 Add `if config.app.env.is_local() {{ middleware.trust_proxies([\"127.0.0.1\", \"::1\"]); }}` to its \
                 `.with_middleware(|middleware, config| ...)`.",
                project.server_path("src/app.rs")
            ));
        }
        if args.no_server {
            ui::warn(format!(
                "Your server's APP_URL must be {url} for redirects and links to work through the tunnel."
            ));
        }
    }

    if !args.no_server && project.app_key_missing() {
        ui::warn(format!(
            "APP_KEY in .env is empty, so every page will fail with a 500 error. Run {} first.",
            ui::cyan(project.server_line(KEY_GENERATE))
        ));
    }

    // Registered before the forwards are set, so an interrupt halfway removes those that are.
    let mut removals: Vec<Command> = reverse(&endpoints, true).iter().map(|remove| remove.command(&project)).collect();
    let _forwards = signals::finally(move || {
        for remove in &mut removals {
            let _ = output_within(remove, QUERY_LIMIT);
        }
    })?;
    for forward in reverse(&endpoints, false) {
        set_forward(&project, &forward)?;
    }
    // Dropped before the forwards, so it can't put them back once they are removed.
    let _usb = watch_usb(&project, &endpoints)?;

    // Show the exact Tauri command, as build does, so the device it targets is visible.
    for platform in &args.platforms {
        if let Some(tauri) = processes.iter().find(|process| process.name == platform.tauri()) {
            ui::step(format!("Running {}...", ui::cyan(tauri.display())));
        }
    }
    let stop_watching = Arc::new(AtomicBool::new(false));
    if ios.is_some() {
        watch_url_types(project.clone(), stop_watching.clone());
    }
    let several = args.platforms.len() > 1;
    let desktop = args.platforms.contains(&Platform::Desktop);
    let android = args.platforms.contains(&Platform::Android);
    let place = |platform: Platform| match platform {
        Platform::Ios => ios.as_ref().map(|device| match device.is_iphone() {
            true => format!("on {}", device.name),
            false => format!("in the {} simulator", device.name),
        }),
        // Alone, the banner says more about how the phone reaches this machine.
        Platform::Android => {
            endpoints.android.as_ref().filter(|_| several).map(|device| match device.serial.starts_with("emulator-") {
                true => format!("on the {} emulator", device.name),
                false => format!("on {}", device.name),
            })
        }
        Platform::Desktop => Some("in a window".to_owned()),
    };
    let banner = Banner {
        name: config.app.name.clone(),
        open,
        endpoints: endpoints.clone(),
        browser: args.platforms.is_empty(),
        place: None,
        no_server: args.no_server,
        details_shown: Arc::default(),
    };
    let banner_for = |platform: Platform| Banner { place: place(platform), ..banner.clone() };
    // "Running" waits until the app is open, not until the server answers. A phone, an emulator,
    // and a simulator say so themselves, and on the desktop Cargo does.
    let watched = endpoints.android.clone();
    let simulator = ios.as_ref().filter(|device| !device.is_iphone()).map(|device| device.id.clone());
    // Read before the build starts: a quick build can install before the server answers.
    let app_id = config.app.id.clone();
    let installed_before = watched.as_ref().and_then(|device| android::last_installed(&device.serial, &app_id));
    let process_before = simulator.as_ref().and_then(|udid| ios::app_process(udid, &app_id));
    // The desktop app can open before the server is seen to answer.
    let (waiting, opened) = (Cell::new(false), Cell::new(false));
    let ready = || {
        if let Some(device) = watched {
            ui::step(format!(
                "{} opens on {} once the Android build finishes. The first build can take a few minutes...",
                config.app.name, device.name
            ));
            let (serial, app_id) = (device.serial, app_id.clone());
            // Tauri's output isn't a reliable sign, and the app may still be running from an earlier install.
            let running = move || {
                let installed = android::last_installed(&serial, &app_id);
                installed.is_some() && installed != installed_before && android::app_running(&serial, &app_id)
            };
            watch_for_launch(running, stop_watching.clone(), banner_for(Platform::Android));
        } else if !desktop && ios.is_none() {
            banner.print();
        }
        let mut server = if args.no_server { "" } else { "The server is ready. " };
        if let Some(device) = &ios {
            let banner = banner_for(Platform::Ios);
            // Nothing says yet when the app opens on an iPhone, so the banner's addresses come now.
            if device.is_iphone() {
                ui::err_line("");
                banner.print_details();
            }
            banner.print_waiting(std::mem::take(&mut server));
            if let Some(udid) = simulator {
                let running = move || {
                    let process = ios::app_process(&udid, &app_id);
                    process.is_some() && process != process_before
                };
                watch_for_launch(running, stop_watching.clone(), banner);
            }
        }
        if desktop && opened.get() {
            banner_for(Platform::Desktop).print();
        } else if desktop {
            banner_for(Platform::Desktop).print_waiting(server);
            waiting.set(true);
        }
        if let Some(own) = own.clone() {
            let port = endpoints.port;
            std::thread::spawn(move || check_own_tunnel(&own, port));
        }
    };
    let mut quiet = Quiet::default();
    let mut built = false;
    let hear = |process: &str, line: &str| {
        if desktop && process == Platform::Desktop.tauri() && !opened.get() && cargo_opens_app(line, &mut built) {
            opened.set(true);
            if waiting.get() {
                banner_for(Platform::Desktop).print();
            }
        }
        let from_android = android && process == Platform::Android.tauri();
        if from_android && no_device_found(line) {
            return Err(no_android_device());
        }
        Ok(!from_android || args.verbose || quiet.show(line))
    };
    let code = if args.no_server {
        ready();
        supervise(&project, marker, tunnel.as_ref(), processes, None, || {}, hear)
    } else {
        ui::step("Starting the server, queue worker, and Vite. The first build can take a few minutes...");
        ui::err_line("");
        supervise(&project, marker, tunnel.as_ref(), processes, Some(endpoints.port), ready, hear)
    };
    stop_watching.store(true, Ordering::SeqCst);
    code
}

/// The `[DEVICE]` to give `tauri android dev`, or `--device` as given for other platforms. With one
/// Android device connected, none: Tauri uses it without matching names. With several, the name
/// Tauri itself gives the picked one, which it fuzzy-matches; a phone's model, which `adb devices`
/// shows, often doesn't match it.
fn tauri_device(devices: &[Device], picked: Option<&Device>, wanted: Option<&str>) -> Result<Option<String>> {
    let Some(picked) = picked else { return Ok(wanted.map(str::to_owned)) };
    if devices.len() == 1 {
        return Ok(None);
    }
    let name = android::tauri_name(picked);
    if let Some(twin) = devices.iter().find(|d| d.serial != picked.serial && android::tauri_name(d) == name) {
        return Err(miette!(
            code = "dev::devices_share_a_name",
            help = format!(
                "disconnect {} ({}) while dev runs, or rename one in its Bluetooth settings",
                twin.name, twin.serial
            ),
            "Tauri knows both {} ({}) and {} ({}) as `{name}`, so it can't be told which to use",
            picked.name,
            picked.serial,
            twin.name,
            twin.serial
        ));
    }
    Ok(Some(name))
}

/// A device as errors list it: its name, quoted for the shell when it has spaces, and its serial.
fn named(device: &Device) -> String {
    format!("{} ({})", shell_quote(&device.name), device.serial)
}

/// `--url`: your own tunnel's public https origin, such as `https://dev.acme.com`.
fn own_tunnel(text: &str, from: &str) -> Result<String> {
    refuse_credentials(text, from)?;
    let host = text.strip_prefix("https://").map(|rest| rest.trim_end_matches('/'));
    let url = host.filter(|host| !host.is_empty() && !host.contains(['/', '?', '#', ' ']) && !local_url(text));
    match url {
        Some(host) => Ok(format!("https://{host}")),
        None => Err(miette!(
            code = "dev::invalid_url",
            help = if from == crate::project::DEV_URL_VAR {
                format!(
                    "set {from} to the https address your tunnel gives this machine, without a path, with \
                     `lairport profiles set development --url https://dev.acme.com`"
                )
            } else {
                format!(
                    "set {from} to the https address your tunnel gives this machine, without a path, such as \
                     `https://dev.acme.com`"
                )
            },
            "{from} `{text}` is not a public https address"
        )),
    }
}

/// Warns when your own tunnel's address doesn't reach this machine.
fn check_own_tunnel(url: &str, port: u16) {
    if let Some(problem) = tunnel_problem(url) {
        ui::warn(format!(
            "Your tunnel at {url} {problem}. Check that it runs and forwards to port {port} on this computer. A tunnel \
             in a container needs this computer's network, such as with `docker run --network host`."
        ));
    }
}

/// Requests a tunnel's address once, and says what went wrong when the request didn't get through.
fn tunnel_problem(url: &str) -> Option<String> {
    // Not followed to where the app redirects: any answer from the app will do.
    let request = agent_waiting(Duration::from_secs(30)).get(url).config().max_redirects(0).build();
    let answer = match request.call() {
        Ok(answer) => answer,
        Err(error) => return Some(format!("did not answer ({error})")),
    };
    // ngrok's own answer, such as a 404 with ERR_NGROK_3200 while its agent is stopped.
    if let Some(code) = answer.headers().get("ngrok-error-code") {
        return Some(format!("answered with {}", code.to_str().unwrap_or("an ngrok error")));
    }
    match answer.status() {
        // What tunnels answer when they can't reach this machine; 520 to 530 are Cloudflare's own.
        status if matches!(status.as_u16(), 502..=504 | 520..=530) => Some(format!("answered with status {status}")),
        _ => None,
    }
}

/// Whether a line from `tauri android dev` says Tauri found no device, after which it looks for an
/// emulator and then opens Android Studio.
fn no_device_found(line: &str) -> bool {
    line.contains("No available Android Emulator detected") || line.contains("Failed to run \"Android Studio\"")
}

/// Whether a line from `tauri dev` is the one Cargo prints as it starts the app it built, such as
/// ``Running `target/debug/native` ``. With `CARGO_TERM_VERBOSE`, Cargo prints one for each compiler
/// it runs too, but those come before it has `Finished`, which `built` remembers.
fn cargo_opens_app(line: &str, built: &mut bool) -> bool {
    let plain = ui::strip_ansi(line);
    // Cargo draws its progress bar on the same line, and returns to the start to write over it.
    let text = plain.rsplit('\r').next().unwrap_or_default().trim_start();
    *built |= text.starts_with("Finished ");
    *built && text.starts_with("Running `")
}

/// Prints the banner once `running` says that the device runs the app this build installed.
fn watch_for_launch(running: impl Fn() -> bool + Send + 'static, stop: Arc<AtomicBool>, banner: Banner) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if running() {
                banner.print();
                return;
            }
        }
    });
}

/// Puts the app's own `CFBundleURLTypes` back while `dev ios` runs, each time the deep-link plugin's
/// build script takes them out. Xcode may have read the file by then, so it says what to do.
// Upstream: not reported yet. Remove when tauri-plugin-deep-link keeps the app's entries.
fn watch_url_types(project: Project, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            // Read each time: `lairport sync` may write new entries while dev runs.
            let put_back = project.config().and_then(|config| sync::put_back_url_types(&project, &config));
            if put_back.is_ok_and(|lost| lost) {
                ui::warn(
                    "The deep-link plugin's build replaced your CFBundleURLTypes in the Xcode project. They are back, but this app may not open those links yet. If it doesn't, stop dev with Ctrl+C and run `lairport dev ios` again.",
                );
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    })
}

/// Hides Gradle's warnings about Tauri's template and the device's own logs, keeping the app's
/// logs and every warning and error. `--verbose` shows everything.
#[derive(Default)]
struct Quiet {
    /// Inside a Kotlin warning, whose message runs onto indented lines.
    in_warning: bool,
}

impl Quiet {
    fn show(&mut self, line: &str) -> bool {
        let plain = ui::strip_ansi(line);
        let text = plain.trim_start();
        let tauri_label = ["Info", "Warn", "Error", "Running", "Finished", "Compiling", "Downloaded", "Blocking"]
            .iter()
            .any(|label| text.starts_with(label));
        if self.in_warning && plain.starts_with(char::is_whitespace) && !tauri_label {
            return false;
        }
        self.in_warning = text.starts_with("w: ");
        if self.in_warning || text.starts_with("warning: [options]") || text.starts_with("Note: ") {
            return false;
        }
        // Gradle's footer about its own deprecations, and Tauri's note on the system libraries.
        if [
            "Deprecated Gradle features",
            "You can use '--warning-mode all'",
            "For more on this, please refer to",
            "[Incubating] Problems report is available at",
        ]
        .iter()
        .any(|start| text.starts_with(start))
            || text.contains("requires shared lib")
        {
            return false;
        }
        // The device's log: every line the app writes, and others' warnings and errors, except
        // the graphics driver's, WebView's, and Play services' known chatter.
        if let Some((level, tag, message)) = logcat_line(text) {
            let noise = ["Adreno", "cr_", "FilePhenotypeFlags", "ziparchive", "VideoCapabilities", "OpenGLRenderer"]
                .iter()
                .any(|start| tag.starts_with(start))
                || message.starts_with("s_gl")
                || ["Accessing hidden ", "HTTP Cache size is"].iter().any(|start| message.contains(start))
                // Chromium's own info log, `[1207/000858.630921:INFO:…]`, which RustStdoutStderr repeats.
                || (message.starts_with('[') && message.split(']').next().is_some_and(|head| head.contains(":INFO:")));
            let ours = tag.starts_with("Tauri")
                || tag.starts_with("Lairport")
                || ["RustStdoutStderr", "chromium"].contains(&tag);
            // The app's own errors always show, whatever they say.
            return (ours && "EFA".contains(level)) || (!noise && (ours || "WEFA".contains(level)));
        }
        true
    }
}

/// The level, tag, and message of a logcat line, in the threadtime format Tauri's
/// `logcat -v color` prints (`12-07 10:00:00.123  4321  4350 I AdrenoVK-0: …`) or the brief one
/// (`I/HWUI( 4321): …`).
fn logcat_line(text: &str) -> Option<(char, &str, &str)> {
    let mut chars = text.chars();
    if let (Some(level), Some('/')) = (chars.next(), chars.next())
        && "VDIWEFA".contains(level)
    {
        let (tag, message) = text[2..].split_once("): ")?;
        let (tag, _) = tag.split_once('(')?;
        return Some((level, tag.trim(), message));
    }
    // Date, time, process, and thread, each followed by spaces, then the level and tag.
    let mut rest = text;
    let mut fields = Vec::new();
    for _ in 0..4 {
        let (field, after) = rest.split_once(char::is_whitespace)?;
        fields.push(field);
        rest = after.trim_start();
    }
    let numbers = fields[2..].iter().all(|field| !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit()));
    if !(fields[0].len() == 5 && fields[0].as_bytes()[2] == b'-' && numbers) {
        return None;
    }
    let level = rest.chars().next().filter(|level| "VDIWEFA".contains(*level))?;
    let (tag, message) = rest[1..].split_once(": ")?;
    Some((level, tag.trim(), message))
}

/// Who else listens on `port` on an IPv6 address, which `localhost` may reach first, such as
/// another project's Vite on `[::1]:5173`.
fn ipv6_listener(port: u16) -> Option<String> {
    let taken = [std::net::Ipv6Addr::LOCALHOST, std::net::Ipv6Addr::UNSPECIFIED].into_iter().any(|address| {
        TcpListener::bind((address, port)).is_err_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)
    });
    taken.then(|| port_owner(port).unwrap_or_else(|| "Another program".to_owned()))
}

/// The program listening on `port`, as `node (pid 2912) in /home/you/other`, from `ss` on Linux
/// and `lsof` on macOS.
fn port_owner(port: u16) -> Option<String> {
    let run = |program: &str, args: &[&str]| {
        let output = std::process::Command::new(program).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let (command, pid) = if cfg!(target_os = "macos") {
        let listing = run("lsof", &["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])?;
        let pid = listing.lines().find_map(|line| line.strip_prefix('p'))?.to_owned();
        let command = listing.lines().find_map(|line| line.strip_prefix('c'))?.to_owned();
        (command, pid)
    } else {
        let listing = run("ss", &["-Hltnp", &format!("sport = :{port}")])?;
        // Another user's program is listed without its name.
        let users = listing.lines().find_map(|line| line.split("users:((\"").nth(1))?;
        let (command, rest) = users.split_once('"')?;
        let pid = rest.split("pid=").nth(1)?.split(',').next()?.to_owned();
        (command.to_owned(), pid)
    };
    let cwd = if cfg!(target_os = "macos") {
        run("lsof", &["-a", "-p", &pid, "-d", "cwd", "-Fn"])
            .and_then(|listing| listing.lines().find_map(|line| line.strip_prefix('n')).map(str::to_owned))
    } else {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|path| path.display().to_string())
    };
    Some(match cwd {
        Some(cwd) => format!("{command} (pid {pid}) in {cwd}"),
        None => format!("{command} (pid {pid})"),
    })
}

/// For `dev android`: starts the emulator `--device` asks for, by AVD name or as `emulator`, or,
/// with nothing connected, offers to start one. Points `device` at the running emulator. A dry
/// run only adds the start to `steps`.
fn start_emulator(
    config: &Config,
    device: &mut Option<String>,
    dry_run: bool,
    steps: &mut Vec<String>,
) -> Result<Option<android::StartedEmulator>> {
    let connected = android::devices();
    let avds = android::avd_names();
    let wanted = device.clone();
    let avd = match wanted.as_deref() {
        Some(wanted) if android::any_emulator(Some(wanted)) => {
            if let Some(running) = connected.iter().find(|device| device.serial.starts_with("emulator-")) {
                *device = Some(running.serial.clone());
                return Ok(None);
            }
            choose_avd(config, &avds)?
        }
        Some(wanted)
            if avds.iter().any(|avd| avd == wanted)
                && !connected.iter().any(|device| device.name == wanted || device.serial == wanted) =>
        {
            wanted.to_owned()
        }
        None if connected.is_empty() && !avds.is_empty() && ui::interactive() && !dry_run => {
            let avd = choose_avd(config, &avds)?;
            let start = ui::answer(
                cliclack::confirm(format!("No phone or emulator is connected. Start the {avd} emulator?"))
                    .initial_value(true)
                    .interact(),
            )?;
            if !start {
                return Ok(None);
            }
            avd
        }
        _ => return Ok(None),
    };
    if dry_run {
        steps.push(format!("start the {avd} emulator"));
        *device = None;
        return Ok(None);
    }
    ui::step(format!("Starting the {avd} emulator..."));
    let started = std::time::Instant::now();
    let emulator = android::start_emulator(&avd)?;
    ui::success(format!("The {avd} emulator is ready after {} s.", started.elapsed().as_secs()));
    *device = Some(emulator.serial.clone());
    Ok(Some(emulator))
}

/// The emulator to start: `[dev] emulator`, else the only one, else the one picked in a terminal.
fn choose_avd(config: &Config, avds: &[String]) -> Result<String> {
    if avds.is_empty() {
        return Err(miette!(
            code = "dev::no_emulator",
            help = "create one with `lairport emulator create`, or connect a phone with USB debugging on",
            "there is no Android emulator to start"
        ));
    }
    if let Some(name) = &config.dev.emulator {
        return match avds.contains(name) {
            true => Ok(name.clone()),
            false => Err(miette!(
                code = "dev::unknown_emulator",
                help = format!("set `[dev] emulator` to one of: {}", avds.join(", ")),
                "`[dev] emulator` names `{name}`, which isn't an emulator on this computer"
            )),
        };
    }
    if let [only] = avds {
        return Ok(only.clone());
    }
    if !ui::interactive() {
        return Err(miette!(
            code = "dev::several_emulators",
            help = format!("pass one, such as `--device {}`, or set `[dev] emulator` in lairport.toml", avds[0]),
            "{} emulators exist: {}",
            avds.len(),
            avds.join(", ")
        ));
    }
    let mut prompt = cliclack::select("Which emulator should dev start?");
    for avd in avds {
        prompt = prompt.item(avd.clone(), avd, "");
    }
    ui::answer(prompt.interact())
}

/// For `dev ios`: the iPhone or simulator `--device` names, else the connected iPhone, else a
/// simulator, which it starts. Points `device` at its whole name, so Tauri never asks. `None`
/// without Xcode. A dry run only adds the start to `steps`.
fn pick_ios_device(
    device: &mut Option<String>,
    dry_run: bool,
    steps: &mut Vec<String>,
) -> Result<Option<devices::Device>> {
    if ios::xcrun().is_none() {
        return Ok(None);
    }
    let devices = devices::apple();
    let (iphones, simulators): (Vec<_>, Vec<_>) = devices.iter().cloned().partition(devices::Device::is_iphone);
    // Tauri can take an unpaired iPhone by mistake. Dev doesn't choose one: pairing needs a tap on the phone.
    let phones: Vec<_> = iphones.iter().filter(|phone| !phone.unpaired()).cloned().collect();
    let any_simulator = android::any_emulator(device.as_deref());
    let wanted = device.as_deref().filter(|_| !any_simulator);
    let label = |device: &devices::Device| format!("{} ({})", shell_quote(&device.name), device.id);
    let labels = |devices: &[devices::Device]| devices.iter().map(label).collect::<Vec<_>>().join(", ");
    // The first device that Tauri can tell from the others by its name.
    let usable = |devices: &[devices::Device]| {
        let usable = |device: &&devices::Device| {
            !device.unpaired()
                && ios::mistaken_for(device, &iphones).is_none()
                && ios::taken_instead(device, &simulators).is_none()
        };
        devices.iter().find(usable).cloned()
    };
    let rename = "Tauri can't tell them apart by name, so disconnect the others while dev runs, or rename one in its \
                  Settings under General, then About";
    // Whether the developer chose this very simulator, rather than its name or none.
    let mut chosen = wanted.is_some_and(|wanted| simulators.iter().any(|simulator| simulator.id == wanted));
    let mut picked = if let Some(wanted) = wanted {
        let found = ios::pick(&devices, Some(wanted)).map_err(|matches| {
            miette!(
                code = "dev::ambiguous_device",
                help = match usable(&matches) {
                    Some(device) => format!("pass more of the name, or the ID, such as `--device {}`", device.id),
                    None => rename.to_owned(),
                },
                "`{wanted}` matches {} devices: {}",
                matches.len(),
                labels(&matches)
            )
        })?;
        let listed: Vec<_> = devices.iter().filter(|device| !device.unpaired()).cloned().collect();
        found.ok_or_else(|| {
            miette!(
                code = "dev::unknown_device",
                help = if listed.is_empty() {
                    "connect an iPhone, unlock it, and trust this Mac, or add a simulator in Xcode under Window, then Devices and Simulators".to_owned()
                } else {
                    format!("pass one of them: {}", labels(&listed))
                },
                "no iPhone or simulator is called `{wanted}`"
            )
        })?
    } else if any_simulator || phones.is_empty() {
        let (simulator, asked) = choose_simulator(&simulators)?;
        chosen = asked;
        simulator
    } else {
        ios::pick(&phones, None).ok().flatten().ok_or_else(|| {
            miette!(
                code = "dev::several_devices",
                help = match usable(&phones) {
                    Some(phone) => format!("pass the one to use, such as `--device {}`", shell_quote(&phone.name)),
                    None => rename.to_owned(),
                },
                "{} iPhones are connected: {}",
                phones.len(),
                labels(&phones)
            )
        })?
    };
    if picked.unpaired() {
        return Err(miette!(
            code = "dev::iphone_not_paired",
            help = "unlock it, tap Trust when it asks, then run the command again",
            "{} is connected, but it isn't paired with this Mac",
            label(&picked)
        ));
    }
    if let Some(taken) = ios::taken_instead(&picked, &simulators) {
        let label = |device: &devices::Device| {
            format!("{} ({}, {})", device.name, device.os.as_deref().unwrap_or("iOS"), device.id)
        };
        if chosen || (wanted.is_some() && taken.name != picked.name) {
            return Err(miette!(
                code = "dev::devices_share_a_name",
                help = format!(
                    "give it a name of its own, such as `xcrun simctl rename {} \"{} {}\"`, then pass that name to --device",
                    picked.id,
                    picked.name,
                    picked.os.as_deref().unwrap_or("iOS")
                ),
                "Tauri gets only a name, and would open {} instead of {}",
                label(taken),
                label(&picked)
            ));
        }
        ui::warn(format!(
            "Tauri gets only a name, and opens {} rather than {}, so dev uses that one.",
            label(taken),
            label(&picked)
        ));
        picked = taken.clone();
    }
    if let Some(phone) = ios::mistaken_for(&picked, &iphones) {
        return Err(miette!(
            code = "dev::devices_share_a_name",
            help = format!(
                "disconnect {} while dev runs, or rename it in its Settings under General, then About",
                label(phone)
            ),
            "Tauri would match the name of {} to {} as well, so it can't be told which to use",
            label(&picked),
            label(phone)
        ));
    }
    // Tauri starts a simulator that --device names.
    if wanted.is_none() && !picked.running() {
        match dry_run {
            true => steps.push(format!("start the {} simulator", picked.name)),
            false => start_simulator(&picked),
        }
    }
    *device = Some(picked.name.clone());
    Ok(Some(picked))
}

/// The booted simulator, else the iPhone picked in a terminal, else the newest iPhone, and whether
/// the developer picked it.
fn choose_simulator(simulators: &[devices::Device]) -> Result<(devices::Device, bool)> {
    if let Some(booted) = simulators.iter().find(|device| device.running()) {
        return Ok((booted.clone(), false));
    }
    let iphones: Vec<&devices::Device> = simulators.iter().filter(|device| device.name.starts_with("iPhone")).collect();
    let Some(newest) = iphones.last().copied() else {
        return Err(miette!(
            code = "dev::no_simulator",
            help = "add one in Xcode under Window, then Devices and Simulators",
            "there is no iPhone simulator to start"
        ));
    };
    if !ui::interactive() || iphones.len() == 1 {
        return Ok((newest.clone(), false));
    }
    let mut prompt = cliclack::select("Which simulator should dev start?").initial_value(newest.id.clone());
    for iphone in &iphones {
        prompt = prompt.item(iphone.id.clone(), &iphone.name, iphone.os.clone().unwrap_or_default());
    }
    let id = ui::answer(prompt.interact())?;
    Ok((iphones.into_iter().find(|iphone| iphone.id == id).expect("picked from the list").clone(), true))
}

/// Boots the simulator and opens Simulator.
fn start_simulator(simulator: &devices::Device) {
    ui::step(format!("Starting the {} simulator...", simulator.name));
    if let Some(xcrun) = ios::xcrun() {
        let _ = output_within(Command::new(xcrun).args(["simctl", "boot", &simulator.id]), Duration::from_secs(120));
        let _ = Command::new("open").args(["-a", "Simulator"]).output();
    }
}

/// The error for Tauri finding no device, in place of its Android Studio fallback.
fn no_android_device() -> miette::Report {
    let devices = android::devices();
    let Some(first) = devices.first() else {
        return miette!(
            code = "dev::no_android_device",
            help = if android::avd_names().is_empty() {
                "connect a phone with USB debugging on and allow this computer when it asks, or create an emulator \
                 with `lairport emulator create`. A phone needs no Android Studio"
            } else {
                "connect a phone with USB debugging on, or run `lairport dev android --device emulator` to start \
                 an emulator. A phone needs no Android Studio"
            },
            "no Android phone or emulator is connected"
        );
    };
    let seen: Vec<String> = devices.iter().map(|device| format!("{} ({})", device.serial, device.name)).collect();
    miette!(
        code = "dev::device_not_found",
        help = format!(
            "adb sees {}; unlock it, allow USB debugging if it asks, and run `lairport dev android --device {}` again",
            seen.join(", "),
            first.serial
        ),
        "Tauri found no Android device to open the app on, so it stopped before opening Android Studio"
    )
}

/// What `dev` says once the app runs: where, at which addresses, and what to do when it doesn't load.
/// With several platforms, each app has one, and the first to open prints the addresses.
#[derive(Clone)]
struct Banner {
    name: String,
    /// The address of the app's first page.
    open: String,
    endpoints: Endpoints,
    /// Whether pages open in a browser only, with no native app.
    browser: bool,
    /// Where the app opens on the desktop and iOS, such as `in the iPhone 17 simulator`, and with
    /// several platforms on Android too.
    place: Option<String>,
    no_server: bool,
    details_shown: Arc<AtomicBool>,
}

impl Banner {
    fn print(&self) {
        let Self { name, endpoints, .. } = self;
        ui::err_line("");
        ui::success(match (&endpoints.usb, &self.place, &endpoints.interface) {
            (_, Some(place), _) => format!("{name} is running {place}."),
            _ if endpoints.public_url.is_some() => {
                format!("{name} is running at a public address, which any phone can open.")
            }
            (Some(device), ..) if device.serial.starts_with("emulator-") => {
                format!("{name} is running on the {} emulator.", device.name)
            }
            (Some(device), ..) => format!("{name} is running on {} over USB.", device.name),
            _ if endpoints.private() => format!("{name} is running on this computer."),
            (.., Some(interface)) => format!(
                "{name} is running on your network at {} ({interface}). Pass --host if your phone cannot reach it.",
                endpoints.host
            ),
            _ => format!("{name} is running on your network."),
        });
        self.print_details();
    }

    /// Says where the app opens, after `server`, which says that the server is ready.
    fn print_waiting(&self, server: &str) {
        if let Some(place) = &self.place {
            ui::step(format!("{server}{} opens {place} once the build finishes.", self.name));
        }
    }

    /// The addresses, and what can keep a phone from them, the first time only.
    fn print_details(&self) {
        if self.details_shown.swap(true, Ordering::SeqCst) {
            return;
        }
        let Self { open, endpoints, .. } = self;
        ui::err_line(format_args!("  {}  {}", ui::dim("App   "), ui::cyan(open)));
        if endpoints.public_url.is_some() {
            let assets = match self.no_server {
                false => "Assets rebuild when you save; pull to refresh to see them.".to_owned(),
                true => format!("Restart your server with `APP_URL={open}` so links and redirects match."),
            };
            ui::err_line(format_args!("  {}", ui::dim(assets)));
            ui::err_line(format_args!("  {}", ui::dim("Anyone with the address can open it while dev runs.")));
            if self.browser {
                print_qr_code(open);
            }
            ui::err_line(format_args!("  {}\n", ui::dim("Press Ctrl+C to stop.")));
            return;
        }
        ui::err_line(format_args!("  {}  http://{}:{}", ui::dim("Vite  "), endpoints.host, endpoints.vite_port));
        if let Some(reverb) = &endpoints.reverb {
            ui::err_line(format_args!("  {}  ws://{}:{}", ui::dim("Reverb"), endpoints.host, reverb.port));
        }
        if endpoints.usb.is_none() && !endpoints.private() {
            // Without a place, the banner's first line says this.
            if let (Some(_), Some(interface)) = (&self.place, &endpoints.interface) {
                let network = format!("Pages load over {interface}. Pass --host if your phone cannot reach it.");
                ui::err_line(format_args!("  {}", ui::dim(network)));
            }
            ui::err_line(format_args!(
                "  {}",
                ui::dim("Anyone on this network can open the app and its frontend files while dev runs.")
            ));
            let mut ports = vec![endpoints.port.to_string(), endpoints.vite_port.to_string()];
            ports.extend(endpoints.reverb.as_ref().map(|reverb| reverb.server_port.to_string()));
            let last = ports.pop().expect("at least two ports");
            ui::err_line(format_args!(
                "  {}",
                ui::dim(format!(
                    "If pages time out on the phone, allow ports {} and {last} through this machine's firewall.",
                    ports.join(", ")
                ))
            ));
            // Beside an app that needs the network, USB doesn't help.
            let fix = match self.place.is_some() && endpoints.android.is_some() {
                true => "Run `lairport dev android` alone, with the phone on USB, to use them.",
                false => "Plug an Android phone in over USB to use them.",
            };
            ui::err_line(format_args!(
                "  {}",
                ui::dim(format!(
                    "Over the network, pages are not a secure context, so camera and microphone streams are off. {fix}"
                ))
            ));
        }
        // A phone can't open this machine's own address.
        if self.browser && !endpoints.private() {
            print_qr_code(open);
            ui::err_line(format_args!(
                "  {}",
                ui::dim(
                    "Your phone must be on the same network. Run `lairport dev ios` or `dev android` for the native app."
                )
            ));
        }
        ui::err_line(format_args!("  {}\n", ui::dim("Press Ctrl+C to stop.")));
    }
}

/// Whether anyone can install Lairport Preview from Google Play. Until then only invited testers
/// can, so its link gets one line instead of a QR code that leads most people to a missing page.
const PREVIEW_LISTED: bool = false;

/// The QR code for `open`, which the phone's browser or a development build's connect screen
/// opens, and the link that opens it in Lairport Preview.
fn print_qr_code(open: &str) {
    ui::err_line(format_args!(
        "\n  Scan with your phone's camera to open the app in its browser, or from a development build's connect screen:"
    ));
    ui::qr(open);
    let preview = preview_link(open);
    if PREVIEW_LISTED {
        ui::err_line(format_args!("\n  Scan with your phone's camera to open in Lairport Preview:"));
        ui::qr(&preview);
    } else {
        ui::err_line(format_args!(
            "  {} {preview}",
            ui::dim("If you are an invited tester of Lairport Preview, open this link on your Android phone:")
        ));
    }
}

/// The preview.lairport.app link that opens `server` in Lairport Preview, with `server` encoded as
/// JavaScript's `encodeURIComponent` does, which is how the page reads it.
///
/// The address belongs in a `#url=` fragment, which never reaches our server. Change `?url=` only
/// once the page at preview.lairport.app and the released Preview app both read the fragment: a
/// Preview that doesn't opens the page on its own server instead.
fn preview_link(server: &str) -> String {
    let encoded: String = server
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("https://preview.lairport.app/open?url={encoded}")
}

enum Event {
    Line(&'static str, AnsiColors, String),
    Interrupted,
}

/// The processes `dev` runs, by name. Dropping them stops them, so a panic leaves none behind.
#[derive(Default)]
struct Children(Vec<(&'static str, Child)>);

impl Drop for Children {
    fn drop(&mut self) {
        stop(self.0.iter_mut().map(|(_, child)| child));
    }
}

/// The log of a `dev` process, which knows when the process went from building the app to running it.
struct DevLog {
    log: Log,
    /// Whether Cargo has `Finished`.
    built: bool,
    /// Whether the app runs, so its output no longer says what is wrong with a build.
    opened: bool,
}

impl DevLog {
    /// A failure comes right after its cause. What was logged long before is something the process
    /// got over.
    const CAUSE_LINES: usize = 50;

    fn new(log: Log) -> Self {
        Self { log, built: false, opened: false }
    }

    /// Keeps a line that `dev` shows for a failure, except the device's own log.
    fn remember(&mut self, line: &str) {
        let plain = ui::strip_ansi(line);
        let text = plain.trim_start();
        let from_device = logcat_line(text).is_some();
        if text.starts_with("Compiling ") {
            // A saved file starts the next build.
            (self.built, self.opened) = (false, false);
        } else if (from_device || cargo_opens_app(line, &mut self.built)) && !self.opened {
            self.opened = true;
            self.log.forget();
        }
        if !from_device {
            self.log.remember(line);
        }
    }

    fn failure(&self) -> (Option<Cause>, String) {
        self.log.failure(if self.opened { 0 } else { Self::CAUSE_LINES })
    }
}

/// Runs every process with prefixed output, calls `ready` once the server accepts connections
/// on `port`, and prints the lines `hear` returns true for, stopping with its error. When one
/// process or the tunnel exits, or Ctrl+C is pressed, stops the rest. Each process's whole output
/// also goes to `target/lairport/logs/dev-<name>.log`.
fn supervise(
    project: &Project,
    marker: &DevMarker,
    tunnel: Option<&Tunnel>,
    processes: Vec<Process>,
    port: Option<u16>,
    ready: impl FnOnce(),
    mut hear: impl FnMut(&str, &str) -> Result<bool>,
) -> Result<u8> {
    let mut ready = Some(ready);
    let mut last_check = std::time::Instant::now();
    let (tx, rx) = mpsc::channel::<Event>();
    // A flag, not only a message: a child printing faster than the terminal keeps the channel
    // full, and the interrupt must not wait behind its lines.
    let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = interrupted.clone();
    let ctrlc_tx = tx.clone();
    // Before the children, so it is still in place while they are stopped.
    let _interrupts = signals::on_interrupt(move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = ctrlc_tx.send(Event::Interrupted);
    })?;
    let mut children = Children::default();
    let mut logs: HashMap<&str, DevLog> = HashMap::new();
    let width = processes.iter().map(|p| p.name.len()).max().unwrap_or(0);

    for process in processes {
        let mut command = process.command(project);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return Err(miette!(
                    code = "dev::spawn_failed",
                    help = "run `lairport doctor` to check your toolchain",
                    "cannot start `{}`: {error}",
                    process.display()
                ));
            }
        };
        for stream in [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as _),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            let (name, color) = (process.name, process.color);
            std::thread::spawn(move || {
                read_lines(stream, |line| tx.send(Event::Line(name, color, line)).is_ok());
            });
        }
        let log = Log::start(project, &format!("dev-{}", process.name), &process);
        logs.insert(process.name, DevLog::new(log));
        children.0.push((process.name, child));
        // Each child leads its own process group, so a later dev can stop what this one leaves.
        let groups = tunnel.map(|tunnel| tunnel.group).into_iter().chain(children.0.iter().map(|(_, c)| c.id()));
        marker.record(&groups.collect::<Vec<_>>());
    }

    if port.is_none() {
        ready.take().expect("not yet called")();
    }

    let mut show = |name, color, line: String| -> Result<()> {
        let log = logs.get_mut(name).expect("each process has a log");
        log.log.save(&line);
        if hear(name, &line)? {
            log.remember(&line);
            let prefix = format!("{name:>width$} │");
            ui::err_line(format_args!("{} {line}", prefix.if_supports_color(Stderr, |t| t.color(color))));
        }
        Ok(())
    };
    let mut code = 0;
    let mut last_exit_check = std::time::Instant::now();
    loop {
        // Nobody sees the output of `lairport dev 2>&1 | head` any more, so it ends as on Ctrl+C.
        if interrupted.load(std::sync::atomic::Ordering::SeqCst) || ui::unread() {
            ui::err_line("");
            ui::info("Stopping...");
            break;
        }
        if let Some(port) = port
            && ready.is_some()
            && last_check.elapsed() >= std::time::Duration::from_millis(300)
        {
            last_check = std::time::Instant::now();
            let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            if std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(100)).is_ok() {
                ready.take().expect("checked above")();
            }
        }
        match rx.recv_timeout(std::time::Duration::from_millis(250)) {
            Ok(Event::Line(name, color, line)) => show(name, color, line)?,
            Ok(Event::Interrupted) => {
                ui::err_line("");
                ui::info("Stopping...");
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        // Checked on a timer rather than only when output pauses, so a process that crashes
        // while another keeps logging, such as Vite, still stops the run.
        if last_exit_check.elapsed() >= std::time::Duration::from_millis(250) {
            last_exit_check = std::time::Instant::now();
            if let Some(tunnel) = tunnel
                && let Some(status) = tunnel.exited()
            {
                ui::warn(format!(
                    "The {} tunnel exited with {status}. Stopping the others... Run dev --tunnel again for a new address.",
                    tunnel.program
                ));
                code = 1;
                break;
            }
            if let Some((name, status)) =
                children.0.iter_mut().find_map(|(name, child)| child.try_wait().ok().flatten().map(|s| (*name, s)))
            {
                if status.success() {
                    ui::info(format!("{name} exited. Stopping the others..."));
                    break;
                }
                // Its last lines, which say why, can still be on their way.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
                while std::time::Instant::now() < deadline
                    && let Ok(Event::Line(name, color, line)) = rx.recv_timeout(std::time::Duration::from_millis(100))
                {
                    show(name, color, line)?;
                }
                ui::warn(format!("{name} exited with {status}. Stopping the others..."));
                let (cause, help) = logs[name].failure();
                return Err(match cause {
                    Some(cause) => {
                        miette!(code = "dev::process_failed", help = help, "{name} stopped: {}", cause.message)
                    }
                    None => miette!(code = "dev::process_failed", help = help, "{name} stopped ({status})"),
                });
            }
        }
    }
    Ok(code)
}

/// Stops what a `dev` killed without cleaning up (such as with `kill -9`) left running: its
/// server, Vite, and Tauri still hold the ports and the build lock this run needs, and its tunnel
/// is still public.
fn stop_orphans(project: &Project) {
    for platform in ["ios", "android", "desktop", "web"] {
        let DevState::Orphaned(groups) = project.dev_state(platform) else { continue };
        #[cfg(not(unix))]
        let _ = groups;
        #[cfg(unix)]
        {
            for group in &groups {
                // SAFETY: kill with a negative ID signals a process group the earlier dev started.
                unsafe { libc::kill(-(*group as i32), libc::SIGTERM) };
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            // SAFETY: signal 0 only checks that the group exists.
            let running = || groups.iter().any(|group| unsafe { libc::kill(-(*group as i32), 0) } == 0);
            while running() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            for group in &groups {
                // SAFETY: as above; the group ignored SIGTERM for 5 seconds.
                unsafe { libc::kill(-(*group as i32), libc::SIGKILL) };
            }
        }
        project.clear_dev_marker(platform);
        ui::info("Stopped the processes an earlier lairport dev left running.");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_preview_link_encodes_the_server_as_the_page_reads_it() {
        assert_eq!(
            super::preview_link("http://192.168.1.20:8000"),
            "https://preview.lairport.app/open?url=http%3A%2F%2F192.168.1.20%3A8000"
        );
        // A path, query, and non-ASCII host survive the trip.
        assert_eq!(
            super::preview_link("https://café.trycloudflare.com/receipts?tab=1&x=a b"),
            "https://preview.lairport.app/open?url=https%3A%2F%2Fcaf%C3%A9.trycloudflare.com%2Freceipts%3Ftab%3D1%26x%3Da%20b"
        );
    }

    use std::io::{Read, Write};
    use std::net::IpAddr;

    use super::{DevLog, Quiet, no_device_found, pick_lan_address, tauri_device};
    use crate::android::Device;
    use crate::process::{Log, Process};
    use crate::project::Project;

    #[test]
    fn dev_puts_back_url_types_a_plugins_build_replaced() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let root = tempfile::tempdir().unwrap();
        let project = Project { root: root.path().into(), package_name: "acme".into() };
        let folder = project.native_dir().join("gen/apple/acme_iOS");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(project.native_dir().join("Cargo.toml"), "[package]\nname = \"acme-native\"\n").unwrap();
        std::fs::write(
            root.path().join("lairport.toml"),
            "[app]\nid = \"com.acme.app\"\nname = \"Acme\"\n[server]\nurl = \"https://acme.com\"\n[deep_links]\nschemes = [\"acme\"]\n[ios.info_plist]\nCFBundleURLTypes = [{ CFBundleURLSchemes = [\"fb123\"] }]\n",
        )
        .unwrap();
        let info = folder.join("Info.plist");
        let types = || -> usize {
            let info = plist::from_file::<_, serde_json::Value>(&info).unwrap();
            info["CFBundleURLTypes"].as_array().unwrap().len()
        };
        // As the plugin's build script leaves it, with a key that Tauri added for dev.
        let schemes = serde_json::json!({
            "CFBundleURLTypes": [{ "CFBundleURLSchemes": ["acme"] }],
            "NSLocalNetworkUsageDescription": "Loads the app.",
        });
        let stop = Arc::new(AtomicBool::new(false));
        plist::to_file_xml(&info, &schemes).unwrap();
        let watcher = super::watch_url_types(project, stop.clone());
        for _ in 0..200 {
            if types() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        stop.store(true, Ordering::SeqCst);
        watcher.join().unwrap();
        assert_eq!(types(), 2);
        let after = plist::from_file::<_, serde_json::Value>(&info).unwrap();
        assert_eq!(after["CFBundleURLTypes"][1]["CFBundleURLSchemes"][0], "fb123");
        assert_eq!(after["NSLocalNetworkUsageDescription"], "Loads the app.");
    }

    #[test]
    fn a_tunnel_has_a_problem_only_when_the_app_does_not_answer() {
        let problem = |answer: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                let (mut visitor, _) = listener.accept().unwrap();
                let _ = visitor.read(&mut [0; 1024]);
                visitor.write_all(format!("HTTP/1.1 {answer}\r\nContent-Length: 0\r\n\r\n").as_bytes()).unwrap();
            });
            super::tunnel_problem(&url)
        };
        assert_eq!(problem("502 Bad Gateway").as_deref(), Some("answered with status 502 Bad Gateway"));
        assert!(problem("530 Origin Error").is_some());
        // ngrok answers with its own 404 while its agent is stopped.
        assert_eq!(
            problem("404 Not Found\r\nngrok-error-code: ERR_NGROK_3200").as_deref(),
            Some("answered with ERR_NGROK_3200")
        );
        // The app's own answers, a redirect to nowhere included.
        for answer in ["200 OK", "302 Found\r\nLocation: http://127.0.0.1:1/login", "404 Not Found", "500 Oops"] {
            assert_eq!(problem(answer), None, "{answer}");
        }
    }

    #[test]
    fn port_in_use_on_ipv6_localhost_leaves_vite_alone() {
        // A machine without IPv6 has nothing to check.
        let Ok(other) = std::net::TcpListener::bind("[::1]:0") else { return };
        let port = other.local_addr().unwrap().port();
        assert!(super::ensure_free(port, &super::LOCALHOST, "Laravel Rust server", "--port", None).is_err());
        assert!(super::ensure_free(port, &super::LOCALHOST[..1], "Vite dev server", "dev.vite_port", None).is_ok());
    }

    #[test]
    fn cargo_opens_the_app_with_its_first_running_line_after_it_finished() {
        let mut built = false;
        for line in [
            "     Running DevCommand (`cargo  run --no-default-features --color always --`)",
            "\u{1b}[1m\u{1b}[92m     Running\u{1b}[0m `rustc --crate-name native src/main.rs`",
            "\u{1b}[1m\u{1b}[96m    Building\u{1b}[0m [=====> ] 9/10: native(bin)",
            "\r\u{1b}[K\u{1b}[1m\u{1b}[92m    Finished\u{1b}[0m `dev` profile [unoptimized] target(s) in 2s",
            "warning: the following packages contain code that will be rejected",
        ] {
            assert!(!super::cargo_opens_app(line, &mut built), "{line}");
        }
        let running = "\u{1b}[1m\u{1b}[92m     Running\u{1b}[0m `/home/you/acme/target/debug/native`";
        assert!(super::cargo_opens_app(running, &mut built));
    }

    #[test]
    fn tauri_gets_a_device_name_only_when_it_must_choose() {
        let emulator = |serial: &str, name: &str| Device { serial: serial.to_owned(), name: name.to_owned() };
        let (pixel, other) = (emulator("emulator-5554", "Pixel_9"), emulator("emulator-5556", "Pixel_8"));
        assert_eq!(tauri_device(std::slice::from_ref(&pixel), Some(&pixel), None).unwrap(), None);
        assert_eq!(tauri_device(&[pixel.clone(), other], Some(&pixel), None).unwrap().as_deref(), Some("Pixel_9"));
        // Tauri's fuzzy match can't tell two devices with one name apart.
        let twin = emulator("emulator-5558", "Pixel_9");
        assert!(tauri_device(&[pixel.clone(), twin], Some(&pixel), None).is_err());
        // iOS and the desktop get --device as given.
        assert_eq!(tauri_device(&[], None, Some("iPhone 17")).unwrap().as_deref(), Some("iPhone 17"));
    }

    #[test]
    fn tauri_android_output_says_when_no_device_is_found() {
        assert!(no_device_found("\u{1b}[31mError\u{1b}[0m No available Android Emulator detected"));
        assert!(no_device_found(r#"Error Failed to run "Android Studio": No such file or directory (os error 2)"#));
        assert!(!no_device_found("Info Installing target aarch64-linux-android"));
    }

    #[test]
    fn quiet_keeps_the_apps_logs_and_every_warning_and_error() {
        let mut quiet = Quiet::default();
        let shown = |quiet: &mut Quiet, line: &str| quiet.show(line);
        // Gradle's notes about Tauri's template, with their indented continuation lines.
        assert!(!shown(
            &mut quiet,
            "w: file:///gen/android/WryActivity.kt:73:46 'fun onBackPressed(): Unit' is deprecated."
        ));
        assert!(!shown(&mut quiet, "      {@link OnBackPressedDispatcher} via {@link #getOnBackPressedDispatcher()}."));
        assert!(!shown(
            &mut quiet,
            "warning: [options] source value 8 is obsolete and will be removed in a future release"
        ));
        assert!(shown(&mut quiet, "        Info Installing target aarch64-linux-android"), "Tauri's own steps stay");
        // The device's log: other tags' chatter goes, the app's own lines and warnings stay.
        assert!(!shown(&mut quiet, "I/ImeTracker( 4321): onRequestHide at ORIGIN_CLIENT"));
        assert!(!shown(&mut quiet, "D/HWUI    ( 4321): s_glBindAttribLocation: bind attrib 0 name position"));
        assert!(shown(&mut quiet, "I/RustStdoutStderr( 4321): server listening"));
        assert!(shown(&mut quiet, "I/chromium( 4321): [INFO:CONSOLE(1)] \"page loaded\""));
        assert!(shown(&mut quiet, "E/AndroidRuntime( 4321): FATAL EXCEPTION: main"));
        assert!(shown(&mut quiet, "W/FrameTracker( 4321): Missed SF frame"));
        assert!(shown(&mut quiet, "BUILD SUCCESSFUL in 1m 2s"));
        // Tauri's `logcat -v color` prints threadtime lines.
        let threadtime = |level: &str, tag: &str| format!("12-07 15:04:05.123  4321  4350 {level} {tag:<8}: message");
        assert!(!shown(&mut quiet, &threadtime("I", "AdrenoVK-0")));
        // The app's main thread, whose thread ID is its process ID.
        assert!(!shown(&mut quiet, "12-07 00:03:27.707 16615 16615 I AdrenoVK-0: QUALCOMM build"));
        assert!(!shown(&mut quiet, "12-07 00:03:27.707 16615 16615 I cr_PolicyProvider: policies"));
        assert!(shown(&mut quiet, "12-07 00:03:27.707 16615 16615 I RustStdoutStderr: server listening"));
        assert!(!shown(
            &mut quiet,
            "12-07 00:03:27.707 16615 16630 I RustStdoutStderr: s_glBindAttribLocation: bind attrib 0"
        ));
        assert!(shown(
            &mut quiet,
            "12-07 00:03:27.707 16615 16630 E RustStdoutStderr: panicked at src/settings_global.rs:12"
        ));
        assert!(!shown(
            &mut quiet,
            "12-07 00:03:27.707 16615 16615 W om.dateplot.app: Accessing hidden method Landroid/x"
        ));
        assert!(!shown(&mut quiet, "12-07 00:03:27.707 16615 16615 W ziparchive: Unable to open base.dm"));
        assert!(shown(&mut quiet, "12-07 00:03:27.707 16615 16615 W chromium: [WARNING:CONSOLE] slow page"));
        let seed = "[1207/000858.630921:INFO:android_webview/browser/variations/variations_seed_loader.cc:67] Failed";
        assert!(!shown(&mut quiet, &format!("12-07 00:08:58.630 16615 16640 I chromium: {seed}")));
        assert!(!shown(&mut quiet, &format!("12-07 00:08:58.630 16615 16640 I RustStdoutStderr: {seed}")));
        assert!(shown(&mut quiet, "12-07 00:08:58.630 16615 16615 I chromium: [INFO:CONSOLE(1)] \"page loaded\""));
        assert!(!shown(&mut quiet, &threadtime("E", "AdrenoGLES-0")));
        assert!(!shown(&mut quiet, &threadtime("I", "cr_AwContents")));
        assert!(!shown(&mut quiet, &threadtime("E", "FilePhenotypeFlags")));
        assert!(!shown(&mut quiet, &threadtime("I", "FirebaseApp")));
        assert!(shown(&mut quiet, &threadtime("W", "FirebaseApp")));
        assert!(shown(&mut quiet, &threadtime("I", "Tauri/Console")));
        assert!(shown(&mut quiet, &threadtime("D", "RustStdoutStderr")));
        assert!(shown(&mut quiet, &threadtime("E", "AndroidRuntime")));
        assert!(!shown(
            &mut quiet,
            "Deprecated Gradle features were used in this build, making it incompatible with Gradle 9.0."
        ));
        assert!(!shown(&mut quiet, "        Info \"libapp.so\" requires shared lib \"libc.so\""));
    }

    #[test]
    fn only_the_end_of_a_build_explains_a_failed_process() {
        const FULL: &str = "java.io.IOException: write failed: ENOSPC (No space left on device)";
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let cause = |lines: &[&str]| {
            let mut log = DevLog::new(Log::start(&project, "dev-test", &Process::new("test", "sh", &[], "")));
            lines.iter().for_each(|line| log.remember(line));
            log.failure().0.map(|cause| cause.code)
        };
        let on_phone = format!("\u{1b}[31m12-07 15:04:05.123  4321  4350 E AndroidRuntime: {FULL}\u{1b}[0m");
        let unplugged = "Error adb: device 'ZY22J64W7V' not found";
        let running = ["    Finished `dev` profile in 2s", "     Running `target/debug/app`"];

        assert_eq!(cause(&[FULL, "BUILD FAILED in 9s"]), Some("build::disk_full"));
        assert_eq!(cause(&[&on_phone, unplugged]), None);
        // The app's own output, and what the build got over before the app ran.
        assert_eq!(cause(&[running[0], running[1], FULL, unplugged]), None);
        assert_eq!(cause(&[FULL, running[0], running[1], unplugged]), None);
        // The next build, after a file was saved.
        assert_eq!(cause(&[running[0], running[1], "   Compiling app v0.1.0", FULL]), Some("build::disk_full"));
        let mut old = vec![FULL];
        old.extend(["page reload"; 60]);
        assert_eq!(cause(&old), None);
    }

    fn interfaces(list: &[(&str, &str)]) -> Vec<(String, IpAddr)> {
        list.iter().map(|(name, address)| ((*name).to_owned(), address.parse().unwrap())).collect()
    }

    #[test]
    fn the_lan_address_skips_bridges_vpns_and_link_local_addresses() {
        // An orb lists its host-facing bridge first; a phone cannot route to it.
        let orb = interfaces(&[("lo", "127.0.0.1"), ("cfeth0", "10.0.0.1"), ("eth0", "192.168.1.20")]);
        assert_eq!(pick_lan_address(&orb), Some(("eth0".into(), "192.168.1.20".parse().unwrap())));

        let laptop = interfaces(&[
            ("docker0", "172.17.0.1"),
            ("utun4", "100.101.102.103"),
            ("en0", "169.254.10.2"),
            ("en0", "10.0.0.42"),
            ("fe80", "fe80::1"),
        ]);
        assert_eq!(pick_lan_address(&laptop), Some(("en0".into(), "10.0.0.42".parse().unwrap())));

        // With only virtual networks, the first private one is still better than nothing.
        let only_bridges = interfaces(&[("lo", "127.0.0.1"), ("cfeth0", "10.0.0.1"), ("docker0", "172.17.0.1")]);
        assert_eq!(pick_lan_address(&only_bridges), Some(("cfeth0".into(), "10.0.0.1".parse().unwrap())));
        assert_eq!(pick_lan_address(&interfaces(&[("lo", "127.0.0.1")])), None);
    }
}
