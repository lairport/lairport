//! `dev --tunnel`: a public HTTPS address for the dev server, for a phone that isn't on this
//! machine's network. It uses whichever tunnel the developer has installed.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use miette::{Result, miette};

use crate::process::{read_lines, stop};
use crate::project::{DevMarker, host};
use crate::signals::{self, Finally};

/// A tunnel program `dev --tunnel` can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Provider {
    /// Quick tunnels from `cloudflared`, which need no account.
    Cloudflared,
    /// Expose, the tunnel behind Herd's and Valet's `share`: `expose`.
    Expose,
}

impl Provider {
    pub fn program(self) -> &'static str {
        match self {
            Self::Cloudflared => "cloudflared",
            Self::Expose => "expose",
        }
    }

    fn args(self, port: u16, http2: bool) -> Vec<String> {
        let local = format!("http://127.0.0.1:{port}");
        match self {
            Self::Cloudflared => {
                let mut args = vec!["tunnel".into(), "--no-autoupdate".into()];
                if http2 {
                    args.extend(["--protocol".into(), "http2".into()]);
                }
                args.extend(["--url".into(), local]);
                args
            }
            Self::Expose => vec!["share".into(), local],
        }
    }

    /// The public address in a line of the program's output, such as
    /// `https://calm-river.trycloudflare.com`.
    fn public_url(self, line: &str) -> Option<String> {
        let host = match self {
            Self::Cloudflared => ".trycloudflare.com",
            Self::Expose => "",
        };
        if self == Self::Expose && !line.contains("Public HTTPS") && !line.contains("Public HTTP") {
            return None;
        }
        line.split(|c: char| c.is_whitespace() || c == '|')
            .find(|word| word.starts_with("https://") && word.contains(host))
            .map(|url| url.trim_end_matches('/').to_owned())
    }

    fn installed(self) -> bool {
        Command::new(self.program()).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
    }
}

/// Whether `url` is a quick tunnel's random address, from cloudflared or Expose's shared
/// server: it stops working when `lairport dev` stops, and the next run gets another one.
pub fn is_quick(url: &str) -> bool {
    host(url).is_some_and(|(host, _)| {
        [".trycloudflare.com", ".sharedwithexpose.com"].iter().any(|domain| host.ends_with(domain))
    })
}

/// The provider to use: the one asked for, else the first one installed.
pub fn pick(wanted: Option<Provider>) -> Result<Provider> {
    let provider = wanted.or_else(|| [Provider::Cloudflared, Provider::Expose].into_iter().find(|p| p.installed()));
    match provider {
        Some(provider) if provider.installed() => Ok(provider),
        Some(provider) => Err(miette!(
            code = "dev::tunnel_missing",
            help = install_help(),
            "`{}` is not installed",
            provider.program()
        )),
        None => Err(miette!(
            code = "dev::tunnel_missing",
            help = install_help(),
            "--tunnel needs cloudflared or Expose, and neither is installed"
        )),
    }
}

fn install_help() -> String {
    "install cloudflared, which needs no account (`brew install cloudflared`, or your system's \
     package manager), or Expose (https://expose.dev), then run dev --tunnel again"
        .into()
}

/// A running tunnel, stopped when dropped or when an interrupt ends the command.
pub struct Tunnel {
    pub url: String,
    /// The program that runs it, such as `cloudflared`.
    pub program: &'static str,
    /// The process group the program leads.
    pub group: u32,
    child: Arc<Mutex<Child>>,
    _stop: Finally,
}

impl Tunnel {
    /// How the program ended, once it has.
    pub fn exited(&self) -> Option<ExitStatus> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner).try_wait().ok().flatten()
    }
}

/// Opens a tunnel to `port` on this machine and waits for its public address. `marker` names its
/// process group from the start, so a later `dev` can stop it if this one is killed.
pub fn open(provider: Provider, port: u16, marker: &DevMarker) -> Result<Tunnel> {
    match open_with(provider, port, false, marker) {
        Err(err) if provider == Provider::Cloudflared && err.to_string().contains("quic") => {
            open_with(provider, port, true, marker)
        }
        other => other,
    }
}

fn open_with(provider: Provider, port: u16, http2: bool, marker: &DevMarker) -> Result<Tunnel> {
    let mut command = Command::new(provider.program());
    command.args(provider.args(port, http2)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| miette!(code = "dev::tunnel_failed", "cannot start `{}`: {error}", provider.program()))?;
    let group = child.id();
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let child = Arc::new(Mutex::new(child));
    let stopped = child.clone();
    // Before anything slower: Ctrl+C doesn't reach the program in its own process group.
    let stop = signals::finally(move || stop([&mut *stopped.lock().unwrap_or_else(PoisonError::into_inner)]))?;
    marker.record(&[group]);

    let (tx, rx) = mpsc::channel::<String>();
    for stream in
        [stdout.map(|s| Box::new(s) as Box<dyn Read + Send>), stderr.map(|s| Box::new(s) as _)].into_iter().flatten()
    {
        let tx = tx.clone();
        // Keep reading after the address arrives, so the tunnel never blocks on a full pipe.
        std::thread::spawn(move || {
            read_lines(stream, |line| {
                let _ = tx.send(line);
                true
            });
        });
    }
    drop(tx);
    let tunnel = |url| Tunnel { url, program: provider.program(), group, child, _stop: stop };

    let deadline = Instant::now() + Duration::from_secs(45);
    let mut output = Vec::new();
    let mut found_url: Option<String> = None;
    let mut registered = provider != Provider::Cloudflared;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let wait = if found_url.is_some() { left.min(Duration::from_secs(12)) } else { left };
        match rx.recv_timeout(wait) {
            Ok(line) => {
                if found_url.is_none()
                    && let Some(url) = provider.public_url(&line)
                {
                    found_url = Some(url);
                    if registered {
                        std::thread::spawn(move || for _ in rx {});
                        return Ok(tunnel(found_url.expect("just set")));
                    }
                    continue;
                }
                if provider == Provider::Cloudflared && line.contains("Registered tunnel connection") {
                    registered = true;
                    if let Some(url) = found_url {
                        std::thread::spawn(move || for _ in rx {});
                        return Ok(tunnel(url));
                    }
                }
                if provider == Provider::Cloudflared && line.contains("Failed to dial a quic connection") {
                    output.push(line);
                    break;
                }
                output.push(line);
            }
            // The program exited without an address, such as Expose without a token.
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => break,
        }
    }
    drop(tunnel);
    let tail: Vec<&str> = output.iter().rev().take(8).rev().map(String::as_str).collect();
    Err(miette!(
        code = "dev::tunnel_failed",
        help = match provider {
            Provider::Expose =>
                "Expose needs a token: run `expose token <token>` from https://expose.dev, or install cloudflared",
            Provider::Cloudflared => "check this machine can reach the internet, then run dev --tunnel again",
        },
        "{} gave no reachable public address{}",
        provider.program(),
        if tail.is_empty() { String::new() } else { format!(":\n{}", tail.join("\n")) }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_public_address_from_each_tunnels_output() {
        let cloudflared =
            "2026-12-04T15:00:00Z INF |  https://calm-river-forest.trycloudflare.com                                |";
        assert_eq!(
            Provider::Cloudflared.public_url(cloudflared).as_deref(),
            Some("https://calm-river-forest.trycloudflare.com")
        );
        // cloudflared names its tunnel service before the address arrives.
        assert_eq!(Provider::Cloudflared.public_url("INF Requesting new quick Tunnel on trycloudflare.com..."), None);

        assert_eq!(
            Provider::Expose.public_url("Public HTTPS:          https://acme.sharedwithexpose.com").as_deref(),
            Some("https://acme.sharedwithexpose.com")
        );
        assert_eq!(Provider::Expose.public_url("Dashboard: https://expose.dev/dashboard"), None);
    }

    #[test]
    fn a_quick_tunnel_is_known_by_its_host() {
        for url in [
            "https://a-b.trycloudflare.com",
            "https://a-b.trycloudflare.com/",
            "https://a-b.trycloudflare.com:8443",
            "https://acme.sharedwithexpose.com/app",
        ] {
            assert!(is_quick(url), "{url}");
        }
        for url in ["https://acme.com", "https://acme.com/a.trycloudflare.com", "https://mytrycloudflare.com"] {
            assert!(!is_quick(url), "{url}");
        }
    }
}
