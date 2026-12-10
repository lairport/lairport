//! `lairport build`: builds the app for a simulator, a device, the stores, or this
//! computer's desktop on this machine, wrapping `tauri <platform> build`, or `tauri build` for
//! the desktop installers.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lairport_config::{ANDROID_SIGNING_ENV, Config};
use miette::{IntoDiagnostic, Result, miette};

use crate::commands::sync;
use crate::process::Process;
use crate::project::{DEV_URL_VAR, DEVELOPMENT, DevState, PRODUCTION, Project};
use crate::{BuildArgs, DesktopTarget, Platform, native, tauri, ui};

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
    if let Some(version) = project.outdated_laravel_rust() {
        return Err(miette!(
            code = "build::laravel_rust_outdated",
            help = format!("upgrade first: {}", crate::project::laravel_rust_upgrade()),
            "this app uses laravel-rust {version}, and lairport works with {}",
            crate::project::laravel_rust_range()
        ));
    }
    let store = args.release || args.aab;
    let mut profile = args.profile.clone();
    // The profile's server.url, when this machine can tell it; the cloud checks a dashboard profile's.
    let local = |profile: Option<&str>| match profile {
        None | Some(PRODUCTION) => true,
        Some(DEVELOPMENT) => config.profiles.contains_key(DEVELOPMENT) || project.development_url(config).is_some(),
        Some(name) => config.profiles.contains_key(name),
    };
    if local(profile.as_deref()) && is_local(&project.config_with(profile.as_deref())?) {
        profile = Some(pick_server(project, config, args.platform, store)?);
    }
    let built = match profile.as_deref() {
        name if local(name) => project.config_with(name)?,
        _ => config.clone(),
    };
    check_quick_tunnel(project, &built, args.release || args.aab)?;
    // The cloud installs with `npm ci`, which refuses a lockfile that doesn't match package.json.
    // Say so here rather than after an upload and a queued build.
    if crate::tauri::PackageManager::detect(&project.root) == crate::tauri::PackageManager::Npm {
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
        let mut targets = vec![DesktopTarget::Linux, DesktopTarget::Windows];
        if !args.target.is_empty() {
            targets.retain(|target| args.target.contains(target));
        }
        let systems = match targets.as_slice() {
            [DesktopTarget::Linux] => "Linux installers",
            [DesktopTarget::Windows] => "Windows installers",
            _ => "Linux and Windows installers",
        };
        ui::info(format!("Lairport Cloud builds the {systems} unsigned."));
        crate::cloud::Kind::Desktop(targets)
    } else {
        ui::warn("Cloud builds are in beta, so expect rough edges.");
        crate::cloud::Kind::Android(if args.aab || args.release || args.submit.is_some() { "aab" } else { "apk" })
    };
    // The prompt may have saved a new server.url, which the build reports to the cloud.
    let config = &project.config()?;
    let track = args.submit.as_ref().map(|track| {
        track.clone().unwrap_or_else(|| {
            serde_json::to_value(config.release.play_track)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "internal".into())
        })
    });
    crate::cloud::build(
        project,
        config,
        kind,
        args.build_number,
        profile.as_deref().filter(|name| *name != PRODUCTION),
        args.environment.as_deref(),
        !args.no_wait,
        track.as_deref(),
    )
}

fn is_local(config: &Config) -> bool {
    matches!(config.server_host().as_str(), "localhost" | "127.0.0.1")
}

/// Whether `url` points at this machine or its local network, which a built app can't reach.
fn local_url(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.rsplit_once(':').map_or(authority, |(host, _)| host),
    }
    .to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") || host.is_empty() {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            ip.is_loopback() || ip.is_private() || ip.is_unspecified() || ip.is_link_local()
        }
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => false,
    }
}

/// What a cloud build loads when server.url is this machine, which a phone can't reach: your
/// tunnel, a profile, or a production URL you set now. A store build needs the production URL.
fn pick_server(project: &Project, config: &Config, platform: Platform, store: bool) -> Result<String> {
    let who = if platform.is_phone() { "a phone" } else { "other computers" };
    let file = project.config_file();
    let tunnel = project.development_url(config).filter(|_| !store);
    let refuse = || {
        let mut fixes =
            vec!["set your production URL with `lairport profiles set production --url https://acme.com`".to_owned()];
        if !store {
            fixes.push("build with your tunnel: `lairport profiles set development --url https://dev.acme.com`, then `--profile development`".into());
            fixes
                .push("build with another profile, such as `--profile staging`; `lairport profiles` lists them".into());
        }
        miette!(
            code = "build::local_server_url",
            help = fixes.join(", or "),
            "server.url in {file} is {}, which {who} cannot reach",
            config.server.url
        )
    };
    if !ui::interactive() {
        // Only the tunnel in your own environment: a `[dev] url` committed for the team would
        // point a CI build at someone's laptop.
        let Some((url, from)) = tunnel.clone().filter(|(_, from)| *from == DEV_URL_VAR) else { return Err(refuse()) };
        ui::info(format!(
            "server.url is {}, so this build loads your tunnel at {url}, from {from}.",
            config.server.url
        ));
        return Ok(DEVELOPMENT.to_owned());
    }
    ui::warn(format!("server.url in {file} is {}, which {who} cannot reach.", config.server.url));
    let mut choice = cliclack::select("What should this build load?");
    if let Some((url, _)) = &tunnel {
        choice = choice.item(DEVELOPMENT.to_owned(), "Your tunnel", url.clone());
    }
    if !store {
        // A profile without its own server.url loads this machine too, so it isn't offered.
        for (name, table) in config.profiles.iter().filter(|(name, _)| name.as_str() != DEVELOPMENT) {
            let url = table.get("server").and_then(|server| server.get("url")).and_then(|url| url.as_str());
            if let Some(url) = url.filter(|url| !local_url(url)) {
                choice = choice.item(name.clone(), format!("The {name} profile"), url.to_owned());
            }
        }
    }
    choice = choice.item(PRODUCTION.to_owned(), "Set your production URL", format!("saved as server.url in {file}"));
    let picked = choice.interact().into_diagnostic()?;
    if picked == PRODUCTION {
        let url: String = cliclack::input("Your production URL")
            .placeholder("https://acme.com")
            .validate(|text: &String| {
                if !text.trim().starts_with("https://") {
                    Err("Use the https address of your server.")
                } else if local_url(text.trim()) {
                    Err("That address is this machine, which phones can't reach. Use your server's public address.")
                } else {
                    Ok(())
                }
            })
            .interact()
            .into_diagnostic()?;
        project.set_server_url(url.trim().trim_end_matches('/'))?;
        ui::success(format!("Set server.url to {} in {file}.", url.trim().trim_end_matches('/')));
    }
    Ok(picked)
}

/// A quick tunnel's address stops working when `lairport dev` stops, and the next one differs, so
/// a build that loads it works for a few hours of testing at most. That's a warning, except for a
/// store build, which surely breaks for everyone who installs it.
fn check_quick_tunnel(project: &Project, config: &Config, for_stores: bool) -> Result<()> {
    if !crate::tunnel::is_quick(&config.server_host()) {
        return Ok(());
    }
    let fix = format!(
        "set server.url in {} to a server that stays up, such as your own tunnel's address in [dev] url, or give a \
         profile one: `[profiles.staging]` with `server.url = \"https://staging.acme.com\"`",
        project.config_file()
    );
    if for_stores {
        return Err(miette!(
            code = "build::tunnel_server_url",
            help = fix,
            "server.url is {}, a quick tunnel that stops working when `lairport dev` stops, so a store build would break for everyone",
            config.server.url
        ));
    }
    ui::warn(format!(
        "server.url is {}, a quick tunnel: this build stops working when `lairport dev` stops. For builds you share, use a profile with a server that stays up.",
        config.server.url
    ));
    Ok(())
}

/// The `tauri <platform> build` command for these arguments, after checking they make sense together.
pub fn tauri_build(project: &Project, config: &Config, args: &BuildArgs) -> Result<Process> {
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

    let host = config.server_host();
    if !args.debug && (host == "localhost" || host == "127.0.0.1") {
        let who = if args.platform.is_phone() { "a phone" } else { "other computers" };
        return Err(miette!(
            code = "build::local_server_url",
            help = local_url_help(project, args.platform),
            "server.url is {}, which {who} cannot reach",
            config.server.url
        ));
    }
    if !args.debug {
        check_quick_tunnel(project, config, args.release || args.aab)?;
    }

    let device_build = args.platform == Platform::Ios && !args.simulator;
    if device_build && config.ios.team_id.is_none() && std::env::var_os("APPLE_DEVELOPMENT_TEAM").is_none() {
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
        check_upload_key(config)?;
    }

    let mut tauri: Vec<String> = Vec::new();
    if args.debug {
        tauri.push("--debug".into());
    }
    if args.simulator {
        let target = if cfg!(target_arch = "x86_64") { "x86_64" } else { "aarch64-sim" };
        tauri.extend(["--target".into(), target.into()]);
    }
    if args.apk {
        tauri.push("--apk".into());
    }
    if args.aab || (args.release && args.platform == Platform::Android) {
        tauri.push("--aab".into());
    }
    if args.release {
        match args.platform {
            Platform::Ios => tauri.extend(["--export-method".into(), "app-store-connect".into()]),
            Platform::Android => {
                for target in &config.release.android_targets {
                    tauri.extend(["--target".into(), target.as_str().into()]);
                }
            }
            // Desktop installers are release builds already; Tauri signs them when its signing
            // variables, such as APPLE_SIGNING_IDENTITY, are set.
            Platform::Desktop => {}
        }
    }
    if let Some(number) = args.build_number {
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
    // Tauri notarizes whenever it finds these, such as the App Store Connect key that `submit ios`
    // uses, and Apple refuses to notarize an ad-hoc signature.
    if signs_ad_hoc(args) {
        process.unset = NOTARIZATION_ENV
            .iter()
            .filter(|name| std::env::var_os(name).is_some())
            .map(|name| (*name).to_owned())
            .collect();
    }
    Ok(process)
}

/// The variables Tauri notarizes the macOS app with.
const NOTARIZATION_ENV: [&str; 6] =
    ["APPLE_ID", "APPLE_PASSWORD", "APPLE_TEAM_ID", "APPLE_API_KEY", "APPLE_API_ISSUER", "APPLE_API_KEY_PATH"];

/// Whether Tauri signs the macOS app with the generated ad-hoc identity, because neither of
/// Tauri's Developer ID variables is set and `--no-sign` doesn't skip signing altogether.
fn signs_ad_hoc(args: &BuildArgs) -> bool {
    cfg!(target_os = "macos")
        && args.platform == Platform::Desktop
        && !args.tauri_args.iter().any(|arg| arg == "--no-sign")
        && ["APPLE_SIGNING_IDENTITY", "APPLE_CERTIFICATE"]
            .iter()
            .all(|name| std::env::var_os(name).is_none_or(|value| value.is_empty()))
}

pub fn run(cwd: &Path, args: BuildArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    // A cloud build's profile may be one from the dashboard, which the cloud lays over the file.
    let config = project.config_with(args.profile.as_deref().filter(|_| !args.cloud))?;
    if args.cloud {
        return cloud(&project, &config, &args);
    }
    let build = tauri_build(&project, &config, &args)?;

    if args.dry_run {
        ui::heading("lairport build would run:");
        native::print_steps(&project, &config, args.platform);
        eprintln!("  {}", build.display());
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

    let plan = sync::plan(&project, &config)?;
    sync::write(&plan)?;
    native::prepare(&project, &config, args.platform)?;

    if signs_ad_hoc(&args) {
        ui::info(
            "Signing the app ad-hoc, so macOS asks people to allow it once in Privacy & Security. Set \
             APPLE_SIGNING_IDENTITY to sign it with your Developer ID.",
        );
    }
    let started = SystemTime::now();
    if args.platform == Platform::Android {
        // Each Android plugin's build copies Tauri's Android library into its own folder, and with
        // several targets those copies can race and lose a file. A second run passes.
        build.run_retrying(
            &project,
            "failed to copy tauri-api to the plugin project",
            "A plugin's build lost a file while copying Tauri's Android library, which happens now and then. Building once more...",
        )?;
    } else {
        build.run(&project)?;
    }

    let outputs = match native::gen_dir(args.platform) {
        Some(dir) => outputs(&project.native_dir().join(dir), started, &["app", "ipa", "apk", "aab"]),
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
    eprintln!();
    let number = args.build_number.unwrap_or(config.app.build);
    ui::success(format!("Built {} {} (build {number}) for {}.", config.app.name, config.app.version, built_for(&args)));
    ui::data("artifacts", outputs.iter().map(|output| ui::relative(output, &project.root)).collect::<Vec<_>>());
    for output in &outputs {
        eprintln!("  {}", ui::cyan(ui::relative(output, &project.root)));
    }
    if args.platform == Platform::Ios && args.simulator {
        eprintln!(
            "  {}",
            ui::dim("Drag the .app onto a running simulator, or run `lairport dev ios` for live reload.")
        );
    }
    if let Some(pacman) = outputs.iter().find(|output| output.ends_with("PKGBUILD")).and_then(|path| path.parent()) {
        eprintln!(
            "  {}",
            ui::dim(format!(
                "On Arch Linux, run `makepkg -si` in {} to install it.",
                ui::relative(pacman, &project.root)
            ))
        );
    }
    Ok(0)
}

/// The system the build is for: the `--target` passed on to Tauri, such as `x86_64-pc-windows-msvc`
/// for Windows installers built elsewhere, or else the platform.
fn built_for(args: &BuildArgs) -> &'static str {
    let target = args.tauri_args.windows(2).find(|pair| pair[0] == "--target" || pair[0] == "-t").map(|pair| &pair[1]);
    match target {
        Some(target) if args.platform == Platform::Desktop && target.contains("windows") => "Windows",
        Some(target) if args.platform == Platform::Desktop && target.contains("apple") => "macOS",
        Some(target) if args.platform == Platform::Desktop && target.contains("linux") => "Linux",
        _ => args.platform.name(),
    }
}

/// The installers and app bundles `tauri build` writes for each desktop: `.deb`, `.rpm`, and
/// `.AppImage` on Linux (and a pacman `PKGBUILD`, listed apart), `.app` and `.dmg` on macOS, and
/// `.msi` and the NSIS `-setup.exe` on Windows.
const DESKTOP_BUNDLES: [&str; 7] = ["deb", "rpm", "AppImage", "app", "dmg", "msi", "exe"];

/// Where `tauri build` writes the desktop bundles: `target/release/bundle` in the project, or the
/// Cargo target directory set by `CARGO_TARGET_DIR`, under the `--target` passed on to Tauri, such
/// as `x86_64-pc-windows-msvc` for Windows installers built elsewhere.
fn bundle_dir(project: &Project, args: &BuildArgs) -> PathBuf {
    let mut dir = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| project.path("target"));
    if let Some(pair) = args.tauri_args.windows(2).find(|pair| pair[0] == "--target" || pair[0] == "-t") {
        dir.push(&pair[1]);
    }
    dir.join(if args.debug { "debug" } else { "release" }).join("bundle")
}

/// Fails before a long build when Google Play would reject the bundle for being unsigned. Reads
/// the upload key the same way the Gradle block `sync` writes does: the key file in the home
/// directory, overridden by `ANDROID_KEYSTORE` and friends.
pub(crate) fn check_upload_key(config: &Config) -> Result<()> {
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
                "run `lairport credentials android create`, which writes {keystore} and {key_file}. \
                 In CI, set ANDROID_KEYSTORE, ANDROID_KEYSTORE_PASSWORD, and ANDROID_KEY_ALIAS instead"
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

/// The ways past `build::local_server_url`: a production URL, `dev` to try the app, or a debug
/// build, which keeps the local URL.
fn local_url_help(project: &Project, platform: Platform) -> String {
    let p = platform.tauri();
    let mut help = format!(
        "set your production URL with `lairport profiles set production --url https://acme.com` (server.url in {}), \
         or build with your own tunnel with `--profile development`.\nTo try the app instead, run `lairport dev {p}`",
        project.config_file()
    );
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
    use super::local_url;

    #[test]
    fn local_urls_are_the_ones_a_built_app_cannot_reach() {
        for url in [
            "https://localhost",
            "https://localhost:8443/",
            "http://127.0.0.1:8000",
            "https://192.168.1.20",
            "https://10.0.0.5:8000/app",
            "https://[::1]:8000",
            "https://acme.local",
            "https://0.0.0.0",
        ] {
            assert!(local_url(url), "{url}");
        }
        for url in ["https://acme.com", "https://staging.acme.com:8443", "https://dev.acme.com/", "https://8.8.8.8"] {
            assert!(!local_url(url), "{url}");
        }
    }
}
