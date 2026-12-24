//! A command the CLI runs, shown exactly as it runs in `--dry-run` output and errors.

use std::io::{BufRead, BufReader, ErrorKind, IsTerminal, Read, Write as _};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::{Mutex, Once, PoisonError, mpsc};
use std::time::{Duration, Instant};

use miette::{Result, miette};
use owo_colors::AnsiColors;

use crate::project::Project;
use crate::ui;

mod failure;
pub use failure::{Cause, Log};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// The prefix on this process's output in `dev`, such as `server`.
    pub name: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Variables of this machine's environment that the process runs without.
    pub unset: Vec<String>,
    /// Relative to the project root.
    pub dir: String,
    pub color: AnsiColors,
    /// Hide the output unless the process fails.
    pub quiet: bool,
}

impl Process {
    pub fn new(name: &'static str, program: &str, args: &[&str], dir: &str) -> Self {
        Self {
            name,
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
            unset: Vec::new(),
            dir: dir.to_owned(),
            color: AnsiColors::Default,
            quiet: false,
        }
    }

    /// The command as a shell line.
    pub fn display(&self) -> String {
        let mut words: Vec<String> = Vec::new();
        if !self.dir.is_empty() {
            words.push(format!("cd {} &&", self.dir));
        }
        if !self.unset.is_empty() {
            words.push("env".into());
            words.extend(self.unset.iter().map(|name| format!("-u {name}")));
        }
        words.extend(self.env.iter().map(|(k, v)| format!("{k}={}", shell_quote(v))));
        words.push(self.program.clone());
        words.extend(self.args.iter().map(|arg| shell_quote(arg)));
        words.join(" ")
    }

    pub fn command(&self, project: &Project) -> Command {
        let dir = project.path(&self.dir);
        // A relative program path, such as the project's `node_modules/.bin/tauri`, is relative
        // to `dir`, as in the displayed `cd dir && program` line.
        let program =
            if self.program.contains('/') { dir.join(&self.program) } else { executable(&self.program).into() };
        let mut command = Command::new(program);
        command.args(&self.args).current_dir(dir);
        // Removed first, as in the displayed line, so a variable in both lists ends up set.
        for name in &self.unset {
            command.env_remove(name);
        }
        command.envs(self.env.iter().cloned());
        command
    }

    /// Runs the process in the foreground with its output shown, failing if it fails.
    pub fn run(&self, project: &Project) -> Result<()> {
        let (status, output) = self.start(project, Show::Directly, None)?;
        self.check(status, &output)
    }

    /// Runs the process like `run`, with its output also in `target/lairport/logs/<log>.log`. When
    /// it fails, the error has the known cause, if there is one, and names the log.
    pub fn run_logged(&self, project: &Project, log: &str) -> Result<()> {
        let log = Mutex::new(Log::start(project, log, self));
        let (status, _) = self.start(project, Show::Copied, Some(&log))?;
        self.check_logged(status, &log)
    }

    /// Runs the process like `run_logged`, and once more when it fails with `flake` in its output: a
    /// known failure that happens now and then and passes when run again. `why` is said first.
    pub fn run_retrying(&self, project: &Project, log: &str, flake: &str, why: &str) -> Result<()> {
        let log = Mutex::new(Log::start(project, log, self));
        let (mut status, output) = self.start(project, Show::Copied, Some(&log))?;
        if !status.success() && String::from_utf8_lossy(&output).contains(flake) {
            crate::ui::warn(why);
            lock(&log).command(self);
            (status, _) = self.start(project, Show::Copied, Some(&log))?;
        }
        self.check_logged(status, &log)
    }

    /// Runs the process with all its output shown on stderr as it arrives, and returns how it ended
    /// and that output: stdout, then stderr. For a program whose exit status doesn't tell enough.
    pub fn run_captured(&self, project: &Project) -> Result<(ExitStatus, String)> {
        let (status, output) = self.start(project, Show::OnStderr, None)?;
        Ok((status, String::from_utf8_lossy(&output).into_owned()))
    }

    /// Fails unless `status` is a success, after showing `hidden`, the output nobody saw yet.
    fn check(&self, status: ExitStatus, hidden: &[u8]) -> Result<()> {
        if status.success() {
            return Ok(());
        }
        let _ = std::io::stderr().write_all(hidden);
        Err(miette!(
            code = "process::failed",
            help = "the output above shows why; run `lairport doctor` if a tool is missing",
            "`{}` failed ({status})",
            self.display()
        ))
    }

    /// Fails unless `status` is a success, with the cause and the error lines found in `log`.
    fn check_logged(&self, status: ExitStatus, log: &Mutex<Log>) -> Result<()> {
        if status.success() {
            return Ok(());
        }
        let (cause, help) = lock(log).failure(failure::TAIL);
        Err(match cause {
            Some(cause) => miette!(code = cause.code, help = help, "{}", cause.message),
            None => miette!(code = "process::failed", help = help, "`{}` failed ({status})", self.display()),
        })
    }

    /// One run, to its end, with a copied output also in `log`. The output is empty when the
    /// process wrote it to the terminal itself.
    fn start(&self, project: &Project, show: Show, log: Option<&Mutex<Log>>) -> Result<(ExitStatus, Vec<u8>)> {
        crate::ui::step(format!("Running {}...", crate::ui::cyan(self.display())));
        let copied = show != Show::Directly;
        let mut command = self.command(project);
        if self.quiet || copied {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
            // Piped, Cargo would drop its colors, which a terminal still shows.
            if copied && crate::ui::interactive() && std::env::var_os("CARGO_TERM_COLOR").is_none() {
                command.env("CARGO_TERM_COLOR", "always");
            }
        } else if crate::ui::json() {
            // With --json, stdout is the JSON document alone.
            command.stdout(std::io::stderr());
        }
        // Written to a file or a CI log, the output reads as plain text, unless you asked for color.
        if !std::io::stderr().is_terminal() {
            for (name, value) in [("NO_COLOR", "1"), ("FORCE_COLOR", "0"), ("CARGO_TERM_COLOR", "never")] {
                if std::env::var_os(name).is_none() && std::env::var_os("FORCE_COLOR").is_none() {
                    command.env(name, value);
                }
            }
        }
        // In a terminal, Ctrl+C reaches the whole process group. A CI runner that cancels by
        // signalling only this process would orphan the build (Tauri, then Gradle or Xcode),
        // so outside a terminal the child leads its own group and the signal is passed on.
        let forward = cfg!(unix) && !crate::ui::interactive();
        #[cfg(unix)]
        if forward {
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
            // Outside the terminal's foreground group, a child that touches a terminal stdin is
            // stopped (SIGTTIN), and the build hangs after its work is done.
            command.stdin(Stdio::null());
        }
        let result = command.spawn().and_then(|mut child| {
            let group = child.id() as i32;
            let _stop = forward
                .then(|| {
                    crate::signals::on_exit(move || {
                        #[cfg(unix)]
                        // SAFETY: kill with a negative PID signals the process group the child leads.
                        unsafe {
                            libc::kill(-group, libc::SIGTERM);
                        }
                        let _ = group;
                    })
                })
                .transpose()
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            if !copied {
                return child.wait_with_output().map(|output| (output.status, [output.stdout, output.stderr].concat()));
            }
            let (stdout, stderr) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
            let to_stdout = show == Show::Copied && !crate::ui::json();
            std::thread::scope(|scope| {
                let stdout = scope.spawn(move || echo(stdout, to_stdout, log));
                let stderr = scope.spawn(move || echo(stderr, false, log));
                let status = child.wait()?;
                let output = [stdout, stderr].map(|copy| copy.join().unwrap_or_default()).concat();
                Ok((status, output))
            })
        });
        result.map_err(|error| {
            miette!(
                code = "process::spawn_failed",
                help = "run `lairport doctor` to check your toolchain",
                "cannot start `{}`: {error}",
                self.display()
            )
        })
    }
}

/// How a run's output reaches the terminal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    /// The process writes it itself, unless it is `quiet`.
    Directly,
    /// It passes through this process, which keeps a copy.
    Copied,
    /// Like `Copied`, with the process's stdout on stderr too.
    OnStderr,
}

/// The log, also after a thread that wrote to it has panicked.
fn lock(log: &Mutex<Log>) -> std::sync::MutexGuard<'_, Log> {
    log.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Copies `from` to this process's stdout or stderr as it arrives, and each full line to `log`,
/// and returns all of it.
fn echo(mut from: impl Read, to_stdout: bool, log: Option<&Mutex<Log>>) -> Vec<u8> {
    let mut buffer = [0u8; 8192];
    let mut all = Vec::new();
    let mut logged = 0;
    let add = |line: &[u8]| {
        if let Some(log) = log {
            lock(log).line(&String::from_utf8_lossy(line));
        }
    };
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) | Err(_) => {
                if logged < all.len() {
                    add(&all[logged..]);
                }
                return all;
            }
            Ok(read) => &buffer[..read],
        };
        if to_stdout {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(read).and_then(|()| out.flush());
        } else {
            let _ = std::io::stderr().lock().write_all(read);
        }
        all.extend_from_slice(read);
        while let Some(end) = all[logged..].iter().position(|byte| *byte == b'\n') {
            add(&all[logged..logged + end]);
            logged += end + 1;
        }
    }
}

/// Stops `children`, each with the process group it leads: SIGTERM, then SIGKILL for what still
/// runs after 5 seconds.
pub fn stop<'a>(children: impl IntoIterator<Item = &'a mut Child>) {
    let mut children: Vec<&mut Child> = children.into_iter().collect();
    for child in &mut children {
        #[cfg(unix)]
        // SAFETY: kill with a negative PID signals the process group this child leads.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGTERM);
        }
        // Windows has no process groups to signal: end the child's whole tree, such as npm's
        // node and cargo, which would otherwise keep the ports.
        #[cfg(not(unix))]
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).output();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    for child in &mut children {
        while child.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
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

/// How long adb, simctl, and the emulator get to answer a question, such as which devices there are.
pub const QUERY_LIMIT: Duration = Duration::from_secs(10);

/// What a query found, or nothing when it failed. One that got no answer in time says so with
/// `warning`, once.
pub fn found_or_warn<T: Default>(found: std::io::Result<T>, warned: &Once, warning: impl FnOnce() -> String) -> T {
    if found.as_ref().is_err_and(|error| error.kind() == ErrorKind::TimedOut) {
        warned.call_once(|| ui::warn(warning()));
    }
    found.unwrap_or_default()
}

/// Runs `command` without input and returns its output, like [`Command::output`], but stops it
/// and fails with [`ErrorKind::TimedOut`] when it takes longer than `limit`.
pub fn output_within(command: &mut Command, limit: Duration) -> std::io::Result<Output> {
    let deadline = Instant::now() + limit;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let stdout = read_in_background(child.stdout.take().expect("piped"));
    let stderr = read_in_background(child.stderr.take().expect("piped"));
    let left = || deadline.saturating_duration_since(Instant::now());
    let status = loop {
        let status = child.try_wait()?;
        if status.is_some() || left().is_zero() {
            break status;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    match status {
        // A program it started may still hold the pipes open, so reading them has the limit too.
        Some(status) => {
            if let (Ok(stdout), Ok(stderr)) = (stdout.recv_timeout(left()), stderr.recv_timeout(left())) {
                return Ok(Output { status, stdout, stderr });
            }
        }
        None => {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    let words = std::iter::once(command.get_program()).chain(command.get_args());
    let line = words.map(|word| shell_quote(&word.to_string_lossy())).collect::<Vec<_>>().join(" ");
    Err(std::io::Error::new(ErrorKind::TimedOut, format!("`{line}` did not finish within {} seconds", limit.as_secs())))
}

/// Everything `from` holds, sent once it ends.
fn read_in_background(mut from: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = from.read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}

/// Calls `each` with every line of `from`, without its line ending, until `from` ends or `each`
/// returns false. Bytes that are not UTF-8 become `\u{fffd}`, so one such line in a log doesn't
/// end it, as it does with [`BufRead::lines`].
pub fn read_lines(from: impl Read, mut each: impl FnMut(String) -> bool) {
    let mut from = BufReader::new(from);
    let mut line = Vec::new();
    // `read_until` itself tries again when a signal interrupts it.
    while from.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        let text = line.strip_suffix(b"\n").map_or(&line[..], |text| text.strip_suffix(b"\r").unwrap_or(text));
        if !each(String::from_utf8_lossy(text).into_owned()) {
            break;
        }
        line.clear();
    }
}

/// The executable `Command` runs for `program`. On Windows, npm and the package managers it
/// installs are `.cmd` scripts, which `Command` finds only by their full name.
pub fn executable(program: &str) -> String {
    if cfg!(windows) && ["npm", "npx", "pnpm", "yarn"].contains(&program) {
        format!("{program}.cmd")
    } else {
        program.to_owned()
    }
}

/// `text` as one word for the shell, in double quotes when it has an apostrophe, as in
/// `"Jane's iPhone"`.
pub fn shell_quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@,".contains(c)) {
        text.to_owned()
    } else if text.contains('\'') && !text.contains(['"', '\\', '$', '`', '!']) {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Process, read_lines};
    use crate::project::Project;

    /// A process that fails with `output` on its first run and passes on its second.
    fn flaky(output: &str) -> Process {
        let script = format!("if [ -e ran ]; then exit 0; fi; touch ran; echo 'error: {output}' >&2; exit 1");
        Process::new("test", "sh", &["-c", &script], "")
    }

    #[test]
    fn a_known_flake_runs_once_more_and_other_failures_do_not() {
        let project = |dir: &tempfile::TempDir| Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let flake = "failed to copy tauri-api to the plugin project";

        let dir = tempfile::tempdir().unwrap();
        let retried = flaky(&format!("Caused by: {flake}"));
        assert!(retried.run_retrying(&project(&dir), "test", flake, "Again.").is_ok(), "the second run passes");

        let dir = tempfile::tempdir().unwrap();
        let other = flaky("linker `cc` not found");
        assert!(other.run_retrying(&project(&dir), "test", flake, "Again.").is_err(), "no second run");
        assert!(dir.path().join("ran").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_failure_saves_its_log_and_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        std::fs::write(
            dir.path().join(".env"),
            "DB_PASSWORD=correct-horse\nDATABASE_URL=postgres://me:battery@db/app\n",
        )
        .unwrap();
        let script = r#"printf '\033[31merror: no way in with correct-horse\033[0m\n'; echo "$UPLOAD_TOKEN battery" >&2; exit 3"#;
        let mut process = Process::new("test", "sh", &["-c", script], "");
        process.env = vec![("UPLOAD_TOKEN".into(), "pin".into()), ("MODE".into(), "fast".into())];

        let error = process.run_logged(&project, "build-test").unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "process::failed");
        let help = error.help().unwrap().to_string();
        assert!(help.ends_with("The full output is in target/lairport/logs/build-test.log"), "{help}");

        let log = std::fs::read_to_string(dir.path().join("target/lairport/logs/build-test.log")).unwrap();
        assert!(log.starts_with("$ UPLOAD_TOKEN='***' MODE=fast sh -c "), "{log}");
        assert!(log.contains("\nerror: no way in with ***\n"), "no colors and no password: {log:?}");
        assert!(!log.contains("correct-horse") && !log.contains("battery"), "{log}");
    }

    #[cfg(unix)]
    #[test]
    fn a_known_cause_replaces_the_exit_status() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let script = "echo 'error: failed to write file x: No space left on device (os error 28)' >&2; exit 1";
        let error = Process::new("test", "sh", &["-c", script], "").run_logged(&project, "build-test").unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "build::disk_full");
        assert_eq!(error.to_string(), "there is no space left on the disk");
    }

    #[cfg(unix)]
    #[test]
    fn a_build_that_cannot_write_its_log_still_runs() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        std::fs::write(dir.path().join("target"), "a file, not a folder").unwrap();
        let sh = |script: &str| Process::new("test", "sh", &["-c", script], "").run_logged(&project, "build-test");
        assert!(sh("exit 0").is_ok());
        let help = sh("exit 1").unwrap_err().help().unwrap().to_string();
        assert!(!help.contains(".log"), "{help}");
    }

    #[cfg(unix)]
    #[test]
    fn run_captured_returns_the_text_and_the_exit_status() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        let process = Process::new("test", "sh", &["-c", "echo out; echo err >&2; exit 3"], "");
        let (status, text) = process.run_captured(&project).unwrap();
        assert_eq!((status.code(), text.as_str()), (Some(3), "out\nerr\n"));

        let missing = Process::new("test", "no-such-program", &[], "");
        assert!(missing.run_captured(&project).unwrap_err().to_string().starts_with("cannot start `no-such-program`"));
    }

    #[test]
    fn read_lines_survives_bytes_that_are_not_utf8() {
        let mut lines = Vec::new();
        read_lines(&b"caf\xe9\r\n\nafter\nend"[..], |line| {
            lines.push(line);
            true
        });
        assert_eq!(lines, ["caf\u{fffd}", "", "after", "end"]);

        let mut first = Vec::new();
        read_lines(&b"one\ntwo\n"[..], |line| {
            first.push(line);
            false
        });
        assert_eq!(first, ["one"], "false stops the reading");
    }

    #[cfg(unix)]
    #[test]
    fn output_within_stops_a_stuck_command() {
        use std::process::Command;
        use std::time::{Duration, Instant};

        use super::output_within;

        let sh = |script: &str, limit| output_within(Command::new("sh").args(["-c", script]), limit);

        let output = sh("echo out; echo err >&2; exit 3", Duration::from_secs(30)).unwrap();
        assert_eq!((&output.stdout[..], &output.stderr[..]), (&b"out\n"[..], &b"err\n"[..]));
        assert_eq!(output.status.code(), Some(3));

        // More than a pipe holds, which would block a command whose output nobody reads.
        let output = sh("head -c 300000 /dev/zero", Duration::from_secs(30)).unwrap();
        assert_eq!(output.stdout.len(), 300_000);

        // The second one ends at once, but leaves a program behind that holds its output open.
        for script in ["exec sleep 20", "sleep 20 & echo started"] {
            let started = Instant::now();
            let error = sh(script, Duration::from_secs(1)).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
            assert_eq!(error.to_string(), format!("`sh -c '{script}'` did not finish within 1 seconds"));
            assert!(started.elapsed() < Duration::from_secs(10), "{script} was not stopped");
        }
    }
}
