//! Reads `lairport.toml` for the provider, and says at boot what is wrong with it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lairport_config::{ConfigError, FILE_NAME, Issue};
use laravel::config::Env;

/// The application's `lairport.toml`, as the server found it.
#[derive(Clone)]
pub(crate) struct Manifest {
    base_path: PathBuf,
    /// `None` when there is no file, as before `lairport init`.
    file: Result<Option<Arc<lairport_config::Config>>, Unusable>,
    /// The file as it is with `[header]`, for [`Self::pages`].
    pages: Option<Arc<lairport_config::Config>>,
    /// What the server stepped over to read the file.
    issues: Vec<Issue>,
}

/// Why the server can't use the file.
#[derive(Clone)]
struct Unusable {
    /// A clause without its period, so a log line can go on with what it means for the app.
    problem: String,
    fix: String,
}

impl Manifest {
    /// Reads the file in `base_path`, with the profile that `LAIRPORT_PROFILE` names over it.
    pub(crate) fn read(base_path: &Path, env: &Env) -> Self {
        // A deployed server's base path is `.`, and the log must name the folder.
        let base_path = std::path::absolute(base_path).unwrap_or_else(|_| base_path.to_owned());
        let profile = env.get::<String>("LAIRPORT_PROFILE");
        let read = source(&base_path).and_then(|source| match source {
            Some(source) => parse(&source, profile.as_deref()).map(|(config, issues)| (Some(Arc::new(config)), issues)),
            None => Ok((None, Vec::new())),
        });
        let (file, issues) = match read {
            Ok((config, issues)) => (Ok(config), issues),
            Err(unusable) => (Err(unusable), Vec::new()),
        };
        let pages = file.as_ref().ok().and_then(Option::as_deref).map(|config| {
            let header = Some(config.header.clone().unwrap_or_default());
            Arc::new(lairport_config::Config { header, ..config.clone() })
        });
        Self { base_path, file, pages, issues }
    }

    pub(crate) fn config(&self) -> Option<&Arc<lairport_config::Config>> {
        self.file.as_ref().ok()?.as_ref()
    }

    /// What to ask for the chrome of a page. It always has `[header]`, so only a rule hides the
    /// header: whether there is one was built into the installed app, which reports it itself.
    pub(crate) fn pages(&self) -> Option<&lairport_config::Config> {
        self.pages.as_deref()
    }

    /// Logs what is wrong with the file. A file the server can't use is an error, except in
    /// production, where the website matters more than the app's links and rules.
    pub(crate) fn check(&self, production: bool) -> laravel::Result<()> {
        for issue in &self.issues {
            let (line, help) = (issue.line(), issue.help_text());
            if issue.code() == "lairport_toml::unknown_key" {
                tracing::warn!(
                    line,
                    help,
                    "{FILE_NAME} has a key this lairport-laravel does not know: `{}`. Run `lairport upgrade` to use \
                     the version that does.",
                    issue.path()
                );
            } else {
                tracing::warn!(
                    line,
                    help,
                    "{FILE_NAME} has a value this lairport-laravel can't use, so it is left out: `{}`. Run `lairport \
                     config check` to see why, or `lairport upgrade` if the file is valid: {}",
                    issue.path(),
                    issue.message()
                );
            }
        }
        match &self.file {
            Err(Unusable { problem, fix }) if production => {
                tracing::error!(
                    "{problem}, so the app's links and rules are not served, and minimum_version is off. {fix}"
                );
            }
            Err(Unusable { problem, fix }) => return Err(laravel::Error::msg(format!("{problem}. {fix}"))),
            Ok(None) if production => {
                tracing::warn!(
                    "There is no {FILE_NAME} in {}, so the app's links and rules are not served. Deploy the file with \
                     your server.",
                    self.base_path.display()
                );
            }
            Ok(_) => {}
        }
        Ok(())
    }
}

/// The text of the file. `None` when there is no file.
fn source(base_path: &Path) -> Result<Option<String>, Unusable> {
    let path = base_path.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(source) => Ok(Some(source)),
        // An app from before Lairport 0.5 has only mobile.toml, which the server no longer reads.
        Err(error) if error.kind() == ErrorKind::NotFound && base_path.join("mobile.toml").exists() => Err(Unusable {
            problem: format!("mobile.toml is now {FILE_NAME}"),
            fix: "Run `lairport upgrade` to rename it.".to_owned(),
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Unusable {
            problem: format!("{} could not be read", path.display()),
            fix: format!("Make sure it is a text file that your server's user can read: {error}"),
        }),
    }
}

fn parse(source: &str, profile: Option<&str>) -> Result<(lairport_config::Config, Vec<Issue>), Unusable> {
    let error = match lairport_config::Config::parse_lenient(source, FILE_NAME, profile) {
        Ok(parsed) => return Ok(parsed),
        Err(error) => error,
    };
    let unknown = error.issues().iter().find(|issue| issue.code() == "lairport_toml::unknown_profile");
    match (profile, unknown) {
        // The CLI builds these without a table, from the file as it is.
        (Some("production" | "development"), Some(_)) => parse(source, None),
        (Some(profile), Some(issue)) => Err(Unusable {
            problem: format!("`LAIRPORT_PROFILE` is `{profile}`, which is not a profile in {FILE_NAME}"),
            fix: format!(
                "Name one of its profiles, or remove the variable to use the file as it is: {}",
                issue.help_text().unwrap_or(issue.message())
            ),
        }),
        _ => Err(Unusable {
            problem: format!("{FILE_NAME} is invalid"),
            fix: format!("Run `lairport config check` to see why: {}", problems(&error)),
        }),
    }
}

/// Every problem on one line, because a production log may be all there is to read.
fn problems(error: &ConfigError) -> String {
    let problems = error.issues().iter().map(|issue| match issue.line() {
        Some(line) => format!("line {line}: {}", issue.message()),
        None => issue.message().to_owned(),
    });
    problems.collect::<Vec<_>>().join("; ")
}
