//! `lairport build`: builds the app for a simulator, a device, the stores, or this
//! computer's desktop on this machine, wrapping `tauri <platform> build`, or `tauri build` for
//! the desktop installers.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lairport_config::{ANDROID_SIGNING_ENV, Config};
use miette::{Result, miette};

use crate::app_store::{ApiKey, AppStore};
use crate::artifact::{self, BuildRecord};
use crate::commands::{submit, sync};
use crate::play::{Play, ServiceAccount};
use crate::process::Process;
use crate::project::{DEVELOPMENT, DevState, PRODUCTION, Project, local_url, on_this_machine};
use crate::tauri::PackageManager;
use crate::{BuildArgs, BuildNumber, DesktopTarget, Platform, macos, native, tauri, ui, updater};

/// `build android --cloud` and `build desktop --cloud`: checks what the cloud can't fix for the
/// developer, then builds there.
fn cloud(project: &Project, config: &Config, args: &BuildArgs) -> Result<u8> {
    if args.platform == Platform::Ios {
        return Err(miette!(
            code = "build::cloud_ios_soon",
            help = "build on a Mac with `lairport build ios`",
            "iOS cloud builds are coming soon"
        ));
    }
    if args.submit.is_some() && args.platform != Platform::Android {
        return Err(miette!(
            code = "build::submit_android_only",
            help = "build on a Mac with `lairport build ios --release`, then run `lairport submit ios`",
            "--submit sends Android builds to Google Play; iOS cloud builds are coming soon"
        ));
    }
    if args.platform == Platform::Desktop && args.target.contains(&DesktopTarget::Macos) {
        return Err(miette!(
            code = "build::cloud_macos_soon",
            help = "build on a Mac with `lairport build desktop`, or build the Linux and Windows installers here \
                    with `lairport build desktop --cloud`",
            "macOS cloud builds are coming soon"
        ));
    }
    if args.platform == Platform::Android && !args.target.is_empty() {
        return Err(miette!(
            code = "build::invalid_flags",
            help = "drop --target; Android cloud builds make an APK, or an AAB with --aab",
            "--target is for desktop builds"
        ));
    }
    if args.platform == Platform::Desktop && (args.apk || args.aab) {
        return Err(miette!(
            code = "build::invalid_flags",
            help = "drop the flag; desktop cloud builds make Linux and Windows installers",
            "--apk and --aab are for Android"
        ));
    }
    if args.apk && (args.aab || args.release) {
        return Err(miette!(
            code = "build::invalid_flags",
            help = "drop --apk for a Google Play bundle, or --aab and --release for an APK",
            "--apk can't be used with --aab or --release"
        ));
    }
    if args.dry_run {
        return crate::cloud::list_sources(&project.root);
    }
    if let Some(version) = project.outdated_laravel_rust() {
        return Err(miette!(
            code = "build::laravel_rust_outdated",
            help = format!("upgrade first: {}", crate::project::laravel_rust_upgrade()),
            "this app uses laravel-rust {version}, and lairport works with {}",
            crate::project::laravel_rust_range()
        ));
    }
    let store = args.release || args.aab || args.submit.is_some();
    let mut profile = args.profile.clone();
    // The profile's server.url, when this machine can tell it; the cloud checks a dashboard profile's.
    let local = |profile: Option<&str>| match profile {
        None | Some(PRODUCTION) | Some(DEVELOPMENT) => true,
        Some(name) => config.profiles.contains_key(name),
    };
    let built = if local(profile.as_deref()) { project.config_with(profile.as_deref())? } else { config.clone() };
    if built.server.connect.is_none() && local(profile.as_deref()) {
        // A profile's own address is not production's, so check_local_server names its key below.
        if store && local_url(&built.server.url) && server_key(project, profile.as_deref())? == SERVER_URL {
            set_production_url(project, &built, args.platform)?;
        } else if !store && on_this_machine(&built.server.url) {
            ui::info(format!(
                "server.url is {}, so this is a development build, which picks its server on the phone.",
                built.server.url
            ));
            profile = Some(DEVELOPMENT.to_owned());
        }
    }
    let built = if local(profile.as_deref()) { project.config_with(profile.as_deref())? } else { built };
    refuse_development_for_stores(&built, store)?;
    if store {
        sync::show_config_warnings(project, &built);
    }
    if built.server.connect.is_none() && local(profile.as_deref()) {
        let key = server_key(project, profile.as_deref())?;
        check_local_server(project, &built, &key, args.platform, store)?;
        check_quick_tunnel(project, &built, &key, store)?;
    }
    // The cloud installs with `npm ci`, which refuses a lockfile that doesn't match package.json.
    // Say so here rather than after an upload and a queued build.
    // Only the app's own lock file counts: the upload has nothing from the folders around it.
    if matches!(PackageManager::locked_in(&project.root), None | Some(PackageManager::Npm)) {
        match crate::cloud::missing_from_npm_lock(&project.root) {
            None => {
                return Err(miette!(
                    code = "build::no_lockfile",
                    help = "run `npm install`, then build again",
                    "this app has no package-lock.json, which cloud builds install from"
                ));
            }
            Some(missing) if !missing.is_empty() => {
                return Err(miette!(
                    code = "build::stale_lockfile",
                    help = "run `npm install` to update package-lock.json, then build again",
                    "package-lock.json is out of date with package.json: {}",
                    missing.join(", ")
                ));
            }
            Some(_) => {}
        }
    }
    let kind = if args.platform == Platform::Desktop {
        if built.plugins.updater {
            if local(profile.as_deref()) {
                updater::check_url(project, &built)?;
            }
            ui::warn(
                "Lairport Cloud doesn't have the key that signs your updates, so this build makes the installers without update files. To publish an update, run `lairport build desktop` on a machine with your key.",
            );
        }
        let mut targets = vec![DesktopTarget::Linux, DesktopTarget::Windows];
        if !args.target.is_empty() {
            targets.retain(|target| args.target.contains(target));
        }
        crate::cloud::Kind::Desktop(targets)
    } else {
        crate::cloud::Kind::Android(if args.aab || args.release || args.submit.is_some() { "aab" } else { "apk" })
    };
    // The prompt may have saved a new server.url, which the build reports to the cloud.
    let config = &project.config()?;
    let track = args.submit.as_ref().map(|to| to.clone().unwrap_or_else(|| submit::play_track(&built)));
    crate::cloud::build(
        project,
        config,
        kind,
        args.build_number,
        profile.as_deref().filter(|name| *name != PRODUCTION),
        args.environment.as_deref(),
        !args.no_wait,
        track.as_deref(),
        args.allow_dirty,
        args.allow_unsigned,
        args.force,
        &args.store_release.release()?,
    )
}

const SERVER_URL: &str = "server.url";

/// The lairport.toml key the build's server comes from: the profile's own, such as
/// `profiles.staging.server.url`, or the file's `server.url`.
fn server_key(project: &Project, profile: Option<&str>) -> Result<String> {
    // A config with a profile over it has no profiles left.
    let profiles = project.config_with(None)?.profiles;
    let names_server = |name: &&str| profiles.get(*name).and_then(|table| table.get("server")?.get("url")).is_some();
    Ok(match profile.filter(names_server) {
        Some(name) => format!("profiles.{name}.{SERVER_URL}"),
        None => SERVER_URL.to_owned(),
    })
}

/// How to give `key`, from [`server_key`], a server everyone reaches.
fn set_public_url(project: &Project, key: &str) -> String {
    if key == SERVER_URL {
        let file = project.config_file();
        return format!(
            "set your production URL with `lairport profiles set production --url https://acme.com` (server.url in {file})"
        );
    }
    format!("set the profile's public URL with `lairport config set {key} https://staging.acme.com`")
}

/// What makes `url` unfit for an app other people install: only this machine has it, or only its network.
fn unreachable(url: &str, platform: Platform) -> &'static str {
    match (on_this_machine(url), platform.is_phone()) {
        (true, true) => "which a phone cannot reach",
        (true, false) => "which other computers cannot reach",
        (false, _) => "which only devices on its own network can reach",
    }
}

/// Stops a build that loads this machine's own address, and a store build that loads one only its
/// network reaches. Any other build may load a company's server on its own network, so that's a
/// warning.
fn check_local_server(project: &Project, config: &Config, key: &str, platform: Platform, store: bool) -> Result<()> {
    let url = &config.server.url;
    let here = on_this_machine(url);
    if !here && !local_url(url) {
        return Ok(());
    }
    let why = unreachable(url, platform);
    if !here && !store {
        ui::warn(format!("{key} is {url}, {why}. For the stores, {}.", set_public_url(project, key)));
        return Ok(());
    }
    let help = if here {
        local_url_help(project, key, platform)
    } else {
        format!(
            "{}, or drop --release, --aab, and --submit to build for devices on that network",
            set_public_url(project, key)
        )
    };
    Err(miette!(code = "build::local_server_url", help = help, "{key} is {url}, {why}"))
}

/// A store build needs the server everyone who installs the app reaches: ask for it in a terminal
/// and save it as server.url, or say how to set it.
fn set_production_url(project: &Project, config: &Config, platform: Platform) -> Result<()> {
    let why = unreachable(&config.server.url, platform);
    let file = project.config_file();
    if !ui::interactive() {
        return Err(miette!(
            code = "build::local_server_url",
            help = "set your production URL with `lairport profiles set production --url https://acme.com`, or \
                    build with a profile that has one, such as `--profile staging`",
            "server.url in {file} is {}, {why}",
            config.server.url
        ));
    }
    ui::warn(format!("server.url in {file} is {}, {why}.", config.server.url));
    let url: String = ui::answer(
        cliclack::input("Your production URL")
            .placeholder("https://acme.com")
            .validate(|text: &String| {
                if !text.trim().starts_with("https://") {
                    Err("Use the https address of your server.")
                } else if local_url(text.trim()) {
                    Err("Only this machine or its network reaches that address. Use your server's public address.")
                } else {
                    Ok(())
                }
            })
            .interact(),
    )?;
    let url = url.trim().trim_end_matches('/');
    project.set_server_url(url)?;
    ui::success(format!("Set server.url to {url} in {file}."));
    Ok(())
}

/// A development build opens on a connect screen that can load any server, so it never goes to a store.
fn refuse_development_for_stores(config: &Config, store: bool) -> Result<()> {
    if store && config.server.connect.is_some() {
        return Err(miette!(
            code = "build::development_for_stores",
            help = "drop --release, --aab, and --submit to install it yourself, or build for the stores with your \
                    production server and no --profile",
            "a development build picks its server on the phone, so it can't go to the stores"
        ));
    }
    Ok(())
}

/// A quick tunnel's address stops working when `lairport dev` stops, and the next one differs, so
/// a build that loads it works for a few hours of testing at most. That's a warning, except for a
/// store build, which surely breaks for everyone who installs it.
fn check_quick_tunnel(project: &Project, config: &Config, key: &str, for_stores: bool) -> Result<()> {
    if !crate::tunnel::is_quick(&config.server.url) {
        return Ok(());
    }
    let mut fix = format!(
        "set {key} in {} to a server that stays up, such as your own tunnel's address in [dev] url",
        project.config_file()
    );
    if key == SERVER_URL {
        fix.push_str(", or give a profile one: `[profiles.staging]` with `server.url = \"https://staging.acme.com\"`");
    }
    if for_stores {
        return Err(miette!(
            code = "build::tunnel_server_url",
            help = fix,
            "{key} is {}, a quick tunnel that stops working when `lairport dev` stops, so a store build would break for everyone",
            config.server.url
        ));
    }
    ui::warn(format!(
        "{key} is {}, a quick tunnel: this build stops working when `lairport dev` stops. For builds you share, use a profile with a server that stays up.",
        config.server.url
    ));
    Ok(())
}

/// The store that takes the platform's builds.
pub(crate) fn store(platform: Platform) -> &'static str {
    if platform == Platform::Ios { "App Store Connect" } else { "Google Play" }
}

/// Whether this machine has the key that reads the platform's store.
pub(crate) fn has_store_key(config: &Config, platform: Platform) -> bool {
    match platform {
        Platform::Android => submit::play_key(&config.app.id, None).is_ok(),
        Platform::Ios => ApiKey::find().is_ok_and(|key| key.path.exists()),
        Platform::Desktop => false,
    }
}

/// The highest build number the platform's store has for the app, or 0 for none. For iOS, `version`
/// asks about the builds of one version only. `profile` is for the command an error suggests.
fn highest_in_store(config: &Config, platform: Platform, version: Option<&str>, profile: Option<&str>) -> Result<u64> {
    let id = &config.app.id;
    if platform != Platform::Ios {
        let account = ServiceAccount::read(&submit::play_key(id, profile)?)?;
        return Play::sign_in(&account)?.highest_version_code(id);
    }
    let store = AppStore::sign_in(&ApiKey::find()?)?;
    // A key of another team finds no app either, so this is not the same as an app without builds.
    let app = store.app_id(id)?.ok_or_else(|| {
        miette!(
            code = "submit::no_app",
            help = "create the app in App Store Connect, or use an API key of the team that has it",
            "App Store Connect has no app for {id}"
        )
    })?;
    store.highest_build(&app, version)
}

/// The highest build number in the store, when `number` is not above it. An iOS build number only
/// has to be new for its version.
pub(crate) fn taken(config: &Config, platform: Platform, number: u32) -> Result<Option<u64>> {
    let highest = highest_in_store(config, platform, Some(&config.app.version), None)?;
    Ok((u64::from(number) <= highest).then_some(highest))
}

/// The number `--build-number` gives this build, looked up in the store for `auto`; `None` leaves
/// `app.build`.
fn build_number(config: &Config, args: &BuildArgs) -> Result<Option<u32>> {
    match args.build_number {
        None => return Ok(None),
        Some(BuildNumber::Number(number)) => return Ok(Some(number)),
        Some(BuildNumber::Auto) => {}
    }
    let store = store(args.platform);
    ui::step(format!("Reading the highest build number from {store}..."));
    let highest = highest_in_store(config, args.platform, None, args.profile.as_deref()).map_err(|error| {
        let fix = error.help().map(|help| format!("{help}. Or ")).unwrap_or_default();
        miette!(
            code = "build::number_lookup_failed",
            help = format!("{fix}pass the number yourself, such as `--build-number 42`"),
            "cannot read the highest build number from {store}: {error}"
        )
    })?;
    let next = next_number(args.platform, highest).map_err(|help| {
        miette!(
            code = "build::no_higher_number",
            help = help,
            "{store} already has build {highest}, and build numbers end at {}",
            BuildNumber::HIGHEST
        )
    })?;
    Ok(Some(next.max(config.app.build)))
}

/// The build number after the store's `highest`, or how to go on when there is none.
pub(crate) fn next_number(platform: Platform, highest: u64) -> Result<u32, &'static str> {
    let next = u32::try_from(highest).ok().and_then(|highest| highest.checked_add(1));
    next.filter(|next| *next <= BuildNumber::HIGHEST).ok_or(match platform {
        Platform::Ios => {
            "raise app.version in lairport.toml, then pass `--build-number 1`: a new version may start again"
        }
        _ => "publish the app under a new app.id, because Google Play takes no higher number",
    })
}

/// Says before a long build that the store will refuse its number. A store that can't be read does
/// not stop the build.
fn warn_when_taken(project: &Project, config: &Config, platform: Platform, number: u32) {
    let store = store(platform);
    match taken(config, platform, number) {
        Ok(None) => {}
        Ok(Some(highest)) => {
            let taken = format!("This is build {number}, but {store} already has build {highest}");
            ui::warn(match next_number(platform, highest) {
                Ok(next) => format!(
                    "{taken}. Pass `--build-number auto`, or set `build = {next}` under [app] in {}.",
                    project.config_file()
                ),
                Err(help) => {
                    format!("{taken}, and build numbers end at {}. To go on, {help}.", BuildNumber::HIGHEST)
                }
            });
        }
        Err(error) => ui::warn(format!("Could not check whether {store} already has build {number}: {error}.")),
    }
}

/// The `tauri <platform> build` command for these arguments, after checking they make sense together.
/// `number` is the build number that replaces `app.build`.
pub fn tauri_build(project: &Project, config: &Config, args: &BuildArgs, number: Option<u32>) -> Result<Process> {
    let usage =
        |message: String, help: &str| miette!(code = "build::invalid_flags", help = help.to_owned(), "{message}");
    match args.platform {
        Platform::Android if args.simulator => {
            return Err(usage(
                "--simulator is for iOS".into(),
                "Android builds run on emulators and devices alike; drop --simulator",
            ));
        }
        Platform::Ios if args.apk || args.aab => {
            return Err(usage(
                "--apk and --aab are for Android".into(),
                "iOS builds produce an .ipa, or an .app with --simulator",
            ));
        }
        Platform::Desktop if args.simulator || args.apk || args.aab => {
            return Err(usage(
                "--simulator, --apk, and --aab are for phones".into(),
                "desktop builds produce this computer's installers; drop the flag",
            ));
        }
        _ => {}
    }

    refuse_development_for_stores(config, args.release || args.aab)?;
    if !args.debug && config.server.connect.is_none() {
        let key = server_key(project, args.profile.as_deref())?;
        check_local_server(project, config, &key, args.platform, args.release || args.aab)?;
        check_quick_tunnel(project, config, &key, args.release || args.aab)?;
    }

    let updates = args.platform == Platform::Desktop && config.plugins.updater;
    if updates && !is_debug(args) {
        updater::check_url(project, config)?;
    }
    let signing_env = match updates && updater::makes_update_files(&args.tauri_args, &project.native_dir()) {
        true => updater::signing_env(project, config)?,
        false => Vec::new(),
    };

    let signed_for_devices = args.platform == Platform::Ios && !args.simulator && !passes(args, "--no-sign");
    if signed_for_devices && config.ios.team_id.is_none() && std::env::var_os("APPLE_DEVELOPMENT_TEAM").is_none() {
        return Err(miette!(
            code = "build::no_team_id",
            help = format!(
                "set ios.team_id in {} to your 10-character Apple team ID (Membership details at \
                 https://developer.apple.com/account), or pass --simulator to build for the simulator",
                project.config_file()
            ),
            "iOS device builds must be signed by an Apple developer team"
        ));
    }

    if args.release && args.platform == Platform::Android {
        check_upload_key(config, args.profile.as_deref())?;
    }
    if args.release && args.platform == Platform::Desktop && cfg!(target_os = "macos") {
        macos::check_release(args, &macos::env, &project.native_dir())?;
    }

    let mut tauri: Vec<String> = Vec::new();
    if args.debug {
        tauri.push("--debug".into());
    }
    if args.simulator {
        let target = if cfg!(target_arch = "x86_64") { "x86_64" } else { "aarch64-sim" };
        tauri.extend(["--target".into(), target.into()]);
    }
    // Without either flag Tauri also makes an AAB, which a development build has no use for.
    let development = args.platform == Platform::Android && config.server.connect.is_some();
    if args.apk || (development && !args.aab && !passes(args, "--apk") && !passes(args, "--aab")) {
        tauri.push("--apk".into());
    }
    if args.aab || (args.release && args.platform == Platform::Android) {
        tauri.push("--aab".into());
    }
    if args.release {
        match args.platform {
            Platform::Ios => tauri.extend(["--export-method".into(), "app-store-connect".into()]),
            Platform::Android => {
                // Gradle refuses a target that is named twice.
                let named = |target: &str| {
                    args.tauri_args.iter().any(|arg| arg.strip_prefix("--target=").unwrap_or(arg) == target)
                };
                for target in config.release.android_targets.iter().filter(|target| !named(target.as_str())) {
                    tauri.extend(["--target".into(), target.as_str().into()]);
                }
            }
            // Desktop installers are release builds already.
            Platform::Desktop => {}
        }
    }
    if let Some(number) = number {
        let bundle = match args.platform {
            Platform::Ios => serde_json::json!({ "bundle": { "iOS": { "bundleVersion": number.to_string() } } }),
            Platform::Android => serde_json::json!({ "bundle": { "android": { "versionCode": number } } }),
            // Only macOS apps have a build number apart from their version.
            Platform::Desktop => serde_json::json!({ "bundle": { "macOS": { "bundleVersion": number.to_string() } } }),
        };
        tauri.extend(["--config".into(), bundle.to_string()]);
    }
    if !ui::interactive() {
        tauri.push("--ci".into());
    }
    tauri.extend(args.tauri_args.iter().cloned());

    let mut process = tauri::process(project, "build", &args.platform.tauri_args("build"));
    process.args.extend(tauri);
    process.env.extend(signing_env);
    if cfg!(target_os = "macos") && args.platform == Platform::Desktop && !passes(args, "--no-sign") {
        let (set, unset) = macos::tauri_env(&macos::env);
        process.env.extend(set);
        process.unset = unset;
    }
    Ok(process)
}

/// Whether `flag` is among the arguments passed on to Tauri, after `--`.
fn passes(args: &BuildArgs, flag: &str) -> bool {
    args.tauri_args.iter().any(|arg| arg == flag)
}

pub fn run(cwd: &Path, args: BuildArgs) -> Result<u8> {
    if args.store_release.is_set() && args.submit.is_none() {
        return Err(miette!(
            code = "build::release_without_submit",
            help = "add --cloud --submit to send the build, or pass them to `lairport submit android` after building",
            "--rollout, --notes, and --notes-file go with the release --submit makes"
        ));
    }
    if args.platform == Platform::Desktop && args.build_number == Some(BuildNumber::Auto) {
        return Err(miette!(
            code = "build::invalid_flags",
            help = "drop --build-number, or pass a number, such as `--build-number 42`",
            "--build-number auto is for Android and iOS; a desktop app has no store to read the highest number from"
        ));
    }
    let project = Project::find(cwd)?;
    // A cloud build's profile may be one from the dashboard, which the cloud lays over the file.
    let config = project.config_with(args.profile.as_deref().filter(|_| !args.cloud))?;
    if args.cloud {
        return cloud(&project, &config, &args);
    }
    let build_number = build_number(&config, &args)?;
    let build = tauri_build(&project, &config, &args, build_number)?;
    let number = build_number.unwrap_or(config.app.build);
    if args.release || args.aab {
        sync::show_config_warnings(&project, &config);
    }

    if args.dry_run {
        let mut steps = native::steps(&project, &config, args.platform);
        steps.push(build.display());
        ui::plan("lairport build would run:", &steps);
        return Ok(0);
    }

    match project.dev_state(args.platform.tauri()) {
        DevState::Stopped => {}
        DevState::Running(pid) => {
            return Err(miette!(
                code = "build::dev_running",
                help = "stop it with Ctrl+C in its terminal, then build again",
                "lairport dev (process {pid}) is running the app, and Tauri holds the build until it stops"
            ));
        }
        DevState::Orphaned(groups) => {
            let kill: Vec<String> = groups.iter().map(|group| format!("-{group}")).collect();
            return Err(miette!(
                code = "build::dev_orphaned",
                help = format!(
                    "stop them with `kill -- {}`, or run `lairport dev {}` again, which stops them first",
                    kill.join(" "),
                    args.platform.tauri()
                ),
                "a lairport dev that was killed left its processes running, and Tauri holds the build until they stop"
            ));
        }
    }

    if args.release && args.build_number != Some(BuildNumber::Auto) && has_store_key(&config, args.platform) {
        warn_when_taken(&project, &config, args.platform, number);
    }

    // Read before the build, which can take long enough for another commit, and before the sync, whose
    // own changes to the native files don't count.
    let git = crate::cloud::commit(&project.root);
    let plan = sync::plan(&project, &config, Some(args.platform))?;
    let other_profile = args.profile.as_deref().is_some_and(|name| name != PRODUCTION);
    let _restore = other_profile.then(|| sync::Restore::new(&project, &plan)).transpose()?;
    sync::write(&plan)?;
    let unpatched = native::prepare(&project, &config, args.platform)?;
    if !unpatched.is_empty() {
        return Err(native::template_changed(&project, &unpatched));
    }

    if cfg!(target_os = "macos")
        && args.platform == Platform::Desktop
        && macos::check_release(&args, &macos::env, &project.native_dir()).is_err()
    {
        ui::info(
            "This is a test build: without your Developer ID and Apple's notarization, other Macs ask people to allow \
             the app in Privacy & Security. `lairport doctor desktop --release` says what a release needs.",
        );
    }
    let started = SystemTime::now();
    let log = format!("build-{}", args.platform.tauri());
    if args.platform == Platform::Android {
        // Each Android plugin's build copies Tauri's Android library into its own folder, and with
        // several targets those copies can race and lose a file. A second run passes.
        // Upstream: not reported yet. Remove when Tauri's plugin build copies the library safely in
        // parallel builds.
        build.run_retrying(
            &project,
            &log,
            "failed to copy tauri-api to the plugin project",
            "A plugin's build lost a file while copying Tauri's Android library, which happens now and then. Building once more...",
        )?;
    } else {
        build.run_logged(&project, &log)?;
        if args.platform == Platform::Ios && sync::lost_url_types(&project, &config) {
            // Cargo keeps the result of the plugin's build script, so it does not run again.
            // Upstream: not reported yet. Remove when tauri-plugin-deep-link keeps the app's entries.
            ui::step(
                "The deep-link plugin's build replaced your CFBundleURLTypes in the Xcode project. Putting them back and building once more...",
            );
            sync::write(&sync::plan(&project, &config, Some(args.platform))?)?;
            build.run_logged(&project, &log)?;
            check_url_types(&project, &config)?;
        }
    }

    let outputs = match native::gen_dir(args.platform) {
        Some(dir) => {
            let dir = project.native_dir().join(dir);
            let mut found = outputs(&dir, started, &["app", "ipa", "apk", "aab"]);
            if args.platform == Platform::Android {
                // Gradle leaves a file alone when nothing in it changed, so it is older than this build.
                for (extension, other) in [("apk", "--aab"), ("aab", "--apk")] {
                    let asked = |flag: &str| build.args.iter().any(|arg| arg == flag);
                    let made = asked(&format!("--{extension}")) || !asked(other);
                    if made && !found.iter().any(|path| path.extension().is_some_and(|ext| ext == extension)) {
                        found.extend(newest(&dir.join("app/build/outputs"), extension, is_debug(&args)));
                    }
                }
            }
            found
        }
        None => {
            let dir = bundle_dir(&project, &args);
            let mut found = outputs(&dir, started, &DESKTOP_BUNDLES);
            // On Linux, Tauri also writes a pacman PKGBUILD beside the archive it installs.
            let pkgbuild = dir.join("pacman/PKGBUILD");
            if std::fs::metadata(&pkgbuild).and_then(|meta| meta.modified()).is_ok_and(|modified| modified >= started) {
                found.push(pkgbuild);
            }
            found
        }
    };
    let update = match args.platform == Platform::Desktop && config.plugins.updater {
        true => {
            let dir = bundle_dir(&project, &args);
            updater::describe(&config, &dir, &self::outputs(&dir, started, &["sig"]), tauri_target(&args))?
        }
        false => updater::Update::default(),
    };
    ui::err_line("");
    let system = built_for(&args);
    ui::success(match args.platform {
        Platform::Desktop => format!("Built the desktop app for {system}."),
        _ => format!("Built {} {} (build {number}) for {system}.", config.app.name, config.app.version),
    });
    ui::data("artifacts", outputs.iter().map(|output| ui::relative(output, &project.root)).collect::<Vec<_>>());
    if !update.descriptions.is_empty() {
        let files = update.descriptions.iter().map(|file| ui::relative(file, &project.root)).collect::<Vec<_>>();
        ui::data("update_files", files);
    }
    for output in outputs.iter().chain(&update.descriptions) {
        ui::err_line(format_args!("  {}", ui::cyan(ui::relative(output, &project.root))));
    }
    let finished: Vec<&PathBuf> = outputs
        .iter()
        .filter(|output| output.extension().is_some_and(|ext| ["aab", "apk", "ipa"].iter().any(|kept| ext == *kept)))
        .collect();
    if args.platform.is_phone() && !finished.is_empty() {
        let record = BuildRecord {
            file: String::new(),
            sha256: String::new(),
            platform: args.platform.tauri().to_owned(),
            app_id: config.app.id.clone(),
            profile: args.profile.clone().unwrap_or_else(|| PRODUCTION.to_owned()),
            server_url: config.server.url.clone(),
            version: config.app.version.clone(),
            build: number,
            store: for_stores(&config, &args),
            commit: git["sha"].as_str().map(str::to_owned),
            dirty: git["dirty"] == true,
        };
        let kept = artifact::keep(&project, &finished, &record)?;
        ui::info(format!("Kept a copy in {}, with a record of this build.", ui::relative(&kept, &project.root)));
    }
    if args.platform == Platform::Android
        && (args.apk || config.server.connect.is_some())
        && outputs.iter().any(|output| {
            output.file_name().and_then(|n| n.to_str()).is_some_and(|name| name.ends_with("-unsigned.apk"))
        })
    {
        let flag = crate::commands::credentials::profile_flag(args.profile.as_deref());
        ui::warn(format!(
            "This APK is unsigned, so Android won't install it as built. Sign it with `apksigner` / a debug key, run `lairport credentials android create{flag}` for release signing, or use `lairport build android --cloud{flag}`."
        ));
    }
    if args.platform == Platform::Ios && args.simulator {
        ui::err_line(format_args!(
            "  {}",
            ui::dim("Drag the .app onto a running simulator, or run `lairport dev ios` for live reload.")
        ));
    }
    if let Some(pacman) = outputs.iter().find(|output| output.ends_with("PKGBUILD")).and_then(|path| path.parent()) {
        ui::err_line(format_args!(
            "  {}",
            ui::dim(format!(
                "On Arch Linux, run `makepkg -si` in {} to install it.",
                ui::relative(pacman, &project.root)
            ))
        ));
    }
    if for_one_kind_of_mac(&system) {
        ui::err_line(format_args!(
            "  {}",
            ui::dim("To cover both kinds of Mac, run `lairport build desktop -- --target universal-apple-darwin`.")
        ));
    }
    if let Some(warning) = replaced_server(&project, &config, &args) {
        ui::warn(warning);
    }
    if !update.descriptions.is_empty() {
        updater::say_how_to_publish(&project, &config, &update);
    }
    Ok(0)
}

/// Stops when the iOS app was built without its own `CFBundleURLTypes`, and puts them back in the
/// Xcode project for the next build.
fn check_url_types(project: &Project, config: &Config) -> Result<()> {
    if !sync::lost_url_types(project, config) {
        return Ok(());
    }
    sync::write(&sync::plan(project, config, Some(Platform::Ios))?)?;
    Err(miette!(
        code = "build::lost_url_types",
        help = "run the same `lairport build ios` again; your entries are back in the Xcode project",
        "the deep-link plugin's build replaced `CFBundleURLTypes` from [ios.info_plist] in {}, so this app does not open those links",
        project.config_file()
    ))
}

/// Whether a store may get this build: it isn't a debug or development build, everyone can reach
/// its server, and on iOS it is signed for the App Store.
fn for_stores(config: &Config, args: &BuildArgs) -> bool {
    let everyone_reaches_it = config.server.connect.is_none()
        && !local_url(&config.server.url)
        && !crate::tunnel::is_quick(&config.server.url);
    let signed = args.platform != Platform::Ios || (args.release && !passes(args, "--no-sign"));
    everyone_reaches_it && signed && !is_debug(args)
}

/// Whether this is a debug build, by Lairport's flag or one passed on to Tauri.
fn is_debug(args: &BuildArgs) -> bool {
    args.debug || passes(args, "--debug") || passes(args, "-d")
}

/// The Rust target passed on to Tauri, such as `x86_64-pc-windows-msvc` for Windows installers
/// built elsewhere.
fn tauri_target(args: &BuildArgs) -> Option<&str> {
    args.tauri_args.iter().enumerate().find_map(|(index, arg)| match arg.as_str() {
        "--target" | "-t" => args.tauri_args.get(index + 1).map(String::as_str),
        arg => arg.strip_prefix("--target="),
    })
}

/// What the build runs on: the phone's platform, or the desktop system and chip, such as
/// `macOS (Apple silicon)`, from the target passed on to Tauri or else this computer.
fn built_for(args: &BuildArgs) -> String {
    if args.platform != Platform::Desktop {
        return args.platform.name().to_owned();
    }
    let target = tauri_target(args);
    let system = match target {
        Some(target) if target.contains("windows") => "Windows",
        Some(target) if target.contains("apple") => "macOS",
        Some(target) if target.contains("linux") => "Linux",
        _ => args.platform.name(),
    };
    let chip = target.map_or(std::env::consts::ARCH, |target| target.split('-').next().unwrap_or(target));
    let chip = match (system, chip) {
        ("macOS", "aarch64") => "Apple silicon",
        ("macOS", "x86_64") => "Intel",
        (_, "aarch64") => "ARM64",
        (_, "x86_64") => "x64",
        (_, other) => other,
    };
    format!("{system} ({chip})")
}

/// Whether a build for `system`, as `built_for` names it, leaves out the other kind of Mac.
fn for_one_kind_of_mac(system: &str) -> bool {
    ["macOS (Apple silicon)", "macOS (Intel)"].contains(&system)
}

/// The warning after a desktop build whose app has the name of the server's binary, and so took
/// its place in the Cargo target directory. With a target, Cargo keeps the app in its own folder.
fn replaced_server(project: &Project, config: &Config, args: &BuildArgs) -> Option<String> {
    let name = config.binary_name();
    if args.platform != Platform::Desktop || tauri_target(args).is_some() || name != project.package_name {
        return None;
    }
    let bundles = bundle_dir(project, args);
    // In a Cargo workspace of its own, the app can have its own folder too.
    if bundles.starts_with(project.native_dir()) {
        return None;
    }
    let app = bundles.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let build = if is_debug(args) { "cargo build" } else { "cargo build --release" };
    Some(format!(
        "{} is now the desktop app. Run `{build}` before you copy the server from there.",
        ui::relative(&app, &project.root)
    ))
}

/// The installers and app bundles `tauri build` writes for each desktop: `.deb`, `.rpm`, and
/// `.AppImage` on Linux (and a pacman `PKGBUILD`, listed apart), `.app` and `.dmg` on macOS, and
/// `.msi` and the NSIS `-setup.exe` on Windows.
const DESKTOP_BUNDLES: [&str; 7] = ["deb", "rpm", "AppImage", "app", "dmg", "msi", "exe"];

/// Where `tauri build` writes the desktop bundles: `release/bundle` in the native app's Cargo target
/// directory, under the `--target` passed on to Tauri, such as `x86_64-pc-windows-msvc` for Windows
/// installers built elsewhere.
fn bundle_dir(project: &Project, args: &BuildArgs) -> PathBuf {
    let mut dir = target_dir(project)
        .or_else(|| std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from))
        .unwrap_or_else(|| project.path("target"));
    if let Some(target) = tauri_target(args) {
        dir.push(target);
    }
    dir.join(if is_debug(args) { "debug" } else { "release" }).join("bundle")
}

/// The target directory Cargo names for the native app, whose workspace and settings can move it.
fn target_dir(project: &Project) -> Option<PathBuf> {
    let metadata = tauri::cargo_metadata(project, &[])?;
    let dir = PathBuf::from(metadata["target_directory"].as_str()?);
    // Cargo resolves links, as in macOS's /tmp.
    let root = project.root.canonicalize().ok()?;
    Some(dir.strip_prefix(root).map(|inside| project.root.join(inside)).unwrap_or(dir))
}

/// Fails before a long build when Google Play would reject the bundle for being unsigned. Reads
/// the upload key the same way the Gradle block `sync` writes does: the key file in the home
/// directory, overridden by `ANDROID_KEYSTORE` and friends.
pub(crate) fn check_upload_key(config: &Config, profile: Option<&str>) -> Result<()> {
    // `HOME`, or `USERPROFILE` on Windows, like the Gradle block's `user.home`.
    let home = std::env::home_dir().unwrap_or_default();
    let key_file = home.join(config.android_key_file());
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(&key_file) {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            ui::warn(format!(
                "~/{} holds your keystore password but other users can read it. Run `chmod 600 ~/{}`.",
                config.android_key_file(),
                config.android_key_file()
            ));
        }
    }
    // Read as Gradle's java.util.Properties does, escapes and all (catalog BLD-08).
    let mut properties = lairport_config::parse_properties(&std::fs::read_to_string(&key_file).unwrap_or_default());
    for (env, key) in ANDROID_SIGNING_ENV {
        if let Ok(value) = std::env::var(env) {
            properties.push((key.to_owned(), value));
        }
    }
    let get = |key: &str| properties.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str());

    let key_file = format!("~/{}", config.android_key_file());
    let Some(store) = get("storeFile") else {
        let keystore = key_file.replace(".properties", ".jks");
        return Err(miette!(
            code = "build::no_upload_key",
            help = format!(
                "run `lairport credentials android create{}`, which writes {keystore} and {key_file}. \
                 In CI, set ANDROID_KEYSTORE, ANDROID_KEYSTORE_PASSWORD, and ANDROID_KEY_ALIAS instead",
                crate::commands::credentials::profile_flag(profile)
            ),
            "Android release builds must be signed with an upload key"
        ));
    };
    let store_path = Path::new(store);
    if store_path.is_absolute() && !store_path.exists() {
        return Err(miette!(
            code = "build::no_upload_key",
            help = format!("fix storeFile in {key_file}, or ANDROID_KEYSTORE"),
            "the upload keystore {store} does not exist"
        ));
    }
    let missing: Vec<&str> = ["storePassword", "keyAlias"].into_iter().filter(|key| get(key).is_none()).collect();
    if !missing.is_empty() {
        return Err(miette!(
            code = "build::no_upload_key",
            help = format!(
                "add {} to {key_file}, or set ANDROID_KEYSTORE_PASSWORD and ANDROID_KEY_ALIAS",
                missing.join(" and ")
            ),
            "the upload key is missing its {}",
            missing.join(" and ")
        ));
    }
    Ok(())
}

/// The files under `dir` with one of `extensions` written since `since`, newest first.
fn outputs(dir: &Path, since: SystemTime, extensions: &[&str]) -> Vec<PathBuf> {
    fn walk(dir: &Path, since: SystemTime, extensions: &[&str], found: &mut Vec<(SystemTime, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_output = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| extensions.contains(&ext));
            let modified = entry.metadata().and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            if is_output {
                if modified >= since {
                    found.push((modified, path));
                }
            // Gradle's intermediate bundles, and the AppImage tools Tauri downloads, are not outputs.
            } else if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && !["intermediates", "tools"].iter().any(|skip| entry.file_name() == *skip)
            {
                walk(&path, since, extensions, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, since, extensions, &mut found);
    found.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    found.into_iter().map(|(_, path)| path).collect()
}

/// The newest debug or release build with this extension under `dir`.
fn newest(dir: &Path, extension: &str, debug: bool) -> Option<PathBuf> {
    // Only the build output's own folders say debug, such as `universalDebug`; the project may
    // live anywhere, such as in ~/debug.
    let says_debug =
        |path: &Path| path.strip_prefix(dir).unwrap_or(path).to_string_lossy().to_lowercase().contains("debug");
    outputs(dir, SystemTime::UNIX_EPOCH, &[extension]).into_iter().find(|path| says_debug(path) == debug)
}

/// The ways past `build::local_server_url`: a public URL for `key`, `dev` to try the app, or a debug
/// build, which keeps the local URL.
fn local_url_help(project: &Project, key: &str, platform: Platform) -> String {
    let p = platform.tauri();
    let public = set_public_url(project, key);
    // A development profile with a server.url of its own doesn't pick its server on the phone.
    let mut help = if key == format!("profiles.{DEVELOPMENT}.{SERVER_URL}") {
        public
    } else {
        format!(
            "make a development build, which picks its server on the phone, with \
             `lairport build {p} --profile development`, or {public}"
        )
    };
    help.push_str(&format!(".\nTo try the app instead, run `lairport dev {p}`"));
    if platform.is_phone() {
        help.push_str(&format!(", or `lairport dev {p} --tunnel` for a public HTTPS address"));
    }
    help.push_str(&format!(".\n`lairport build {p} --debug` makes a test build that keeps the local URL"));
    if platform == Platform::Android {
        help.push_str("; a phone reaches it only over USB, through `adb reverse`");
    }
    help.push('.');
    help
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use lairport_config::Config;

    use super::{built_for, bundle_dir, check_url_types, for_one_kind_of_mac, newest, replaced_server};
    use crate::project::Project;
    use crate::{BuildArgs, Cli, Command};

    fn build(args: &str) -> BuildArgs {
        match Cli::parse_from(format!("lairport build {args}").split(' ')).command {
            Command::Build(args) => args,
            _ => unreachable!(),
        }
    }

    #[test]
    fn url_types_a_plugins_build_replaced_are_put_back() {
        let root = tempfile::tempdir().unwrap();
        let project = Project { root: root.path().into(), package_name: "acme".into() };
        let config = Config::parse(
            r#"
            app = { id = "com.acme.app", name = "Acme" }
            server = { url = "https://acme.com" }
            deep_links = { schemes = ["acme"] }
            ios = { info_plist = { CFBundleURLTypes = [{ CFBundleURLSchemes = ["fb123"] }] } }
            "#,
            "lairport.toml",
        )
        .unwrap();
        let folder = project.native_dir().join("gen/apple/acme_iOS");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(project.native_dir().join("Cargo.toml"), "[package]\nname = \"acme-native\"\n").unwrap();
        let info = folder.join("Info.plist");
        // As the plugin's build script leaves it: only the schemes of `deep_links`.
        let schemes = serde_json::json!({ "CFBundleURLTypes": [
            { "CFBundleURLSchemes": ["acme"], "CFBundleURLName": "$(PRODUCT_BUNDLE_IDENTIFIER).acme" },
        ] });
        plist::to_file_xml(&info, &schemes).unwrap();

        let error = check_url_types(&project, &config).unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "build::lost_url_types");
        let types = plist::from_file::<_, serde_json::Value>(&info).unwrap()["CFBundleURLTypes"].clone();
        assert_eq!(types[0]["CFBundleURLSchemes"][0], "acme");
        assert_eq!(types[1]["CFBundleURLSchemes"][0], "fb123");
        check_url_types(&project, &config).unwrap();

        // An app with no entries of its own has none to lose.
        let mut plain = config.clone();
        plain.ios.info_plist.clear();
        plist::to_file_xml(&info, &serde_json::json!({})).unwrap();
        check_url_types(&project, &plain).unwrap();
    }

    #[test]
    fn a_desktop_build_names_the_computers_it_runs_on() {
        let here = built_for(&build("desktop"));
        let chip = match (cfg!(target_os = "macos"), cfg!(target_arch = "aarch64")) {
            (true, true) => "Apple silicon",
            (true, false) => "Intel",
            (false, true) => "ARM64",
            (false, false) => "x64",
        };
        assert_eq!(here, format!("{} ({chip})", crate::Platform::Desktop.name()));
        for (target, system) in [
            ("--target universal-apple-darwin", "macOS (universal)"),
            ("--target aarch64-apple-darwin", "macOS (Apple silicon)"),
            ("-t x86_64-apple-darwin", "macOS (Intel)"),
            ("--target x86_64-pc-windows-msvc", "Windows (x64)"),
            ("--target=aarch64-pc-windows-msvc", "Windows (ARM64)"),
            ("--target x86_64-unknown-linux-gnu", "Linux (x64)"),
            ("--target aarch64-unknown-linux-gnu", "Linux (ARM64)"),
        ] {
            assert_eq!(built_for(&build(&format!("desktop -- {target}"))), system);
        }
        assert_eq!(built_for(&build("android -- --target aarch64")), "Android");
    }

    #[test]
    fn only_a_build_for_one_kind_of_mac_points_to_the_universal_target() {
        assert!(for_one_kind_of_mac("macOS (Apple silicon)"));
        assert!(for_one_kind_of_mac("macOS (Intel)"));
        assert!(!for_one_kind_of_mac("macOS (universal)"));
        assert!(!for_one_kind_of_mac("Linux (x64)"));
    }

    #[test]
    fn a_desktop_app_with_the_servers_name_warns_that_it_replaced_the_server() {
        let mut config = Config::parse(
            "[app]\nname = \"Receipts\"\nid = \"com.acme.receipts\"\n\n[server]\nurl = \"https://acme.com\"\n",
            "lairport.toml",
        )
        .unwrap();
        let project = Project { root: "/work/receipts".into(), package_name: "receipts".into() };
        let warning = |config: &Config, args: &str| replaced_server(&project, config, &build(args));

        let exe = std::env::consts::EXE_SUFFIX;
        let release = warning(&config, "desktop").unwrap();
        assert!(release.contains(&format!("release/receipts{exe} is now the desktop app. ")), "{release}");
        assert!(release.contains("Run `cargo build --release` before you copy the server"), "{release}");
        for debug in ["desktop --debug", "desktop -- --debug"] {
            let debug = warning(&config, debug).unwrap();
            assert!(debug.contains(&format!("debug/receipts{exe} is now the desktop app. ")), "{debug}");
            assert!(debug.contains("Run `cargo build` before"), "{debug}");
        }
        assert_eq!(warning(&config, "desktop -- --target x86_64-pc-windows-msvc"), None);
        assert_eq!(warning(&config, "android"), None);

        config.app.name = "Acme Receipts".into();
        assert_eq!(warning(&config, "desktop"), None);
    }

    #[test]
    fn a_server_in_a_virtual_workspace_is_known_by_its_own_name() {
        let app = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(app.path().join("server")).unwrap();
        std::fs::write(app.path().join("Cargo.toml"), "[workspace]\nmembers = [\"server\"]\n").unwrap();
        let manifest = "[package]\nname = \"receipts\"\n\n[dependencies]\nlaravel-rust = \"0.8\"\n";
        std::fs::write(app.path().join("server/Cargo.toml"), manifest).unwrap();
        std::fs::write(app.path().join("lairport.toml"), "").unwrap();
        let warning = |name: &str| {
            let toml = format!(
                "[app]\nname = \"{name}\"\nid = \"com.acme.receipts\"\n\n[server]\nurl = \"https://acme.com\"\n"
            );
            let config = Config::parse(&toml, "lairport.toml").unwrap();
            replaced_server(&Project::find(app.path()).unwrap(), &config, &build("desktop"))
        };
        assert!(warning("Receipts").is_some());
        assert_eq!(warning("App"), None);
    }

    #[test]
    fn desktop_bundles_are_where_cargo_builds_the_native_app() {
        if std::env::var_os("CARGO_TARGET_DIR").is_some() {
            return;
        }
        let app = tempfile::tempdir().unwrap();
        let native = app.path().join("apps/native");
        std::fs::create_dir_all(native.join("src")).unwrap();
        std::fs::write(native.join("src/lib.rs"), "").unwrap();
        let manifest = "[package]\nname = \"native\"\nversion = \"0.1.0\"\n";
        std::fs::write(native.join("Cargo.toml"), manifest).unwrap();
        let project = Project { root: app.path().into(), package_name: "receipts".into() };
        let bundles = || bundle_dir(&project, &build("desktop"));
        let config = Config::parse(
            "[app]\nname = \"Receipts\"\nid = \"com.acme.receipts\"\n\n[server]\nurl = \"https://acme.com\"\n",
            "lairport.toml",
        )
        .unwrap();

        std::fs::write(app.path().join("Cargo.toml"), "[workspace]\nmembers = [\"apps/native\"]\n").unwrap();
        assert_eq!(bundles(), app.path().join("target/release/bundle"));
        assert!(replaced_server(&project, &config, &build("desktop")).is_some());

        // An app inside a parent workspace builds into the parent's folder.
        let parent = Project { root: app.path().join("apps"), package_name: "receipts".into() };
        std::fs::rename(&native, app.path().join("native")).unwrap();
        std::fs::create_dir_all(app.path().join("apps/apps")).unwrap();
        std::fs::rename(app.path().join("native"), app.path().join("apps/apps/native")).unwrap();
        std::fs::write(app.path().join("Cargo.toml"), "[workspace]\nmembers = [\"apps/apps/native\"]\n").unwrap();
        // Cargo names the folder as it found it: on Windows a short name such as RUNNER~1, which
        // `canonicalize` spells out in full.
        let shared = app.path().join("target/release/bundle");
        std::fs::create_dir_all(&shared).unwrap();
        let found = bundle_dir(&parent, &build("desktop"));
        assert_eq!(found.canonicalize().unwrap(), shared.canonicalize().unwrap());
        std::fs::rename(app.path().join("apps/apps/native"), &native).unwrap();

        std::fs::write(app.path().join("Cargo.toml"), "[workspace]\nexclude = [\"apps/native\"]\n").unwrap();
        std::fs::write(native.join("Cargo.toml"), format!("{manifest}\n[workspace]\n")).unwrap();
        assert_eq!(bundles(), native.join("target/release/bundle"));
        assert_eq!(replaced_server(&project, &config, &build("desktop")), None);
    }

    #[test]
    fn the_newest_release_build_is_found_in_a_project_whose_path_says_debug() {
        let home = tempfile::Builder::new().prefix("debug-tools").tempdir().unwrap();
        let out = home.path().join("gen/android/app/build/outputs");
        for build in ["universalRelease", "universalDebug"] {
            std::fs::create_dir_all(out.join("bundle").join(build)).unwrap();
            std::fs::write(out.join("bundle").join(build).join("app.aab"), "").unwrap();
        }
        assert_eq!(newest(&out, "aab", false), Some(out.join("bundle/universalRelease/app.aab")));
        assert_eq!(newest(&out, "aab", true), Some(out.join("bundle/universalDebug/app.aab")));
        assert_eq!(newest(&out, "apk", false), None);
    }
}
