//! `lairport doctor`: checks that this machine can build and run the app, and says how to
//! fix each problem.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use lairport_config::{Config, ConfigError, NativeScreens, Presentation, Rule};
use miette::{Result, miette};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::ResponseExt;

use crate::commands::build;
use crate::commands::credentials::profile_flag;
use crate::commands::submit::{MEDIA_DECLARATION, MEDIA_DECLARATION_FIX};
use crate::commands::sync;
use crate::commands::upgrade::{self, Skew};
use crate::project::{ANDROID_SCREENS, IOS_SCREENS, PRODUCTION, Project, SHARED_DIR, cli_version, local_url};
use crate::source::without_comments;
use crate::tauri::{self, CORE_PACKAGE, PackageManager, Probe, Source};
use crate::{BuildNumber, DoctorArgs, Platform, macos, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    /// The group the check belongs to, such as `Project`, `Rust`, `iOS`.
    pub group: &'static str,
    pub name: String,
    pub status: Status,
    /// What was found, such as a version or the problem.
    pub detail: String,
    /// The shell command that fixes a failed check, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// Whether `fix` is the developer's to run, so `--fix` never does.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
    /// What to do when there is no command, such as a download link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Check {
    fn new(group: &'static str, name: impl Into<String>, status: Status, detail: impl Into<String>) -> Self {
        Self { group, name: name.into(), status, detail: detail.into(), fix: None, manual: false, hint: None }
    }
    fn ok(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Ok, detail)
    }
    fn fail(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Fail, detail)
    }
    fn warn(group: &'static str, name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(group, name, Status::Warn, detail)
    }
    fn fix(mut self, command: impl Into<String>) -> Self {
        self.fix = Some(command.into());
        self
    }
    /// A fix that decides something for the developer, such as one that accepts a license or
    /// creates a key.
    fn manual_fix(mut self, command: impl Into<String>) -> Self {
        self.manual = true;
        self.fix(command)
    }
    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// The first line of `program args` when it exits successfully.
fn version(program: &str, args: &[&str]) -> Option<String> {
    output(program, args)?.lines().find(|line| !line.trim().is_empty()).map(|line| line.trim().to_owned())
}

/// What `program args` prints when it exits successfully.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = if output.stdout.is_empty() { output.stderr } else { output.stdout };
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn project_checks(cwd: &Path) -> Vec<Check> {
    const G: &str = "Project";
    let project = match Project::find(cwd) {
        Ok(project) => project,
        Err(error) => {
            return vec![
                Check::fail(G, "Laravel Rust project", error.to_string())
                    .hint("run doctor inside a Laravel Rust app, or create one with `laravel new my-app --rust`"),
            ];
        }
    };
    let mut checks = vec![Check::ok(G, "Laravel Rust project", project.root.display().to_string())];
    let locked = project.locked_laravel_rust();
    match project.laravel_rust_version() {
        Some(version) if project.outdated_laravel_rust().is_some() => checks.push(
            Check::fail(
                G,
                "laravel-rust",
                format!("{version}; lairport works with {}", crate::project::laravel_rust_range()),
            )
            .hint(crate::project::laravel_rust_upgrade()),
        ),
        Some(_) if locked.len() > 1 => checks.push(
            Check::fail(
                G,
                "laravel-rust",
                format!("{} in Cargo.lock, so the server won't compile", locked.join(" and ")),
            )
            .fix("cargo update -p lairport-laravel"),
        ),
        // The app's lairport-laravel already accepts it, or Cargo.lock would hold two versions, so
        // only this CLI is behind.
        Some(version) if project.newer_laravel_rust().is_some() => checks.push(
            Check::warn(
                G,
                "laravel-rust",
                format!(
                    "{version}, newer than this lairport was tested with ({})",
                    crate::project::laravel_rust_range()
                ),
            )
            .fix("cargo install lairport"),
        ),
        Some(version) => checks.push(Check::ok(G, "laravel-rust", version)),
        None => {}
    }

    let config_file = project.config_file();
    match project.check() {
        Ok(_) => checks.push(Check::ok(G, config_file, "valid")),
        Err(error) if project.config_source().is_err() => {
            checks.push(Check::fail(G, config_file, error.to_string()).manual_fix("lairport init"));
            return checks;
        }
        Err(error) => {
            let keys: Vec<String> = error
                .downcast_ref::<ConfigError>()
                .map(|error| error.issues().iter().map(|issue| issue.path()).filter(|path| !path.is_empty()).collect())
                .unwrap_or_default();
            let detail = if keys.is_empty() { error.to_string() } else { format!("{error}: {}", keys.join(", ")) };
            checks.push(
                Check::fail(G, config_file, detail)
                    .hint("run `lairport config check` to see each problem on its line, and how to fix it"),
            );
        }
    }
    if let Some(warning) = upgrade::warning(&project) {
        checks.push(Check::warn(G, "lairport-laravel", warning).fix("lairport upgrade"));
    }

    checks.push(workspace_check(&project));
    let (plugins, lairport): (Vec<Skew>, Vec<Skew>) =
        upgrade::version_skew(&project).into_iter().partition(Skew::is_plugin);
    checks.push(versions_check(&project, "Lairport versions", &lairport));

    if let Ok(config) = project.config()
        && project.native_dir().join("Cargo.toml").exists()
    {
        checks.push(versions_check(&project, "Plugin versions", &plugins));
        let plan = sync::plan(&project, &config, None);
        for missing in plan.iter().flat_map(|plan| &plan.unpatched) {
            let check = Check::warn(G, "Android project", format!("{missing}, so Android builds stop"));
            checks.push(check.hint(sync::remake_android(&project)));
        }
        match plan {
            Ok(plan) if plan.is_empty() => {
                checks.push(Check::ok(G, "Native files", format!("up to date with {config_file}")))
            }
            Ok(plan) => {
                let names = plan.files(&project);
                let detail = match names.as_slice() {
                    [one] => format!("{one} is out of date"),
                    many => format!("{} are out of date", many.join(", ")),
                };
                checks.push(Check::warn(G, "Native files", detail).fix("lairport sync"));
            }
            Err(error) => {
                let check = Check::fail(G, "Native files", error.to_string());
                checks.push(match error.help() {
                    Some(help) => check.hint(help.to_string()),
                    None => check,
                });
            }
        }
        if let Err(error) = sync::with_android_variables(&project, &config) {
            let fix = error.help().map(|help| help.to_string()).unwrap_or_default();
            checks.push(Check::warn(G, "Android variables", error.to_string()).hint(fix));
        }
    }

    let scripts = project.npm_scripts();
    let missing: Vec<&str> =
        ["dev:server", "dev:queue", "dev:vite"].into_iter().filter(|s| !scripts.iter().any(|x| x == s)).collect();
    if missing.is_empty() {
        checks.push(Check::ok(G, "package.json scripts", "dev:server, dev:queue, dev:vite"));
    } else {
        checks.push(
            Check::warn(G, "package.json scripts", format!("missing {}", missing.join(", ")))
                .hint("`lairport dev` runs these scripts (or pass `--no-server` if your app is already running)"),
        );
    }
    let key_generate = project.server_line(crate::project::KEY_GENERATE);
    if !project.path(".env").exists() {
        let copy = if cfg!(windows) { "copy .env.example .env" } else { "cp .env.example .env" };
        let check = Check::fail(G, "APP_KEY", ".env is missing");
        checks.push(match project.path(".env.example").exists() {
            true => check.fix(format!("{copy} && {key_generate}")),
            false => check.hint(format!("create .env with your app's settings, then run `{key_generate}`")),
        });
    } else if project.app_key_missing() {
        checks.push(Check::fail(G, "APP_KEY", "empty, so every page fails with a 500 error").fix(key_generate));
    } else {
        checks.push(Check::ok(G, "APP_KEY", "set"));
    }
    checks.extend(vite_check(&project));
    let manager = PackageManager::detect(&project.root);
    if !tauri::js_roots(&project.root).any(|dir| dir.join("node_modules").exists()) {
        checks.push(Check::warn(G, "node_modules", "not installed").fix(manager.install()));
    }
    checks.push(tauri_check(&project, manager));
    if let Some(check) = build_dir_check(&project) {
        checks.push(check);
    }
    if let Ok(config) = project.config() {
        checks.extend(native_screens_checks(&project, &config));
        checks.extend(server_build_check(&project, &config));
        checks.extend(paid_plugins_check(&project, &config));
        checks.extend(community_plugins_check(&project, &config));
        checks.extend(offline_requests_check(&project, &config));
        checks.extend(tailwind_check(&project, &config));
        checks.extend(dev_url_check(&project, &config));
        checks.extend(cloud_settings_check(&project, &config));
    }
    checks
}

/// Whether parts of the app are at the versions this CLI goes with. Only a warning: with another
/// minor version, `sync --check` fails.
fn versions_check(project: &Project, name: &str, skews: &[Skew]) -> Check {
    const G: &str = "Project";
    if skews.is_empty() {
        return Check::ok(G, name, format!("up to date with Lairport {}", cli_version()));
    }
    let differences: Vec<String> = skews.iter().map(Skew::sentence).collect();
    Check::warn(G, name, differences.join("; ")).fix(upgrade::skew_fix(project, skews))
}

/// Whether Cargo builds `apps/native` and `crates/shared`: the native app as a member of the
/// server's workspace, or in one of its own.
fn workspace_check(project: &Project) -> Check {
    const G: &str = "Project";
    const NAME: &str = "Cargo workspace";
    let native_dir = project.native_dir_name();
    if !project.native_dir().join("Cargo.toml").exists() {
        // Not `init --force`, which would also replace lairport.toml and crates/shared.
        return Check::fail(G, NAME, format!("{native_dir}/Cargo.toml is missing")).hint(format!(
            "restore {native_dir} from version control, or move {} aside, run `lairport init`, and move it back",
            project.config_file()
        ));
    }
    let members = project.workspace_member_dirs();
    let is_member = |dir: &str| members.iter().any(|member| member == dir);
    let own = project.native_workspace();
    // Cargo refuses a member that is a workspace itself. `exclude` wins only over a glob.
    let named = project.workspace_members().iter().any(|member| member == native_dir);
    if own && is_member(native_dir) && (named || !project.workspace_excludes(native_dir)) {
        return Check::fail(G, NAME, format!("{native_dir} has its own workspace and is a member of the server's"))
            .hint(match named {
                true => format!("move {native_dir} from `members` to `exclude` under [workspace] in Cargo.toml"),
                false => format!("add {native_dir} to `[workspace] exclude` in Cargo.toml"),
            });
    }
    let wanted = if own { vec![SHARED_DIR] } else { vec![native_dir, SHARED_DIR] };
    let missing: Vec<&str> = wanted.into_iter().filter(|dir| !is_member(dir)).collect();
    if !missing.is_empty() {
        return Check::fail(G, NAME, format!("[workspace] members lacks {}", missing.join(" and ")))
            .hint(format!("add {} to `[workspace] members` in Cargo.toml", missing.join(", ")));
    }
    Check::ok(
        G,
        NAME,
        match own {
            true => format!("{native_dir} has its own, and {SHARED_DIR} is a member of the server's"),
            false => format!("{native_dir} and {SHARED_DIR} are members"),
        },
    )
}

/// Whether Vite, which `lairport dev` serves to the whole network, keeps the server's files to
/// itself. `None` without a Vite config.
fn vite_check(project: &Project) -> Option<Check> {
    const G: &str = "Project";
    const NAME: &str = "Vite file access";
    let (file, text) = sync::vite_config(project)?;
    if sync::vite_denies_rust(&text) {
        return Some(Check::ok(G, NAME, format!("{file} denies Rust files")));
    }
    let check = Check::warn(
        G,
        NAME,
        format!("{file} doesn't deny *.rs, so `lairport dev` can serve project files to your network"),
    );
    Some(match sync::deny_project_files_in_vite(&text) {
        Some(_) => check.fix("lairport sync"),
        None => {
            let globs = sync::VITE_DENY.map(|glob| format!("'{glob}'")).join(", ");
            check.hint(format!("set `fs: {{ deny: [{globs}] }}` under `server` in {file}"))
        }
    })
}

/// The page of an Inertia component, `resources/js/pages/<component>` with one of these.
const PAGE_EXTENSIONS: [&str; 6] = ["tsx", "jsx", "vue", "svelte", "ts", "js"];

/// Whether the native rules, the screens of each phone, and the web pages agree. A part that is
/// missing breaks nothing, since the web page opens, so nobody would notice. Empty for an app
/// without native rules and screens.
fn native_screens_checks(project: &Project, config: &Config) -> Vec<Check> {
    const G: &str = "Project";
    const NAME: &str = "Native screens";
    let warn = |detail: String| Check::warn(G, NAME, detail);
    let (skipped, rules): (Vec<&Rule>, Vec<&Rule>) =
        config.rules.iter().filter(|rule| rule.presentation == Some(Presentation::Native)).partition(|rule| {
            rule.minimum_version.as_deref().is_some_and(|minimum| is_older(&config.app.version, minimum))
        });
    let read = |file: &str| std::fs::read_to_string(project.native_dir().join(file)).unwrap_or_default();
    let ios = registered_screens(&read(IOS_SCREENS), ":");
    let android = registered_screens(&read(ANDROID_SCREENS), "to");
    let screens: BTreeSet<&String> = ios.union(&android).collect();
    if rules.is_empty() && skipped.is_empty() && screens.is_empty() {
        return Vec::new();
    }

    let mut checks = Vec::new();
    let phones = project.native_screens();
    if !rules.is_empty() || !screens.is_empty() {
        for (_, file) in [(phones.ios, IOS_SCREENS), (phones.android, ANDROID_SCREENS)].iter().filter(|(has, _)| !has) {
            let file = format!("{}/{file}", project.native_dir_name());
            let detail = match rules.is_empty() {
                true => format!("the other phone has screens, but {file} is missing"),
                false => format!("{} opens pages natively, but {file} is missing", project.config_file()),
            };
            checks.push(warn(detail).fix("lairport install native-screens"));
        }
    }
    // A rule for a later version has its own warning below.
    if rules.is_empty() && skipped.is_empty() {
        let file = project.config_file();
        checks.push(warn(format!("{file} has no native rule, so every page opens as a web page")).hint(format!(
            "add a rule with `presentation = \"native\"` under [[rules]] in {file} for the pages that have a screen"
        )));
    }
    // A phone without the file has the warning above, not one for each screen.
    if phones.ios && phones.android {
        for (here, there, on, off) in [(&ios, &android, "iOS", "Android"), (&android, &ios, "Android", "iOS")] {
            checks.extend(here.difference(there).map(|name| {
                warn(format!("{name} has a screen on {on} but not on {off}, where it opens as a web page"))
                    .hint(format!("register {name} in both {IOS_SCREENS} and {ANDROID_SCREENS}"))
            }));
        }
    }
    let pages = project.path("resources/js/pages");
    // Without the folder, the app keeps its pages somewhere else.
    if pages.is_dir() {
        let has_page = |name: &str| PAGE_EXTENSIONS.iter().any(|end| pages.join(format!("{name}.{end}")).is_file());
        checks.extend(screens.iter().filter(|name| !has_page(name)).map(|name| {
            warn(format!("{name} has a screen but no page in resources/js/pages, which browsers and older apps need"))
                .hint(format!(
                    "add the page, or register the screen under the component's new name if you renamed {name}"
                ))
        }));
    }
    let versions: BTreeSet<&str> = skipped.iter().filter_map(|rule| rule.minimum_version.as_deref()).collect();
    checks.extend(versions.into_iter().map(|minimum| {
        warn(format!(
            "a native rule asks for version {minimum}, but app.version is {}, so this app skips it",
            config.app.version
        ))
        .hint(format!("set `app.version` to {minimum} in the release that has the screens"))
    }));
    let inertia = ["@inertiajs/react", "@inertiajs/vue3", "@inertiajs/svelte"]
        .into_iter()
        .find_map(|package| upgrade::asked_version(project, package));
    if let Some(version) = inertia.filter(|version| version.major < 3) {
        checks.push(
            warn(format!("native screens need Inertia 3, and package.json has {}.x", version.major))
                .hint("upgrade with https://inertiajs.com/docs/v3/getting-started/upgrade-guide"),
        );
    }
    if let Some(version) = installed_core(project).filter(|version| (version.major, version.minor) < (0, 14)) {
        let detail = format!("native screens need {CORE_PACKAGE} 0.14 or newer, and node_modules has {version}");
        let asks_for_older = upgrade::asked_version(project, CORE_PACKAGE).is_none_or(|asked| asked <= version);
        checks.push(warn(detail).fix(match asks_for_older {
            true => "lairport upgrade".to_owned(),
            false => PackageManager::detect(&project.root).install(),
        }));
    }
    if checks.is_empty() {
        checks.push(Check::ok(
            G,
            NAME,
            match screens.len() {
                0 => "none registered yet, so every page opens as a web page".to_owned(),
                1 => "1 screen, on iOS and Android".to_owned(),
                count => format!("{count} screens, each on iOS and Android"),
            },
        ));
    }
    checks
}

/// Whether the app at `version` skips a rule with this `minimum_version`. Only the three numbers
/// count, so a `1.2.0-beta` has reached `1.2.0`.
fn is_older(version: &str, minimum: &str) -> bool {
    let numbers = |text: &str| Version::parse(text).map(|version| (version.major, version.minor, version.patch));
    matches!((numbers(version), numbers(minimum)), (Ok(version), Ok(minimum)) if version < minimum)
}

/// The Inertia components in `Screens.swift`, as `"Receipts/Show": screen(`, or in `Screens.kt`, as
/// `"Receipts/Show" to screen<`. `separator` is what stands between the two.
fn registered_screens(text: &str, separator: &str) -> BTreeSet<String> {
    let code = without_comments(text, b"\"");
    let parts: Vec<&str> = code.split('"').collect();
    let is_screen = |after: &str| {
        let screen =
            after.trim_start().strip_prefix(separator).and_then(|rest| rest.trim_start().strip_prefix("screen"));
        screen.is_some_and(|rest| rest.trim_start().starts_with(['(', '<']))
    };
    parts.windows(2).filter(|pair| is_screen(pair[1])).map(|pair| pair[0].to_owned()).collect()
}

/// The version of `@lairport/core` in the nearest `node_modules` that has it.
pub fn installed_core(project: &Project) -> Option<Version> {
    let package = tauri::js_roots(&project.root).find_map(|dir| {
        std::fs::read_to_string(dir.join("node_modules").join(CORE_PACKAGE).join("package.json")).ok()
    })?;
    let package: Value = serde_json::from_str(&package).ok()?;
    Version::parse(package["version"].as_str()?).ok()
}

/// Whether the server builds without Lairport's registry, which needs a token. Cargo reads the
/// registry of every crate in `Cargo.lock`, so a paid plugin there stops a server build that has
/// no token. `None` without a paid plugin, unless `Cargo.lock` is out of date.
fn server_build_check(project: &Project, config: &Config) -> Option<Check> {
    const G: &str = "Project";
    const NAME: &str = "Server build";
    if let Some(lock) = crate::split::stale_lock(project) {
        let detail = format!(
            "`cargo build --locked` fails, because {} lists crates that only the native app uses",
            crate::ui::relative(&lock, &project.root)
        );
        return Some(Check::warn(G, NAME, detail).fix("lairport sync"));
    }
    let paid: Vec<&str> = config
        .enabled_plugins()
        .into_iter()
        .filter(|plugin| plugin.registry.is_some())
        .map(|plugin| plugin.crate_name)
        .collect();
    if paid.is_empty() {
        return None;
    }
    let own = project.native_workspace();
    // A plugin that isn't locked yet joins the server's Cargo.lock with the next build, unless the
    // native app has its own. One from a folder needs no registry.
    let needs_registry = |name: &&&str| match project.locked(name).as_slice() {
        [] => !own,
        locked => locked.iter().any(|(_, registry)| *registry),
    };
    let named: Vec<&str> = paid.iter().filter(needs_registry).copied().collect();
    if named.is_empty() {
        return Some(Check::ok(G, NAME, "needs no token for the Lairport registry"));
    }
    if let Some(folder) = crate::paid::vendored(&project.root)
        && named.iter().all(|name| project.root.join(&folder).join(name).is_dir())
    {
        return Some(Check::ok(G, NAME, format!("takes the paid plugins from {folder}, so it needs no token")));
    }
    let check =
        Check::warn(G, NAME, format!("needs a token for the Lairport registry, because of {}", named.join(", ")));
    if own {
        return Some(
            check.hint("run `cargo check` in the app's root, which takes them out of Cargo.lock, and commit it"),
        );
    }
    if crate::split::due(project, config) {
        return Some(check.fix("lairport sync"));
    }
    Some(
        check.hint(format!(
            "where `lairport` isn't installed, such as on Laravel Cloud, {}",
            crate::paid::server_token()
        )),
    )
}

/// Whether Cargo can download the app's paid plugins on this machine. `None` when none comes from
/// the registry. The cloud says whether it accepts Cargo's token, and which plan the sign-in is on.
/// The two tokens end separately.
fn paid_plugins_check(project: &Project, config: &Config) -> Option<Check> {
    const G: &str = "Project";
    const NAME: &str = "Paid plugins";
    let keys = crate::paid::from_registry(project, config);
    if keys.is_empty() {
        return None;
    }
    let names = keys.join(", ");
    let cargo = crate::paid::require_cargo_token();
    let downloads = cargo.is_ok();
    let error = match cargo.and_then(|()| crate::paid::require_plan(&keys)) {
        Ok(()) => return Some(Check::ok(G, NAME, format!("your plan includes {names}"))),
        Err(error) => error,
    };
    let help = error.help().map(|help| help.to_string());
    let code = error.code().map(|code| code.to_string()).unwrap_or_default();
    Some(match code.as_str() {
        // Your plan is free. The registry still serves the versions from before a plan ended.
        _ if crate::paid::is_not_in_plan(&error) => {
            Check::warn(G, NAME, format!("your account's Free plan doesn't include {names}"))
                .hint(format!(
                    "choose the Starter plan at {}; if you had a plan, Cargo still downloads the versions published before it ended",
                    crate::cloud::Cloud::connect().map(|cloud| cloud.usage_url()).unwrap_or_default()
                ))
        }
        // The `registry` scope reads the registry and nothing else, so the plan stays unknown.
        "cloud::token_scope" => {
            Check::ok(G, NAME, format!("LAIRPORT_CLOUD_TOKEN only downloads paid plugins: {names}"))
        }
        "cloud::not_signed_in" if downloads => Check::warn(
            G,
            NAME,
            format!("Cargo can download, but your plan for {names} couldn't be checked: {error}"),
        )
        .manual_fix("lairport login"),
        "cloud::not_signed_in" => {
            let check = Check::fail(G, NAME, format!("Cargo can't download {names}: {error}"));
            // LAIRPORT_CLOUD_TOKEN wins over a sign-in, so a new one wouldn't be used.
            match std::env::var("LAIRPORT_CLOUD_TOKEN").is_ok_and(|token| !token.is_empty()) {
                true => check.hint("set LAIRPORT_CLOUD_TOKEN to a new API token from your dashboard, or unset it and run `lairport login`"),
                false => check.manual_fix("lairport login"),
            }
        }
        _ => {
            let check = Check::warn(G, NAME, format!("your plan for {names} couldn't be checked: {error}"));
            check.hint(help.unwrap_or_else(|| "run `lairport doctor` again in a minute".to_owned()))
        }
    })
}

/// Whether each custom plugin's crate stays the same until the developer changes it. A plugin in a
/// folder is the app's own. `None` without a crate from somewhere else.
fn community_plugins_check(project: &Project, config: &Config) -> Option<Check> {
    const G: &str = "Project";
    const NAME: &str = "Community plugins";
    let plugins: Vec<_> = config
        .plugins
        .custom
        .iter()
        .filter(|(_, plugin)| plugin.path.is_none())
        .filter_map(|(name, plugin)| Some((name, plugin, plugin.package(name)?)))
        .collect();
    if plugins.is_empty() {
        return None;
    }
    let (mut unpinned, mut fixes) = (Vec::new(), Vec::new());
    for (name, plugin, package) in plugins {
        if plugin.rev.is_some() || plugin.version.as_deref().is_some_and(is_exact) {
            continue;
        }
        let table = format!("[plugins.custom.{name}]");
        match (&plugin.tag, &plugin.version) {
            (Some(tag), _) => {
                unpinned.push(format!("{package} uses the tag {tag}, which its author can move"));
                fixes.push(format!("replace `tag` with the commit, as `rev`, under {table}"));
            }
            (None, version) => {
                let version = version.as_deref().unwrap_or("*");
                unpinned.push(format!("{package} {version} also takes releases you haven't tested"));
                fixes.push(match project.native_locked(&package).as_slice() {
                    [(locked, _)] => format!("set `version = \"={locked}\"` under {table}"),
                    _ => format!("set `version` to an exact one, such as `\"=1.0.0\"`, under {table}"),
                });
            }
        }
    }
    if unpinned.is_empty() {
        return Some(Check::ok(G, NAME, "each has an exact version or a commit"));
    }
    let hint = format!("{} in {}, then run `lairport sync`", fixes.join("; "), project.config_file());
    Some(Check::warn(G, NAME, unpinned.join("; ")).hint(hint))
}

/// Whether a Cargo version requirement allows one version only. `=1.0` allows each `1.0` release.
fn is_exact(requirement: &str) -> bool {
    semver::VersionReq::parse(requirement).is_ok_and(|requirement| {
        requirement.comparators.iter().any(|each| each.op == semver::Op::Exact && each.patch.is_some())
    })
}

/// The first iOS with every CSS feature that Tailwind CSS 4 uses.
const TAILWIND_IOS: (u32, u32) = (16, 4);

/// Whether the oldest iPhones the app runs on can show Tailwind CSS 4. `None` when they can, and
/// for an app without it.
fn tailwind_check(project: &Project, config: &Config) -> Option<Check> {
    upgrade::asked_version(project, "tailwindcss").filter(|version| version.major >= 4)?;
    let minimum = &config.ios.minimum_version;
    let (major, minor) = minimum.split_once('.').unwrap_or((minimum, "0"));
    if (major.parse().ok()?, minor.parse().ok()?) >= TAILWIND_IOS {
        return None;
    }
    let (major, minor) = TAILWIND_IOS;
    Some(
        Check::warn(
            "Project",
            "iOS minimum version",
            format!("the app runs on iOS {minimum}, but Tailwind CSS 4 needs iOS {major}.{minor}, so its pages can look broken"),
        )
        .hint(format!(
            "set `minimum_version = \"{major}.{minor}\"` under [ios] in {}. Older iPhones then keep the version they have",
            project.config_file()
        )),
    )
}

/// Whether the server runs a request that the phone sends again only once. `None` without
/// `offline`.
fn offline_requests_check(project: &Project, config: &Config) -> Option<Check> {
    const G: &str = "Project";
    const NAME: &str = "Offline requests";
    if !config.enabled_plugins().iter().any(|plugin| plugin.key == "offline") {
        return None;
    }
    let source = project.path(&project.server_path("src"));
    let mut files =
        ignore::WalkBuilder::new(source).require_git(false).build().flatten().map(|entry| entry.into_path());
    let found = files.any(|path| {
        path.extension().is_some_and(|extension| extension == "rs")
            && std::fs::read_to_string(&path).is_ok_and(|text| uses_idempotent(&text))
    });
    if found {
        return Some(Check::ok(G, NAME, "`lairport::idempotent` runs each one once"));
    }
    Some(
        Check::warn(
            G,
            NAME,
            "`lairport::idempotent` isn't in src/, so a request that the phone sends again runs twice",
        )
        .hint(format!(
            "add `middleware.web(|web| {{ web.append(lairport::idempotent); }})` to {}",
            project.server_path("src/app.rs")
        )),
    )
}

/// Whether Rust source names the `idempotent` middleware, by its path or in a `use` list.
fn uses_idempotent(text: &str) -> bool {
    let code = crate::source::without_comments(text, b"\"");
    code.contains("lairport::idempotent")
        || code.split("lairport::{").skip(1).any(|list| {
            let list = list.split(';').next().unwrap_or_default();
            list.split(|character: char| !character.is_alphanumeric() && character != '_')
                .any(|word| word == "idempotent")
        })
}

/// `[dev] url` is shared with the team through the file; a developer's own tunnel belongs in
/// `.env` as `LAIRPORT_DEV_URL`, which is theirs alone.
fn dev_url_check(project: &Project, config: &Config) -> Option<Check> {
    let shared = config.dev.url.as_deref()?.trim_end_matches('/');
    let var = crate::project::DEV_URL_VAR;
    let own = std::env::var(var).ok().or_else(|| project.env().get(var).cloned())?;
    (own.trim().trim_end_matches('/') == shared).then(|| {
        Check::warn(
            "Project",
            "[dev] url",
            format!("{shared} is your own {var}, which everyone who clones the app shares"),
        )
        .hint(format!("remove `url` under [dev] in {} and keep it in .env only", project.config_file()))
    })
}

/// Where lairport.toml's [cloud] and profiles differ from what Lairport Cloud builds with. Only
/// when the app has [cloud] and you are signed in; an unreachable cloud skips it.
fn cloud_settings_check(project: &Project, config: &Config) -> Option<Check> {
    config.cloud.as_ref()?;
    let cloud = crate::cloud::Cloud::connect().ok()?;
    let settings = cloud.call("GET", &format!("/v1/projects/{}/settings", config.app.id), None).ok()?;
    let file = project.config_file();
    let differences: Vec<String> = settings["differences"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|each| {
            let name = each["name"].as_str().unwrap_or_default().replace('/', " ");
            let where_ = match (each["in_file"].is_null(), each["in_cloud"].is_null()) {
                (true, _) => "only in Lairport Cloud".to_owned(),
                (_, true) => format!("only in {file}"),
                _ => format!("set differently in {file} and in Lairport Cloud"),
            };
            format!("the {} {name} is {where_}", each["kind"].as_str().unwrap_or_default())
        })
        .collect();
    let removals = settings["removals"].as_array().map_or(0, Vec::len);
    let pull = settings["pull_request"]["url"].as_str().map(str::to_owned);
    if differences.is_empty() && removals == 0 {
        return Some(Check::ok("Project", "Lairport Cloud settings", format!("match {file}")));
    }
    let mut detail = differences.join("; ");
    if removals > 0 {
        let removed = format!("{removals} removed from {file} and waiting for a confirm in the dashboard");
        detail = if detail.is_empty() { removed } else { format!("{detail}; {removed}") };
    }
    let check = Check::warn("Project", "Lairport Cloud settings", detail);
    Some(match pull {
        Some(url) => check.hint(format!("merge {url} to bring the dashboard's changes into {file}")),
        None => check.hint(format!("see them at {}", cloud.app_url(&config.app.id, "/settings"))),
    })
}

/// Above this, the native build folder gets a warning that says it can be emptied.
const BUILD_DIR_WARN_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// The size of `target/mobile-build`, where Tauri builds each app apart from Laravel Rust's
/// shared build folder. Nothing else cleans it up, so doctor says how big it is.
fn build_dir_check(project: &Project) -> Option<Check> {
    const G: &str = "Project";
    let dir = project.path(tauri::BUILD_DIR);
    if !dir.is_dir() {
        return None;
    }
    let bytes = dir_size(&dir);
    let size = format!("{:.1} GB", bytes as f64 / 1e9);
    // A hint, not a fix: `--fix` never deletes anything.
    let check = if bytes > BUILD_DIR_WARN_BYTES {
        Check::warn(G, "Native build folder", format!("{size} in {}", tauri::BUILD_DIR)).hint(format!(
            "delete {} to free the space; the next native build recompiles from scratch, which takes a few minutes",
            tauri::BUILD_DIR
        ))
    } else {
        Check::ok(G, "Native build folder", format!("{size} in {}", tauri::BUILD_DIR))
    };
    Some(check)
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// The Tauri CLI belongs in `package.json`, so `npm install` brings the same version to every
/// machine and CI. A global `cargo tauri` still works, with a warning to pin it in the project.
fn tauri_check(project: &Project, manager: PackageManager) -> Check {
    const G: &str = "Project";
    const NAME: &str = "Tauri CLI";
    let probe = tauri::probe(project);
    if let Probe::Version(text) = &probe
        && let Some(cli) = tauri::cli_version(text)
    {
        if cli.0 != 2 {
            return Check::fail(G, NAME, format!("{text}; Tauri v2 is required")).fix(manager.add_dev());
        }
        let locked =
            project.native_locked("tauri").into_iter().filter_map(|(version, _)| Version::parse(&version).ok());
        if let Some(newest) = locked.max().filter(|version| cli < (version.major, version.minor)) {
            return Check::warn(G, NAME, format!("{text}, older than the app's tauri {newest}")).fix(manager.add_dev());
        }
    }
    match (tauri::source(project), probe) {
        (_, Probe::Failed(detail)) => {
            Check::fail(G, NAME, format!("installed, but `tauri --version` failed: {detail}"))
                .hint("run it yourself to see the full output, then run doctor again")
        }
        (Source::Package, Probe::Version(v)) => Check::ok(G, NAME, format!("{v} ({})", tauri::PACKAGE)),
        (Source::Package, Probe::Missing) => {
            Check::fail(G, NAME, format!("{} is in package.json but not installed", tauri::PACKAGE))
                .fix(manager.install())
        }
        (Source::Cargo, Probe::Version(v)) => {
            Check::warn(G, NAME, format!("{v} from cargo install, not in package.json")).fix(manager.add_dev()).hint(
                format!(
                    "with {} in package.json, teammates and CI get the same version from `{}`",
                    tauri::PACKAGE,
                    manager.install()
                ),
            )
        }
        (Source::Cargo, Probe::Missing) => Check::fail(G, NAME, "not installed").fix(manager.add_dev()),
    }
}

/// Where rustup puts rustc and cargo: `$CARGO_HOME/bin`, else `~/.cargo/bin`.
fn cargo_bin() -> std::path::PathBuf {
    std::env::var_os("CARGO_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home().join(".cargo")).join("bin")
}

/// The oldest Rust that `laravel-rust` compiles with. The native app needs less.
const RUST_MINIMUM: (u64, u64) = (1, 99);

/// Whether `rustc`, the first line of `rustc --version`, is new enough for the app. `None` when the
/// line has no version.
fn rust_version_check(rustc: &str) -> Option<Check> {
    const G: &str = "Rust";
    const NAME: &str = "Rust version";
    let found = Version::parse(rustc.split_whitespace().nth(1)?).ok()?;
    let (major, minor) = RUST_MINIMUM;
    if (found.major, found.minor) >= RUST_MINIMUM {
        return Some(Check::ok(G, NAME, format!("{found}; your app needs {major}.{minor} or newer")));
    }
    Some(Check::fail(G, NAME, format!("{found}, but your app needs Rust {major}.{minor} or newer")).hint(
        "run `rustup update`. If the app has a rust-toolchain.toml that names an older version, raise its `channel`",
    ))
}

fn rust_checks(platform: Option<Platform>) -> Vec<Check> {
    const G: &str = "Rust";
    let mut checks = Vec::new();
    match version("rustc", &["--version"]) {
        Some(v) => {
            let new_enough = rust_version_check(&v);
            checks.push(Check::ok(G, "rustc", v));
            checks.extend(new_enough);
        }
        // rustup installs into ~/.cargo/bin and only shells that source ~/.cargo/env find it.
        None if cargo_bin().join(format!("rustc{}", std::env::consts::EXE_SUFFIX)).exists() => {
            let dir = cargo_bin().display().to_string();
            checks.push(Check::fail(G, "rustc", format!("installed in {dir}, which is not on PATH")).hint(format!(
                "run `. \"$HOME/.cargo/env\"`, and add that line to your shell profile so new terminals find {dir}"
            )));
            return checks;
        }
        None => {
            checks.push(Check::fail(G, "rustc", "not found").hint("install Rust from https://rustup.rs"));
            return checks;
        }
    }
    // Targets added with rustup only exist in rustup's toolchains. A system rustc earlier on
    // PATH, such as a distribution's rust package, has no standard library for phones, and
    // builds fail with "can't find crate for `std`".
    if let (Some(sysroot), Some(_)) = (version("rustc", &["--print", "sysroot"]), version("rustup", &["--version"])) {
        let rustup_home =
            std::env::var_os("RUSTUP_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home().join(".rustup"));
        let from_rustup = Path::new(&sysroot).starts_with(rustup_home.join("toolchains"));
        if !from_rustup {
            let cargo_bin = cargo_bin().display().to_string();
            checks.push(
                Check::fail(G, "rustc", format!("{sysroot} is not a rustup toolchain, so it has no phone targets"))
                    .hint(format!(
                        "put {cargo_bin} before other directories on PATH, or uninstall the system Rust package"
                    )),
            );
        }
    }

    let installed = version("rustup", &["target", "list", "--installed"]).map(|_| {
        Command::new("rustup")
            .args(["target", "list", "--installed"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect::<Vec<_>>())
            .unwrap_or_default()
    });
    let wanted: Vec<(&str, &[&str])> = [
        (Platform::Ios, &["aarch64-apple-ios", "aarch64-apple-ios-sim"][..]),
        (
            Platform::Android,
            &["aarch64-linux-android", "armv7-linux-androideabi", "i686-linux-android", "x86_64-linux-android"][..],
        ),
    ]
    .into_iter()
    .filter(|(p, _)| platform.is_none_or(|want| want == *p) && (*p != Platform::Ios || cfg!(target_os = "macos")))
    .map(|(p, targets)| (p.name(), targets))
    .collect();
    for (name, targets) in wanted {
        let label = format!("{name} targets");
        match &installed {
            None => checks.push(
                Check::warn(G, label, "rustup not found; cannot check targets")
                    .hint("install Rust with https://rustup.rs"),
            ),
            Some(installed) => {
                let missing: Vec<&str> =
                    targets.iter().copied().filter(|t| !installed.iter().any(|i| i == t)).collect();
                if missing.is_empty() {
                    checks.push(Check::ok(G, label, targets.join(", ")));
                } else {
                    checks.push(
                        Check::fail(G, label, format!("missing {}", missing.join(", ")))
                            .fix(format!("rustup target add {}", missing.join(" "))),
                    );
                }
            }
        }
    }
    checks
}

/// The oldest Node that Laravel Rust supports.
const NODE_MINIMUM: (u32, u32) = (22, 18);

fn node_checks() -> Vec<Check> {
    const G: &str = "Node";
    match version("node", &["--version"]) {
        Some(v) => {
            let mut parts = v.trim_start_matches('v').split('.').map(|part| part.parse::<u32>().unwrap_or(0));
            let found = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
            if found >= NODE_MINIMUM {
                vec![Check::ok(G, "node", v)]
            } else {
                vec![
                    Check::fail(G, "node", format!("{v}; Laravel Rust needs Node 22.18 or newer"))
                        .hint("install Node 22 or 24 from https://nodejs.org"),
                ]
            }
        }
        None => vec![Check::fail(G, "node", "not found").hint("install Node 22 or 24 from https://nodejs.org")],
    }
}

/// Whether the shell completes lairport's commands and device names. Never a problem, so always
/// ok, with the line to add when it isn't set up.
fn completion_check() -> Option<Check> {
    use crate::commands::completions::{Shell, install_line};
    let shell = match std::env::var("SHELL").ok()?.rsplit('/').next()? {
        "bash" => Shell::Bash,
        "zsh" => Shell::Zsh,
        "fish" => Shell::Fish,
        _ => return None,
    };
    let (file, fix) = install_line(shell);
    let path = std::env::home_dir()?.join(file);
    let set_up = match shell {
        Shell::Fish => path.is_file(),
        _ => std::fs::read_to_string(&path).is_ok_and(|text| text.contains("lairport completions")),
    };
    Some(Check::ok(
        "Shell",
        "Completions",
        if set_up { format!("on, in ~/{file}") } else { format!("off; {fix} to complete commands and devices") },
    ))
}

fn ios_checks() -> Vec<Check> {
    const G: &str = "iOS";
    if !cfg!(target_os = "macos") {
        return vec![Check::warn(G, "Xcode", "iOS builds need a Mac").hint(
            "use `lairport dev` to preview on a phone from this machine; native iOS builds need macOS with Xcode",
        )];
    }
    let mut checks = Vec::new();
    match version("xcodebuild", &["-version"]) {
        Some(v) => {
            let major: u32 = v.trim_start_matches("Xcode ").split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
            checks.push(Check::ok(G, "Xcode", v));
            if major >= 27 {
                checks.push(llvm_tools_check());
            }
        }
        None => checks.push(
            Check::fail(G, "Xcode", "not installed or not selected")
                .hint("install Xcode from the App Store, then run `sudo xcode-select -s /Applications/Xcode.app`"),
        ),
    }
    match version("xcrun", &["simctl", "help"]) {
        Some(_) => checks.push(Check::ok(G, "Simulator", "simctl available")),
        None => checks.push(Check::fail(G, "Simulator", "simctl not found").fix("xcode-select --install")),
    }
    match version("pod", &["--version"]) {
        Some(v) => checks.push(Check::ok(G, "CocoaPods", v)),
        None => checks.push(Check::fail(G, "CocoaPods", "not installed").fix("brew install cocoapods")),
    }
    checks
}

/// Xcode 27 needs rustup's llvm-tools to link the app's Swift plugins; see
/// [`crate::native::needs_llvm_tools`]. `dev ios` and `build ios` add it themselves.
fn llvm_tools_check() -> Check {
    const G: &str = "iOS";
    if !crate::native::needs_llvm_tools() {
        Check::ok(G, "llvm-tools", "installed")
    } else {
        Check::fail(G, "llvm-tools", "missing; Xcode 27 cannot link the app's Swift plugins without it")
            .fix("rustup component add llvm-tools")
    }
}

/// The oldest Java that the Android Gradle plugin runs on.
const JAVA_MINIMUM: u32 = 17;

/// The JDK Gradle will use: `JAVA_HOME`, which it never looks past, else the `java` on `PATH`.
fn java_check() -> Check {
    const G: &str = "Android";
    const NAME: &str = "JDK";
    let java = crate::android::java();
    if let Some(home) = crate::android::java_home()
        && !java.starts_with(&home)
    {
        return Check::fail(G, NAME, format!("JAVA_HOME is {}, which has no bin/java", home.display())).hint(
            format!("set JAVA_HOME to JDK {JAVA_MINIMUM} or newer, such as the one bundled with Android Studio, or unset it to use the `java` on PATH"),
        );
    }
    let install = format!(
        "install JDK {JAVA_MINIMUM} or newer, such as the one bundled with Android Studio, and set JAVA_HOME to it"
    );
    let Some(text) = output(&java.display().to_string(), &["-version"]) else {
        let detail = match crate::android::java_home() {
            Some(_) => format!("`{} -version` failed", java.display()),
            None => "not found".to_owned(),
        };
        return Check::fail(G, NAME, detail).hint(install);
    };
    // JAVA_TOOL_OPTIONS makes Java print a line of its own first.
    let line = text.lines().find(|line| line.contains(" version ")).or(text.lines().next()).unwrap_or_default().trim();
    match java_major(line) {
        Some(major) if major < JAVA_MINIMUM => {
            let path = on_path(&java).unwrap_or(java);
            Check::fail(
                G,
                NAME,
                format!("{line} in {}; Android builds need Java {JAVA_MINIMUM} or newer", path.display()),
            )
            .hint(install)
        }
        _ => Check::ok(G, NAME, line),
    }
}

/// The major version in the first line of `java -version`: 17 for `17.0.12`, and 8 for
/// `1.8.0_402`, as Java named its versions before 9.
fn java_major(line: &str) -> Option<u32> {
    let version = line.split('"').nth(1).unwrap_or(line);
    let mut parts = version.split(|c: char| !c.is_ascii_digit()).map(|part| part.parse::<u32>().ok());
    match parts.next()?? {
        1 => parts.next()?,
        major => Some(major),
    }
}

/// Where `PATH` finds `program`.
fn on_path(program: &Path) -> Option<PathBuf> {
    let file = format!("{}{}", program.display(), std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(&file)).find(|path| path.is_file())
}

fn android_checks() -> Vec<Check> {
    const G: &str = "Android";
    let mut checks = vec![java_check()];
    let sdk = crate::android::sdk();
    match &sdk {
        Some(sdk) if sdk.from_env => checks.push(Check::ok(G, "Android SDK", sdk.path.display().to_string())),
        Some(sdk) => checks.push(Check::ok(
            G,
            "Android SDK",
            format!("{} (found at Android Studio's default location)", sdk.path.display()),
        )),
        None => {
            let default = crate::android::default_sdk().map_or("~/Android/Sdk".into(), |p| p.display().to_string());
            checks.push(Check::fail(G, "Android SDK", "not found").hint(format!(
                "install Android Studio, or without it, unzip the command-line tools from https://developer.android.com/studio#command-line-tools-only into {default}/cmdline-tools/latest, then run `sdkmanager --licenses` and `sdkmanager {SDK_PACKAGES}`; or set ANDROID_HOME to an SDK you have"
            )))
        }
    }
    let sdk_path = sdk.as_ref().map(|sdk| sdk.path.as_path());
    if let Some(sdk) = sdk_path {
        checks.extend(sdk_package_checks(sdk));
    }
    match crate::android::ndk(sdk_path) {
        Some(path) => checks.push(Check::ok(G, "Android NDK", path.display().to_string())),
        None if std::env::var_os("NDK_HOME").is_some() => checks.push(
            Check::fail(G, "Android NDK", "NDK_HOME does not point to a directory")
                .hint("point NDK_HOME at an installed NDK, or unset it to use the newest NDK in the SDK"),
        ),
        None => {
            let check = Check::fail(G, "Android NDK", "not installed in the SDK");
            checks.push(match sdk_path {
                Some(sdk) if crate::android::sdkmanager(sdk).exists() => {
                    check.fix(crate::android::install_ndk_command(sdk))
                }
                _ => check.hint("install it in Android Studio's SDK Manager (SDK Tools, then NDK)"),
            });
        }
    }
    let adb = crate::android::adb(sdk_path);
    match version(&adb.display().to_string(), &["version"]) {
        Some(v) => checks.push(Check::ok(G, "adb", format!("{v} ({})", adb.display()))),
        None => checks.push(
            Check::warn(G, "adb", "not found")
                .hint("install the SDK's platform tools to launch on emulators and devices"),
        ),
    }
    // Without KVM the emulator can't start, so doctor never offers to download one.
    let no_kvm = cfg!(target_os = "linux") && !Path::new("/dev/kvm").exists();
    if let Some(avds) = crate::android::avds().filter(|avds| !(no_kvm && avds.count == 0 && avds.hidden.is_none())) {
        let plural = |n: usize| if n == 1 { "1 emulator".to_owned() } else { format!("{n} emulators") };
        match avds.hidden {
            Some((xdg, n)) if avds.count == 0 => checks.push(
                Check::warn(G, "Emulators", format!("{} in {}, where the emulator does not look", plural(n), xdg.display()))
                    .hint(format!(
                        "add `export ANDROID_AVD_HOME={}` to your shell profile; avdmanager put them there because XDG_CONFIG_HOME is set",
                        xdg.display()
                    )),
            ),
            _ if avds.count > 0 => checks.push(Check::ok(G, "Emulators", format!("{} ({})", plural(avds.count), avds.dir.display()))),
            _ => checks.push(match sdk_path {
                Some(sdk) if crate::commands::emulator::newest_image(sdk).is_none() => Check::warn(
                    G,
                    "Emulators",
                    "none, and no system image to create one from",
                )
                .fix(crate::commands::emulator::install_image_command(sdk))
                .hint("then run `lairport emulator create`; a phone with USB debugging on needs neither"),
                _ => Check::warn(G, "Emulators", "none").fix("lairport emulator create").hint(
                    "or connect a phone with USB debugging on; `lairport dev android --device emulator` starts it",
                ),
            }),
        }
    }
    if no_kvm && crate::android::avds().is_none_or(|avds| avds.count == 0 && avds.hidden.is_none()) {
        checks
            .push(Check::warn(G, "Emulators", "none, and this machine has no KVM, so the emulator can't run here").hint(
            "connect a phone with USB debugging on, or build on Lairport Cloud with `lairport build android --cloud`",
        ));
    }
    checks
}

/// The SDK packages a build needs, as `sdkmanager` names them. Gradle can download the platform
/// and build tools itself, but only once the licenses are accepted.
const SDK_PACKAGES: &str = "\"platform-tools\" \"platforms;android-36\" \"build-tools;36.0.0\"";

fn sdk_package_checks(sdk: &Path) -> Vec<Check> {
    const G: &str = "Android";
    let sdkmanager = crate::android::sdkmanager(sdk);
    let manager = sdkmanager.exists().then(|| format!("\"{}\"", sdkmanager.display()));
    let mut checks = Vec::new();
    checks.push(if sdk.join("licenses/android-sdk-license").is_file() {
        Check::ok(G, "SDK licenses", "accepted")
    } else {
        let check = Check::fail(G, "SDK licenses", "not accepted, so Gradle can't download what the build needs");
        match &manager {
            Some(manager) => check.manual_fix(format!("{manager} --licenses")).hint("read each license and accept it"),
            None => check.hint("accept them in Android Studio's SDK Manager, or install the command-line tools and run `sdkmanager --licenses`"),
        }
    });
    let installed =
        |folder: &str| std::fs::read_dir(sdk.join(folder)).is_ok_and(|mut entries| entries.next().is_some());
    let missing: Vec<&str> = [("platforms", "platform"), ("build-tools", "build tools")]
        .into_iter()
        .filter(|(folder, _)| !installed(folder))
        .map(|(_, name)| name)
        .collect();
    if missing.is_empty() {
        checks.push(Check::ok(G, "SDK packages", "a platform and build tools"));
    } else {
        let check = Check::warn(G, "SDK packages", format!("no {} installed", missing.join(" or ")));
        checks.push(match &manager {
            Some(manager) => check.fix(format!("{manager} {SDK_PACKAGES}")),
            None => check.hint("install them in Android Studio's SDK Manager, under SDK Platforms and SDK Tools"),
        });
    }
    checks
}

pub fn checks(cwd: &Path, platform: Option<Platform>, release: bool, profile: Option<&str>) -> Vec<Check> {
    let mut checks = project_checks(cwd);
    checks.extend(rust_checks(platform));
    checks.extend(node_checks());
    checks.extend(completion_check());
    if platform.is_none_or(|p| p == Platform::Ios) {
        checks.extend(ios_checks());
    }
    if platform.is_none_or(|p| p == Platform::Android) {
        checks.extend(android_checks());
    }
    if platform.is_none_or(|p| p == Platform::Desktop) {
        checks.extend(desktop_checks(platform == Some(Platform::Desktop)));
    }
    if release
        && let Ok(project) = Project::find(cwd)
        && let Ok(config) = project.config_with(profile)
    {
        // A cloud build needs none of this machine's toolchain, so with --release only the
        // release checks fail; the rest stay as warnings for building here.
        const RELEASE_NEEDS: [&str; 4] = ["Laravel Rust project", "laravel-rust", "Cargo workspace", "Native files"];
        for check in checks
            .iter_mut()
            .filter(|check| check.status == Status::Fail && !RELEASE_NEEDS.contains(&check.name.as_str()))
        {
            check.status = Status::Warn;
            check.detail = format!("{} (needed only to build on this machine)", check.detail);
        }
        checks.extend(release_checks(&project, &config, platform, profile));
    }
    checks
}

/// Whether Android opens `[deep_links] hosts` links in the app: each host's live assetlinks.json
/// must list the keys Google Play signs the app with, which Lairport Cloud reads after its first
/// send, and the keys in `android_fingerprints`. Who serves the file doesn't matter, so a host that
/// lists every key passes even when `android_fingerprints` lacks Play's. Nothing without hosts.
pub(crate) fn app_link_checks(config: &Config) -> Vec<Check> {
    const G: &str = "Release";
    let file = lairport_config::FILE_NAME;
    if config.deep_links.hosts.is_empty() {
        return Vec::new();
    }
    let mut checks = Vec::new();
    let mut wanted: Vec<String> = config.deep_links.android_fingerprints.iter().map(|key| key.to_uppercase()).collect();
    // Play's keys: its app signing key, and after a rotation the key phones see now.
    let play: Vec<String> = crate::cloud::Cloud::connect()
        .ok()
        .and_then(|cloud| cloud.call("GET", "/v1/projects", None).ok())
        .and_then(|apps| {
            let app = apps.as_array()?.iter().find(|app| app["app_id"] == config.app.id.as_str())?.clone();
            app["play_signing_sha256"]
                .as_str()
                .map(|keys| keys.split(',').map(|key| key.trim().to_uppercase()).collect())
        })
        .unwrap_or_default();
    for key in &play {
        if !wanted.contains(key) {
            wanted.push(key.clone());
        }
    }
    if wanted.is_empty() {
        checks.push(
            Check::warn(G, "Android app links", "[deep_links] has hosts but no android_fingerprints, so their links open in the browser")
                .hint(format!(
                    "add Google Play's app signing key to android_fingerprints under [deep_links] in {file}. It's on Lairport Cloud's Signing page after the first send, or in Play Console under Test and release, App integrity"
                )),
        );
        return checks;
    }
    for host in &config.deep_links.hosts {
        checks.push(asset_links_check(config, &wanted, &play, host, &format!("https://{host}")));
    }
    checks
}

/// Whether the assetlinks.json at `origin`, which is `host`'s, lists the `wanted` keys. `play` are
/// the ones Google Play signs with.
fn asset_links_check(config: &Config, wanted: &[String], play: &[String], host: &str, origin: &str) -> Check {
    const G: &str = "Release";
    let file = lairport_config::FILE_NAME;
    let url = format!("{origin}/.well-known/assetlinks.json");
    let links = live_json(&url);
    // The keys that no statement for the app gives `relation`.
    let lacking = |relation: &str| -> Vec<&str> {
        let relation = format!("delegate_permission/common.{relation}");
        let listed: Vec<String> = links
            .iter()
            .flat_map(|links| {
                fingerprints_where(links, |statement| {
                    statement["target"]["package_name"] == config.app.id.as_str()
                        && statement["relation"].as_array().is_some_and(|all| all.iter().any(|each| *each == relation))
                })
            })
            .collect();
        wanted.iter().filter(|key| !listed.contains(key)).map(String::as_str).collect()
    };
    let missing = lacking("handle_all_urls");
    let mut served = config.clone();
    served.deep_links.android_fingerprints = wanted.to_vec();
    let paste = served.asset_links().unwrap_or_default();
    // lairport-laravel serves android_fingerprints, so a missing Play key goes there.
    let unset: Vec<String> = missing
        .iter()
        .filter(|key| {
            play.iter().any(|each| each == *key)
                && !config.deep_links.android_fingerprints.iter().any(|each| each.eq_ignore_ascii_case(key))
        })
        .map(|key| format!("\"{key}\""))
        .collect();
    let fix = match unset.as_slice() {
        [] => format!("serve this at {url}: {paste}"),
        keys => format!(
            "add {} to android_fingerprints under [deep_links] in {file} and deploy, so lairport-laravel serves it, or serve this at {url}: {paste}",
            keys.join(", ")
        ),
    };
    let name = format!("{host} assetlinks.json");
    if links.is_none() {
        return Check::fail(G, name, format!("{url} can't be read")).hint(fix);
    }
    if !missing.is_empty() {
        return Check::fail(G, name, format!("doesn't list {}", missing.join(", "))).hint(fix);
    }
    let no_passkeys = if config.deep_links.credentials { lacking("get_login_creds") } else { Vec::new() };
    if !no_passkeys.is_empty() {
        return Check::warn(
            G,
            name,
            format!(
                "links open the app, but its passkeys won't work: get_login_creds is missing for {}",
                no_passkeys.join(", ")
            ),
        )
        .hint(format!("{fix}. Without passkeys, set `credentials = false` under [deep_links] in {file} instead"));
    }
    Check::ok(G, name, format!("lists {} key(s) for {}", wanted.len(), config.app.id))
}

/// The key fingerprints, in capitals, of the statements in an assetlinks.json that `matches`.
fn fingerprints_where(links: &Value, matches: impl Fn(&Value) -> bool) -> Vec<String> {
    let statements = links.as_array().into_iter().flatten().filter(|statement| matches(statement));
    let keys = statements.filter_map(|statement| statement["target"]["sha256_cert_fingerprints"].as_array()).flatten();
    keys.filter_map(|key| key.as_str().map(str::to_uppercase)).collect()
}

/// Whether iOS opens the links of `host`, whose address is `origin`, in the app that `team` signs:
/// its live apple-app-site-association must list the app.
fn apple_link_check(config: &Config, team: &str, host: &str, origin: &str) -> Check {
    const G: &str = "Release";
    let app_id = format!("{team}.{}", config.app.id);
    let url = format!("{origin}/.well-known/apple-app-site-association");
    let mut served = config.clone();
    served.ios.team_id = Some(team.to_owned());
    let paste = served.apple_app_site_association().unwrap_or_default();
    let file = lairport_config::FILE_NAME;
    let deploy = match &config.ios.team_id {
        Some(_) => format!("deploy {file} with your server"),
        None => format!("set `team_id = \"{team}\"` under [ios] in {file} and deploy it with your server"),
    };
    let fix = format!("{deploy}, so lairport-laravel serves the file, or serve this at {url}: {paste}");
    let name = format!("{host} apple-app-site-association");
    // Apple doesn't follow a redirect to this file.
    let response = live_agent().get(&url).config().max_redirects(0).build().call();
    if response.as_ref().is_ok_and(|response| response.status().is_redirection()) {
        return Check::fail(G, name, format!("{url} redirects, which Apple doesn't follow")).hint(fix);
    }
    let Some(association) = response.ok().and_then(json_body) else {
        return Check::fail(G, name, format!("{url} can't be read")).hint(fix);
    };
    let details = association["applinks"]["details"].as_array().into_iter().flatten();
    // `appID` is the older spelling, for one app.
    let mut listed = details
        .flat_map(|detail| detail["appIDs"].as_array().into_iter().flatten().chain(std::iter::once(&detail["appID"])));
    match listed.any(|each| *each == app_id) {
        true => Check::ok(G, name, format!("lists {app_id}")),
        false => Check::fail(G, name, format!("doesn't list {app_id}")).hint(fix),
    }
}

/// Asks a live server, which has 10 seconds for the whole answer.
fn live_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .build()
        .into()
}

/// The JSON that `url` answers with, or `None` when it can't be read.
fn live_json(url: &str) -> Option<Value> {
    json_body(live_agent().get(url).call().ok()?)
}

fn json_body(mut response: ureq::http::Response<ureq::Body>) -> Option<Value> {
    response.status().is_success().then(|| response.body_mut().read_json().ok()).flatten()
}

/// What the server at `server.url` answers now, before a store build relies on it.
fn live_server_checks(project: &Project, config: &Config, routes: Option<&[Route]>) -> Vec<Check> {
    let page = format!("{}{}", config.server.url.trim_end_matches('/'), config.server.start_path);
    match live_agent().get(&page).call() {
        Ok(response) => {
            let mut checks = live_page_checks(project, config, &page, &response);
            checks.push(released_paths_check(project, config, routes));
            checks
        }
        Err(error) => vec![
            Check::warn("Release", "Live server", format!("{page} can't be read: {error}"))
                .hint("deploy your server before you send the app to a store, since the app opens this page"),
        ],
    }
}

/// Whether `page`, the first one the app opens, answers from an address the app trusts and limits
/// its scripts.
fn live_page_checks(
    project: &Project,
    config: &Config,
    page: &str,
    response: &ureq::http::Response<ureq::Body>,
) -> Vec<Check> {
    const G: &str = "Release";
    const NAME: &str = "Live server";
    let host = |url: &str| crate::project::host(url).map(|(host, _)| host).unwrap_or_default();
    let answered = host(&response.get_uri().to_string());
    if !config.native_origins().iter().any(|origin| host(origin) == answered) {
        return vec![
            Check::warn(
                G,
                NAME,
                format!("{page} redirects to {answered}, where the app's pages can't use its device features"),
            )
            .hint(format!(
                "if your site is moving there, set `next_url = \"https://{answered}\"` under [server] in {} and release that build before the redirect starts; if not, set `url` to the address your site stays at",
                project.config_file()
            )),
        ];
    }
    if !response.status().is_success() {
        return vec![
            Check::warn(G, NAME, format!("{page} answers with status {}", response.status().as_u16()))
                .hint("fix the page before you send the app to a store, since the app opens it first"),
        ];
    }
    const POLICY: &str = "Content-Security-Policy";
    vec![
        Check::ok(G, NAME, format!("{page} answers from {answered}")),
        match response.headers().contains_key(POLICY) {
            true => Check::ok(G, POLICY, "set"),
            false => Check::warn(
                G,
                POLICY,
                "no Content-Security-Policy, so a script injected into a page can use the app's device features",
            )
            .hint(format!(
                "add `middleware.web(|web| {{ web.append(lairport::content_security_policy); }})` to {}, and deploy",
                project.server_path("src/app.rs")
            )),
        },
    ]
}

/// A route, as `route:list --json` prints it.
#[derive(Debug, Deserialize)]
struct Route {
    methods: Vec<String>,
    uri: String,
    handler: String,
    /// The host the route answers on, such as `{account}.acme.com`. `None` for every host.
    domain: Option<String>,
}

impl Route {
    /// Whether the route answers on one of `hosts`. This machine's `.env` may have named a domain
    /// that is only for development, so that one could be any host.
    fn is_on(&self, hosts: &[String]) -> bool {
        let Some(domain) = self.domain.as_deref().map(|domain| domain.to_ascii_lowercase()) else { return true };
        // A parameter matches one label.
        let labels: Vec<&str> = domain.split('.').collect();
        let is_host = |host: &String| {
            let parts: Vec<&str> = host.split('.').collect();
            parts.len() == labels.len()
                && labels.iter().zip(parts).all(|(label, part)| label.starts_with('{') || *label == part)
        };
        local_url(&domain.replace(['{', '}'], "")) || hosts.iter().any(is_host)
    }

    fn takes(&self, method: &str) -> bool {
        self.methods.iter().any(|each| each.eq_ignore_ascii_case(method) || each.eq_ignore_ascii_case("ANY"))
    }

    /// Whether the route looks like the one that deletes the user's own account, such as
    /// `DELETE /settings/profile` or `POST /account/delete`.
    fn deletes_user(&self) -> bool {
        const USER: [&str; 5] = ["account", "me", "profile", "user", "users"];
        const DELETE: [&str; 3] = ["close", "delete", "destroy"];
        let parts = self.uri.split('/').filter(|part| !part.contains('{'));
        let words: Vec<&str> = parts.flat_map(|part| part.split(['-', '_'])).filter(|word| !word.is_empty()).collect();
        let last = words.iter().rev().find(|word| !DELETE.contains(word));
        last.is_some_and(|word| USER.contains(word))
            && (self.takes("DELETE") || (self.takes("POST") && words.iter().any(|word| DELETE.contains(word))))
    }

    /// Whether the route answers a GET request for `path`. A parameter matches any one part, and a
    /// wildcard the rest.
    fn answers(&self, path: &str) -> bool {
        // A fallback answers every path, usually with the 404 page.
        if self.uri.ends_with("{fallback}") || !self.takes("GET") {
            return false;
        }
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        for wanted in self.uri.split('/').filter(|part| !part.is_empty()) {
            let (text, parameter) = match wanted.split_once('{') {
                Some((text, parameter)) => (text, Some(parameter)),
                None => (wanted, None),
            };
            let matches = match (parts.next(), parameter) {
                (Some(part), None) => part == text,
                (Some(part), Some(parameter)) => {
                    let matches = part.len() > text.len() && part.starts_with(text);
                    if matches && parameter.starts_with('*') {
                        return true;
                    }
                    matches
                }
                (None, parameter) => text.is_empty() && parameter.is_some_and(|name| name.ends_with("?}")),
            };
            if !matches {
                return false;
            }
        }
        parts.next().is_none()
    }

    /// Whether the route renders a page, and doesn't send the app to another one.
    fn renders(&self, path: &str) -> bool {
        !self.handler.starts_with("redirect ") && self.answers(path)
    }
}

/// The app's routes. `None` when the app doesn't build or start.
fn routes(project: &Project) -> Option<Vec<Route>> {
    ui::step("Building the app to list its routes...");
    let output = Command::new("cargo")
        .args(project.server_command(&["route:list", "--json"]))
        .current_dir(&project.root)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    // The app may log to stdout before it prints the routes.
    String::from_utf8_lossy(&output.stdout).lines().rev().find_map(|line| serde_json::from_str(line).ok())
}

/// The hosts the app opens its own paths on: `server.url`'s, and `server.next_url`'s.
fn app_hosts(config: &Config) -> Vec<String> {
    let hosts = config.native_origins();
    hosts.iter().filter_map(|origin| crate::project::host(origin)).map(|(host, _)| host).collect()
}

/// The paths installed apps open on their own: the tabs, the menu, and the start path.
fn app_paths(config: &Config) -> Vec<(&'static str, &str)> {
    let mut paths = vec![("start_path", config.server.start_path.as_str())];
    paths.extend(config.tabs.iter().map(|tab| ("tab", tab.path.as_str())));
    paths.extend(config.menu.iter().map(|item| ("menu", item.path.as_str())));
    paths
}

/// Whether each path the app opens on its own has a route.
fn app_paths_check(project: &Project, config: &Config, routes: Option<&[Route]>) -> Check {
    const G: &str = "Release";
    const NAME: &str = "App paths";
    let Some(routes) = routes else {
        return Check::warn(G, NAME, "not checked, because the app doesn't build or start")
            .hint(format!("run `{}` to see why", project.server_line("route:list")));
    };
    let hosts = app_hosts(config);
    let lost: Vec<String> = app_paths(config)
        .into_iter()
        .filter(|(_, path)| !routes.iter().any(|route| route.is_on(&hosts) && route.answers(path)))
        .map(|(kind, path)| format!("{path} ({kind})"))
        .collect();
    if lost.is_empty() {
        return Check::ok(G, NAME, "every tab, menu and start path has a route");
    }
    Check::warn(G, NAME, format!("no GET route on {} for {}", hosts.join(" or "), lost.join(", ")))
        .hint(format!("add a route that renders the page, or correct the path in {}", project.config_file()))
}

/// Whether the paths the last deploy gave to installed apps still work after the next one. A tab
/// or menu path is part of the installed app, so it outlives its entry in `lairport.toml`.
fn released_paths_check(project: &Project, config: &Config, routes: Option<&[Route]>) -> Check {
    const G: &str = "Release";
    const NAME: &str = "Released paths";
    let url = format!("{}/.well-known/lairport/path-configuration.json", config.server.url.trim_end_matches('/'));
    let file = project.config_file();
    let Some(deployed) = live_json(&url) else {
        return Check::warn(G, NAME, format!("{url} can't be read")).hint(format!(
            "deploy {file} with your server, in the folder it starts in, so lairport-laravel serves it"
        ));
    };
    let settings = &deployed["settings"];
    let listed = |key: &str| settings[key].as_array().into_iter().flatten().filter_map(|each| each["path"].as_str());
    let kept = app_paths(config);
    let mut gone: Vec<&str> = Vec::new();
    for path in listed("tabs").chain(listed("menu")).chain(settings["start_path"].as_str()) {
        if !kept.iter().any(|(_, each)| *each == path) && !gone.contains(&path) {
            gone.push(path);
        }
    }
    let hosts = app_hosts(config);
    let renders =
        |path: &str| routes.is_some_and(|routes| routes.iter().any(|route| route.is_on(&hosts) && route.renders(path)));
    gone.retain(|path| !renders(path));
    if gone.is_empty() {
        return Check::ok(G, NAME, "every path of the deployed app still works");
    }
    let gone = gone.join(", ");
    let detail = match routes {
        Some(_) => format!("installed apps still open {gone}, and no route renders it any more"),
        None => format!("installed apps still open {gone}, which {file} no longer has"),
    };
    Check::warn(G, NAME, detail).hint(
        "keep a route that renders the page at the old path. A redirect isn't enough, because an installed app then hides its tab bar",
    )
}

/// What the desktop app needs on this computer. Phones are what most apps ship, so a missing
/// desktop toolchain fails doctor only when asked about it with `lairport doctor desktop`.
fn desktop_checks(required: bool) -> Vec<Check> {
    const G: &str = "Desktop";
    let name = format!("{} WebView", crate::desktop_name());
    match crate::desktop::missing() {
        None => vec![Check::ok(G, name, crate::desktop::webview().unwrap_or_else(|| "installed".into()))],
        Some(missing) => {
            let detail = format!("{} is not installed", missing.what);
            let check = if required { Check::fail(G, name, detail) } else { Check::warn(G, name, detail) };
            let check = check.hint(missing.hint);
            vec![match missing.fix {
                Some(fix) => check.fix(fix),
                None => check,
            }]
        }
    }
}

/// Google Play rejects new apps and updates that target an older Android API level.
const PLAY_TARGET_SDK: u32 = 36;

/// What `build --release` and `submit` need, so a release fails here in a second rather than
/// after a long build.
fn release_checks(project: &Project, config: &Config, platform: Option<Platform>, profile: Option<&str>) -> Vec<Check> {
    const G: &str = "Release";
    let from_error = |name: &str, error: miette::Report| {
        let check = Check::fail(G, name, error.to_string());
        match error.help() {
            Some(help) => check.hint(help.to_string()),
            None => check,
        }
    };
    let flag = profile_flag(profile);
    let from = profile.unwrap_or(PRODUCTION);
    let mut checks = vec![Check::ok(G, "App ID", format!("{}, from the {from} profile", config.app.id))];

    let local_server = config.server.url.starts_with("http://") || local_url(&config.server.url);
    if local_server {
        checks.push(Check::fail(G, "server.url", format!("{} is not a production URL", config.server.url)).hint(
            format!("release builds load server.url, so set it to your app's https URL in {}", project.config_file()),
        ));
    } else {
        checks.push(Check::ok(G, "server.url", config.server.url.clone()));
    }
    let routes = routes(project);
    checks.push(app_paths_check(project, config, routes.as_deref()));
    if !local_server {
        checks.extend(live_server_checks(project, config, routes.as_deref()));
    }
    // A phone without screens has a `Native screens` check, with a fix.
    let with_screens = Config { native_screens: NativeScreens { ios: true, android: true }, ..config.clone() };
    checks.extend(sync::config_warnings(project, &with_screens).into_iter().map(|(key, why)| Check::warn(G, key, why)));

    if platform.is_none_or(|p| p == Platform::Android) {
        match build::check_upload_key(config, profile) {
            Ok(()) => checks.push(Check::ok(G, "Android upload key", format!("~/{}", config.android_key_file()))),
            Err(error) => {
                let missing =
                    !home().join(config.android_key_file()).exists() && std::env::var_os("ANDROID_KEYSTORE").is_none();
                let check = from_error("Android upload key", error);
                checks.push(if missing {
                    check.manual_fix(format!("lairport credentials android create{flag}"))
                } else {
                    check
                });
            }
        }
        match crate::commands::submit::play_key(&config.app.id, profile)
            .and_then(|path| crate::play::ServiceAccount::read(&path))
        {
            Ok(account) => checks.push(Check::ok(G, "Google Play service account", account.client_email)),
            Err(error) => checks.push(
                from_error("Google Play service account", error)
                    .manual_fix(format!("lairport credentials android setup{flag}")),
            ),
        }
        checks.extend(build_number_check(project, config, Platform::Android));
        let gradle = project.native_dir().join(lairport_config::ANDROID_GRADLE);
        // The last `targetSdk` wins: `sync` writes `android.target_sdk` after Tauri's own.
        let target = std::fs::read_to_string(&gradle).ok().and_then(|text| {
            text.lines()
                .filter_map(|line| line.split_once("targetSdk =").map(|(_, value)| value))
                .next_back()
                .and_then(|value| value.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u32>().ok())
        });
        match target {
            Some(sdk) if sdk < PLAY_TARGET_SDK => checks.push(
                Check::fail(G, "Android targetSdk", format!("{sdk}, but Google Play requires {PLAY_TARGET_SDK}")).hint(
                    format!(
                        "set `target_sdk = {PLAY_TARGET_SDK}` under [android] in {}, then run `lairport sync`",
                        project.config_file()
                    ),
                ),
            ),
            Some(sdk) => checks.push(Check::ok(G, "Android targetSdk", sdk.to_string())),
            // Before the Gradle project exists, lairport.toml's own setting is the answer.
            None => match config.android.target_sdk {
                Some(sdk) if sdk < PLAY_TARGET_SDK => checks.push(
                    Check::fail(G, "Android targetSdk", format!("{sdk}, but Google Play requires {PLAY_TARGET_SDK}"))
                        .hint(format!("set `target_sdk = {PLAY_TARGET_SDK}` under [android] in {}", project.config_file())),
                ),
                Some(sdk) => checks.push(Check::ok(G, "Android targetSdk", format!("{sdk}, from {}", project.config_file()))),
                None => checks.push(
                    Check::warn(G, "Android targetSdk", "unknown: the Android project isn't generated yet").hint(format!(
                        "run `lairport sync` to check Tauri's default, or set `target_sdk = {PLAY_TARGET_SDK}` under [android] in {}",
                        project.config_file()
                    )),
                ),
            },
        }
        checks.extend(app_link_checks(config));
        if config.android.photo_library {
            checks.push(
                Check::warn(G, "android.photo_library", "Google Play asks you to declare why the app reads every photo")
                    .hint(format!(
                        "fill in the photo and video permissions form in Play Console under App content, or remove the key from {} if people only pick photos, which needs no permission",
                        project.config_file()
                    )),
            );
        }
        if config.plugins.media {
            checks
                .push(Check::warn(G, "Foreground service declaration", MEDIA_DECLARATION).hint(MEDIA_DECLARATION_FIX));
        }
    }

    if platform.is_none_or(|p| p == Platform::Ios) {
        match config.ios.team_id.clone().or_else(|| std::env::var("APPLE_DEVELOPMENT_TEAM").ok()) {
            Some(team) => {
                for host in &config.deep_links.hosts {
                    checks.push(apple_link_check(config, &team, host, &format!("https://{host}")));
                }
                checks.push(Check::ok(G, "Apple team", team));
            }
            None => checks.push(Check::fail(G, "Apple team", "ios.team_id is not set").hint(format!(
                "set ios.team_id in {} to your 10-character team ID from https://developer.apple.com/account",
                project.config_file()
            ))),
        }
        let key = std::env::var("APPLE_API_KEY").ok().filter(|key| !key.is_empty());
        let issuer = std::env::var("APPLE_API_ISSUER").ok().filter(|issuer| !issuer.is_empty());
        let hint = "create an API key in App Store Connect (Users and Access, Integrations) with the App Manager role, \
                    then set APPLE_API_KEY, APPLE_API_ISSUER, and APPLE_API_KEY_PATH, or save the .p8 to ~/.appstoreconnect/private_keys/";
        match (key, issuer) {
            (Some(key), Some(_)) => {
                let file = std::env::var_os("APPLE_API_KEY_PATH")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| home().join(format!(".appstoreconnect/private_keys/AuthKey_{key}.p8")));
                if file.exists() {
                    checks.push(Check::ok(G, "App Store Connect key", key));
                } else {
                    checks.push(
                        Check::fail(G, "App Store Connect key", format!("{} does not exist", file.display()))
                            .hint(hint),
                    );
                }
            }
            _ => checks.push(
                Check::fail(G, "App Store Connect key", "APPLE_API_KEY and APPLE_API_ISSUER are not set").hint(hint),
            ),
        }
        checks.extend(build_number_check(project, config, Platform::Ios));
        checks.extend(app_review_checks(project, config, routes.as_deref()));
    }

    // Most apps ship only phones, so a Developer ID is asked for only with `doctor desktop`.
    if platform == Some(Platform::Desktop) && cfg!(target_os = "macos") {
        let identities = output("security", &["find-identity", "-v", "-p", "codesigning"]).unwrap_or_default();
        checks.extend(macos_checks(&macos::env, &project.native_dir(), &identities));
    }
    checks
}

/// What `build desktop --release` needs on a Mac. `identities` is what `security find-identity`
/// prints: a line such as `1) 0A1B... "Developer ID Application: Acme (ABCDE12345)"` for each.
fn macos_checks(env: macos::Env, native: &Path, identities: &str) -> Vec<Check> {
    const G: &str = "Release";
    const NAME: &str = "Developer ID";
    let named = |line: &str| line.split('"').nth(1).map(str::to_owned);
    let mut installed = identities.lines().filter(|line| line.contains(macos::DEVELOPER_ID));
    let create = format!(
        "create a {} certificate at https://developer.apple.com/account/resources/certificates, which only the \
         account holder can do, and open it on this Mac. Then set {} to its name",
        macos::DEVELOPER_ID,
        macos::IDENTITY
    );
    let signature = if macos::signs_ad_hoc(env) {
        match installed.next().and_then(named) {
            Some(name) => Check::fail(G, NAME, format!("{} is not set", macos::IDENTITY))
                .hint(format!("run `export {}=\"{name}\"`, and add it to your shell profile", macos::IDENTITY)),
            None => Check::fail(G, NAME, "this Mac has none to sign the app with").hint(create),
        }
    } else if macos::has_certificate(env) && macos::other_certificate(env).is_none() {
        Check::ok(G, NAME, "from APPLE_CERTIFICATE")
    } else {
        // `codesign` takes part of the name, or the certificate's hash.
        let wanted = env(macos::IDENTITY).unwrap_or_default();
        match installed.find(|line| line.contains(&wanted)).and_then(named) {
            Some(name) => Check::ok(G, NAME, name),
            None => Check::fail(
                G,
                NAME,
                format!("{} is {wanted}, and this Mac has no Developer ID with that name", macos::IDENTITY),
            )
            .hint(create),
        }
    };
    let notarization = match macos::notarization(env, native) {
        Ok(with) => Check::ok(G, "Notarization", with),
        Err(why) => Check::fail(G, "Notarization", why).hint(macos::NOTARIZATION_HELP),
    };
    vec![signature, notarization]
}

/// What App Review and App Store Connect ask that Lairport can't answer for the app. `routes` tell
/// whether people can delete their account.
fn app_review_checks(project: &Project, config: &Config, routes: Option<&[Route]>) -> Vec<Check> {
    const G: &str = "Release";
    const GUIDE: &str = "https://docs.lairport.app/app-store-readiness/";
    const ENCRYPTION: &str = "ITSAppUsesNonExemptEncryption";
    let file = project.config_file();
    let native = project.native_dir_name();
    let mut checks = Vec::new();

    let manifest = format!("{native}/{PRIVACY_MANIFEST}");
    checks.push(match project.native_dir().join(PRIVACY_MANIFEST).is_file() {
        true => Check::ok(G, "Privacy manifest", manifest),
        false => {
            Check::fail(G, "Privacy manifest", format!("{manifest} is missing, so App Store Connect refuses the app"))
                .fix("lairport sync")
        }
    });
    checks.push(match config.ios.info_plist.get(ENCRYPTION) {
        Some(answer) => Check::ok(G, "Export compliance", format!("{ENCRYPTION} = {answer}")),
        None => Check::warn(
            G,
            "Export compliance",
            "TestFlight holds each build until you answer Apple's encryption question in App Store Connect",
        )
        .hint(format!(
            "to answer it once, set `{ENCRYPTION} = false` under [ios.info_plist] in {file}. That is right only when the app uses no encryption, or only exempt encryption. HTTPS through iOS is typically exempt. The `http`, `websocket`, `transfer`, and `stronghold` plugins bring their own encryption code, so check Apple's rules before you answer for them"
        )),
    });
    let entitlements = config.ios_entitlements();
    let capabilities: Vec<&str> = entitlements.keys().filter_map(|key| capability(key)).collect();
    if !capabilities.is_empty() {
        checks.push(
            Check::warn(G, "App ID capabilities", format!("{} needs {}", config.app.id, capabilities.join(", "))).hint(
                "check that each is on for the app ID at https://developer.apple.com/account/resources/identifiers, or the build can't be signed",
            ),
        );
    }
    if config.plugins.oauth {
        checks.push(
            Check::warn(
                G,
                "Sign in options",
                "App Review guideline 4.8 asks for a private way to sign in beside one such as Google or Facebook",
            )
            .hint(format!(
                "offer Sign in with Apple too, unless people sign in only with accounts of your own company. See {GUIDE}"
            )),
        );
    }
    checks.push(match routes {
        None => Check::warn(G, "Account deletion", "not checked, because the app doesn't build or start")
            .hint(format!("run `{}` to see why", project.server_line("route:list"))),
        Some(routes) => match routes.iter().find(|route| route.deletes_user()) {
            Some(route) => {
                Check::ok(G, "Account deletion", format!("{} {}", route.methods.join("|"), route.uri))
            }
            None => Check::warn(
                G,
                "Account deletion",
                "no route deletes the user, which App Review guideline 5.1.1(v) asks for when people can create an account",
            )
            .hint(format!(
                "add a page where people delete their account, with a route such as `route.delete(\"/settings/profile\", profile::destroy)`. See {GUIDE}"
            )),
        },
    });
    checks
}

/// The iOS app's privacy manifest, which `sync` writes in the native app's folder.
const PRIVACY_MANIFEST: &str = "PrivacyInfo.xcprivacy";

/// What Apple's developer site calls the capability behind an entitlement, or the entitlement's own
/// name. `None` for one that no app ID needs.
fn capability(entitlement: &str) -> Option<&str> {
    Some(match entitlement {
        "aps-environment" => "Push Notifications",
        "com.apple.developer.applesignin" => "Sign in with Apple",
        "com.apple.developer.associated-domains" => "Associated Domains",
        "com.apple.developer.nfc.readersession.formats" => "NFC Tag Reading",
        "com.apple.security.application-groups" => "App Groups",
        other if other.starts_with("com.apple.developer.") => other,
        _ => return None,
    })
}

/// Whether the store takes `app.build`, and the next number it takes when it doesn't. Without the
/// store's key there is nothing to read it with, which has a check of its own.
fn build_number_check(project: &Project, config: &Config, platform: Platform) -> Option<Check> {
    const G: &str = "Release";
    const NAME: &str = "Build number";
    if !build::has_store_key(config, platform) {
        return None;
    }
    let (store, number) = (build::store(platform), config.app.build);
    Some(match build::taken(config, platform, number) {
        Ok(None) => Check::ok(G, NAME, format!("{number} is free in {store}")),
        Ok(Some(highest)) => {
            let taken = format!("app.build is {number}, but {store} already has build {highest}");
            match build::next_number(platform, highest) {
                Ok(next) => Check::warn(G, NAME, format!("{taken}; the next free one is {next}")).hint(format!(
                    "set `build = {next}` under [app] in {}, or build with `--build-number auto`",
                    project.config_file()
                )),
                Err(help) => {
                    Check::warn(G, NAME, format!("{taken}, and build numbers end at {}", BuildNumber::HIGHEST))
                        .hint(help)
                }
            }
        }
        Err(error) => {
            let check = Check::warn(G, NAME, format!("not checked in {store}: {error}"));
            match error.help() {
                Some(help) => check.hint(help.to_string()),
                None => check,
            }
        }
    })
}

/// The home directory: HOME, or USERPROFILE on Windows, which does not set HOME.
fn home() -> std::path::PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn print(checks: &[Check]) {
    let mut group = "";
    for check in checks {
        if check.group != group {
            group = check.group;
            ui::err_line("");
            ui::heading(group);
        }
        let line = format!("{}  {}", check.name, ui::dim(&check.detail));
        match check.status {
            Status::Ok => ui::success(line),
            Status::Warn => ui::warn(line),
            Status::Fail => ui::error(line),
        }
        if check.status != Status::Ok {
            if let Some(fix) = &check.fix {
                ui::err_line(format_args!(
                    "    {}: {}",
                    if check.manual { "run yourself" } else { "fix" },
                    ui::cyan(fix)
                ));
            }
            if let Some(hint) = &check.hint {
                ui::err_line(format_args!("    {}", ui::dim(hint)));
            }
        }
    }
}

pub fn run(cwd: &Path, args: DoctorArgs) -> Result<u8> {
    let platform = args.platform();
    let profile = args.profile.as_deref();
    // A profile that isn't there is an error, not a report without its checks.
    if profile.is_some() {
        Project::find(cwd)?.config_with(profile)?;
    }
    let mut results = checks(cwd, platform, args.release, profile);

    if args.fix {
        let fixes: Vec<String> = fixes(&results).into_iter().map(str::to_owned).collect();
        if !fixes.is_empty() && !args.yes && !ui::interactive() {
            ui::data("fixes", fixes.iter().map(|fix| serde_json::json!({ "command": fix })).collect::<Vec<_>>());
            report(&results, false);
            return Err(miette!(
                code = "doctor::needs_yes",
                help = format!("add `--yes` to run them:\n  {}", fixes.join("\n  ")),
                "doctor has fixes to run and no terminal to ask in"
            ));
        }
        let mut ran = Vec::new();
        // npm and Cargo fixes run at the project root, wherever doctor was started.
        let root = Project::find(cwd).map(|project| project.root).unwrap_or_else(|_| cwd.to_path_buf());
        for fix in fixes {
            if !args.yes {
                let go = ui::answer(cliclack::confirm(format!("Run `{fix}`?")).initial_value(true).interact())?;
                if !go {
                    continue;
                }
            }
            ui::step(format!("Running {}...", ui::cyan(&fix)));
            let mut command = fix_command(&root, &fix);
            // With --json, stdout is the report alone; the fix's own output goes with the messages.
            if ui::json() {
                command.stdout(std::io::stderr());
            }
            let ok = match command.status() {
                Ok(s) if s.success() => {
                    ui::success(format!("Fixed with `{fix}`."));
                    true
                }
                Ok(_) => {
                    ui::warn(format!("`{fix}` failed. Its output above says why."));
                    false
                }
                Err(error) => {
                    ui::warn(format!("Could not run `{fix}`: {error}."));
                    false
                }
            };
            ran.push(serde_json::json!({ "command": fix, "ok": ok }));
        }
        ui::data("fixes", ran);
        results = checks(cwd, platform, args.release, profile);
    }

    report(&results, !args.fix);
    Ok(u8::from(results.iter().any(|check| check.status == Status::Fail)))
}

/// The distinct commands `--fix` runs: the fix of every failure and warning that has one, except
/// the ones the developer runs.
fn fixes(checks: &[Check]) -> Vec<&str> {
    let mut fixes: Vec<&str> = Vec::new();
    for fix in checks.iter().filter(|c| c.status != Status::Ok && !c.manual).filter_map(|c| c.fix.as_deref()) {
        if !fixes.contains(&fix) {
            fixes.push(fix);
        }
    }
    fixes
}

/// Prints what doctor found, then the fixes: the ones `--fix` runs when `offer_fix`, and the ones
/// the developer runs.
fn report(results: &[Check], offer_fix: bool) {
    let failed = results.iter().filter(|c| c.status == Status::Fail).count();
    let warned = results.iter().filter(|c| c.status == Status::Warn).count();
    if ui::json() {
        ui::data("checks", results);
    } else {
        print(results);
        ui::err_line("");
        if failed == 0 && warned == 0 {
            ui::success("No problems found.");
        } else if failed == 0 {
            ui::warn(format!(
                "Nothing failed, but {} {} a look.",
                count(warned, "warning"),
                if warned == 1 { "needs" } else { "need" }
            ));
        } else {
            ui::error(format!("{} failed, {}.", count(failed, "check"), count(warned, "warning")));
        }
        // Lairport Cloud builds Android with none of this machine's toolchain.
        if results.iter().any(|c| c.group == "Android" && c.status == Status::Fail) {
            ui::info(format!(
                "You can build without the Android toolchain: {} builds the APK on Lairport Cloud, with no SDK, NDK, or JDK on this machine.",
                ui::cyan("lairport build android --cloud")
            ));
        }
        let fixes = fixes(results);
        if !fixes.is_empty() && offer_fix {
            ui::err_line(format_args!(
                "  Run {} to run {}, asking before each:",
                ui::cyan("lairport doctor --fix"),
                if fixes.len() == 1 { "its fix".to_owned() } else { format!("these {} fixes", fixes.len()) }
            ));
            for fix in fixes {
                ui::err_line(format_args!("    {}", ui::cyan(fix)));
            }
        }
    }
    let manual: Vec<(&str, String)> = results
        .iter()
        .filter(|check| check.status != Status::Ok && check.manual)
        .filter_map(|check| Some((check.fix.as_deref()?, format!("fixes {}; --fix never runs it", check.name))))
        .collect();
    if !manual.is_empty() {
        ui::next_steps(&manual.iter().map(|(command, why)| (*command, why.as_str())).collect::<Vec<_>>());
    }
}

/// `1 check`, `2 checks`.
fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// The fix as a process: `lairport …` fixes rerun this binary, others run through the shell.
fn fix_command(cwd: &Path, fix: &str) -> Command {
    let mut command = match fix.strip_prefix("lairport ") {
        Some(rest) => {
            let mut c = Command::new(std::env::current_exe().unwrap_or_else(|_| "lairport".into()));
            c.args(rest.split_whitespace());
            c
        }
        #[cfg(windows)]
        None => {
            // cmd reads its own quotes, which Rust's argument quoting would escape.
            use std::os::windows::process::CommandExt;
            let mut c = Command::new("cmd");
            c.arg("/C").raw_arg(fix);
            c
        }
        #[cfg(not(windows))]
        None => {
            let mut c = Command::new("sh");
            c.args(["-c", fix]);
            c
        }
    };
    command.current_dir(cwd);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app whose `server.url` is `url`, with `more` in its `lairport.toml`.
    fn app(url: &str, more: &str) -> (tempfile::TempDir, Project, Config) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"acme\"\n\n[dependencies]\nlaravel-rust = \"0.5\"\n",
        )
        .unwrap();
        let source = format!(
            "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\nversion = \"1.0.0\"\n\n[server]\nurl = \"https://acme.com\"\n{more}"
        );
        let mut config = Config::parse(&source, "lairport.toml").unwrap();
        config.server.url = url.to_owned();
        let project = Project::find(dir.path()).unwrap();
        (dir, project, config)
    }

    fn route(uri: &str) -> Route {
        Route {
            methods: vec!["GET".into(), "HEAD".into()],
            uri: uri.into(),
            handler: "app::http::handlers::page".into(),
            domain: None,
        }
    }

    fn named<'a>(checks: &'a [Check], name: &str) -> &'a Check {
        checks.iter().find(|check| check.name == name).unwrap_or_else(|| panic!("no {name} in {checks:?}"))
    }

    #[test]
    fn a_macos_release_needs_a_developer_id_and_notarization() {
        const KEYCHAIN: &str = "  1) 0A1B2C \"Apple Development: Meir (XYZ)\"\n  2) 3D4E5F \"Developer ID Application: Acme (ABCDE12345)\"\n     2 valid identities found\n";
        let check = |vars: &[(&str, &str)], identities: &str| {
            let env = |name: &str| vars.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string());
            macos_checks(&env, Path::new("/nowhere"), identities)
        };

        let none = check(&[], "     0 valid identities found\n");
        assert_eq!(named(&none, "Developer ID").status, Status::Fail);
        assert!(named(&none, "Developer ID").hint.as_ref().unwrap().contains("only the account holder"));
        assert_eq!(named(&none, "Notarization").detail, "the notarization key is not set");
        assert_eq!(named(&none, "Notarization").status, Status::Fail);

        let unset = check(&[], KEYCHAIN);
        let hint = named(&unset, "Developer ID").hint.clone().unwrap();
        assert!(
            hint.contains("export APPLE_SIGNING_IDENTITY=\"Developer ID Application: Acme (ABCDE12345)\""),
            "{hint}"
        );

        for identity in ["Developer ID Application: Acme (ABCDE12345)", "3D4E5F", "Developer ID Application"] {
            let ready = check(
                &[
                    ("APPLE_SIGNING_IDENTITY", identity),
                    ("APPLE_ID", "a@acme.com"),
                    ("APPLE_PASSWORD", "x"),
                    ("APPLE_TEAM_ID", "ABCDE12345"),
                ],
                KEYCHAIN,
            );
            assert!(ready.iter().all(|check| check.status == Status::Ok), "{ready:?}");
        }
        let development = check(&[("APPLE_SIGNING_IDENTITY", "Apple Development: Meir (XYZ)")], KEYCHAIN);
        assert_eq!(named(&development, "Developer ID").status, Status::Fail);

        let ci = check(&[("APPLE_CERTIFICATE", "MIIK"), ("APPLE_CERTIFICATE_PASSWORD", "x")], "");
        assert_eq!(named(&ci, "Developer ID").status, Status::Ok);
        let secrets = |identity: &str| {
            let vars = [
                ("APPLE_CERTIFICATE", "MIIK"),
                ("APPLE_CERTIFICATE_PASSWORD", ""),
                ("APPLE_SIGNING_IDENTITY", identity),
            ];
            named(&check(&vars, ""), "Developer ID").status
        };
        assert_eq!(secrets("Developer ID Application: Acme (ABCDE12345)"), Status::Ok, "an empty password");
        assert_eq!(secrets(""), Status::Fail, "a missing password");
        assert_eq!(secrets("Apple Development: Meir (XYZ)"), Status::Fail);
    }

    #[test]
    fn every_request_to_a_live_server_has_ten_seconds() {
        let limits = live_agent().config().timeouts();
        assert_eq!(limits.global, Some(std::time::Duration::from_secs(10)));
    }

    #[test]
    fn doctor_reads_the_apple_app_site_association() {
        let mut server = mockito::Server::new();
        let (_dir, _, config) =
            app("https://acme.com", "\n[deep_links]\nhosts = [\"acme.com\"]\n\n[ios]\nteam_id = \"ABCDE12345\"\n");
        let path = "/.well-known/apple-app-site-association";
        let check = |team: &str, server: &mockito::Server| apple_link_check(&config, team, "acme.com", &server.url());

        server.mock("GET", path).with_body(config.apple_app_site_association().unwrap().to_string()).create();
        let ok = check("ABCDE12345", &server);
        assert_eq!((ok.status, ok.detail.as_str()), (Status::Ok, "lists ABCDE12345.com.acme.app"));

        let other = check("OTHER12345", &server);
        assert_eq!((other.status, other.detail.as_str()), (Status::Fail, "doesn't list OTHER12345.com.acme.app"));
        assert!(other.hint.unwrap().contains(r#""appIDs":["OTHER12345.com.acme.app"]"#));

        server.reset();
        server
            .mock("GET", path)
            .with_body(r#"{"applinks":{"details":[{"appID":"ABCDE12345.com.acme.app"}]}}"#)
            .create();
        assert_eq!(check("ABCDE12345", &server).status, Status::Ok, "the older spelling");

        server.reset();
        let missing = check("ABCDE12345", &server);
        assert_eq!(missing.status, Status::Fail);
        assert!(missing.detail.ends_with("can't be read"), "{}", missing.detail);

        server.mock("GET", path).with_status(301).with_header("location", "/elsewhere").create();
        let moved = check("ABCDE12345", &server);
        assert_eq!(moved.status, Status::Fail);
        assert!(moved.detail.ends_with("redirects, which Apple doesn't follow"), "{}", moved.detail);
    }

    #[test]
    fn a_key_without_passkeys_in_assetlinks_is_a_warning() {
        let mut server = mockito::Server::new();
        let key = vec!["AB"; 32].join(":");
        let more = format!("\n[deep_links]\nhosts = [\"acme.com\"]\nandroid_fingerprints = [\"{key}\"]\n");
        let (_dir, _, mut config) = app("https://acme.com", &more);
        let wanted = [key];
        let serve = |server: &mut mockito::Server, links: &Value| {
            server.reset();
            server.mock("GET", "/.well-known/assetlinks.json").with_body(links.to_string()).create();
        };
        let check = |config: &Config, server: &mockito::Server| {
            asset_links_check(config, &wanted, &[], "acme.com", &server.url())
        };
        let all = config.asset_links().unwrap();

        serve(&mut server, &all);
        assert_eq!(check(&config, &server).status, Status::Ok);

        let mut links_only = all.clone();
        links_only[0]["relation"] = serde_json::json!(["delegate_permission/common.handle_all_urls"]);
        serve(&mut server, &links_only);
        let warned = check(&config, &server);
        assert_eq!(warned.status, Status::Warn);
        assert!(warned.detail.starts_with("links open the app, but its passkeys won't work"), "{}", warned.detail);
        assert!(
            warned.hint.unwrap().contains(&all.to_string()),
            "the text to paste is the one the server crate serves"
        );
        config.deep_links.credentials = false;
        assert_eq!(check(&config, &server).status, Status::Ok, "the app doesn't ask for passkeys");

        let mut passkeys_only = all;
        passkeys_only[0]["relation"] = serde_json::json!(["delegate_permission/common.get_login_creds"]);
        serve(&mut server, &passkeys_only);
        assert_eq!(check(&config, &server).status, Status::Fail, "its links open in the browser");
    }

    #[test]
    fn a_redirect_to_a_host_the_app_does_not_know_is_a_warning() {
        let mut old = mockito::Server::new();
        let mut new = mockito::Server::new();
        new.mock("GET", "/").with_body("home").create();
        old.mock("GET", "/login").with_body("log in").create();
        let (_dir, project, mut config) = app(&old.url(), "");
        let live = |config: &Config| named(&live_server_checks(&project, config, None), "Live server").clone();

        old.mock("GET", "/").with_status(302).with_header("location", "/login").create();
        assert_eq!(live(&config).status, Status::Ok, "a redirect on its own host");

        old.reset();
        let address = new.url().replace("127.0.0.1", "localhost");
        old.mock("GET", "/").with_status(301).with_header("location", &format!("{address}/")).create();
        let moved = live(&config);
        assert_eq!(moved.status, Status::Warn);
        assert!(moved.detail.contains("redirects to localhost"), "{}", moved.detail);
        assert!(moved.hint.unwrap().contains("next_url = \"https://localhost\""));

        config.server.next_url = Some(address);
        assert_eq!(live(&config).status, Status::Ok, "the site is moving to next_url");

        old.reset();
        old.mock("GET", "/").with_status(503).create();
        assert!(live(&config).detail.ends_with("answers with status 503"));

        // Nothing listens on the discard port, so there is one warning and no second wait.
        config.server.url = "http://127.0.0.1:9".into();
        let checks = live_server_checks(&project, &config, None);
        assert_eq!(checks.len(), 1);
        assert!(checks[0].detail.contains("can't be read"), "{}", checks[0].detail);
    }

    #[test]
    fn a_page_without_a_content_security_policy_is_a_warning() {
        let mut server = mockito::Server::new();
        let (_dir, project, config) = app(&server.url(), "");
        let policy = || named(&live_server_checks(&project, &config, None), "Content-Security-Policy").clone();

        server.mock("GET", "/").create();
        let warned = policy();
        assert_eq!(warned.status, Status::Warn);
        assert!(warned.detail.starts_with("no Content-Security-Policy"), "{}", warned.detail);
        assert!(warned.hint.unwrap().contains("lairport::content_security_policy"));

        server.reset();
        server.mock("GET", "/").with_header("content-security-policy", "script-src 'self'").create();
        assert_eq!(policy().status, Status::Ok);
    }

    #[test]
    fn a_route_answers_the_paths_its_parameters_match() {
        for (uri, path, answers) in [
            ("/", "/", true),
            ("/", "/lists", false),
            ("/lists", "/lists?sort=new", true),
            ("/lists", "/lists/3", false),
            ("/{household}/lists", "/home/lists", true),
            ("/{household}/lists", "/lists", false),
            ("/lists/{list:slug}", "/lists/food", true),
            ("/lists/{list?}", "/lists", true),
            ("/post-{id}", "/post-3", true),
            ("/post-{id}", "/page-3", false),
            ("/docs/{*page}", "/docs/a/b", true),
            ("/docs/{*page}", "/docs", false),
            ("/{fallback}", "/lists", false),
        ] {
            assert_eq!(route(uri).answers(path), answers, "{uri} for {path}");
        }
    }

    #[test]
    fn a_route_that_only_takes_posts_shows_no_page() {
        let posts = Route { methods: vec!["POST".into()], ..route("/lists") };
        assert!(!posts.answers("/lists"));
        assert!(Route { methods: vec!["ANY".into()], ..posts }.answers("/lists"));
    }

    #[test]
    fn a_route_on_another_host_is_not_the_apps() {
        let next = "next_url = \"https://acme.app\"\nstart_path = \"/home\"\n";
        let (_dir, project, config) = app("https://acme.com", next);
        for (domain, status) in [
            (None, Status::Ok),
            (Some("acme.com"), Status::Ok),
            (Some("ACME.com"), Status::Ok),
            (Some("{name}.com"), Status::Ok),
            (Some("acme.app"), Status::Ok),
            (Some("admin.acme.com"), Status::Warn),
            (Some("{account}.acme.com"), Status::Warn),
            // This machine's `.env` names them, so the live server has others.
            (Some("acme.test"), Status::Ok),
            (Some("{account}.localhost"), Status::Ok),
        ] {
            let home = Route { domain: domain.map(str::to_owned), ..route("/home") };
            let check = app_paths_check(&project, &config, Some(&[home]));
            assert_eq!(check.status, status, "{domain:?}: {}", check.detail);
            if status == Status::Warn {
                assert_eq!(check.detail, "no GET route on acme.com or acme.app for /home (start_path)");
            }
        }
    }

    #[test]
    fn a_route_that_deletes_the_user_is_found() {
        for (method, uri, deletes) in [
            ("DELETE", "/settings/profile", true),
            ("DELETE", "/users/{user}", true),
            ("ANY", "/account", true),
            ("POST", "/account/delete", true),
            ("POST", "/delete-account", true),
            ("POST", "/settings/profile", false),
            ("GET", "/account/delete", false),
            ("DELETE", "/profile/photo", false),
            ("DELETE", "/lists/{list}", false),
            ("DELETE", "/", false),
        ] {
            let route = Route { methods: vec![method.into()], ..route(uri) };
            assert_eq!(route.deletes_user(), deletes, "{method} {uri}");
        }
    }

    #[test]
    fn only_a_full_version_after_an_equals_sign_is_exact() {
        for (requirement, exact) in [
            ("=1.0.0", true),
            ("= 1.0.0-beta.1", true),
            ("=1.0", false),
            ("1.0.0", false),
            ("~1.0.0", false),
            ("*", false),
        ] {
            assert_eq!(is_exact(requirement), exact, "{requirement}");
        }
    }

    #[test]
    fn released_paths_need_a_route_that_renders_the_page() {
        let mut server = mockito::Server::new();
        let tabs = |second: &str| {
            format!(
                "\n[[tabs]]\ntitle = \"Home\"\npath = \"/\"\nicon = \"home\"\n\n[[tabs]]\ntitle = \"Lists\"\npath = \"{second}\"\nicon = \"list\"\n"
            )
        };
        let (_dir, project, config) = app(&server.url(), &tabs("/lists"));
        let (_old, _, deployed) = app(&server.url(), &tabs("/shopping"));
        let url = "/.well-known/lairport/path-configuration.json";
        let served = |server: &mut mockito::Server, config: &Config| {
            server.reset();
            server.mock("GET", url).with_body(config.path_configuration().to_string()).create();
        };
        let check = |routes: Option<&[Route]>| released_paths_check(&project, &config, routes);
        let now = [route("/"), route("/lists")];

        served(&mut server, &config);
        assert_eq!(check(Some(&now)).status, Status::Ok);
        assert_eq!(check(None).status, Status::Ok, "nothing is gone");

        served(&mut server, &deployed);
        let warned = check(Some(&now));
        assert_eq!(warned.status, Status::Warn);
        assert!(warned.detail.contains("still open /shopping, and no route"), "{}", warned.detail);
        assert!(warned.hint.unwrap().contains("A redirect isn't enough"));
        assert_eq!(check(None).status, Status::Warn, "the routes are unknown");
        assert_eq!(check(Some(&[route("/shopping")])).status, Status::Ok);
        let redirect = Route { handler: "redirect 301 → /lists".into(), ..route("/shopping") };
        assert_eq!(check(Some(&[redirect])).status, Status::Warn);
        let elsewhere = Route { domain: Some("admin.acme.com".into()), ..route("/shopping") };
        assert_eq!(check(Some(&[elsewhere])).status, Status::Warn);

        server.reset();
        let missing = check(Some(&now));
        assert_eq!(missing.status, Status::Warn);
        assert!(missing.detail.ends_with("path-configuration.json can't be read"), "{}", missing.detail);
    }

    #[test]
    fn java_major_reads_old_and_new_versions() {
        for (line, major) in [
            ("1.8.0_402", Some(8)),
            ("17.0.12", Some(17)),
            (r#"java version "1.8.0_402""#, Some(8)),
            (r#"openjdk version "11.0.2" 2019-01-15"#, Some(11)),
            (r#"openjdk version "17" 2021-09-14"#, Some(17)),
            (r#"openjdk version "25-ea" 2025-09-16"#, Some(25)),
            ("a JDK of its own kind", None),
            ("", None),
        ] {
            assert_eq!(java_major(line), major, "{line}");
        }
    }
}
