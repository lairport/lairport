//! The `lairport` CLI. `main.rs` only parses arguments and renders errors; every command
//! lives in [`commands`].

mod android;
mod app_store;
mod cloud;
pub mod commands;
mod desktop;
mod native;
mod paid;
mod play;
mod process;
mod project;
mod signals;
mod tauri;
mod tunnel;
mod ui;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

const EXAMPLES: &str = "\
Examples:
  lairport init              Add a mobile app to this Laravel Rust project
  lairport install tabs      Add a native tab bar
  lairport doctor            Check the iOS, Android, and desktop toolchains
  lairport dev               Serve the app to phones on your network
  lairport dev ios           Run the app in the iOS simulator
  lairport dev desktop       Run the desktop app on this computer
  lairport build ios --simulator   Build the app for the iOS simulator
  lairport build android     Build a release APK and AAB
  lairport build desktop     Build this computer's desktop installers
  lairport credentials android create   Create the key Google Play builds are signed with
  lairport credentials ios check   Check the App Store Connect key and app record
  lairport submit android    Upload the latest release build to Google Play
  lairport sync              Regenerate native files after editing mobile.toml

Documentation: https://docs.lairport.app";

/// Build native iOS, Android, and desktop apps from your Laravel Rust + Inertia app.
#[derive(Debug, Parser)]
#[command(name = "lairport", version, after_help = EXAMPLES, max_term_width = 100)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Run as if started in this directory.
    #[arg(long, global = true, value_name = "DIR")]
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add a mobile app to a Laravel Rust project.
    ///
    /// Writes mobile.toml, the Tauri v2 shell in apps/mobile, and the crates/shared crate, and adds
    /// both crates to the Cargo workspace. Prompts for the app's name, ID, and URL in a terminal;
    /// pass --yes to accept the defaults.
    Init(InitArgs),

    /// Add an optional feature to the app.
    ///
    /// Updates mobile.toml, adds the feature's files without replacing any you have, and
    /// regenerates the native files. Paid features are named after their [plugins] key.
    Install(InstallArgs),

    /// Check that this machine can build and run the app.
    ///
    /// Checks mobile.toml, the workspace, Rust, the Tauri CLI, Node, and the iOS, Android, and
    /// desktop toolchains. Every failed check prints the command that fixes it; --fix runs those commands.
    Doctor(DoctorArgs),

    /// Run the app on a phone, simulator, or emulator with live reload.
    ///
    /// Starts the Laravel Rust server, queue worker, and Vite on your LAN address so phones can reach
    /// them. With no platform, prints a URL and QR code to open on any phone on the same network.
    /// With ios or android, also builds and launches the native app, pointed at this machine. With
    /// desktop, serves on 127.0.0.1 and opens the desktop app on this computer.
    /// Other dev:* scripts that `npm run dev` starts, such as a scheduler, run too. When .env sets
    /// BROADCAST_CONNECTION=reverb with a local REVERB_HOST, also starts Reverb and points Echo at
    /// the same address.
    Dev(DevArgs),

    /// Build the app on this machine.
    ///
    /// Creates the Xcode or Gradle project in apps/mobile/gen if it is missing, generates every icon
    /// size from icon.source, applies mobile.toml, then runs `tauri <platform> build` with the project's @tauri-apps/cli. Release
    /// builds load server.url, so it must be your production URL. `build desktop` writes this
    /// computer's installers: .dmg and .app on macOS, .msi and -setup.exe on Windows, and .deb, .rpm,
    /// .AppImage, and a PKGBUILD for Arch's `makepkg -si` on Linux.
    Build(BuildArgs),

    /// Upload the latest release build to TestFlight or Google Play.
    ///
    /// Uploads the newest .ipa or .aab from `build <platform> --release`. iOS uses Xcode's altool
    /// with an App Store Connect API key (APPLE_API_KEY and APPLE_API_ISSUER). Android uses the
    /// Google Play Developer API with a service account key in ~/.lairport/google-play.json
    /// or GOOGLE_APPLICATION_CREDENTIALS, and releases to release.play_track.
    Submit(SubmitArgs),

    /// Regenerate the native files in apps/mobile from mobile.toml.
    ///
    /// Writes tauri.conf.json, capabilities/mobile.json, Info.ios.plist, path-configuration.json, and
    /// src/plugins.rs, and the plugin crates in apps/mobile/Cargo.toml. It also lets your server's
    /// pages call the commands you register with `tauri::generate_handler!`. Run it after editing
    /// mobile.toml or adding a command; dev runs it for you.
    Sync(SyncArgs),

    /// Validate mobile.toml and print its schema or generated config.
    #[command(subcommand)]
    Config(ConfigCommand),

    /// Create and check the keys the app stores need, on this machine.
    #[command(subcommand)]
    Credentials(CredentialsCommand),

    /// Sign in to your Lairport account on this machine.
    ///
    /// Prints a code to approve in your dashboard, then saves an API token in ~/.lairport/cloud.json.
    /// Cloud builds use it, and Cargo uses it to download paid plugins. In CI, set
    /// LAIRPORT_CLOUD_TOKEN to a token from the dashboard instead.
    Login,

    /// Sign out of your Lairport account on this machine.
    ///
    /// Revokes the token that `login` saved, then deletes ~/.lairport/cloud.json.
    Logout,

    /// Print the cloud token for Cargo, which runs this to download paid plugins.
    #[command(hide = true)]
    RegistryToken,
}

#[derive(Debug, Subcommand)]
pub enum CredentialsCommand {
    /// Android upload keys.
    #[command(subcommand)]
    Android(AndroidCredentialsCommand),

    /// App Store Connect keys.
    #[command(subcommand)]
    Ios(IosCredentialsCommand),
}

#[derive(Debug, Subcommand)]
pub enum IosCredentialsCommand {
    /// Check that the App Store Connect key works and the app is set up for TestFlight.
    ///
    /// Signs in with APPLE_API_KEY, APPLE_API_ISSUER, and the key's .p8 file, then checks that
    /// app.id is registered to ios.team_id and has an app record in App Store Connect. Runs on
    /// any machine; nothing is changed.
    Check,
}

#[derive(Debug, Subcommand)]
pub enum AndroidCredentialsCommand {
    /// Create the upload key that signs release builds for Google Play.
    ///
    /// Writes a keystore and its password to ~/.lairport/keystores/<app.id>, outside the
    /// project, where `build android --release` finds them. Back both files up: Google Play needs
    /// the same key for every update.
    Create {
        /// Print what would be created, then exit.
        #[arg(long)]
        dry_run: bool,

        /// Create the key in Lairport Cloud instead, where it never leaves the cloud and signs
        /// cloud builds. For an app Google Play has never seen. Needs `lairport login`.
        #[arg(long, conflicts_with = "dry_run")]
        cloud: bool,
    },

    /// Send this machine's upload key to Lairport Cloud, so cloud builds are signed with it.
    ///
    /// Reads the key `create` wrote to ~/.lairport/keystores/<app.id>. Needs `lairport login`.
    Push,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// The app's name, shown under its icon.
    #[arg(long)]
    pub name: Option<String>,

    /// The bundle ID and Android application ID, such as com.acme.app.
    #[arg(long)]
    pub id: Option<String>,

    /// The production URL the app loads, such as https://acme.com.
    #[arg(long)]
    pub url: Option<String>,

    /// Accept the defaults instead of prompting.
    #[arg(long, short)]
    pub yes: bool,

    /// Overwrite mobile.toml, apps/mobile, and crates/shared if they exist.
    #[arg(long)]
    pub force: bool,

    /// Add the Tauri CLI to package.json without running `npm install`.
    #[arg(long)]
    pub no_install: bool,

    /// Show the changes without writing anything.
    #[arg(long)]
    pub dry_run: bool,

    /// Also add these features, as `lairport install` does. In a terminal, init asks.
    #[arg(long, value_enum, value_delimiter = ',', value_name = "FEATURES")]
    pub with: Vec<commands::install::Feature>,

    /// Add a starter kit to a new `laravel new --rust` app: login, registration, settings, and a
    /// layout for the web and the app. In a terminal on a new app, init asks.
    #[arg(long, value_enum, value_name = "KIT", num_args = 0..=1, default_missing_value = "hybrid")]
    pub starter_kit: Option<commands::starter_kit::StarterKit>,
}

#[derive(Debug, Args)]
pub struct InstallArgs {
    /// The feature to add.
    #[arg(value_enum)]
    pub feature: commands::install::Feature,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Check only this platform's toolchain.
    #[arg(long, value_enum)]
    pub platform: Option<Platform>,

    /// Also check what a store release needs: a production server.url, signing keys, and the
    /// store credentials `submit` uses.
    #[arg(long)]
    pub release: bool,

    /// Run the fix for every failed check that has one, then check again.
    #[arg(long)]
    pub fix: bool,

    /// With --fix, run fixes without asking.
    #[arg(long, short)]
    pub yes: bool,

    /// Print the results as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct DevArgs {
    /// Also build and launch the native app on this platform.
    #[arg(value_enum)]
    pub platform: Option<Platform>,

    /// The simulator, emulator, or device to launch: its name, such as "iPhone 17 Pro" or
    /// "Pixel 9", or an adb serial from `adb devices`.
    #[arg(long, requires = "platform")]
    pub device: Option<String>,

    /// The address phones use to reach this machine. Overrides dev.host. A connected Android
    /// phone or emulator is otherwise reached over USB.
    #[arg(long)]
    pub host: Option<String>,

    /// The Laravel Rust server's port. Overrides dev.port and SERVER_PORT.
    #[arg(long)]
    pub port: Option<u16>,

    /// Use a server that is already running instead of starting one.
    #[arg(long)]
    pub no_server: bool,

    /// Reach the app at a public HTTPS address, for a phone that isn't on this network. Uses
    /// cloudflared or Expose, whichever is installed; name one to choose it.
    #[arg(long, value_enum, value_name = "PROVIDER", conflicts_with_all = ["host", "device"])]
    #[allow(clippy::option_option)]
    pub tunnel: Option<Option<crate::tunnel::Provider>>,

    /// Print the commands dev would run, then exit.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct BuildArgs {
    /// The platform to build for.
    #[arg(value_enum)]
    pub platform: Platform,

    /// Build with debug symbols and the web inspector, allowing a local server.url.
    #[arg(long)]
    pub debug: bool,

    /// iOS only: build an .app for the simulator, which needs no signing.
    #[arg(long)]
    pub simulator: bool,

    /// Android only: build an APK.
    #[arg(long)]
    pub apk: bool,

    /// Android only: build an AAB for Google Play.
    #[arg(long)]
    pub aab: bool,

    /// Build for the stores: an .ipa for App Store Connect, or an AAB with the architectures in
    /// release.android_targets.
    #[arg(long, conflicts_with_all = ["debug", "simulator", "apk"])]
    pub release: bool,

    /// Use this build number instead of app.build. Stores reject a number they have already seen.
    #[arg(long, value_name = "NUMBER", value_parser = clap::value_parser!(u32).range(1..=2_100_000_000))]
    pub build_number: Option<u32>,

    /// Android only (beta): build on Lairport Cloud instead of this machine, then download the
    /// APK, or the AAB with --aab or --release, to target/mobile-cloud. Needs `lairport login`.
    #[arg(long, conflicts_with_all = ["debug", "simulator", "dry_run", "tauri_args"])]
    pub cloud: bool,

    /// With --cloud: build with this environment's variables from the dashboard, such as staging.
    #[arg(long, requires = "cloud", value_name = "NAME")]
    pub environment: Option<String>,

    /// With --cloud: start the build and return, instead of following its log and downloading it.
    #[arg(long, requires = "cloud")]
    pub no_wait: bool,

    /// Print the commands build would run, then exit.
    #[arg(long)]
    pub dry_run: bool,

    /// Extra arguments passed to `tauri <platform> build`, after `--`.
    #[arg(last = true, value_name = "TAURI_ARGS")]
    pub tauri_args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct SubmitArgs {
    /// The store to upload to: ios for App Store Connect, android for Google Play.
    #[arg(value_enum)]
    pub platform: Platform,

    /// The .ipa or .aab to upload, instead of the newest release build.
    #[arg(long, value_name = "FILE")]
    pub path: Option<PathBuf>,

    /// Android only: the Google Play track, instead of release.play_track.
    #[arg(long, value_parser = ["internal", "alpha", "beta", "production"])]
    pub track: Option<String>,

    /// Print what would be uploaded, then exit.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Fail if any generated file is out of date, without writing. For CI.
    #[arg(long)]
    pub check: bool,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Check mobile.toml and report every problem.
    Check,
    /// Print the JSON Schema of mobile.toml, for editor completion.
    Schema,
    /// Print the path-configuration.json generated from mobile.toml.
    PathConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Platform {
    Ios,
    Android,
    /// The desktop app for this computer: macOS, Windows, or Linux.
    Desktop,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ios => "iOS",
            Self::Android => "Android",
            Self::Desktop => desktop_name(),
        }
    }

    /// The platform as typed on the command line, such as `ios`.
    pub fn tauri(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Desktop => "desktop",
        }
    }

    /// The `tauri` arguments for `command`, such as `ios build`. The desktop app is Tauri's
    /// default, so it has no platform argument: `build`.
    pub fn tauri_args(self, command: &'static str) -> Vec<&'static str> {
        match self {
            Self::Desktop => vec![command],
            phone => vec![phone.tauri(), command],
        }
    }

    pub fn is_phone(self) -> bool {
        self != Self::Desktop
    }
}

/// This computer's operating system, which the desktop app is built for.
pub fn desktop_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}

/// The parts of the release in alpha that `command` uses on `host`. Android on Linux is the
/// beta; iOS, desktop, other hosts, the newer paid plugins, and store submission are alpha.
fn alpha_parts(command: &Command, host: &str) -> Vec<String> {
    use commands::install::Feature;

    let mut parts = Vec::new();
    let platform = match command {
        Command::Doctor(args) => args.platform,
        Command::Dev(args) => args.platform,
        Command::Build(args) => Some(args.platform),
        Command::Submit(args) => Some(args.platform),
        Command::Credentials(CredentialsCommand::Ios(_)) => Some(Platform::Ios),
        _ => None,
    };
    match platform {
        Some(Platform::Ios) => parts.push("iOS".to_owned()),
        Some(Platform::Desktop) => parts.push("the desktop app".to_owned()),
        _ => {}
    }
    match command {
        Command::Submit(_) => parts.push("store submission".to_owned()),
        Command::Doctor(args) if args.release => parts.push("the store release check".to_owned()),
        Command::Install(args)
            if matches!(args.feature, Feature::BiometricLogin | Feature::SecureStorage | Feature::PrivacyScreen) =>
        {
            parts.push(args.feature.name().replace('-', " "))
        }
        Command::Install(args) if args.feature == Feature::Oauth => parts.push("OAuth sign-in".to_owned()),
        _ => {}
    }
    // Last, so "the CLI on macOS, iOS" can't read as "the CLI on macOS and on iOS".
    if host != "Linux" {
        parts.push(format!("the CLI on {host}"));
    }
    parts
}

/// One line naming everything alpha a command uses, such as "iOS and store submission are in
/// alpha, so expect rough edges."
fn alpha_warning(parts: &[String]) -> Option<String> {
    let (last, rest) = parts.split_last()?;
    let list = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
    let verb = if rest.is_empty() { "is" } else { "are" };
    let mut sentence = format!("{list} {verb} in alpha, so expect rough edges.");
    if !sentence.starts_with("iOS") {
        sentence[..1].make_ascii_uppercase();
    }
    Some(sentence)
}

/// Runs the command and returns the process exit code.
pub fn run(cli: Cli) -> miette::Result<u8> {
    let cwd =
        match cli.cwd {
            Some(dir) => std::path::absolute(&dir)
                .map_err(|error| miette::miette!("cannot use --cwd {}: {error}", dir.display()))?,
            None => std::env::current_dir()
                .map_err(|error| miette::miette!("cannot read the current directory: {error}"))?,
        };
    if let Some(warning) = alpha_warning(&alpha_parts(&cli.command, desktop_name())) {
        ui::warn(warning);
    }
    match cli.command {
        Command::Init(args) => commands::init::run(&cwd, args),
        Command::Install(args) => commands::install::run(&cwd, args),
        Command::Doctor(args) => commands::doctor::run(&cwd, args),
        Command::Dev(args) => commands::dev::run(&cwd, args),
        Command::Build(args) => commands::build::run(&cwd, args),
        Command::Submit(args) => commands::submit::run(&cwd, args),
        Command::Sync(args) => commands::sync::run(&cwd, args),
        Command::Config(command) => commands::config::run(&cwd, command),
        Command::Credentials(command) => commands::credentials::run(&cwd, command),
        Command::Login => commands::login::login(),
        Command::Logout => commands::login::logout(),
        Command::RegistryToken => paid::registry_token(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warning(host: &str, args: &[&str]) -> Option<String> {
        let cli = Cli::try_parse_from([&["lairport"], args].concat()).unwrap();
        alpha_warning(&alpha_parts(&cli.command, host))
    }

    #[test]
    fn only_alpha_parts_of_the_release_warn() {
        assert_eq!(warning("Linux", &["dev", "android"]), None);
        assert_eq!(warning("Linux", &["build", "android", "--release"]), None);
        assert_eq!(warning("Linux", &["credentials", "android", "create"]), None);
        assert_eq!(warning("Linux", &["install", "offline"]), None);
        assert_eq!(warning("Linux", &["build", "ios"]).as_deref(), Some("iOS is in alpha, so expect rough edges."));
        assert_eq!(
            warning("Linux", &["install", "secure-storage"]).as_deref(),
            Some("Secure storage is in alpha, so expect rough edges.")
        );
        assert_eq!(
            warning("macOS", &["submit", "ios"]).as_deref(),
            Some("iOS, store submission and the CLI on macOS are in alpha, so expect rough edges.")
        );
        assert_eq!(
            warning("Windows", &["doctor", "--release"]).as_deref(),
            Some("The store release check and the CLI on Windows are in alpha, so expect rough edges.")
        );
        assert_eq!(
            warning("macOS", &["init"]).as_deref(),
            Some("The CLI on macOS is in alpha, so expect rough edges.")
        );
    }
}
