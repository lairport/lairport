//! Terminal output in Laravel Rust's console style: `●` info, `◆` success, `◇` step, `▲` warning,
//! and `■` error, each a full sentence. Redirected output, such as a coding agent's or CI's, gets
//! the severity as a word instead of a marker: `INFO`, `DONE`, `STEP`, `WARN`, and `ERROR`.
//! Status messages go to stderr so stdout stays clean for data such as `config schema`.
//!
//! With `--json`, every command prints one JSON document to stdout when it ends: `ok`, the
//! command's own data from [`data`], every message it showed, and its next steps.

use std::fmt::Display;
use std::io::IsTerminal;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};
use serde_json::{Map, Value, json};

static JSON: AtomicBool = AtomicBool::new(false);

/// What `--json` prints when the command ends.
static REPORT: Mutex<Report> = Mutex::new(Report { data: Vec::new(), messages: Vec::new(), next_steps: Vec::new() });

struct Report {
    data: Vec<(String, Value)>,
    messages: Vec<Value>,
    next_steps: Vec<Value>,
}

/// Turns on `--json` output for this run.
pub fn use_json() {
    JSON.store(true, Ordering::Relaxed);
}

/// Whether this run prints JSON to stdout.
pub fn json() -> bool {
    JSON.load(Ordering::Relaxed)
}

/// Adds `value` to the command's JSON output under `key`, such as the files `sync` wrote.
pub fn data(key: &str, value: impl serde::Serialize) {
    let value = serde_json::to_value(value).expect("CLI data always serializes");
    let mut report = REPORT.lock().expect("one thread prints");
    report.data.retain(|(existing, _)| existing != key);
    report.data.push((key.to_owned(), value));
}

/// The JSON document a finished command prints with `--json`.
pub fn json_output(ok: bool, error: Option<Value>) -> Value {
    let report = REPORT.lock().expect("one thread prints");
    let mut out = Map::new();
    out.insert("ok".into(), json!(ok));
    if let Some(error) = error {
        out.insert("error".into(), error);
    }
    for (key, value) in &report.data {
        out.insert(key.clone(), value.clone());
    }
    out.insert("messages".into(), json!(report.messages));
    out.insert("next_steps".into(), json!(report.next_steps));
    Value::Object(out)
}

/// Prints the command's JSON document to stdout.
pub fn print_json(ok: bool, error: Option<Value>) {
    let text = serde_json::to_string_pretty(&json_output(ok, error)).expect("JSON values always serialize");
    println!("{text}");
}

fn marked(level: &str, marker: &str, color: AnsiColors, message: impl Display) {
    let message = message.to_string();
    if json() {
        let plain = strip_ansi(&message);
        REPORT.lock().expect("one thread prints").messages.push(json!({ "level": level, "message": plain }));
    }
    if std::io::stderr().is_terminal() {
        let message = message.replace('\n', "\n  ");
        eprintln!("{} {message}", marker.if_supports_color(Stderr, |t| t.color(color)));
    } else {
        let word = level.to_uppercase();
        let message = message.replace('\n', "\n      ");
        eprintln!("{word:<5} {message}");
    }
}

pub fn info(message: impl Display) {
    marked("info", "●", AnsiColors::Blue, message);
}

pub fn success(message: impl Display) {
    marked("done", "◆", AnsiColors::Green, message);
}

pub fn step(message: impl Display) {
    marked("step", "◇", AnsiColors::Green, message);
}

pub fn warn(message: impl Display) {
    marked("warn", "▲", AnsiColors::Yellow, message);
}

pub fn error(message: impl Display) {
    marked("error", "■", AnsiColors::Red, message);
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
    if json() {
        let mut report = REPORT.lock().expect("one thread prints");
        report.next_steps =
            steps.iter().map(|(command, why)| json!({ "command": command, "description": why })).collect();
    }
    let width = steps.iter().map(|(command, _)| command.len()).max().unwrap_or(0);
    eprintln!();
    heading("Next steps");
    for (index, (command, why)) in steps.iter().enumerate() {
        eprintln!("  {}. {}  {}", index + 1, cyan(format!("{command:<width$}")), dim(why));
    }
}

/// Prints `url` as a QR code a phone's camera opens, light on dark so it scans in dark terminals.
pub fn qr(url: &str) {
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

/// Whether a person can answer prompts. Never with `--json`, whose reader is a program.
pub fn interactive() -> bool {
    !json() && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// A path relative to the project root, for display.
pub fn relative(path: &std::path::Path, root: &std::path::Path) -> String {
    match path.strip_prefix(root) {
        // The same `apps/native/capabilities/mobile.json` on every OS, as in lairport.toml and the docs.
        Ok(inside) => inside.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"),
        Err(_) => path.display().to_string(),
    }
}

/// `text` without terminal colors, for JSON.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for end in chars.by_ref() {
                if end.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
