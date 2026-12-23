//! `lairport completions`: shell completion through clap's dynamic engine. The shell calls back
//! into lairport for each Tab, so `--device` completes the devices connected right now.

use std::time::Duration;

use clap::ValueEnum;
use clap_complete::engine::CompletionCandidate;
use miette::{Result, miette};

use crate::{android, commands, ui};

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
    let failed = |why: &str| {
        miette!(
            code = "completions::failed",
            help = format!("run `COMPLETE={name} lairport` to see what it answers"),
            "cannot write the {name} completion script: {why}"
        )
    };
    let output = std::env::current_exe()
        .and_then(|lairport| std::process::Command::new(lairport).env("COMPLETE", &name).output())
        .map_err(|error| failed(&error.to_string()))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(failed("lairport answered with nothing"));
    }
    let script = String::from_utf8_lossy(&output.stdout);
    match ui::json() {
        true => ui::data("script", script),
        false => ui::out(script),
    }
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

/// How long each list of devices may take while someone waits for Tab.
const TAB_LIMIT: Duration = Duration::from_secs(5);

/// What `--device` can be: `emulator`, the connected Android devices by name and serial, the
/// emulators that can start, and connected iPhones and iOS simulators on a Mac. Says nothing about a
/// list that doesn't answer: bash would print it into the command being typed.
pub fn devices() -> Vec<CompletionCandidate> {
    // Bash inserts a candidate as it is, so spaces and apostrophes in a name are escaped there. Only its
    // script sets this; clap has already cleared `COMPLETE`.
    let bash = std::env::var_os("_CLAP_COMPLETE_COMP_TYPE").is_some();
    let value = |text: &str| if bash { text.replace(' ', "\\ ").replace('\'', "\\'") } else { text.to_owned() };
    let candidate = |text: &str, help: String| CompletionCandidate::new(value(text)).help(Some(help.into()));

    let mut candidates = vec![candidate("emulator", "a running emulator, or start one".to_owned())];
    let connected = android::devices_within(TAB_LIMIT).unwrap_or_default();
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
    for device in commands::devices::ios_within(TAB_LIMIT) {
        candidates.push(candidate(&device.name, device.os.unwrap_or_else(|| "iOS".to_owned())));
    }
    candidates
}
