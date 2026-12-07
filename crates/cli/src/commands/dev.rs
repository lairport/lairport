//! `lairport dev`: runs the app's server, queue worker, and Vite on the LAN, plus the Tauri
//! dev loop or a QR code, and stops them all together. The desktop app runs on this computer, so
//! `dev desktop` serves on 127.0.0.1 instead.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, TcpListener};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;

use lairport_config::Config;
use miette::{Result, miette};
use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};
use serde_json::json;

use crate::android::{self, Device};
use crate::commands::sync;
use crate::process::Process;
use crate::project::{DevMarker, DevState, KEY_GENERATE, Project};
use crate::tauri::PackageManager;
use crate::{DevArgs, Platform, ui};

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
}

/// The host, ports, and processes for a `dev` run. Pure apart from reading `.env` and the LAN
/// address, so `--dry-run` and the tests see exactly what runs. `public_url` is the tunnel's
/// address with `--tunnel`.
pub fn plan(
    project: &Project,
    config: &Config,
    args: &DevArgs,
    public_url: Option<&str>,
) -> Result<(Endpoints, Vec<Process>)> {
    let env = project.env();
    // A connected Android phone or emulator is reached over USB unless --host says otherwise. With
    // --tunnel, pages come through the tunnel, and USB still carries Reverb.
    let devices = match args.platform {
        Some(Platform::Android) => android::devices(),
        _ => Vec::new(),
    };
    let device = android::pick(&devices, args.device.as_deref());
    if args.platform == Some(Platform::Desktop) && args.device.is_some() {
        return Err(miette!(
            code = "dev::device_for_phones",
            help = "the desktop app opens on this computer; drop --device",
            "--device picks a phone, simulator, or emulator"
        ));
    }
    // Tauri asks which device to use when it cannot tell, and `dev` cannot answer: its output
    // is piped, so the prompt repeats forever. Choose here, or say how to.
    if args.platform == Some(Platform::Android) && device.is_none() && devices.len() > 1 {
        let list: Vec<String> = devices.iter().map(|d| format!("{} ({})", d.name, d.serial)).collect();
        let first = &devices[0].serial;
        return Err(match &args.device {
            Some(wanted) => miette!(
                code = "dev::unknown_device",
                help = format!("pass one of them, such as `--device {first}`"),
                "no connected device is called `{wanted}`; connected: {}",
                list.join(", ")
            ),
            None => miette!(
                code = "dev::several_devices",
                help = format!("pass the one to use, such as `--device {first}`"),
                "{} Android devices are connected: {}",
                devices.len(),
                list.join(", ")
            ),
        });
    }
    // adb's own error for these comes after the whole build and doesn't say what to do (catalog DEV-16).
    if let Some(device) = device.as_ref().filter(|_| args.platform == Some(Platform::Android))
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
    let tauri_device = tauri_device(&devices, device.as_ref(), args.device.as_deref())?;
    let usb = device.clone().filter(|_| args.host.is_none());
    let desktop = args.platform == Some(Platform::Desktop) && args.host.is_none();
    let (host, interface) = match (&usb, args.host.as_deref().unwrap_or(&config.dev.host)) {
        (Some(_), _) => (LOOPBACK.to_owned(), None),
        (None, _) if public_url.is_some() => (LOOPBACK.to_owned(), None),
        (None, _) if desktop => (LOOPBACK.to_owned(), None),
        // The iOS simulator shares this machine's network, and 127.0.0.1 keeps pages a secure
        // context, which camera and clipboard APIs need, and working without Wi-Fi.
        (None, _)
            if args.platform == Some(Platform::Ios) && args.host.is_none() && ios_simulator(args.device.as_deref()) =>
        {
            (LOOPBACK.to_owned(), None)
        }
        (None, "auto") => {
            let (interface, address) = lan_address()?;
            (address.to_string(), Some(interface))
        }
        (None, host) => (host.to_owned(), None),
    };
    let port = match (args.port, config.dev.port, env.get("SERVER_PORT")) {
        (Some(port), _, _) | (None, Some(port), _) => port,
        (None, None, Some(text)) => text.parse().map_err(|_| {
            miette!(
                code = "dev::invalid_port",
                help = "set SERVER_PORT in .env to a port number such as 8000",
                "SERVER_PORT in .env is `{text}`, not a port"
            )
        })?,
        (None, None, None) => 8000,
    };
    let reverb = reverb(project, &env, args.no_server)?;
    let public_url = public_url.map(str::to_owned);
    let endpoints = Endpoints { host, port, vite_port: config.dev.vite_port, usb, reverb, interface, public_url };
    let url = endpoints.app_url();

    let mut processes = Vec::new();
    if !args.no_server {
        let scripts = project.npm_scripts();
        // dev:queue is optional: an app without queued jobs may have removed it.
        for script in ["dev:server", "dev:vite"] {
            if !scripts.iter().any(|s| s == script) {
                return Err(miette!(
                    code = "dev::missing_script",
                    help = "lairport dev runs the dev:server and dev:vite scripts from a `laravel new --rust` app; add them back to package.json, or pass --no-server and run your server yourself with SERVER_HOST=0.0.0.0",
                    "package.json has no `{script}` script"
                ));
            }
        }
        let manager = PackageManager::detect(&project.root);
        let server_env = vec![
            ("SERVER_HOST".to_owned(), "0.0.0.0".to_owned()),
            ("SERVER_PORT".to_owned(), port.to_string()),
            ("APP_URL".to_owned(), url.clone()),
        ];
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
        for script in dev_scripts(project).into_iter().filter(|script| !ours(script)) {
            let name: &'static str = Box::leak(script.trim_start_matches("dev:").to_owned().into_boxed_str());
            processes.push(npm(name, &script, vec![], server_env.clone(), AnsiColors::BrightBlue));
        }
        let mut vite_env = vec![("APP_URL".to_owned(), url.clone())];
        if let Some(reverb) = endpoints.reverb.as_ref().filter(|reverb| reverb.started) {
            let port = reverb.server_port.to_string();
            let mut process = match scripts.iter().any(|s| s == "dev:reverb") {
                true => npm("reverb", "dev:reverb", vec![], vec![], AnsiColors::Cyan),
                false => Process::new(
                    "reverb",
                    "cargo",
                    &["run", "--quiet", "--", "reverb:start", "--host", "0.0.0.0", "--port", &port],
                    "",
                ),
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
            return finish(project, config, args, endpoints, processes, tauri_device);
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

    finish(project, config, args, endpoints, processes, tauri_device)
}

/// Adds the Tauri dev loop for `dev <platform>`, which opens the app at `endpoints`.
fn finish(
    project: &Project,
    config: &Config,
    args: &DevArgs,
    endpoints: Endpoints,
    mut processes: Vec<Process>,
    tauri_device: Option<String>,
) -> Result<(Endpoints, Vec<Process>)> {
    let url = endpoints.app_url();
    if let Some(platform) = args.platform {
        // Point the app at this machine and let the LAN origin call native code, without writing
        // either into tauri.conf.json. The window opens the LAN URL itself rather than through
        // `devUrl`: Tauri serves a localhost or IP `devUrl` through its own protocol on phones,
        // and Android's WebView and WKWebView drop Set-Cookie on those responses, so sessions
        // and CSRF tokens never stuck and every form POST failed with 419.
        let origin = [format!("{url}/*")];
        let dev = match platform {
            Platform::Desktop => config.desktop_capability("dev", &origin),
            _ => config.capability("dev", &origin),
        };
        let capabilities = vec![json!("mobile"), json!("desktop"), dev];
        // The whole window, since `--config` replaces the list: the desktop app keeps its size.
        let mut window = config.main_window();
        window["url"] = json!(format!("{url}{}", config.server.start_path));
        if platform == Platform::Desktop {
            window["userAgent"] = json!(config.desktop_user_agent(std::env::consts::OS));
        }
        let mut overrides = json!({
            "app": {
                "windows": [window],
                "security": { "capabilities": capabilities },
            },
        });
        // Tauri merges tauri.<os>.conf.json after `--config`, so on the desktop the window keeps
        // its `start_path` URL, which dev resolves against `devUrl`. The desktop WebView loads
        // `devUrl` directly, without the phones' protocol and its dropped cookies.
        if platform == Platform::Desktop {
            overrides["build"] = json!({ "devUrl": url });
        }
        let mut tauri = crate::tauri::process(project, platform.tauri(), &platform.tauri_args("dev"));
        tauri.args.extend(tauri_device);
        tauri.args.extend(["--config".to_owned(), overrides.to_string()]);
        tauri.color = AnsiColors::Yellow;
        processes.push(tauri);
    }
    Ok((endpoints, processes))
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

/// The `adb reverse` commands that map the phone's server, Vite, and Reverb ports to this machine.
fn reverse(endpoints: &Endpoints, remove: bool) -> Vec<Process> {
    let Some(device) = &endpoints.usb else { return Vec::new() };
    let adb = android::adb_path().display().to_string();
    let reverb = endpoints.reverb.as_ref().map(|reverb| (reverb.port, reverb.server_port));
    [(endpoints.port, endpoints.port), (endpoints.vite_port, endpoints.vite_port)]
        .into_iter()
        .chain(reverb)
        .map(|(phone, here)| {
            let (phone, here) = (format!("tcp:{phone}"), format!("tcp:{here}"));
            let args: Vec<&str> = if remove {
                vec!["-s", &device.serial, "reverse", "--remove", &phone]
            } else {
                vec!["-s", &device.serial, "reverse", &phone, &here]
            };
            let mut process = Process::new("adb", &adb, &args, "");
            process.quiet = true;
            process
        })
        .collect()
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

/// Whether `dev ios` opens a simulator rather than a connected iPhone or iPad: the simulator
/// named with `--device`, or with no name, any simulator when no device is connected, as Tauri
/// picks a connected device first.
fn ios_simulator(device: Option<&str>) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let listing = std::process::Command::new("xcrun")
        .args(["xctrace", "list", "devices"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let connected = connected_ios_devices(&listing);
    match device {
        Some(name) => !connected.iter().any(|line| line.contains(name)),
        None => connected.is_empty(),
    }
}

/// The iPhones and iPads in `xcrun xctrace list devices`: lines under `== Devices ==` with an
/// OS version, such as `Jane's iPhone (18.1) (00008110-001234)`. This Mac is listed there too,
/// without one.
fn connected_ios_devices(listing: &str) -> Vec<&str> {
    let mut section = "";
    let mut devices = Vec::new();
    for line in listing.lines().map(str::trim) {
        if line.starts_with("==") {
            section = line;
        } else if section == "== Devices ==" && line.matches(" (").count() >= 2 {
            devices.push(line);
        }
    }
    devices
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

fn ensure_free(port: u16, what: &str, flag: &str) -> Result<()> {
    if TcpListener::bind(("0.0.0.0", port)).is_ok() {
        return Ok(());
    }
    Err(miette!(
        code = "dev::port_in_use",
        help =
            format!("stop whatever is listening on {port} (such as `laravel dev`), or choose another port with {flag}"),
        "port {port} for the {what} is already in use"
    ))
}

pub fn run(cwd: &Path, args: DevArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    // The tunnel opens first: its address is the APP_URL the server, Vite, and the app use.
    let tunnel = match args.tunnel {
        Some(wanted) if !args.dry_run => {
            let provider = crate::tunnel::pick(wanted)?;
            let port = plan(&project, &config, &args, Some("https://tunnel"))?.0.port;
            ui::step(format!(
                "Opening a tunnel to port {port} with {}...",
                ui::cyan(format!("{provider:?}").to_lowercase())
            ));
            Some(crate::tunnel::open(provider, port)?)
        }
        _ => None,
    };
    // Your own tunnel's lasting address, unless --tunnel asks for a quick one this time.
    let own = match (&args.url, &config.dev.url) {
        _ if args.tunnel.is_some() => None,
        (Some(url), _) => Some(own_tunnel(url, "--url")?),
        (None, Some(url)) => Some(url.trim_end_matches('/').to_owned()),
        (None, None) => None,
    };
    let public_url = match (&tunnel, args.tunnel, &own) {
        (Some(tunnel), ..) => Some(tunnel.url.as_str()),
        (None, Some(_), _) => Some("https://<tunnel address>"),
        (None, None, own) => own.as_deref(),
    };
    let (endpoints, processes) = plan(&project, &config, &args, public_url)?;
    let url = endpoints.app_url();
    let open = match config.server.start_path.as_str() {
        "/" => url.clone(),
        path => format!("{url}{path}"),
    };

    if args.dry_run {
        ui::heading("lairport dev would run:");
        if let Some(platform) = args.platform {
            crate::native::print_steps(&project, &config, platform);
        }
        for process in reverse(&endpoints, false).iter().chain(&processes) {
            eprintln!("  {}", process.display());
        }
        eprintln!("  App URL: {open}");
        return Ok(0);
    }

    let plan = sync::plan(&project, &config)?;
    if !plan.writes.is_empty() {
        sync::write(&plan)?;
        ui::success(format!("Synced {} native files from {}.", plan.writes.len(), project.config_file()));
    }
    if let Some(platform) = args.platform {
        crate::native::prepare(&project, &config, platform)?;
    }
    stop_orphans(&project);
    if !args.no_server {
        ensure_free(endpoints.port, "Laravel Rust server", "--port")?;
        if endpoints.public_url.is_none() {
            ensure_free(
                endpoints.vite_port,
                "Vite dev server",
                &format!("dev.vite_port in {}", project.config_file()),
            )?;
        }
        if let Some(reverb) = endpoints.reverb.as_ref().filter(|reverb| reverb.started) {
            ensure_free(reverb.server_port, "Reverb server", "REVERB_SERVER_PORT in .env")?;
        }
    }

    if let Some(own) = &own {
        ui::info(format!("Using your tunnel at {own}, which must forward to port {}.", endpoints.port));
    }
    if endpoints.public_url.is_some() {
        // A hot file left by an earlier Vite dev server would send pages to it instead of the build.
        let _ = std::fs::remove_file(project.path("public/hot"));
        if args.no_server {
            ui::warn(format!(
                "Your server's APP_URL must be {url} for redirects and links to work through the tunnel."
            ));
        }
    }

    if !args.no_server && project.app_key_missing() {
        ui::warn(format!(
            "APP_KEY in .env is empty, so every page will fail with a 500 error. Run {} first.",
            ui::cyan(KEY_GENERATE)
        ));
    }

    for forward in reverse(&endpoints, false) {
        forward.run(&project)?;
    }

    // Show the exact Tauri command, as build does, so the device it targets is visible.
    if let Some(platform) = args.platform
        && let Some(tauri) = processes.iter().find(|process| process.name == platform.tauri())
    {
        ui::step(format!("Running {}...", ui::cyan(tauri.display())));
    }
    let marker = project.mark_dev_running(args.platform.map_or("web", Platform::tauri));
    let banner = || print_banner(&config.app.name, &open, &endpoints, args.platform, args.no_server);
    // On Android, "running" waits until the app opens on the device, not until the server answers.
    let android = args.platform == Some(Platform::Android);
    let ready = || match android {
        true => ui::step(format!(
            "{} opens on the device once the Android build finishes. The first build can take a few minutes...",
            config.app.name
        )),
        false => banner(),
    };
    let mut opened = false;
    let hear = |process: &str, line: &str| match android_news(android && process == Platform::Android.tauri(), line) {
        Some(AndroidNews::Opened) if !opened => {
            opened = true;
            banner();
            Ok(())
        }
        Some(AndroidNews::NoDevice) => Err(no_android_device()),
        _ => Ok(()),
    };
    let code = if args.no_server {
        ready();
        supervise(&project, &marker, processes, None, || {}, hear)
    } else {
        ui::step("Starting the server, queue worker, and Vite. The first build can take a few minutes...");
        eprintln!();
        supervise(&project, &marker, processes, Some(endpoints.port), ready, hear)
    };
    for remove in reverse(&endpoints, true) {
        let _ = remove.command(&project).output();
    }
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

/// `--url`: your own tunnel's public https origin, such as `https://dev.acme.com`.
fn own_tunnel(text: &str, from: &str) -> Result<String> {
    let host = text.strip_prefix("https://").map(|rest| rest.trim_end_matches('/'));
    let url = host.filter(|host| {
        !host.is_empty()
            && !host.contains(['/', '?', '#', ' '])
            && !["localhost", "127.0.0.1"].contains(&host.split(':').next().unwrap_or_default())
    });
    match url {
        Some(host) => Ok(format!("https://{host}")),
        None => Err(miette!(
            code = "dev::invalid_url",
            help = "pass the https address your tunnel gives this machine, without a path, such as `--url https://dev.acme.com`",
            "{from} `{text}` is not a public https address"
        )),
    }
}

/// What a line from `tauri android dev` says about the device.
#[derive(Debug, PartialEq, Eq)]
enum AndroidNews {
    /// `adb shell am start` printed `Starting: Intent { cmp=… }`: the app is open on the device.
    Opened,
    /// Tauri found no device to use, so it looks for an emulator and then opens Android Studio.
    NoDevice,
}

fn android_news(from_tauri: bool, line: &str) -> Option<AndroidNews> {
    if !from_tauri {
        None
    } else if line.contains("Starting: Intent {") {
        Some(AndroidNews::Opened)
    } else if line.contains("No available Android Emulator detected")
        || line.contains("Failed to run \"Android Studio\"")
    {
        Some(AndroidNews::NoDevice)
    } else {
        None
    }
}

/// The error for Tauri finding no device, in place of its Android Studio fallback.
fn no_android_device() -> miette::Report {
    let devices = android::devices();
    let Some(first) = devices.first() else {
        return miette!(
            code = "dev::no_android_device",
            help = "connect a phone with USB debugging on and allow this computer when it asks, or start an emulator; \
                    `lairport devices` lists what adb sees. A phone needs no Android Studio",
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

fn print_banner(name: &str, open: &str, endpoints: &Endpoints, platform: Option<Platform>, no_server: bool) {
    eprintln!();
    let local = endpoints.host == LOOPBACK;
    if endpoints.public_url.is_some() {
        ui::success(format!("{name} is running at a public address, which any phone can open."));
        eprintln!("  {}  {}", ui::dim("App   "), ui::cyan(open));
        if !no_server {
            eprintln!("  {}", ui::dim("Assets rebuild when you save; pull to refresh to see them."));
        }
        eprintln!("  {}", ui::dim("Anyone with the address can open it while dev runs."));
        if platform.is_none() {
            eprintln!("\n  Scan with your phone's camera to open the app in its browser:");
            ui::qr(open);
        }
        eprintln!("  {}\n", ui::dim("Press Ctrl+C to stop."));
        return;
    }
    match &endpoints.usb {
        Some(device) => ui::success(format!("{name} is running on {} over USB.", device.name)),
        None if local => ui::success(format!("{name} is running on this computer.")),
        None => match &endpoints.interface {
            Some(interface) => ui::success(format!(
                "{name} is running on your network at {} ({interface}). Pass --host if your phone cannot reach it.",
                endpoints.host
            )),
            None => ui::success(format!("{name} is running on your network.")),
        },
    }
    eprintln!("  {}  {}", ui::dim("App   "), ui::cyan(open));
    eprintln!("  {}  http://{}:{}", ui::dim("Vite  "), endpoints.host, endpoints.vite_port);
    if let Some(reverb) = &endpoints.reverb {
        eprintln!("  {}  ws://{}:{}", ui::dim("Reverb"), endpoints.host, reverb.port);
    }
    if endpoints.usb.is_none() && !local {
        let mut ports = vec![endpoints.port.to_string(), endpoints.vite_port.to_string()];
        ports.extend(endpoints.reverb.as_ref().map(|reverb| reverb.server_port.to_string()));
        let last = ports.pop().expect("at least two ports");
        eprintln!(
            "  {}",
            ui::dim(format!(
                "If pages time out on the phone, allow ports {} and {last} through this machine's firewall.",
                ports.join(", ")
            ))
        );
        eprintln!(
            "  {}",
            ui::dim(
                "Over the network, pages are not a secure context, so camera and microphone streams are off. \
                 Plug an Android phone in over USB to use them."
            )
        );
    }
    if platform.is_none() {
        eprintln!("\n  Scan with your phone's camera to open the app in its browser:");
        ui::qr(open);
        eprintln!(
            "  {}",
            ui::dim(
                "Your phone must be on the same network. Run `lairport dev ios` or `dev android` for the native app."
            )
        );
    }
    eprintln!("  {}\n", ui::dim("Press Ctrl+C to stop."));
}

enum Event {
    Line(&'static str, AnsiColors, String),
    Interrupted,
}

/// Runs every process with prefixed output, calls `ready` once the server accepts connections
/// on `port`, and shows `hear` each line, stopping with its error. When one process exits or Ctrl+C is pressed, stops the rest.
fn supervise(
    project: &Project,
    marker: &DevMarker,
    processes: Vec<Process>,
    port: Option<u16>,
    ready: impl FnOnce(),
    mut hear: impl FnMut(&str, &str) -> Result<()>,
) -> Result<u8> {
    let mut ready = Some(ready);
    let mut last_check = std::time::Instant::now();
    let (tx, rx) = mpsc::channel::<Event>();
    let mut children: Vec<(&'static str, Child)> = Vec::new();
    let width = processes.iter().map(|p| p.name.len()).max().unwrap_or(0);

    for process in processes {
        let mut command = process.command(project);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                stop(&mut children);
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
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    if tx.send(Event::Line(name, color, line)).is_err() {
                        break;
                    }
                }
            });
        }
        children.push((process.name, child));
        // Each child leads its own process group, so a later dev can stop what this one leaves.
        marker.record(&children.iter().map(|(_, child)| child.id()).collect::<Vec<_>>());
    }

    if port.is_none() {
        ready.take().expect("not yet called")();
    }

    // A flag, not only a message: a child printing faster than the terminal keeps the channel
    // full, and the interrupt must not wait behind its lines.
    let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = interrupted.clone();
    let ctrlc_tx = tx.clone();
    crate::signals::on_interrupt(move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = ctrlc_tx.send(Event::Interrupted);
    })?;

    let mut code = 0;
    let mut last_exit_check = std::time::Instant::now();
    loop {
        if interrupted.load(std::sync::atomic::Ordering::SeqCst) {
            eprintln!();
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
            Ok(Event::Line(name, color, line)) => {
                let prefix = format!("{name:>width$} │");
                eprintln!("{} {line}", prefix.if_supports_color(Stderr, |t| t.color(color)));
                if let Err(report) = hear(name, &line) {
                    stop(&mut children);
                    return Err(report);
                }
            }
            Ok(Event::Interrupted) => {
                eprintln!();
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
            if let Some((name, status)) =
                children.iter_mut().find_map(|(name, child)| child.try_wait().ok().flatten().map(|s| (*name, s)))
            {
                if !status.success() {
                    ui::warn(format!("{name} exited with {status}. Stopping the others..."));
                    code = 1;
                } else {
                    ui::info(format!("{name} exited. Stopping the others..."));
                }
                break;
            }
        }
    }
    stop(&mut children);
    Ok(code)
}

/// Stops what a `dev` killed without cleaning up (such as with `kill -9`) left running: its
/// server, Vite, and Tauri still hold the ports and the build lock this run needs.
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
        ui::info("Stopped the server, Vite, and app processes an earlier lairport dev left running.");
    }
}

fn stop(children: &mut [(&'static str, Child)]) {
    for (_, child) in children.iter_mut() {
        #[cfg(unix)]
        // SAFETY: kill with a negative PID signals the process group this child leads.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGTERM);
        }
        // Windows has no process groups to signal: end the child's whole tree, such as npm's
        // node and cargo, which would otherwise keep the ports.
        #[cfg(not(unix))]
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).output();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    for (_, child) in children.iter_mut() {
        while child.try_wait().ok().flatten().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // The whole group, not only the child: nodemon can start the server again while it stops,
        // such as when a desktop build has just rewritten Cargo.lock, and that server must not outlive dev.
        #[cfg(unix)]
        // SAFETY: as above; the group had 5 seconds to stop on SIGTERM.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::{AndroidNews, android_news, connected_ios_devices, pick_lan_address, tauri_device};
    use crate::android::Device;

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
    fn tauri_android_output_says_when_the_app_opens_or_no_device_is_found() {
        let opened = "Starting: Intent { cmp=com.acme.app/.MainActivity }";
        assert_eq!(android_news(true, opened), Some(AndroidNews::Opened));
        assert_eq!(android_news(false, opened), None, "only Tauri's own lines count");
        assert_eq!(
            android_news(true, "\u{1b}[31mError\u{1b}[0m No available Android Emulator detected"),
            Some(AndroidNews::NoDevice)
        );
        assert_eq!(
            android_news(true, r#"Error Failed to run "Android Studio": No such file or directory (os error 2)"#),
            Some(AndroidNews::NoDevice)
        );
        assert_eq!(android_news(true, "Info Installing target aarch64-linux-android"), None);
    }

    #[test]
    fn connected_iphones_are_told_apart_from_this_mac_and_simulators() {
        let listing = "== Devices ==\nMeir's MacBook Pro (00006000-001A)\nMeir's iPhone (18.1) (00008110-001234)\n\n\
                       == Devices Offline ==\nOld iPad (17.0) (00008020-00FF)\n\n\
                       == Simulators ==\niPhone 17 Pro Simulator (26.0) (5D1C-AA)\n";
        assert_eq!(connected_ios_devices(listing), ["Meir's iPhone (18.1) (00008110-001234)"]);
        assert!(
            connected_ios_devices("== Devices ==\nMac (0000)\n== Simulators ==\niPhone 17 (26.0) (AB)\n").is_empty()
        );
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
