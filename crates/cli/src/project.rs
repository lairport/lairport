//! Finding the Laravel Rust project and reading its files.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use ignore::gitignore::GitignoreBuilder;
use lairport_config::{Config, DEFAULT_ICON, FILE_NAME, LEGACY_FILE_NAME, NativeScreens};
use miette::{Report, Result, miette};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use toml_edit::DocumentMut;
use url::Url;

use crate::process::shell_quote;

/// The directory of the Tauri shell, relative to the project root.
pub const NATIVE_DIR: &str = "apps/native";
/// The app's own native files, such as its icon, relative to the project root.
pub const RESOURCES_DIR: &str = "resources/native";
/// Names the app's SwiftUI screens, in `apps/native`.
pub const IOS_SCREENS: &str = "ios/Screens/Screens.swift";
/// Names the app's Compose screens, in `apps/native`.
pub const ANDROID_SCREENS: &str = "android/screens/Screens.kt";
/// Holds the version of the CLI that made the native files. The team commits it.
pub const VERSION_FILE: &str = "apps/native/.lairport-version";
/// Set to `1` by Lairport Cloud's build scripts, whose CLI may be older than the app's.
const SKIP_VERSION_CHECK_VAR: &str = "LAIRPORT_SKIP_VERSION_CHECK";
/// The names from before Lairport 0.5, newest first, each with the name that replaced it. Only
/// `lairport upgrade` reads them, to rename them; every other command asks for it first.
pub const RENAMED: [(&str, &str); 3] =
    [(LEGACY_FILE_NAME, FILE_NAME), ("apps/mobile", NATIVE_DIR), ("resources/mobile", RESOURCES_DIR)];
/// The directory of the crate shared by the server and the app, relative to the project root.
pub const SHARED_DIR: &str = "crates/shared";

/// The server's command that sets `APP_KEY`.
pub const KEY_GENERATE: &str = "key:generate";

/// The built-in profile that is `lairport.toml` as it is.
pub const PRODUCTION: &str = "production";
/// The built-in profile whose builds pick their server on the phone.
pub const DEVELOPMENT: &str = "development";
/// Your own server's address, in `.env`, which development builds offer first.
pub const DEV_URL_VAR: &str = "LAIRPORT_DEV_URL";

/// Where a running `dev` keeps its lock and its marker, next to the build it holds.
const DEV_MARKER_DIR: &str = "target/mobile-build";

/// Marks a running `dev`: for each of its platforms, it holds the lock, and names its process and
/// the ones it started. Removed, and the locks freed, when dropped.
#[derive(Debug)]
pub struct DevMarker {
    run: DevRun,
    /// Each platform's marker, and its lock, held until `dev` ends. The system frees it when `dev`
    /// is killed.
    held: Vec<(PathBuf, File)>,
}

/// What the marker file holds. Process IDs are used again, so each has the time it started, and the
/// whole file counts for one start of the computer only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DevRun {
    boot: Option<String>,
    pid: u32,
    started: Option<String>,
    groups: Vec<ProcessGroup>,
    /// The ports its servers listen on. None with `--no-server`.
    #[serde(default)]
    ports: Vec<u16>,
}

/// A process group that `dev` started, by the process that leads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ProcessGroup {
    id: u32,
    started: Option<String>,
}

impl DevMarker {
    /// Adds the ports this `dev` serves on, so another `dev` that finds one taken can say by whom.
    pub fn serve(&mut self, ports: Vec<u16>) {
        self.run.ports = ports;
        for (path, _) in &self.held {
            let _ = self.run.write(path);
        }
    }

    /// Adds the process groups `dev` started, so a later `dev` can stop them if this one is killed.
    /// Each platform's marker has them all: its app needs the one server.
    pub fn record(&self, groups: &[u32]) {
        let groups = groups.iter().map(|&id| ProcessGroup { id, started: started(id) }).collect();
        let run = DevRun { groups, ..self.run.clone() };
        for (path, _) in &self.held {
            let _ = run.write(path);
        }
    }
}

impl DevRun {
    /// The run marked at `path`. `None` without a marker, or with one from before Lairport 0.14,
    /// which held bare process IDs.
    fn read(path: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, serde_json::to_string(self)?)
    }
}

impl ProcessGroup {
    /// Whether the group still runs, and is not a newer one with the same ID. Its leader may have
    /// exited before the rest of the group.
    fn runs(&self) -> bool {
        group_exists(self.id) && started(self.id).is_none_or(|now| self.started.as_ref() == Some(&now))
    }
}

/// What a `dev` run for one platform is doing.
#[derive(Debug, PartialEq, Eq)]
pub enum DevState {
    Stopped,
    Running(u32),
    /// `dev` died, but these process groups it started still run.
    Orphaned(Vec<u32>),
}

/// This CLI's version.
pub fn cli_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo checks a crate's version")
}

/// Whether to leave the recorded version alone: neither compare it nor write it.
pub fn skips_version_check() -> bool {
    std::env::var(SKIP_VERSION_CHECK_VAR).is_ok_and(|value| value == "1")
}

/// The lowest version a Cargo or npm requirement allows, such as `0.12.0` for `^0.12`, or `0.0.0`
/// for `*`. `None` for anything else, such as `latest` or `file:../core`.
pub fn lowest_version(requirement: &str) -> Option<Version> {
    use semver::Op;
    let requirement = VersionReq::parse(requirement).ok()?;
    let floors = requirement.comparators.iter().filter(|part| !matches!(part.op, Op::Less | Op::LessEq));
    let lowest = floors.map(|part| Version {
        major: part.major,
        minor: part.minor.unwrap_or(0),
        patch: part.patch.unwrap_or(0),
        pre: part.pre.clone(),
        build: semver::BuildMetadata::EMPTY,
    });
    Some(lowest.max().unwrap_or(Version::new(0, 0, 0)))
}

/// Refuses to go on when a newer CLI made the native files, as this one would undo its changes.
pub fn refuse_older_cli(recorded: &Version) -> Result<()> {
    let current = cli_version();
    if current.cmp_precedence(recorded).is_ge() {
        return Ok(());
    }
    Err(miette!(
        code = "project::older_cli",
        help = format!("run `cargo install lairport --version {recorded} --locked`"),
        "this app's native files come from Lairport {recorded}, and this is {current}"
    ))
}

/// The host of `url` in lowercase, such as `acme.com`, and its IP address when it is one. An
/// IPv4 address written as IPv6 counts as the IPv4 address.
pub(crate) fn host(url: &str) -> Option<(String, Option<IpAddr>)> {
    let url = if url.contains("://") { Url::parse(url) } else { Url::parse(&format!("http://{url}")) }.ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    let address = host.parse::<IpAddr>().ok().map(|address| address.to_canonical());
    Some((host, address))
}

// `cloud/api/src/addresses.ts` has the same rules as the next two functions. Change them together.

/// Whether `url` names this machine: localhost, a `.localhost` name, or a loopback address.
pub fn on_this_machine(url: &str) -> bool {
    host(url).is_some_and(|(host, address)| {
        host == "localhost" || host.ends_with(".localhost") || address.is_some_and(|address| address.is_loopback())
    })
}

/// Whether `url` points at this machine or its own network, so the people who install the app
/// can't reach it. An address without a host counts too.
pub fn local_url(url: &str) -> bool {
    let Some((host, address)) = host(url) else { return true };
    match address {
        Some(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_unspecified() || ip.is_link_local(),
        Some(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unspecified() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        None => ["localhost", "local", "test", "internal"].contains(&host.rsplit('.').next().unwrap_or_default()),
    }
}

/// Refuses a server's address with a user name or password in it, without repeating it. `from` is
/// where it was set, such as `--url`. An origin has no other use for an `@`.
pub fn refuse_credentials(url: &str, from: &str) -> Result<()> {
    if url.contains('@') {
        return Err(miette!(
            code = "project::url_credentials",
            help = format!(
                "set {from} to the bare origin, such as `https://dev.acme.com`; the address ships inside the app"
            ),
            "{from} cannot hold a user name or password"
        ));
    }
    Ok(())
}

/// The error for a file or folder that can't be read, for `map_err`.
pub fn cannot_read(path: &Path) -> impl FnOnce(io::Error) -> Report {
    move |error| {
        let fix = match error.kind() {
            ErrorKind::InvalidData => "save it as UTF-8",
            ErrorKind::NotFound => "put it back",
            _ => "make it readable for your user",
        };
        miette!(
            code = "project::cannot_read",
            help = format!("{fix}, then run this command again"),
            "cannot read {}: {error}",
            path.display()
        )
    }
}

/// The error for a file or folder that can't be written, for `map_err`.
pub fn cannot_write(path: &Path) -> impl FnOnce(io::Error) -> Report {
    move |error| cannot_change("write", &path.display().to_string(), &error)
}

/// The error for a file or folder that can't be removed, for `map_err`.
pub fn cannot_remove(path: &Path) -> impl FnOnce(io::Error) -> Report {
    move |error| cannot_change("remove", &path.display().to_string(), &error)
}

fn cannot_change(verb: &str, file: &str, error: &io::Error) -> Report {
    let fix = match error.kind() {
        ErrorKind::StorageFull => "free some space on the disk".to_owned(),
        _ => format!("make {file} and its folder writable for your user"),
    };
    miette!(
        code = "project::cannot_write",
        help = format!("{fix}, then run this command again"),
        "cannot {verb} {file}: {error}"
    )
}

/// Writes `path` through a temporary file beside it, so a failed or interrupted write leaves the old
/// file whole. The file keeps its permissions, and a symbolic link stays a link.
pub fn write_atomic(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    let target = match path.canonicalize() {
        Ok(target) => target,
        Err(error) if error.kind() == ErrorKind::NotFound => match path.read_link() {
            // A link to a file that is not there yet.
            Ok(link) => return write_atomic(&path.parent().unwrap_or(Path::new("")).join(link), contents),
            Err(_) => path.to_path_buf(),
        },
        Err(error) => return Err(error),
    };
    // Opened for writing, because a rename would replace a read-only file too.
    let permissions = match OpenOptions::new().write(true).open(&target) {
        Ok(file) => Some(file.metadata()?.permissions()),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    if permissions.is_none() {
        // What a new file gets, less the umask. A temporary file is private otherwise.
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    }
    let mut file = builder.tempfile_in(target.parent().unwrap_or(Path::new("")))?;
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
    }
    file.write_all(contents.as_ref())?;
    match file.persist(&target) {
        // The file is a mount of its own, such as a .env shared with a container, which nothing can
        // replace.
        Err(error) if error.error.kind() == ErrorKind::ResourceBusy => std::fs::write(&target, contents),
        result => Ok(result.map(drop)?),
    }
}

fn group_exists(id: u32) -> bool {
    #[cfg(unix)]
    // SAFETY: signal 0 only checks that the group exists. IDs 0 and 1 would mean this process's own
    // group and every process.
    return i32::try_from(id).is_ok_and(|id| id > 1 && unsafe { libc::kill(-id, 0) } == 0);
    #[cfg(not(unix))]
    {
        let _ = id;
        false
    }
}

/// Names this start of the computer. `None` on Windows, which has no process groups to find again.
fn boot() -> Option<String> {
    let id = if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?
    } else if cfg!(target_os = "macos") {
        // Not kern.boottime, which moves when the clock is set.
        output_of("sysctl", &["-n", "kern.bootsessionuuid"])?
    } else {
        return None;
    };
    Some(id.trim().to_owned()).filter(|id| !id.is_empty())
}

/// When a process started, to compare with an earlier answer. `None` when there is no such process.
fn started(id: u32) -> Option<String> {
    if cfg!(target_os = "linux") {
        let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        // Field 22. The second is the program's name in parentheses, which may hold spaces.
        return stat.rsplit_once(')')?.1.split_whitespace().nth(19).map(str::to_owned);
    }
    if cfg!(target_os = "macos") {
        let time = output_of("ps", &["-o", "lstart=", "-p", &id.to_string()])?;
        return Some(time.trim().to_owned()).filter(|time| !time.is_empty());
    }
    None
}

/// What a system command prints, the same in every language and time zone.
fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program).args(args).env("LC_ALL", "C").env("TZ", "UTC").output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

impl Drop for DevMarker {
    fn drop(&mut self) {
        for (path, lock) in &self.held {
            // Without its lock file, such as after `cargo clean`, another dev may have marked itself here.
            if DevRun::read(path).is_some_and(|run| (run.pid, &run.started) == (self.run.pid, &self.run.started)) {
                let _ = std::fs::remove_file(path);
            }
            // Not left to the closing file: a process just being started holds a copy of it for a moment.
            let _ = fs4::FileExt::unlock(lock);
        }
    }
}

/// Files with work that Git can't bring back, relative to the project.
#[derive(Debug, Default)]
pub struct Uncommitted {
    /// Files Git tracks, with changes since the last commit.
    pub changed: Vec<String>,
    /// Files Git doesn't track, ignored ones too.
    pub untracked: Vec<String>,
}

/// A Laravel Rust application: the directory whose `Cargo.toml` depends on `laravel-rust`.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    /// The `[package] name` of the server's crate, or `app` when it has none.
    pub package_name: String,
}

impl Project {
    /// Finds the project that contains `cwd`, walking up past other crates such as `apps/native`.
    /// From the server's crate in a virtual workspace, that is the workspace with `lairport.toml`.
    pub fn find(cwd: &Path) -> Result<Self> {
        let mut nearest: Option<Self> = None;
        for dir in cwd.ancestors() {
            if let Some(doc) = manifest_in(dir) {
                let mut project = Self { root: dir.to_path_buf(), package_name: "app".to_owned() };
                // A virtual workspace has no name of its own; its server is a member.
                let server = project.manifest(&project.server_dir());
                if let Some(name) = server.as_ref().and_then(|doc| doc.get("package")?.get("name")?.as_str()) {
                    project.package_name = name.to_owned();
                }
                let configured = [FILE_NAME, LEGACY_FILE_NAME].iter().any(|name| dir.join(name).exists());
                match &nearest {
                    None if depends_on_laravel(&doc) => {
                        if configured {
                            return Ok(project);
                        }
                        nearest = Some(project);
                    }
                    // A workspace that leaves `laravel-rust` to its server's own Cargo.toml.
                    None if configured && !project.server_dir().is_empty() => return Ok(project),
                    Some(server) if configured && project.path(&project.server_dir()) == server.root => {
                        return Ok(project);
                    }
                    _ => {}
                }
            }
            if nearest.is_some() && dir.join(".git").exists() {
                break;
            }
        }
        nearest.ok_or_else(|| {
            miette!(
                code = "project::not_found",
                help = "run this inside a Laravel Rust app, or create one with `laravel new my-app --rust`",
                "{} is not inside a Laravel Rust project (no Cargo.toml that depends on `laravel-rust`)",
                cwd.display()
            )
        })
    }

    /// `relative`, written with `/` as in lairport.toml, inside the project, with this OS's separators.
    pub fn path(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.root.clone(), |path, part| path.join(part))
    }

    /// The config file, `lairport.toml`.
    pub fn config_file(&self) -> &'static str {
        FILE_NAME
    }

    /// The Tauri shell's directory, relative to the root: `apps/native`.
    pub fn native_dir_name(&self) -> &'static str {
        NATIVE_DIR
    }

    pub fn native_dir(&self) -> PathBuf {
        self.path(NATIVE_DIR)
    }

    /// `name` in the app's own native files, relative to the root, such as
    /// `resources/native/offline.html`.
    pub fn resource(&self, name: &str) -> String {
        format!("{RESOURCES_DIR}/{name}")
    }

    /// The names from before Lairport 0.5 this app still uses, such as `mobile.toml`.
    pub fn old_names(&self) -> Vec<&'static str> {
        RENAMED
            .iter()
            .filter(|(old, new)| !self.path(new).exists() && self.path(old).exists())
            .map(|(old, _)| *old)
            .collect()
    }

    /// Stops a command in an app that still uses the names from before Lairport 0.5.
    pub fn require_current_names(&self) -> Result<()> {
        let old = self.old_names();
        let Some((last, rest)) = old.split_last() else { return Ok(()) };
        let list = if rest.is_empty() { last.to_string() } else { format!("{} and {last}", rest.join(", ")) };
        Err(miette!(
            code = "project::old_names",
            help = "run `lairport upgrade` to rename them, then run this command again",
            "this app still uses {list}, the names from before Lairport 0.5, which Lairport no longer reads"
        ))
    }

    /// The version of the CLI that made the native files, or none for an app from before
    /// Lairport 0.14, which has no record.
    pub fn recorded_version(&self) -> Result<Option<Version>> {
        if skips_version_check() {
            return Ok(None);
        }
        let bytes = match std::fs::read(self.path(VERSION_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(miette!(
                    code = "project::cannot_read",
                    help = format!("restore it with `git checkout -- {VERSION_FILE}`, or check its permissions"),
                    "cannot read {VERSION_FILE}: {error}"
                ));
            }
        };
        Version::parse(String::from_utf8_lossy(&bytes).trim()).map(Some).map_err(|_| {
            miette!(
                code = "project::invalid_version_file",
                help = "run `lairport sync` with the newest CLI to write it again",
                "{VERSION_FILE} does not hold a version"
            )
        })
    }

    /// Stops a command that writes native files when a newer CLI made them. For commands that
    /// write or start something before they call `sync::plan`, which checks this too.
    pub fn require_current_cli(&self) -> Result<()> {
        self.recorded_version()?.as_ref().map_or(Ok(()), refuse_older_cli)
    }

    /// Reads and validates `lairport.toml`.
    pub fn config(&self) -> Result<Config> {
        self.config_with(None)
    }

    /// Reads `lairport.toml` and validates it and the app each of its profiles makes. For commands
    /// that check the file: another profile's mistake must not stop a build or `config set`.
    pub fn check(&self) -> Result<Config> {
        Config::parse_all(&self.config_source()?, self.config_file())?;
        self.config()
    }

    /// The phones that the app has screens of its own for, which `presentation = "native"` pages
    /// open in.
    pub fn native_screens(&self) -> NativeScreens {
        let exists = |file: &str| self.native_dir().join(file).is_file();
        NativeScreens { ios: exists(IOS_SCREENS), android: exists(ANDROID_SCREENS) }
    }

    /// `lairport.toml` with the keys of `[profiles.<profile>]` laid over it. `production` and
    /// `development` work without a table: production is the file itself, and development loads
    /// your tunnel's address, from [`Project::development_url`].
    pub fn config_with(&self, profile: Option<&str>) -> Result<Config> {
        let source = self.config_source()?;
        let base = Config::parse_profile(&source, self.config_file(), None)?;
        let profile = profile.filter(|name| !(*name == PRODUCTION && !base.profiles.contains_key(PRODUCTION)));
        let mut config = match profile {
            Some(DEVELOPMENT) if !base.profiles.contains_key(DEVELOPMENT) => base.clone(),
            Some(name) => Config::parse_profile(&source, self.config_file(), Some(name))?,
            None => base.clone(),
        };
        // The built-in development profile picks its server on the phone, unless its table names one.
        let names_server = |table: &toml::Table| table.get("server").and_then(|server| server.get("url")).is_some();
        if profile == Some(DEVELOPMENT) && !base.profiles.get(DEVELOPMENT).is_some_and(names_server) {
            config.server.connect = Some(self.development_urls(&base)?);
            // The connect page scans the code `lairport dev` prints.
            config.plugins.barcode_scanner = true;
            config.permissions.camera.get_or_insert_with(|| "Scans the code `lairport dev` shows.".to_owned());
        }
        if config.icon.source == DEFAULT_ICON {
            config.icon.source = self.resource("icon.png");
        }
        config.native_screens = self.native_screens();
        Ok(config)
    }

    /// Your own tunnel's lasting address, and where it came from: `LAIRPORT_DEV_URL` in the
    /// environment or `.env`, which is yours alone, else `url` under `[dev]`, which the team shares.
    pub fn development_url(&self, config: &Config) -> Result<Option<(String, &'static str)>> {
        let personal = std::env::var(DEV_URL_VAR).ok().or_else(|| self.env().get(DEV_URL_VAR).cloned());
        Ok(match personal.filter(|url| !url.trim().is_empty()) {
            Some(url) => {
                refuse_credentials(&url, DEV_URL_VAR)?;
                Some((url.trim().trim_end_matches('/').to_owned(), DEV_URL_VAR))
            }
            None => config.dev.url.as_ref().map(|url| (url.trim_end_matches('/').to_owned(), "[dev] url")),
        })
    }

    /// The servers a development build offers first on the phone: yours, from `LAIRPORT_DEV_URL`,
    /// then the team's, from `url` under `[dev]`.
    pub fn development_urls(&self, config: &Config) -> Result<Vec<String>> {
        let mut urls: Vec<String> = self.development_url(config)?.map(|(url, _)| url).into_iter().collect();
        if let Some(team) = config.dev.url.as_ref().map(|url| url.trim_end_matches('/').to_owned())
            && !urls.contains(&team)
        {
            urls.push(team);
        }
        Ok(urls)
    }

    /// Writes `file`, such as `.env`, or leaves it as it was.
    pub fn write(&self, file: &str, text: &str) -> Result<()> {
        write_atomic(&self.path(file), text).map_err(|error| cannot_change("write", file, &error))
    }

    /// Sets `server.url` in `lairport.toml`, keeping the rest of the file as it is. A bad address
    /// names its line, and leaves the file as it was.
    pub fn set_server_url(&self, url: &str) -> Result<()> {
        let mut document = self.document()?;
        document["server"]["url"] = toml_edit::value(url);
        let text = document.to_string();
        Config::parse(&text, self.config_file())?;
        self.write(self.config_file(), &text)
    }

    /// Sets a variable in `.env`, replacing its line or adding one, and creating the file if needed.
    pub fn set_env(&self, key: &str, value: &str) -> Result<()> {
        let text = match std::fs::read_to_string(self.path(".env")) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => {
                let fix = match error.kind() {
                    ErrorKind::InvalidData => "save it as UTF-8",
                    _ => "make it readable for your user",
                };
                return Err(miette!(
                    code = "project::cannot_read",
                    help = format!("{fix}, then run this command again, or add `{key}={value}` to it yourself"),
                    "cannot read .env: {error}"
                ));
            }
        };
        let line = format!("{key}={value}");
        let mut found = false;
        let mut lines: Vec<String> = text
            .lines()
            .map(|each| {
                if each.trim_start().strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('=')) {
                    found = true;
                    line.clone()
                } else {
                    each.to_owned()
                }
            })
            .collect();
        if !found {
            lines.push(line);
        }
        self.write(".env", &(lines.join("\n") + "\n"))
    }

    pub fn config_source(&self) -> Result<String> {
        let path = self.path(self.config_file());
        std::fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                miette!(
                    code = "project::no_lairport_toml",
                    help = "run `lairport init` to add the iOS, Android, and desktop apps to this project",
                    "{} has no {FILE_NAME}",
                    self.root.display()
                )
            } else {
                cannot_read(&path)(error)
            }
        })
    }

    /// `lairport.toml` to edit, with its comments and order. Broken TOML names its line. A bad value
    /// is no error, so `config set` can repair it.
    pub fn document(&self) -> Result<DocumentMut> {
        let source = self.config_source()?;
        source.parse().map_err(|error| match Config::parse(&source, self.config_file()) {
            Err(problem) => problem.into(),
            Ok(_) => miette!(
                code = "lairport_toml::syntax",
                help = "fix the line above, then run this command again",
                "invalid TOML syntax in {}: {error}",
                self.config_file()
            ),
        })
    }

    /// What Git has no commit of among `files`, relative to the root, so a command that replaces them
    /// would lose it. `None` without a Git repository, or before its first commit.
    pub fn uncommitted(&self, files: &[String]) -> Option<Uncommitted> {
        // Without a path, Git lists every file.
        if files.is_empty() {
            return Some(Uncommitted::default());
        }
        let listed = |args: &[&str]| -> Option<Vec<String>> {
            let mut command = std::process::Command::new("git");
            command.arg("--literal-pathspecs").args(args).arg("--").args(files).current_dir(&self.root);
            let out = command.output().ok().filter(|out| out.status.success())?;
            let text = String::from_utf8_lossy(&out.stdout);
            Some(text.split('\0').filter(|line| !line.is_empty()).map(str::to_owned).collect())
        };
        Some(Uncommitted {
            changed: listed(&["diff", "--name-only", "--relative", "-z", "HEAD"])?,
            // Without --exclude-standard, so it lists ignored files too: Git can't bring those back.
            untracked: listed(&["ls-files", "--others", "-z"])?,
        })
    }

    /// Whether the last Git commit has files of this app. A new app has none, also inside a larger
    /// repository.
    pub fn has_a_commit(&self) -> bool {
        let mut command = std::process::Command::new("git");
        command.args(["ls-tree", "--name-only", "HEAD"]).current_dir(&self.root);
        command.output().is_ok_and(|out| out.status.success() && !out.stdout.is_empty())
    }

    /// The variables in `.env`, or none when it does not exist.
    pub fn env(&self) -> HashMap<String, String> {
        dotenvy::from_path_iter(self.path(".env")).map(|vars| vars.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Whether the app has no encryption key, so every request fails until `key:generate` runs.
    pub fn app_key_missing(&self) -> bool {
        let set = |value: Option<&str>| value.is_some_and(|key| !key.trim().is_empty());
        !set(self.env().get("APP_KEY").map(String::as_str)) && !set(std::env::var("APP_KEY").ok().as_deref())
    }

    /// The names of the scripts in `package.json`.
    pub fn npm_scripts(&self) -> Vec<String> {
        self.npm_script_commands().into_iter().map(|(name, _)| name).collect()
    }

    /// The scripts in `package.json`, as name and command.
    pub fn npm_script_commands(&self) -> Vec<(String, String)> {
        std::fs::read_to_string(self.path("package.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|json| {
                let scripts = json.get("scripts")?.as_object()?;
                Some(
                    scripts
                        .iter()
                        .map(|(name, command)| (name.clone(), command.as_str().unwrap_or("").to_owned()))
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    /// Records that `dev` runs, for each of `platforms` (`ios`, `android`, `desktop`, or `web`),
    /// until the marker drops. Tauri's dev loop holds Cargo's build lock the whole time, so a
    /// `build` or a second `dev` alongside it would wait forever.
    pub fn mark_dev_running(&self, platforms: &[&str]) -> Result<DevMarker> {
        let dir = self.path(DEV_MARKER_DIR);
        std::fs::create_dir_all(&dir).map_err(cannot_write(&dir))?;
        let pid = std::process::id();
        let run = DevRun { boot: boot(), pid, started: started(pid), groups: Vec::new(), ports: Vec::new() };
        // Filled one by one, so an error drops the marker, which frees the platforms before it.
        let mut marker = DevMarker { run, held: Vec::new() };
        for platform in platforms {
            let (path, lock_path) = (self.dev_marker(platform), self.dev_lock(platform));
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&lock_path)
                .map_err(cannot_write(&lock_path))?;
            // Any other error is a file system without locks, where dev runs unguarded.
            if let Err(fs4::TryLockError::WouldBlock) = fs4::FileExt::try_lock(&lock) {
                let process = DevRun::read(&path).map(|run| format!(" (process {})", run.pid)).unwrap_or_default();
                return Err(miette!(
                    code = "dev::already_running",
                    help = "stop it with Ctrl+C in its terminal, then run dev again",
                    "lairport dev{process} is already running the app"
                ));
            }
            marker.run.write(&path).map_err(cannot_write(&path))?;
            marker.held.push((path, lock));
        }
        Ok(marker)
    }

    /// Removes the marker of a `dev` that no longer runs.
    pub fn clear_dev_marker(&self, platform: &str) {
        let _ = std::fs::remove_file(self.dev_marker(platform));
    }

    /// What the `dev` marked for `platform` is doing.
    pub fn dev_state(&self, platform: &str) -> DevState {
        let Some(run) = DevRun::read(&self.dev_marker(platform)) else { return DevState::Stopped };
        let locked = File::open(self.dev_lock(platform)).is_ok_and(|lock| {
            let taken = matches!(fs4::FileExt::try_lock_shared(&lock), Err(fs4::TryLockError::WouldBlock));
            let _ = fs4::FileExt::unlock(&lock);
            taken
        });
        if locked {
            return DevState::Running(run.pid);
        }
        if run.boot.is_none() || run.boot != boot() {
            return DevState::Stopped;
        }
        // `dev` was killed without stopping its processes, such as with `kill -9`.
        let groups: Vec<u32> = run.groups.iter().filter(|group| group.runs()).map(|group| group.id).collect();
        if groups.is_empty() { DevState::Stopped } else { DevState::Orphaned(groups) }
    }

    /// The process of the running `dev` for `platform` that serves on `port`.
    pub fn dev_serving(&self, platform: &str, port: u16) -> Option<u32> {
        let DevState::Running(pid) = self.dev_state(platform) else { return None };
        DevRun::read(&self.dev_marker(platform)).filter(|run| run.ports.contains(&port)).map(|_| pid)
    }

    fn dev_marker(&self, platform: &str) -> PathBuf {
        self.path(&format!("{DEV_MARKER_DIR}/lairport-dev-{platform}.pid"))
    }

    fn dev_lock(&self, platform: &str) -> PathBuf {
        self.path(&format!("{DEV_MARKER_DIR}/lairport-dev-{platform}.lock"))
    }

    /// The `Cargo.toml` in `dir`, relative to the root, such as `""` for the root's own.
    fn manifest(&self, dir: &str) -> Option<DocumentMut> {
        manifest_in(&self.root.join(dir))
    }

    /// The `[package] name` of the crate in `dir`, relative to the root.
    pub fn crate_name(&self, dir: &str) -> Option<String> {
        Some(self.manifest(dir)?.get("package")?.get("name")?.as_str()?.to_owned())
    }

    /// The crate that runs the Laravel server, relative to the root: `""` for the root itself, or
    /// in a virtual workspace the member that depends on `laravel-rust`, such as `app`.
    pub fn server_dir(&self) -> String {
        if self.manifest("").is_none_or(|root| root.get("package").is_some()) {
            return String::new();
        }
        self.workspace_member_dirs()
            .into_iter()
            .find(|member| self.manifest(member).is_some_and(|doc| depends_on_laravel(&doc)))
            .unwrap_or_default()
    }

    /// `path` inside the server's crate, such as `src/app.rs`, relative to the root.
    pub fn server_path(&self, path: &str) -> String {
        match self.server_dir().as_str() {
            "" => path.to_owned(),
            dir => format!("{dir}/{path}"),
        }
    }

    /// Cargo's arguments that run `command` of the server, such as `key:generate`, in the root. In a
    /// virtual workspace they name the server's crate, since Cargo can't choose between the members.
    pub fn server_command(&self, command: &[&str]) -> Vec<String> {
        let mut args = vec!["run".to_owned()];
        if !self.server_dir().is_empty() {
            args.extend(["--manifest-path".to_owned(), self.server_path("Cargo.toml")]);
        }
        args.push("--".to_owned());
        args.extend(command.iter().map(|&word| word.to_owned()));
        args
    }

    /// [`Self::server_command`] as a shell line, such as `cargo run -- key:generate`.
    pub fn server_line(&self, command: &str) -> String {
        let words: Vec<String> = self.server_command(&[command]).iter().map(|word| shell_quote(word)).collect();
        format!("cargo {}", words.join(" "))
    }

    /// The features the server turns on for `laravel-rust`, in its own `Cargo.toml` and in the
    /// workspace's `[workspace.dependencies]`.
    pub fn laravel_features(&self) -> Vec<String> {
        let features = |doc: Option<DocumentMut>, workspace: bool| -> Vec<String> {
            doc.and_then(|doc| {
                let dependencies =
                    if workspace { doc.get("workspace")?.get("dependencies")? } else { doc.get("dependencies")? };
                let features = dependencies.get("laravel-rust")?.get("features")?.as_array()?;
                Some(features.iter().filter_map(|feature| feature.as_str().map(str::to_owned)).collect())
            })
            .unwrap_or_default()
        };
        let mut all = features(self.manifest(&self.server_dir()), false);
        all.extend(features(self.manifest(""), true));
        if let Some((ws_manifest, _)) = self.enclosing_workspace() {
            let ws_doc = std::fs::read_to_string(ws_manifest).ok().and_then(|t| t.parse::<DocumentMut>().ok());
            all.extend(features(ws_doc, true));
        }
        all
    }

    /// The `laravel-rust` version the app builds with: the oldest in `Cargo.lock`, which is the
    /// app's own when lairport pulled in a second one, else the version `Cargo.toml` asks for.
    pub fn laravel_rust_version(&self) -> Option<String> {
        let locked = self.locked_laravel_rust().into_iter().min_by_key(|version| minor_version(version));
        locked.or_else(|| {
            let root = self.manifest("")?;
            let dep = root
                .get("dependencies")
                .and_then(|deps| deps.get("laravel-rust"))
                .or_else(|| root.get("workspace")?.get("dependencies")?.get("laravel-rust"))?;
            let requirement = dep.as_str().or_else(|| dep.get("version")?.as_str())?.to_owned();
            Some(requirement.trim_start_matches(['^', '=', '~', '>', ' ']).to_owned())
        })
    }

    /// Every `laravel-rust` version in `Cargo.lock`. Two mean the server builds two `laravel`
    /// crates and stops compiling.
    pub fn locked_laravel_rust(&self) -> Vec<String> {
        self.locked("laravel-rust").into_iter().map(|(version, _)| version).collect()
    }

    /// Whether `apps/native` has a Cargo workspace of its own, with its own `Cargo.lock`, rather
    /// than sharing the server's. Cargo also gives it one when the server's `exclude` lists it.
    pub fn native_workspace(&self) -> bool {
        let excluded =
            || self.workspace_excludes(NATIVE_DIR) && !self.workspace_members().iter().any(|dir| dir == NATIVE_DIR);
        self.manifest(NATIVE_DIR).is_some_and(|doc| doc.contains_key("workspace") || excluded())
    }

    /// The `Cargo.lock` the server builds with. An app inside a parent workspace shares the parent's.
    pub fn server_lock(&self) -> PathBuf {
        let own = self.path("Cargo.lock");
        match self.enclosing_workspace() {
            Some((manifest, _)) if !own.exists() => manifest.with_file_name("Cargo.lock"),
            _ => own,
        }
    }

    /// The `Cargo.lock` the native app builds with: the server's, unless it has its own workspace.
    pub fn native_lock(&self) -> PathBuf {
        if self.native_workspace() { self.native_dir().join("Cargo.lock") } else { self.server_lock() }
    }

    /// Every version of `crate_name` the server is locked to, and whether it comes from a registry
    /// rather than a folder or Git.
    pub fn locked(&self, crate_name: &str) -> Vec<(String, bool)> {
        locked_in(&self.server_lock(), crate_name)
    }

    /// The same for a crate of the native app, such as a plugin's.
    pub fn native_locked(&self, crate_name: &str) -> Vec<(String, bool)> {
        locked_in(&self.native_lock(), crate_name)
    }

    /// The crates of the native app that depend on `crate_name`.
    pub fn native_locked_with(&self, crate_name: &str) -> Vec<String> {
        let lock = std::fs::read_to_string(self.native_lock()).ok().and_then(|text| text.parse::<DocumentMut>().ok());
        let packages = lock.as_ref().and_then(|lock| lock.get("package")?.as_array_of_tables());
        let depends = |package: &&toml_edit::Table| {
            let crates = package.get("dependencies").and_then(|crates| crates.as_array());
            // Such as `tauri-plugin 2.8.1` when the app has two versions of it.
            let mut names = crates.into_iter().flatten().filter_map(|name| name.as_str()?.split(' ').next());
            names.any(|name| name == crate_name)
        };
        let users = packages.into_iter().flatten().filter(depends);
        users.filter_map(|package| Some(package.get("name")?.as_str()?.to_owned())).collect()
    }

    /// The app's `laravel-rust` version when it is older than the oldest Lairport works with.
    pub fn outdated_laravel_rust(&self) -> Option<String> {
        self.laravel_rust_version().filter(|version| minor_version(version).is_some_and(|v| v < LARAVEL_RUST.0))
    }

    /// The app's `laravel-rust` version when it is newer than the newest this release of Lairport
    /// was tested with, such as a release that came out after it.
    pub fn newer_laravel_rust(&self) -> Option<String> {
        self.laravel_rust_version().filter(|version| minor_version(version).is_some_and(|v| v > LARAVEL_RUST.1))
    }

    /// The directories of the workspace's members, with globs such as `crates/*` expanded.
    pub fn workspace_member_dirs(&self) -> Vec<String> {
        member_dirs(&self.root, self.workspace_members())
    }

    /// The members of `[workspace]` in the root `Cargo.toml`.
    pub fn workspace_members(&self) -> Vec<String> {
        self.workspace_paths("members")
    }

    /// Whether the workspace's `exclude` covers `dir`. Cargo then skips it when a glob in `members`
    /// matches it, but not when `members` names it.
    pub fn workspace_excludes(&self, dir: &str) -> bool {
        self.workspace_paths("exclude").iter().any(|excluded| Path::new(dir).starts_with(excluded))
    }

    /// The paths `[workspace]` lists under `key`: in the root `Cargo.toml`, or else those inside the
    /// app in the workspace around it.
    fn workspace_paths(&self, key: &str) -> Vec<String> {
        let local: Vec<String> = std::fs::read_to_string(self.path("Cargo.toml"))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|doc| {
                let paths = doc.get("workspace")?.get(key)?.as_array()?;
                Some(paths.iter().filter_map(|path| path.as_str().map(workspace_path)).collect())
            })
            .unwrap_or_default();
        if !local.is_empty() {
            return local;
        }
        let Some((ws_manifest, prefix)) = self.enclosing_workspace() else {
            return local;
        };
        let prefix = format!("{prefix}/");
        std::fs::read_to_string(ws_manifest)
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|doc| {
                let paths = doc.get("workspace")?.get(key)?.as_array()?;
                Some(
                    paths
                        .iter()
                        .filter_map(|path| path.as_str().map(workspace_path))
                        .filter_map(|path| path.strip_prefix(&prefix).map(str::to_owned))
                        .collect(),
                )
            })
            .unwrap_or_default()
    }

    /// If `self.root` sits inside a parent Cargo workspace (e.g. `examples/shop` inside `rust/`),
    /// returns `(workspace_Cargo_toml, relative_prefix_with_slashes)`.
    pub fn enclosing_workspace(&self) -> Option<(PathBuf, String)> {
        for dir in self.root.ancestors().skip(1) {
            let manifest = dir.join("Cargo.toml");
            let Ok(text) = std::fs::read_to_string(&manifest) else { continue };
            let Ok(doc) = text.parse::<DocumentMut>() else { continue };
            if doc.get("workspace").is_some() {
                let rel = self.root.strip_prefix(dir).ok()?;
                let prefix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                if !prefix.is_empty() {
                    return Some((manifest, prefix));
                }
            }
        }
        None
    }
}

/// `path` from a workspace's `members` or `exclude` without what Cargo ignores: `apps/native` for
/// `./apps/native/`.
pub fn workspace_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    if parts.is_empty() || path.starts_with('/') { path.to_owned() } else { parts.join("/") }
}

/// The `members` of the workspace in `root`, with globs such as `crates/*` and `modules/**/server`
/// expanded.
pub fn member_dirs(root: &Path, members: Vec<String>) -> Vec<String> {
    let mut dirs = Vec::new();
    for member in members {
        if !is_glob(&member) {
            dirs.push(member);
            continue;
        }
        let mut found = vec![String::new()];
        for part in member.split('/') {
            found = found.iter().flat_map(|dir| glob_part(root, dir, part)).collect();
        }
        found.retain(|dir| root.join(dir).join("Cargo.toml").is_file());
        found.sort();
        found.dedup();
        dirs.extend(found);
    }
    dirs
}

fn is_glob(path: &str) -> bool {
    path.contains(['*', '?', '['])
}

/// The folders in `dir`, a path from `root`, that one part of a glob matches.
fn glob_part(root: &Path, dir: &str, part: &str) -> Vec<String> {
    let inside = |name: &str| if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") };
    if !is_glob(part) {
        return vec![inside(part)];
    }
    let folders = std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten();
    let folders = folders.filter(|entry| entry.path().is_dir());
    if part == "**" {
        // This folder and every one below. A link could lead back up, so it isn't followed.
        let below = folders.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
        let below = below.flat_map(|entry| glob_part(root, &inside(&entry.file_name().to_string_lossy()), part));
        return std::iter::once(dir.to_owned()).chain(below).collect();
    }
    let mut glob = GitignoreBuilder::new("");
    let Some(glob) = glob.add_line(None, &format!("/{part}")).ok().and_then(|glob| glob.build().ok()) else {
        return Vec::new();
    };
    let names = folders.map(|entry| entry.file_name().to_string_lossy().into_owned());
    names.filter(|name| glob.matched(name, true).is_ignore()).map(|name| inside(&name)).collect()
}

/// Every version of `crate_name` in a `Cargo.lock`, and whether it comes from a registry.
fn locked_in(lock: &Path, crate_name: &str) -> Vec<(String, bool)> {
    std::fs::read_to_string(lock)
        .ok()
        .and_then(|text| text.parse::<DocumentMut>().ok())
        .and_then(|lock| {
            let packages = lock.get("package")?.as_array_of_tables()?;
            Some(
                packages
                    .iter()
                    .filter(|package| package.get("name").and_then(|name| name.as_str()) == Some(crate_name))
                    .filter_map(|package| {
                        let source = package.get("source").and_then(|source| source.as_str()).unwrap_or_default();
                        let registry = ["registry+", "sparse+"].iter().any(|kind| source.starts_with(kind));
                        Some((package.get("version")?.as_str()?.to_owned(), registry))
                    })
                    .collect(),
            )
        })
        .unwrap_or_default()
}

/// The oldest and newest `laravel-rust` minor versions this release was tested with.
/// `lairport-laravel` asks Cargo for the oldest and up, below 1.0, so a newer one builds too.
pub const LARAVEL_RUST: ((u64, u64), (u64, u64)) = ((0, 2), (0, 5));

/// The versions in [`LARAVEL_RUST`], as messages name them: "0.2, 0.3, 0.4 and 0.5".
pub fn laravel_rust_range() -> String {
    let ((major, oldest), (_, newest)) = LARAVEL_RUST;
    let mut versions: Vec<String> = (oldest..=newest).map(|minor| format!("{major}.{minor}")).collect();
    let last = versions.pop().unwrap_or_default();
    if versions.is_empty() { last } else { format!("{} and {last}", versions.join(", ")) }
}

/// How to move an app to the newest `laravel-rust` lairport works with.
pub fn laravel_rust_upgrade() -> String {
    let (major, minor) = LARAVEL_RUST.1;
    format!(
        "set `laravel-rust = \"{major}.{minor}\"` in Cargo.toml and run `cargo update -p laravel-rust`; Laravel Rust's upgrade guide lists the code changes: https://docs.rs/crate/laravel-rust/latest/source/docs/upgrade.md"
    )
}

/// The major and minor parts of a version such as `0.1.4` or `0.2`.
pub fn minor_version(version: &str) -> Option<(u64, u64)> {
    let mut parts = version.split(['.', ',', ' ']);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The `Cargo.toml` in `dir`, when there is one that parses.
fn manifest_in(dir: &Path) -> Option<DocumentMut> {
    std::fs::read_to_string(dir.join("Cargo.toml")).ok()?.parse().ok()
}

fn depends_on_laravel(doc: &DocumentMut) -> bool {
    let tables = [doc.get("dependencies"), doc.get("workspace").and_then(|workspace| workspace.get("dependencies"))];
    tables.into_iter().flatten().filter_map(|deps| deps.as_table_like()).any(|deps| {
        deps.iter().any(|(name, dep)| {
            name == "laravel-rust"
                || dep.as_table_like().and_then(|dep| dep.get("package")).and_then(|p| p.as_str())
                    == Some("laravel-rust")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lowest_version_of_a_requirement() {
        for (requirement, lowest) in [
            ("2", "2.0.0"),
            ("^0.12", "0.12.0"),
            ("=0.1.0-alpha.2", "0.1.0-alpha.2"),
            (">=0.2, <0.6", "0.2.0"),
            ("~1.4.2", "1.4.2"),
            ("*", "0.0.0"),
            ("<3", "0.0.0"),
        ] {
            assert_eq!(lowest_version(requirement), Some(Version::parse(lowest).unwrap()), "{requirement}");
        }
        for other in ["latest", "file:../core", "workspace:*", "$(cat apps/native/.lairport-version)", ""] {
            assert_eq!(lowest_version(other), None, "{other}");
        }
    }

    #[test]
    fn local_urls_are_the_ones_a_built_app_cannot_reach() {
        for url in [
            "https://localhost",
            "https://localhost:8443/",
            "https://LOCALHOST.",
            "https://acme.localhost",
            "http://127.0.0.1:8000",
            "http://127.1:8000",
            "https://192.168.1.20",
            "https://10.0.0.5:8000/app",
            "https://172.16.4.1",
            "https://169.254.1.1",
            "https://0.0.0.0",
            "https://[::1]:8000",
            "https://[::]",
            "https://[fc00::1]",
            "https://[fd12:3456:789a::1]:8443",
            "https://[fe80::1]",
            "https://[febf::1]",
            "https://[::ffff:192.168.1.20]",
            "https://[::ffff:127.0.0.1]:8000",
            "https://acme.local",
            "https://acme.test",
            "https://api.acme.internal:8443",
            "https://me@localhost",
            "localhost:8000",
            "",
        ] {
            assert!(local_url(url), "{url}");
        }
        for url in [
            "https://acme.com",
            "https://staging.acme.com:8443",
            "https://dev.acme.com/",
            "https://8.8.8.8",
            "https://172.32.0.1",
            "https://[2606:4700::1111]",
            "https://[fec0::1]",
            "https://[::ffff:8.8.8.8]",
            "https://localhost.acme.com",
            "https://test.acme.com",
            "https://acmelocal.com",
        ] {
            assert!(!local_url(url), "{url}");
        }
    }

    #[test]
    fn only_loopback_addresses_are_this_machine() {
        for url in ["http://localhost:8000", "http://api.localhost", "http://127.0.0.2", "http://[::1]:8000"] {
            assert!(on_this_machine(url), "{url}");
        }
        for url in ["https://192.168.1.20", "https://acme.test", "https://localhost@acme.com", "https://acme.com", ""] {
            assert!(!on_this_machine(url), "{url}");
        }
    }

    #[test]
    fn a_bad_server_url_leaves_lairport_toml_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "acme".into() };
        let source = "[app]\nid = \"com.acme.app\"\nname = \"Acme\"\n\n[server]\nurl = \"https://acme.com\"\n";
        std::fs::write(project.path(FILE_NAME), source).unwrap();

        assert!(project.set_server_url("acme.com").is_err());
        assert_eq!(project.config_source().unwrap(), source);
        project.set_server_url("https://acme.dev").unwrap();
        assert_eq!(project.config_source().unwrap(), source.replace("acme.com\"", "acme.dev\""));
    }

    /// A project whose `dev android` was killed, and the live process group it left.
    #[cfg(unix)]
    fn killed_dev() -> (tempfile::TempDir, Project, std::process::Child) {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "acme".into() };
        let mut command = std::process::Command::new("sleep");
        std::os::unix::process::CommandExt::process_group(command.arg("300"), 0);
        let child = command.spawn().unwrap();
        let marker = project.mark_dev_running(&["android"]).unwrap();
        marker.record(&[child.id()]);
        let path = project.dev_marker("android");
        let left = std::fs::read(&path).unwrap();
        drop(marker);
        std::fs::write(path, left).unwrap();
        (dir, project, child)
    }

    #[cfg(unix)]
    fn change_marker(project: &Project, change: impl FnOnce(&mut DevRun)) {
        let path = project.dev_marker("android");
        let mut run = DevRun::read(&path).unwrap();
        change(&mut run);
        run.write(&path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_marker_from_another_boot_is_ignored() {
        let (_dir, project, mut child) = killed_dev();
        let state = project.dev_state("android");
        change_marker(&project, |run| run.boot = Some("another".into()));
        let other_boot = project.dev_state("android");
        // Bare process IDs, as Lairport 0.13 wrote them.
        std::fs::write(project.dev_marker("android"), format!("{} {}", std::process::id(), child.id())).unwrap();
        let old_format = project.dev_state("android");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(state, DevState::Orphaned(vec![child.id()]));
        assert_eq!(other_boot, DevState::Stopped);
        assert_eq!(old_format, DevState::Stopped);
    }

    #[cfg(unix)]
    #[test]
    fn a_reused_process_id_is_not_an_orphan() {
        let (_dir, project, mut child) = killed_dev();
        change_marker(&project, |run| run.groups[0].started = Some("earlier".into()));
        let state = project.dev_state("android");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(state, DevState::Stopped);
    }

    #[test]
    fn dev_removes_only_its_own_marker() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "acme".into() };
        let path = project.dev_marker("android");

        let marker = project.mark_dev_running(&["android"]).unwrap();
        assert_eq!(project.dev_state("android"), DevState::Running(std::process::id()));
        assert_eq!(project.dev_state("ios"), DevState::Stopped);
        assert!(project.mark_dev_running(&["android"]).is_err());
        assert!(project.mark_dev_running(&["ios"]).is_ok(), "the lock is for one platform");
        assert!(project.mark_dev_running(&["ios", "android"]).is_err());
        assert_eq!(project.dev_state("ios"), DevState::Stopped, "a dev that can't have both keeps neither");
        assert!(!project.dev_marker("ios").exists());
        drop(marker);
        assert!(!path.exists());

        let marker = project.mark_dev_running(&["android"]).unwrap();
        let other = DevRun { pid: marker.run.pid + 1, ..marker.run.clone() };
        other.write(&path).unwrap();
        drop(marker);
        assert_eq!(DevRun::read(&path), Some(other));
    }

    #[test]
    fn dev_for_several_platforms_marks_each() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project { root: dir.path().to_path_buf(), package_name: "acme".into() };
        let mut marker = project.mark_dev_running(&["android", "desktop"]).unwrap();
        assert_eq!(project.dev_serving("android", 8000), None);
        marker.serve(vec![8000]);
        marker.record(&[std::process::id()]);
        for platform in ["android", "desktop"] {
            assert_eq!(project.dev_state(platform), DevState::Running(std::process::id()));
            let groups = DevRun::read(&project.dev_marker(platform)).unwrap().groups;
            assert_eq!(groups.len(), 1, "{platform} names the process groups");
            assert_eq!(project.dev_serving(platform, 8000), Some(std::process::id()));
            assert_eq!(project.dev_serving(platform, 5173), None);
        }
        drop(marker);
        for platform in ["android", "desktop"] {
            assert_eq!(project.dev_state(platform), DevState::Stopped);
            assert!(!project.dev_marker(platform).exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_treats_permissions_and_links_as_a_plain_write_does() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let mode = |name: &str| std::fs::metadata(dir.path().join(name)).unwrap().permissions().mode() & 0o777;

        std::fs::write(dir.path().join("plain"), "").unwrap();
        write_atomic(&dir.path().join("new"), "new").unwrap();
        assert_eq!(mode("new"), mode("plain"));

        // A link to a file that is not there yet makes the file.
        symlink("target", dir.path().join("link")).unwrap();
        write_atomic(&dir.path().join("link"), "linked").unwrap();
        assert!(dir.path().join("link").is_symlink());
        assert_eq!(std::fs::read(dir.path().join("target")).unwrap(), b"linked");

        let locked = dir.path().join("locked");
        std::fs::write(&locked, "old").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).unwrap();
        // Root may write any file.
        if OpenOptions::new().write(true).open(&locked).is_err() {
            assert_eq!(write_atomic(&locked, "new").unwrap_err().kind(), ErrorKind::PermissionDenied);
            assert_eq!(std::fs::read(&locked).unwrap(), b"old");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 5, "no temporary file is left");
    }

    #[test]
    fn lairport_laravel_takes_the_oldest_supported_laravel_rust_and_all_below_1_0() {
        let manifest: DocumentMut =
            include_str!("../../laravel/Cargo.toml").parse().expect("crates/laravel/Cargo.toml parses");
        let requirement = manifest["dependencies"]["laravel"]["version"].as_str().unwrap();
        let (major, minor) = LARAVEL_RUST.0;
        assert_eq!(requirement, format!(">={major}.{minor}, <1"));
    }

    #[test]
    fn the_guides_name_the_tested_laravel_rust_versions() {
        let guides = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs-site/src/content/docs");
        // Neither the published crate nor the public repository has the guides.
        if !guides.exists() {
            return;
        }
        for guide in ["requirements.mdx", "upgrading.mdx"] {
            let text = std::fs::read_to_string(guides.join(guide)).unwrap();
            assert!(text.contains(&laravel_rust_range()), "{guide} doesn't name {}", laravel_rust_range());
        }
    }
}
