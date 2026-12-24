//! Terminal output in Laravel Rust's console style: `●` info, `◆` success, `◇` step, `▲` warning,
//! and `■` error, each a full sentence. Redirected output, such as a coding agent's or CI's, gets
//! the severity as a word instead of a marker: `INFO`, `DONE`, `STEP`, `WARN`, and `ERROR`.
//! Status messages go to stderr so stdout stays clean for data such as `config schema`.
//!
//! With `--json`, every command prints one JSON document to stdout when it ends: `ok`, the
//! command's own data from [`data`], every message it showed, and its next steps.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::io::{ErrorKind, IsTerminal, Write as _};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use miette::miette;
use owo_colors::{AnsiColors, OwoColorize, Stream::Stderr};
use serde_json::{Map, Value, json};

static JSON: AtomicBool = AtomicBool::new(false);

/// Whether the reader of stderr closed the pipe.
static UNREAD: AtomicBool = AtomicBool::new(false);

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
    print_document(&json_output(ok, error));
}

/// Prints one JSON document to stdout. A reader that closed the pipe leaves the command its own
/// exit code, unlike [`out`].
pub fn print_document(document: &Value) {
    match write_stdout(&format!("{document:#}\n")) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => stdout_failed(&error),
        _ => {}
    }
}

/// Prints data to stdout as it is. Ends the command when the reader has read enough and closed the
/// pipe, as `head` does; `print!` would panic.
pub fn out(text: impl Display) {
    match write_stdout(&text.to_string()) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::BrokenPipe => std::process::exit(0),
        Err(error) => stdout_failed(&error),
    }
}

/// Prints one line of data to stdout, like [`out`].
pub fn out_line(text: impl Display) {
    out(format_args!("{text}\n"));
}

fn write_stdout(text: &str) -> std::io::Result<()> {
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(text.as_bytes())?;
    stdout.flush()
}

fn stdout_failed(why: &std::io::Error) -> ! {
    error(format!("Cannot write the output: {why}. Check where stdout goes, such as a file on a full disk."));
    std::process::exit(1)
}

/// Prints one line to stderr. A closed terminal or pipe is no error, since `eprintln!` would panic
/// and end the command halfway through its work. A command without an end checks [`unread`].
pub fn err_line(text: impl Display) {
    if writeln!(std::io::stderr(), "{text}").is_err_and(|error| error.kind() == ErrorKind::BrokenPipe) {
        UNREAD.store(true, Ordering::Relaxed);
    }
}

/// Whether the reader of stderr has read enough and closed the pipe, as in `lairport dev 2>&1 | head`.
pub fn unread() -> bool {
    UNREAD.load(Ordering::Relaxed)
}

fn marked(level: &str, marker: &str, color: AnsiColors, message: impl Display) {
    let message = message.to_string();
    if json() {
        let plain = strip_ansi(&message);
        REPORT.lock().expect("one thread prints").messages.push(json!({ "level": level, "message": plain }));
    }
    if std::io::stderr().is_terminal() {
        let message = message.replace('\n', "\n  ");
        err_line(format_args!("{} {message}", marker.if_supports_color(Stderr, |t| t.color(color))));
    } else {
        let word = level.to_uppercase();
        let message = message.replace('\n', "\n      ");
        err_line(format_args!("{word:<5} {message}"));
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

/// A warning that shows once in a run, because `build` and `dev` work out the native files twice.
pub fn warn_once(message: &str) {
    static SHOWN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if SHOWN.lock().expect("one thread prints").insert(message.to_owned()) {
        warn(message);
    }
}

pub fn error(message: impl Display) {
    marked("error", "■", AnsiColors::Red, message);
}

pub fn heading(message: impl Display) {
    err_line(format_args!("{}", message.if_supports_color(Stderr, |t| t.bold())));
}

pub fn dim(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.dimmed()).to_string()
}

pub fn cyan(message: impl Display) -> String {
    message.if_supports_color(Stderr, |t| t.cyan()).to_string()
}

/// Prints what `--dry-run` would do, one step per line, and records it for `--json`.
pub fn plan(title: &str, steps: &[String]) {
    data("dry_run", true);
    data("steps", steps);
    if steps.is_empty() {
        return;
    }
    heading(title);
    for step in steps {
        err_line(format_args!("  {step}"));
    }
}

/// Prints numbered next steps, such as the commands to run after `init`.
pub fn next_steps(steps: &[(&str, &str)]) {
    if json() {
        let mut report = REPORT.lock().expect("one thread prints");
        report.next_steps =
            steps.iter().map(|(command, why)| json!({ "command": command, "description": why })).collect();
    }
    let width = steps.iter().map(|(command, _)| command.len()).max().unwrap_or(0);
    err_line("");
    heading("Next steps");
    for (index, (command, why)) in steps.iter().enumerate() {
        err_line(format_args!("  {}. {}  {}", index + 1, cyan(format!("{command:<width$}")), dim(why)));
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
        err_line(format_args!("{image}"));
    }
}

/// Whether a person can answer prompts. Never with `--json`, whose reader is a program.
pub fn interactive() -> bool {
    !json() && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// The answer to a prompt. Ctrl+C is the error [`cancelled`] knows, which ends the command with 130.
pub fn answer<T>(result: std::io::Result<T>) -> miette::Result<T> {
    result.map_err(|error| match error.kind() {
        ErrorKind::Interrupted => miette!(code = "cli::cancelled", "Cancelled."),
        _ => miette!(
            code = "cli::prompt_failed",
            help = "pass the answer as an option, which the command's `--help` lists, or run it in another terminal",
            "cannot ask a question in this terminal: {error}"
        ),
    })
}

/// Whether the command ended because the developer cancelled a prompt.
pub fn cancelled(report: &miette::Report) -> bool {
    report.code().is_some_and(|code| code.to_string() == "cli::cancelled")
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

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};

    #[test]
    fn a_cancelled_prompt_is_not_a_failed_one() {
        assert!(super::answer(Ok(true)).unwrap());

        let cancelled = super::answer::<bool>(Err(ErrorKind::Interrupted.into())).unwrap_err();
        assert!(super::cancelled(&cancelled));
        assert_eq!(cancelled.to_string(), "Cancelled.");

        let failed = super::answer::<bool>(Err(Error::other("not a terminal"))).unwrap_err();
        assert!(!super::cancelled(&failed));
        assert_eq!(failed.code().unwrap().to_string(), "cli::prompt_failed");
        assert!(failed.to_string().contains("not a terminal") && failed.help().is_some());
    }
}
