//! Terminal output. Status messages go to stderr so stdout stays clean for data such as
//! `config schema` and `doctor --json`.

use std::fmt::Display;
use std::io::IsTerminal;

use owo_colors::{OwoColorize, Stream::Stderr};

pub fn success(message: impl Display) {
    eprintln!("{} {message}", "✓".if_supports_color(Stderr, |t| t.green()));
}

pub fn warn(message: impl Display) {
    eprintln!("{} {message}", "!".if_supports_color(Stderr, |t| t.yellow()));
}

pub fn info(message: impl Display) {
    eprintln!("{} {message}", "•".if_supports_color(Stderr, |t| t.cyan()));
}

pub fn heading(message: impl Display) {
    eprintln!("{}", message.if_supports_color(Stderr, |t| t.bold()));
}

pub fn dim(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.dimmed()).to_string()
}

pub fn red(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.red()).to_string()
}

pub fn cyan(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.cyan()).to_string()
}

/// Prints numbered next steps, such as the commands to run after `init`.
pub fn next_steps(steps: &[(&str, &str)]) {
    eprintln!();
    heading("Next steps");
    for (index, (command, why)) in steps.iter().enumerate() {
        eprintln!("  {}. {}  {}", index + 1, cyan(command), dim(why));
    }
}

/// Whether a person can answer prompts.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// A path relative to the project root, for display.
pub fn relative(path: &std::path::Path, root: &std::path::Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}
