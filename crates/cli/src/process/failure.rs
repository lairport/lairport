//! What a failed build leaves for the developer: a log file, its error lines, and the cause when
//! it is a known one.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write as _;

use super::Process;
use crate::project::Project;
use crate::ui;

/// Where the output of builds and `dev` goes, relative to the project root, as `<name>.log`. The
/// earlier ones are `<name>.1.log`, the newest of them, to `<name>.4.log`.
pub const LOGS_DIR: &str = "target/lairport/logs";
/// How many logs of each name stay.
const KEPT: usize = 5;
/// The lines kept for a failure. `dev` can print for days, and a failure ends the output.
pub const TAIL: usize = 2000;
/// How many error lines a failure shows.
const ERROR_LINES: usize = 10;
/// What the log has in place of a password or token.
const HIDDEN: &str = "***";
/// A shorter value, such as `root`, is too common a word to hide wherever it appears.
const SECRET_LENGTH: usize = 6;

/// The output of one process, saved without colors, passwords, or tokens as it arrives.
pub struct Log {
    /// Relative to the project root. None when the file could not be made.
    path: Option<String>,
    file: Option<File>,
    secrets: Vec<String>,
    /// The last lines, as the process wrote them but without colors.
    tail: VecDeque<String>,
}

impl Log {
    /// Starts `<name>.log` for `process`. A log that cannot be written is no reason to stop a build.
    pub fn start(project: &Project, name: &str, process: &Process) -> Self {
        // The name of a package.json script can have a `:` or `/`.
        let name = name.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_', "-");
        let path = format!("{LOGS_DIR}/{name}.log");
        let (path, file) = match create(project, &name) {
            Ok(file) => (Some(path), Some(file)),
            Err(error) => {
                ui::warn(format!("Cannot write {path} ({error}), so this run leaves no log."));
                (None, None)
            }
        };
        let mut log = Self { path, file, secrets: secrets(project, process), tail: VecDeque::new() };
        log.command(process);
        log
    }

    /// Writes the command line of a run, whose output follows, and forgets the run before it.
    pub fn command(&mut self, process: &Process) {
        self.tail.clear();
        let mut shown = process.clone();
        for (name, value) in &mut shown.env {
            if is_secret(name) {
                *value = HIDDEN.to_owned();
            }
        }
        let line = format!("$ {}", self.mask(&shown.display()));
        self.write(&line);
    }

    /// Adds one line of output.
    pub fn line(&mut self, line: &str) {
        self.save(line);
        self.remember(line);
    }

    /// Writes one line of output to the file only, so a failure doesn't show it.
    pub fn save(&mut self, line: &str) {
        self.write(&self.mask(&plain(line)));
    }

    /// Keeps one line of output for a failure, without writing it to the file.
    pub fn remember(&mut self, line: &str) {
        if self.tail.len() == TAIL {
            self.tail.pop_front();
        }
        self.tail.push_back(plain(line));
    }

    /// Forgets the output so far, which a later failure has nothing to do with.
    pub fn forget(&mut self) {
        self.tail.clear();
    }

    /// Shows the last error lines, adds them and the log to the `--json` output, and returns the
    /// known cause, looked for in the last `cause_lines` lines, and the help for the error.
    pub fn failure(&self, cause_lines: usize) -> (Option<Cause>, String) {
        // Hidden before a long line is cut, which could leave the first part of a password.
        let output = self.tail.iter().map(|line| self.mask(line)).collect::<Vec<_>>().join("\n");
        let mut lines = error_lines(&output);
        let title = if lines.is_empty() { "The end of the output:" } else { "The last errors in the output:" };
        if lines.is_empty() {
            lines = last(output.lines().map(str::trim).filter(|line| !line.is_empty()));
        }
        if !lines.is_empty() {
            ui::err_line("");
            ui::heading(title);
            for line in &lines {
                ui::err_line(format_args!("  {line}"));
            }
            ui::err_line("");
        }
        ui::data("error_lines", &lines);
        ui::data("log", &self.path);
        let recent = self.tail.iter().skip(self.tail.len().saturating_sub(cause_lines));
        let cause = explain(&recent.map(String::as_str).collect::<Vec<_>>().join("\n"));
        let mut help = match &cause {
            Some(cause) => cause.help.to_owned(),
            None => "the output above shows why; run `lairport doctor` if a tool is missing".to_owned(),
        };
        if let Some(path) = &self.path {
            help += &format!(". The full output is in {path}");
        }
        (cause, help)
    }

    fn mask(&self, text: &str) -> String {
        self.secrets.iter().fold(text.to_owned(), |text, secret| text.replace(secret, HIDDEN))
    }

    fn write(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            // On a full disk the output still reaches the terminal, and the error says why.
            let _ = file.write_all(format!("{line}\n").as_bytes());
        }
    }
}

/// A line of output as a terminal leaves it, without colors.
fn plain(line: &str) -> String {
    // A progress bar returns to the start of its line to write over it.
    ui::strip_ansi(line).trim_end().rsplit('\r').next().unwrap_or_default().to_owned()
}

/// Makes room for `<name>.log` by renaming the earlier ones, and creates it.
fn create(project: &Project, name: &str) -> std::io::Result<File> {
    let dir = project.path(LOGS_DIR);
    std::fs::create_dir_all(&dir)?;
    let log = |age: usize| match age {
        0 => dir.join(format!("{name}.log")),
        _ => dir.join(format!("{name}.{age}.log")),
    };
    for age in (0..KEPT - 1).rev() {
        // The first runs have no earlier logs.
        let _ = std::fs::rename(log(age), log(age + 1));
    }
    File::create(log(0))
}

/// Whether the environment variable `name` holds a password, token, or key.
fn is_secret(name: &str) -> bool {
    let name = name.to_uppercase();
    let names_a_file = ["_PATH", "_FILE"].iter().any(|end| name.ends_with(end));
    let words = ["PASSWORD", "PASSWD", "PASSPHRASE", "SECRET", "TOKEN", "CREDENTIAL", "PRIVATE_KEY", "APIKEY"];
    // Too short to look for inside other words, such as COMPASS and PATH.
    let short = ["PASS", "PWD", "PAT"];
    !names_a_file
        // The shell's current folder.
        && name != "PWD"
        && (name.split('_').any(|word| short.contains(&word))
            || words.iter().any(|word| name.contains(word))
            || ["_KEY", "_CERTIFICATE"].iter().any(|end| name.ends_with(end)))
}

/// The passwords and tokens `process` can print: those in its environment and in `.env`, and the
/// password in an address there, such as `DATABASE_URL`'s. The longest first, as one can hold another.
fn secrets(project: &Project, process: &Process) -> Vec<String> {
    let machine =
        std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    let mut secrets: Vec<String> = machine
        .chain(project.env())
        .chain(process.env.iter().cloned())
        .flat_map(|(name, value)| match is_secret(&name) {
            // A key can have several lines, and the log is written line by line.
            true => value.lines().map(|line| line.trim().to_owned()).collect(),
            false => address_passwords(&value),
        })
        .filter(|secret| secret.len() >= SECRET_LENGTH)
        .collect();
    secrets.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    secrets.dedup();
    secrets
}

/// The password in the address `value` in each form a program can print: as written, as a URL parser
/// encodes it, and decoded.
fn address_passwords(value: &str) -> Vec<String> {
    let Some((_, rest)) = value.split_once("://") else { return Vec::new() };
    let (parsed, authority) = match url::Url::parse(value) {
        Ok(url) => match url.password() {
            Some(password) => (Some(password.to_owned()), rest.split(['/', '?', '#']).next().unwrap_or_default()),
            None => return Vec::new(),
        },
        // A password with a `/`, `?`, or `#` that should have been encoded.
        Err(_) => (None, rest),
    };
    let written = authority.rsplit_once('@').and_then(|(user, _)| user.split_once(':')).map(|(_, password)| password);
    let decoded = written.map(percent_decoded);
    written.map(str::to_owned).into_iter().chain(parsed).chain(decoded).collect()
}

/// `text` with each `%40` and the like as the character it stands for.
fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let digit = |at: usize| after.get(at).and_then(|byte| (*byte as char).to_digit(16));
        (rest, _) = match (first, digit(0), digit(1)) {
            (b'%', Some(high), Some(low)) => (&after[2..], bytes.push((high * 16 + low) as u8)),
            _ => (after, bytes.push(*first)),
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The last [`ERROR_LINES`] of `lines`, each short enough to read.
fn last<'a>(lines: impl DoubleEndedIterator<Item = &'a str>) -> Vec<String> {
    const LONGEST: usize = 300;
    let mut kept: Vec<String> = lines
        .rev()
        .take(ERROR_LINES)
        .map(|line| match line.char_indices().nth(LONGEST) {
            Some((end, _)) => format!("{}...", &line[..end]),
            None => line.to_owned(),
        })
        .collect();
    kept.reverse();
    kept
}

/// The last lines of `output` that say what went wrong, at most [`ERROR_LINES`].
pub fn error_lines(output: &str) -> Vec<String> {
    let mut found: Vec<&str> = Vec::new();
    // Gradle's reasons are the lines between "* What went wrong:" and "* Try:".
    let mut in_reasons = false;
    let mut after_caused_by = false;
    for line in output.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with("* ") {
            in_reasons = line == "* What went wrong:";
        } else if line == "Caused by:" {
            after_caused_by = true;
        } else {
            // Rust's `--> src/lib.rs:3:5` says where the error above it is.
            let place = line.starts_with("--> ") && found.last().is_some_and(|last| last.starts_with("error"));
            if (in_reasons || after_caused_by || place || is_error(line)) && found.last() != Some(&line) {
                found.push(line);
            }
            after_caused_by = false;
        }
    }
    last(found.into_iter())
}

/// Whether `line` is an error by itself, as Cargo, Kotlin, Xcode, Tauri, and Node write them.
fn is_error(line: &str) -> bool {
    let lower = line.to_lowercase();
    let first = lower.split_whitespace().next().unwrap_or_default();
    ["error", "fatal", "e: ", "npm err"].iter().any(|start| lower.starts_with(start))
        // `TypeError:`, `java.io.IOError:`
        || first.ends_with("error:")
        || [": error:", " error: ", " panicked at "].iter().any(|text| lower.contains(text))
}

/// A known reason for a failure, with its fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cause {
    pub code: &'static str,
    pub message: &'static str,
    pub help: &'static str,
}

/// Each known cause with the texts that give it away, in lower case. The network comes last: a
/// build can go on after a download that failed.
const CAUSES: [(&[&str], Cause); 7] = [
    (
        &["licences have not been accepted", "licenses have not been accepted", "not accepted the license agreements"],
        Cause {
            code: "build::licenses_not_accepted",
            message: "the Android SDK licenses are not accepted, so Gradle cannot install what the build needs",
            help: "run `sdkmanager --licenses`, or accept them in Android Studio's SDK Manager; \
                   `lairport doctor android` shows the full command",
        },
    ),
    (
        &["no space left on device", "not enough space on the disk"],
        Cause {
            code: "build::disk_full",
            message: "there is no space left on the disk",
            help: "free some space, then try again. You can delete target/mobile-build, and the next build makes it again",
        },
    ),
    (
        &[
            "ndk not configured",
            "ndk is not installed",
            "no version of ndk matched",
            "did not have a source.properties file",
            "android ndk not found",
            "android ndk invalid",
            "have you installed the ndk?",
        ],
        Cause {
            code: "build::no_ndk",
            message: "the Android NDK is not installed, or NDK_HOME does not point to it",
            help: "run `lairport doctor android`, which shows the command that installs it",
        },
    ),
    (
        &[
            "keystore password was incorrect",
            "tampered with, or password was incorrect",
            "get key failed: given final block not properly padded",
        ],
        Cause {
            code: "build::wrong_keystore_password",
            message: "the password of the Android upload key is wrong",
            help: "fix storePassword and keyPassword in ~/.lairport/keystores/<app.id>.properties, or \
                   ANDROID_KEYSTORE_PASSWORD and ANDROID_KEY_PASSWORD, which replace them when set",
        },
    ),
    (
        &[
            "java_home is not set and no 'java' command",
            "java_home is set to an invalid directory",
            "java not found in path",
            "unable to locate a java runtime",
        ],
        Cause {
            code: "build::no_jdk",
            message: "there is no JDK for Gradle to run with, or JAVA_HOME does not point to it",
            help: "install a JDK, or set JAVA_HOME to the one bundled with Android Studio; \
                   `lairport doctor android` says which version you need",
        },
    ),
    (
        &[
            "requires a development team",
            "requires a provisioning profile",
            "no profiles for '",
            "no signing certificate \"",
            "no account for team",
            "no accounts: add a new account",
        ],
        Cause {
            code: "build::no_signing_profile",
            message: "Xcode has no signing team or provisioning profile for this app",
            help: "set ios.team_id to your Apple team ID, and add that team's Apple account in Xcode under \
                   Settings > Accounts; then try again",
        },
    ),
    (
        &[
            "could not get 'https://",
            "could not head 'https://",
            "exception in thread \"main\" java.net.",
            "[6] could not resolve",
            "[6] couldn't resolve",
            "[7] could not connect",
            "[7] couldn't connect",
            "[7] failed to connect",
            "[28] timeout was reached",
        ],
        Cause {
            code: "build::download_failed",
            message: "Gradle or Cargo cannot reach the server it downloads packages from",
            help: "check your internet connection, VPN, and proxy, then try again",
        },
    ),
];

/// The known cause of a failure that printed `output`.
pub fn explain(output: &str) -> Option<Cause> {
    let lines: Vec<String> = output
        .lines()
        .map(|line| line.trim_start().to_lowercase())
        // Cargo warns about each try that fails, then goes on. A server that answers was reached.
        .filter(|line| !line.starts_with("warning:") && !line.contains("received status code"))
        .collect();
    CAUSES
        .iter()
        .find(|(texts, _)| lines.iter().any(|line| texts.iter().any(|text| line.contains(text))))
        .map(|(_, cause)| *cause)
}

#[cfg(test)]
mod tests {
    use super::{LOGS_DIR, Log, address_passwords, error_lines, explain, is_secret};
    use crate::process::Process;
    use crate::project::Project;

    // Gradle 9.9.2 with the Android Gradle plugin 9.5.2, an empty SDK, and no licenses.
    const LICENSES: &str = "FAILURE: Build failed with an exception.

* What went wrong:
Could not determine the dependencies of task ':app:compileReleaseJavaWithJavac'.
> Failed to install the following Android SDK packages as some licences have not been accepted.
     build-tools;36.0.0 Android SDK Build-Tools 36
     platforms;android-36 Android SDK Platform 36
  To build this project, accept the SDK license agreements and install the missing components using the Android Studio SDK Manager.
  All licenses can be accepted using the sdkmanager command line tool:
  sdkmanager --licenses

* Try:
> Run with --stacktrace option to get the stack trace.

BUILD FAILED in 9s";

    // Cargo with a target folder on a full disk.
    const DISK_FULL: &str = "   Compiling x v0.1.0 (/home/me/acme)
error: failed to write file /home/me/acme/target/debug/incremental/x-3adhjsrvw6pde/dep-graph.part.bin: No space left on device (os error 28)
rustc-LLVM ERROR: IO failure on output stream: No space left on device";

    // Gradle, with an SDK that has no NDK, and with an empty folder for one.
    const NDK: &str = "* What went wrong:
A problem occurred configuring project ':app'.
> NDK not configured. Download it with SDK manager. Preferred NDK version is '28.2.13676358'. ";
    const NDK_EMPTY: &str =
        "> [CXX1101] NDK at /home/me/Android/Sdk/ndk/29.0.14206865 did not have a source.properties file";
    // The text in the Tauri CLI's binary.
    const NDK_TAURI: &str = "       Error Android NDK not found. Make sure the NDK is installed and the NDK_HOME environment variable is set.";

    // Gradle, signing with a keystore made with another password.
    const KEYSTORE: &str = "> Task :app:packageRelease FAILED

FAILURE: Build failed with an exception.

* What went wrong:
Execution failed for task ':app:packageRelease' (registered by plugin 'com.android.internal.application').
> A failure occurred while executing com.android.build.gradle.tasks.PackageAndroidArtifact$IncrementalSplitterRunnable
   > com.android.ide.common.signing.KeytoolException: Failed to read key upload from store \"/home/me/k.jks\": keystore password was incorrect

* Try:
> Run with --stacktrace option to get the stack trace.

BUILD FAILED in 28s";

    // The Gradle wrapper, without Java and with a wrong JAVA_HOME.
    const JDK: &str = "ERROR: JAVA_HOME is not set and no 'java' command could be found in your PATH.

Please set the JAVA_HOME variable in your environment to match the
location of your Java installation.";
    const JDK_HOME: &str = "ERROR: JAVA_HOME is set to an invalid directory: /nope";

    // Xcode's words, not saved from a Mac.
    const TEAM: &str = "/Users/me/acme/apps/native/gen/apple/native.xcodeproj: error: Signing for \"native_iOS\" requires a development team. Select a development team in the Signing & Capabilities editor. (in target 'native_iOS' from project 'native')";
    const PROFILE: &str = "/Users/me/acme/apps/native/gen/apple/native.xcodeproj: error: No profiles for 'com.acme.app' were found: Xcode couldn't find any iOS App Development provisioning profiles matching 'com.acme.app'.";

    // Gradle, its wrapper, and Cargo in a network namespace without a network.
    const NETWORK_GRADLE: &str = "* What went wrong:
A problem occurred configuring root project 'x'.
> Could not resolve all artifacts for configuration 'classpath'.
   > Could not resolve com.android.tools.build:gradle:9.5.2.
         > Could not get resource 'https://dl.google.com/dl/android/maven2/com/android/tools/build/gradle/9.5.2/gradle-9.5.2.pom'.
            > Could not GET 'https://dl.google.com/dl/android/maven2/com/android/tools/build/gradle/9.5.2/gradle-9.5.2.pom'.
                  > Network is unreachable";
    const NETWORK_WRAPPER: &str = "Downloading https://services.gradle.org/distributions/gradle-9.9.2-bin.zip

Attempt 1/1 failed. Reason: Network is unreachable
Exception in thread \"main\" java.net.SocketException: Network is unreachable";
    const NETWORK_CARGO: &str = "    Updating crates.io index
warning: spurious network error (1 try remaining): [7] Could not connect to server (Failed to connect to index.crates.io:443 after 0 ms: Could not connect to server)
error: failed to get `serde` as a dependency of package `x v0.1.0 (/home/me/acme)`

Caused by:
  failed to load source for dependency `serde`

Caused by:
  unable to update registry `crates-io`

Caused by:
  download of config.json failed

Caused by:
  [7] Could not connect to server (Failed to connect to index.crates.io:443 after 0 ms: Could not connect to server)";

    #[test]
    fn each_known_cause_is_explained() {
        for (output, code) in [
            (LICENSES, "build::licenses_not_accepted"),
            (DISK_FULL, "build::disk_full"),
            (NDK, "build::no_ndk"),
            (NDK_EMPTY, "build::no_ndk"),
            (NDK_TAURI, "build::no_ndk"),
            (KEYSTORE, "build::wrong_keystore_password"),
            (JDK, "build::no_jdk"),
            (JDK_HOME, "build::no_jdk"),
            (TEAM, "build::no_signing_profile"),
            (PROFILE, "build::no_signing_profile"),
            (NETWORK_GRADLE, "build::download_failed"),
            (NETWORK_WRAPPER, "build::download_failed"),
            (NETWORK_CARGO, "build::download_failed"),
        ] {
            assert_eq!(explain(output).map(|cause| cause.code), Some(code), "{output}");
        }
    }

    #[test]
    fn other_failures_have_no_known_cause() {
        for output in [
            "error[E0425]: cannot find value `x` in this scope",
            // Cargo got through on its next try.
            "warning: spurious network error (3 tries remaining): [7] Could not connect to server\nerror: could not compile `x`",
            "> Could not GET 'https://maven.acme.com/a.pom'. Received status code 401 from server: Unauthorized",
            "Error: ENOSPC: System limit for number of file watchers reached",
            "error: password authentication failed for user \"me\"",
        ] {
            assert_eq!(explain(output), None, "{output}");
        }
    }

    #[test]
    fn error_lines_leave_out_the_noise() {
        assert_eq!(
            error_lines(KEYSTORE),
            [
                "Execution failed for task ':app:packageRelease' (registered by plugin 'com.android.internal.application').",
                "> A failure occurred while executing com.android.build.gradle.tasks.PackageAndroidArtifact$IncrementalSplitterRunnable",
                "> com.android.ide.common.signing.KeytoolException: Failed to read key upload from store \"/home/me/k.jks\": keystore password was incorrect",
            ]
        );
        let rust = "   Compiling x v0.1.0\nwarning: unused import\n --> src/a.rs:1:5\n\nerror[E0425]: cannot find value `x`\n   --> src/lib.rs:3:5\n    |\nerror: could not compile `x`";
        assert_eq!(
            error_lines(rust),
            ["error[E0425]: cannot find value `x`", "--> src/lib.rs:3:5", "error: could not compile `x`"]
        );
        assert_eq!(error_lines(NETWORK_CARGO).len(), 5);

        let many: String = (0..30).map(|n| format!("error: {n}{}\n", "é".repeat(400))).collect();
        let lines = error_lines(&many);
        assert_eq!(lines.len(), 10);
        assert!(lines[0].starts_with("error: 20") && lines[9].starts_with("error: 29") && lines[9].ends_with("é..."));
    }

    #[test]
    fn the_five_newest_logs_stay() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "app".into() };
        for run in 1..=7 {
            Log::start(&project, "dev-queue:mail", &Process::new("test", "sh", &[], "")).line(&format!("run {run}"));
        }
        let logs = dir.path().join(LOGS_DIR);
        assert_eq!(std::fs::read_dir(&logs).unwrap().count(), 5);
        let read = |name: &str| std::fs::read_to_string(logs.join(name)).unwrap();
        assert_eq!(read("dev-queue-mail.log"), "$ sh\nrun 7\n");
        assert_eq!(read("dev-queue-mail.4.log"), "$ sh\nrun 3\n");
    }

    #[test]
    fn secret_variables_are_known_by_name() {
        for name in [
            "APP_KEY",
            "DB_PASSWORD",
            "TAURI_SIGNING_PRIVATE_KEY",
            "APPLE_CERTIFICATE",
            "npm_token",
            "SMTP_PASS",
            "DB_PWD",
            "GITHUB_PAT",
            "MAPS_APIKEY",
        ] {
            assert!(is_secret(name), "{name}");
        }
        for name in [
            "APP_URL",
            "APPLE_API_KEY_PATH",
            "ANDROID_KEY_ALIAS",
            "NDK_HOME",
            "SERVER_PORT",
            "PWD",
            "OLDPWD",
            "PATH",
            "COMPASS_URL",
            "DB_PASS_FILE",
        ] {
            assert!(!is_secret(name), "{name}");
        }
    }

    #[test]
    fn the_password_in_an_address_is_known_in_every_form() {
        for (address, forms) in [
            ("postgres://me:c2VjcmV0cGFzcw==@db/app", &["c2VjcmV0cGFzcw==", "c2VjcmV0cGFzcw%3D%3D"][..]),
            ("postgres://me:horse%40battery@db/app?x=a@b", &["horse%40battery", "horse@battery"]),
            ("postgres://me:horse@battery@db/app", &["horse@battery", "horse%40battery"]),
            ("postgres://me:horse/battery@db/app", &["horse/battery"]),
            ("redis://:battery100%@cache", &["battery100%"]),
        ] {
            let found = address_passwords(address);
            assert!(forms.iter().all(|form| found.iter().any(|password| password == form)), "{address}: {found:?}");
        }
        for address in ["http://localhost:8000/@vite/client", "me@acme.com", "https://acme.com/a:b@c", "local"] {
            assert_eq!(address_passwords(address), [""; 0], "{address}");
        }
    }
}
