//! Terminal output in Laravel Rust's console style: `●` info, `◆` success, `◇` step, `▲` warning,
//! and `■` error, each a full sentence. Redirected output gets plain lines without markers.
//! Status messages go to stderr so stdout stays clean for data such as `config schema` and
//! `doctor --json`.

use std::fmt::Display;
use std::io::IsTerminal;

use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};

fn marked(marker: &str, color: AnsiColors, message: impl Display) {
    if std::io::stderr().is_terminal() {
        let message = message.to_string().replace('\n', "\n  ");
        eprintln!("{} {message}", marker.if_supports_color(Stderr, |t| t.color(color)));
    } else {
        eprintln!("{message}");
    }
}

pub fn info(message: impl Display) {
    marked("●", AnsiColors::Blue, message);
}

pub fn success(message: impl Display) {
    marked("◆", AnsiColors::Green, message);
}

pub fn step(message: impl Display) {
    marked("◇", AnsiColors::Green, message);
}

pub fn warn(message: impl Display) {
    marked("▲", AnsiColors::Yellow, message);
}

pub fn error(message: impl Display) {
    marked("■", AnsiColors::Red, message);
}

pub fn heading(message: impl Display) {
    eprintln!("{}", message.if_supports_color(Stderr, |t| t.bold()));
}

pub fn dim(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.dimmed()).to_string()
}

pub fn cyan(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.cyan()).to_string()
}

/// Prints numbered next steps, such as the commands to run after `init`.
pub fn next_steps(steps: &[(&str, &str)]) {
    let width = steps.iter().map(|(command, _)| command.len()).max().unwrap_or(0);
    eprintln!();
    heading("Next steps");
    for (index, (command, why)) in steps.iter().enumerate() {
        eprintln!("  {}. {}  {}", index + 1, cyan(format!("{command:<width$}")), dim(why));
    }
}

/// Whether a person can answer prompts.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// A path relative to the project root, for display.
pub fn relative(path: &std::path::Path, root: &std::path::Path) -> String {
    match path.strip_prefix(root) {
        // The same `apps/mobile/capabilities/mobile.json` on every OS, as in mobile.toml and the docs.
        Ok(inside) => inside.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"),
        Err(_) => path.display().to_string(),
    }
}
