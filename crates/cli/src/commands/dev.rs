//! `laravel-mobile dev`: runs the app's server, queue worker, and Vite on the LAN, plus the Tauri
//! dev loop or a QR code, and stops them all together.

use std::io::{BufRead, BufReader};
use std::net::{IpAddr, TcpListener};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use laravel_mobile_config::MobileConfig;
use miette::{IntoDiagnostic, Result, miette};
use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};
use serde_json::json;

use crate::commands::sync;
use crate::project::Project;
use crate::{DevArgs, ui};

/// One process `dev` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub name: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Relative to the project root.
    pub dir: String,
    color: AnsiColors,
}

impl Process {
    /// The command as a shell line, for `--dry-run` and errors.
    pub fn display(&self) -> String {
        let env: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={}", shell_quote(v))).collect();
        let cd = if self.dir.is_empty() { String::new() } else { format!("cd {} && ", self.dir) };
        let args: Vec<String> = self.args.iter().map(|a| shell_quote(a)).collect();
        format!(
            "{cd}{}{} {}",
            if env.is_empty() { String::new() } else { env.join(" ") + " " },
            self.program,
            args.join(" ")
        )
        .trim_end()
        .to_owned()
    }
}

fn shell_quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@,".contains(c)) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// Where phones reach this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub host: String,
    pub port: u16,
    pub vite_port: u16,
}

impl Endpoints {
    pub fn app_url(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        format!("http://{host}:{}", self.port)
    }
}

/// The host, ports, and processes for a `dev` run. Pure apart from reading `.env` and the LAN
/// address, so `--dry-run` and the tests see exactly what runs.
pub fn plan(project: &Project, config: &MobileConfig, args: &DevArgs) -> Result<(Endpoints, Vec<Process>)> {
    let env = project.env();
    let host = match args.host.as_deref().unwrap_or(&config.dev.host) {
        "auto" => lan_address()?.to_string(),
        host => host.to_owned(),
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
    let endpoints = Endpoints { host, port, vite_port: config.dev.vite_port };
    let url = endpoints.app_url();

    let mut processes = Vec::new();
    if !args.no_server {
        let scripts = project.npm_scripts();
        for script in ["dev:server", "dev:queue", "dev:vite"] {
            if !scripts.iter().any(|s| s == script) {
                return Err(miette!(
                    code = "dev::missing_script",
                    help = "laravel-mobile dev runs the dev:server, dev:queue, and dev:vite scripts from a `laravel new --rust` app; add them back to package.json, or pass --no-server and run your server yourself with SERVER_HOST=0.0.0.0",
                    "package.json has no `{script}` script"
                ));
            }
        }
        let server_env = vec![
            ("SERVER_HOST".to_owned(), "0.0.0.0".to_owned()),
            ("SERVER_PORT".to_owned(), port.to_string()),
            ("APP_URL".to_owned(), url.clone()),
        ];
        let npm = |name, script: &str, extra: Vec<String>, env: Vec<(String, String)>, color| {
            let mut args = vec!["run".to_owned(), script.to_owned()];
            if !extra.is_empty() {
                args.push("--".to_owned());
                args.extend(extra);
            }
            Process { name, program: "npm".into(), args, env, dir: String::new(), color }
        };
        processes.push(npm("server", "dev:server", vec![], server_env.clone(), AnsiColors::Blue));
        processes.push(npm("queue", "dev:queue", vec![], server_env, AnsiColors::Green));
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
            vec![("APP_URL".to_owned(), url.clone())],
            AnsiColors::Magenta,
        ));
    }

    if let Some(platform) = args.platform {
        // Point the app at this machine and let the LAN origin call native code, without writing
        // either into tauri.conf.json.
        let mut capabilities = vec![json!("mobile")];
        capabilities.push(config.capability("dev", &[format!("{url}/*")]));
        let overrides = json!({
            "build": { "devUrl": url },
            "app": { "security": { "capabilities": capabilities } },
        });
        let mut tauri_args = vec!["tauri".to_owned(), platform.tauri().to_owned(), "dev".to_owned()];
        if let Some(device) = &args.device {
            tauri_args.push(device.clone());
        }
        tauri_args.extend(["--config".to_owned(), overrides.to_string()]);
        processes.push(Process {
            name: platform.tauri(),
            program: "cargo".into(),
            args: tauri_args,
            env: vec![],
            dir: crate::project::MOBILE_DIR.into(),
            color: AnsiColors::Yellow,
        });
    }
    Ok((endpoints, processes))
}

fn lan_address() -> Result<IpAddr> {
    local_ip_address::local_ip().map_err(|error| {
        miette!(
            code = "dev::no_lan_address",
            help = "connect to Wi-Fi or Ethernet, or pass --host with an address your phone can reach",
            "cannot find this machine's LAN address: {error}"
        )
    })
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

fn print_qr(url: &str) {
    if let Ok(code) = qrcode::QrCode::new(url.as_bytes()) {
        let image = code
            .render::<qrcode::render::unicode::Dense1x2>()
            .dark_color(qrcode::render::unicode::Dense1x2::Light)
            .light_color(qrcode::render::unicode::Dense1x2::Dark)
            .quiet_zone(true)
            .build();
        eprintln!("{image}");
    }
}

pub fn run(cwd: &Path, args: DevArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let (endpoints, processes) = plan(&project, &config, &args)?;
    let url = endpoints.app_url();
    let open = match config.server.start_path.as_str() {
        "/" => url.clone(),
        path => format!("{url}{path}"),
    };

    if args.dry_run {
        ui::heading("laravel-mobile dev would run:");
        for process in &processes {
            eprintln!("  {}", process.display());
        }
        eprintln!("  App URL: {open}");
        return Ok(0);
    }

    let plan = sync::plan(&project, &config)?;
    if !plan.writes.is_empty() {
        sync::write(&plan)?;
        ui::success(format!("Synced {} native files from mobile.toml", plan.writes.len()));
    }
    if !args.no_server {
        ensure_free(endpoints.port, "Laravel Rust server", "--port")?;
        ensure_free(endpoints.vite_port, "Vite dev server", "dev.vite_port in mobile.toml")?;
    }

    eprintln!();
    ui::heading(format!("{} is running on your network", config.app.name));
    eprintln!("  {}  {}", ui::dim("App   "), ui::cyan(&open));
    eprintln!("  {}  http://{}:{}", ui::dim("Vite  "), endpoints.host, endpoints.vite_port);
    if args.platform.is_none() {
        eprintln!("\n  Scan with your phone's camera to open the app in its browser:");
        print_qr(&open);
        eprintln!(
            "  {}",
            ui::dim(
                "Your phone must be on the same network. Run `laravel-mobile dev ios` or `dev android` for the native app."
            )
        );
    }
    eprintln!("  {}\n", ui::dim("Press Ctrl+C to stop."));

    supervise(&project, processes)
}

enum Event {
    Line(&'static str, AnsiColors, String),
    Interrupted,
}

/// Runs every process with prefixed output. When one exits or Ctrl+C is pressed, stops the rest.
fn supervise(project: &Project, processes: Vec<Process>) -> Result<u8> {
    let (tx, rx) = mpsc::channel::<Event>();
    let mut children: Vec<(&'static str, Child)> = Vec::new();
    let width = processes.iter().map(|p| p.name.len()).max().unwrap_or(0);

    for process in processes {
        let mut command = Command::new(&process.program);
        command
            .args(&process.args)
            .envs(process.env.iter().cloned())
            .current_dir(project.path(&process.dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                stop(&mut children);
                return Err(miette!(
                    code = "dev::spawn_failed",
                    help = "run `laravel-mobile doctor` to check your toolchain",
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
    }

    let ctrlc_tx = tx.clone();
    ctrlc::set_handler(move || {
        let _ = ctrlc_tx.send(Event::Interrupted);
    })
    .into_diagnostic()?;

    let mut code = 0;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(250)) {
            Ok(Event::Line(name, color, line)) => {
                let prefix = format!("{name:>width$} │");
                eprintln!("{} {line}", prefix.if_supports_color(Stderr, |t| t.color(color)));
            }
            Ok(Event::Interrupted) => {
                eprintln!();
                ui::info("Stopping…");
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some((name, status)) =
                    children.iter_mut().find_map(|(name, child)| child.try_wait().ok().flatten().map(|s| (*name, s)))
                {
                    if !status.success() {
                        ui::warn(format!("{name} exited with {status}; stopping the others"));
                        code = 1;
                    } else {
                        ui::info(format!("{name} exited; stopping the others"));
                    }
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    stop(&mut children);
    Ok(code)
}

fn stop(children: &mut [(&'static str, Child)]) {
    for (_, child) in children.iter_mut() {
        #[cfg(unix)]
        // SAFETY: kill with a negative PID signals the process group this child leads.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGTERM);
        }
        #[cfg(not(unix))]
        let _ = child.kill();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    for (_, child) in children.iter_mut() {
        while child.try_wait().ok().flatten().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}
