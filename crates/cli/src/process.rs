//! A command the CLI runs, shown exactly as it runs in `--dry-run` output and errors.

use std::process::{Command, Stdio};

use miette::{Result, miette};
use owo_colors::AnsiColors;

use crate::project::Project;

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
        command.args(&self.args).envs(self.env.iter().cloned()).current_dir(dir);
        for name in &self.unset {
            command.env_remove(name);
        }
        command
    }

    /// Runs the process in the foreground with its output shown, failing if it fails.
    pub fn run(&self, project: &Project) -> Result<()> {
        crate::ui::step(format!("Running {}...", crate::ui::cyan(self.display())));
        let mut command = self.command(project);
        if self.quiet {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else if crate::ui::json() {
            // With --json, stdout is the JSON document alone.
            command.stdout(std::io::stderr());
        }
        // In a terminal, Ctrl+C reaches the whole process group. A CI runner that cancels by
        // signalling only this process would orphan the build (Tauri, then Gradle or Xcode),
        // so outside a terminal the child leads its own group and the signal is passed on.
        let forward = cfg!(unix) && !crate::ui::interactive();
        #[cfg(unix)]
        if forward {
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
        }
        let result = command.spawn().and_then(|child| {
            if forward {
                let group = child.id() as i32;
                crate::signals::on_interrupt(move || {
                    #[cfg(unix)]
                    // SAFETY: kill with a negative PID signals the process group the child leads.
                    unsafe {
                        libc::kill(-group, libc::SIGTERM);
                    }
                    let _ = group;
                    std::process::exit(130);
                })
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            }
            let output = child.wait_with_output();
            if forward {
                crate::signals::clear();
            }
            output
        });
        let (status, output) =
            result.map(|output| (output.status, [output.stdout, output.stderr].concat())).map_err(|error| {
                miette!(
                    code = "process::spawn_failed",
                    help = "run `lairport doctor` to check your toolchain",
                    "cannot start `{}`: {error}",
                    self.display()
                )
            })?;
        if !status.success() {
            eprint!("{}", String::from_utf8_lossy(&output));
        }
        if status.success() {
            Ok(())
        } else {
            Err(miette!(
                code = "process::failed",
                help = "the output above shows why; run `lairport doctor` if a tool is missing",
                "`{}` failed ({status})",
                self.display()
            ))
        }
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

pub fn shell_quote(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@,".contains(c)) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}
