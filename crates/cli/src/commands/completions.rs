//! `lairport completions`: shell completion through clap's dynamic engine. The shell calls back
//! into lairport for each Tab, so `--device` completes the devices connected right now.

use clap::ValueEnum;
use clap_complete::engine::CompletionCandidate;
use miette::{IntoDiagnostic, Result, miette};

use crate::{android, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

/// Prints the shell's completion script, which is what lairport answers when the shell asks with
/// `COMPLETE=<shell>`.
pub fn run(shell: Shell) -> Result<u8> {
    let name = shell.to_possible_value().expect("no skipped shells").get_name().to_owned();
    let output = std::process::Command::new(std::env::current_exe().into_diagnostic()?)
        .env("COMPLETE", &name)
        .output()
        .into_diagnostic()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(miette!(code = "completions::failed", "cannot write the {name} completion script"));
    }
    print!("{}", String::from_utf8_lossy(&output.stdout));
    ui::data("shell", name);
    Ok(0)
}

/// Where `shell` loads completions from, relative to home, and how to set them up there: a line
/// in the startup file for bash and zsh, and fish's own completions folder for fish.
pub fn install_line(shell: Shell) -> (&'static str, &'static str) {
    match shell {
        Shell::Bash => (".bashrc", "add `source <(lairport completions bash)` to ~/.bashrc"),
        Shell::Zsh => (".zshrc", "add `source <(lairport completions zsh)` to ~/.zshrc"),
        Shell::Fish => (
            ".config/fish/completions/lairport.fish",
            "run `lairport completions fish > ~/.config/fish/completions/lairport.fish`",
        ),
    }
}

/// What `--device` can be: `emulator`, the connected Android devices by name and serial, the
/// emulators that can start, and iOS simulators on a Mac.
pub fn devices() -> Vec<CompletionCandidate> {
    // Bash inserts a candidate as it is, so a name with spaces needs them escaped there. Only its
    // script sets this; clap has already cleared `COMPLETE`.
    let bash = std::env::var_os("_CLAP_COMPLETE_COMP_TYPE").is_some();
    let value = |text: &str| if bash { text.replace(' ', "\\ ") } else { text.to_owned() };
    let candidate = |text: &str, help: String| CompletionCandidate::new(value(text)).help(Some(help.into()));

    let mut candidates = vec![candidate("emulator", "a running emulator, or start one".to_owned())];
    let connected = android::devices();
    for device in &connected {
        candidates.push(candidate(&device.name, format!("Android, {}", device.serial)));
        if device.name != device.serial {
            candidates.push(candidate(&device.serial, format!("Android, {}", device.name)));
        }
    }
    for avd in android::avd_names() {
        if !connected.iter().any(|device| device.name == avd) {
            candidates.push(candidate(&avd, "Android emulator, starts it".to_owned()));
        }
    }
    for simulator in crate::commands::devices::list().into_iter().filter(|device| device.platform == "ios") {
        candidates.push(candidate(&simulator.name, simulator.os.unwrap_or_else(|| "iOS".to_owned())));
    }
    candidates
}
