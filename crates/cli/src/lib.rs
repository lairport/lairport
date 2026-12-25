//! The `lairport` CLI. [`main`] parses arguments and renders errors; every command lives in
//! [`commands`]. The `lairport` binary, and `lairport-cli`'s, only call [`main`].

// `print!` and `eprint!` panic when the reader closes the pipe, as `head` does. Use `ui::out`,
// `ui::out_line`, or `ui::err_line`.
#![deny(clippy::print_stdout, clippy::print_stderr)]

mod android;
mod app_store;
mod artifact;
mod cloud;
pub mod commands;
mod desktop;
mod http;
mod ios;
mod macos;
mod native;
mod overlay;
mod paid;
mod play;
mod plist;
mod process;
mod project;
mod signals;
mod skill;
mod source;
mod split;
mod tauri;
mod tunnel;
mod ui;
mod updater;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};

const EXAMPLES: &str = "\
Examples:
  lairport init              Add iOS, Android, and desktop apps to this project
  lairport install tabs      Add a native tab bar
  lairport doctor            Check the iOS, Android, and desktop toolchains
  lairport dev               Serve the app to phones on your network
  lairport dev ios           Run the app in the iOS simulator
  lairport dev desktop       Run the desktop app on this computer
  lairport dev ios android   Run the app on both, with one server
  lairport build ios --simulator   Build the app for the iOS simulator
  lairport build android     Build a release APK and AAB
  lairport build desktop     Build this computer's desktop installers
  lairport credentials android create   Create the key Google Play builds are signed with
  lairport credentials ios check   Check the App Store Connect key and app record
  lairport submit android    Upload the latest release build to Google Play
  lairport sync              Regenerate native files after editing lairport.toml
  lairport diff              Say whether your changes need a store release
  lairport verify            Open the app, visit its pages, and screenshot each one
  lairport docs tabs         Read the docs for this app's version of Lairport

Documentation: https://docs.lairport.app";

/// The CLI's version and the commit it was built from, such as `0.6.0 (abc1234)`.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), env!("LAIRPORT_COMMIT"));

/// Build native iOS, Android, and desktop apps from your Laravel Rust + Inertia app.
#[derive(Debug, Parser)]
#[command(name = "lairport", version = VERSION, after_help = EXAMPLES, max_term_width = 100)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Run as if started in this directory, like Composer's `--working-dir`.
    #[arg(long, global = true, value_name = "DIR", alias = "cwd")]
    pub working_dir: Option<PathBuf>,

    /// Print the result as one JSON document on stdout, for scripts and coding agents. Messages
    /// still go to stderr, and nothing prompts.
    #[arg(long, global = true)]
    pub json: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add iOS, Android, and desktop apps to a Laravel Rust project.
    ///
    /// Writes lairport.toml, the Tauri v2 shell in apps/native, and the crates/shared crate, and adds
    /// both crates to the Cargo workspace. Prompts for the app's name, ID, and URL in a terminal;
    /// pass --yes to accept the defaults. Keeps a crates/shared you already have. When a run stops
    /// halfway, run it again to add what is missing.
    Init(InitArgs),

    /// Add optional features to the app.
    ///
    /// Updates lairport.toml, adds each feature's files without replacing any you have, and
    /// regenerates the native files. Plugins are named after their [plugins] key, such as
    /// `lairport install haptics barcode-scanner`. Run `lairport install` alone to see every
    /// feature, grouped.
    Install(InstallArgs),

    /// Check that this machine can build and run the app.
    ///
    /// Checks lairport.toml, the workspace, Rust, the Tauri CLI, Node, and the iOS, Android, and
    /// desktop toolchains. A failed check prints the command that fixes it, or what to do. --fix runs
    /// those commands, except the ones that are yours to run: it never runs `lairport init`, accepts
    /// the Android SDK licenses, or creates keys and accounts.
    Doctor(DoctorArgs),

    /// Run the app on a phone, simulator, or emulator with live reload.
    ///
    /// Starts the Laravel Rust server, queue worker, and Vite on your LAN address so phones can reach
    /// them. With no platform, prints a URL and QR code to open on any phone on the same network.
    /// With ios or android, also builds and launches the native app, pointed at this machine. With
    /// desktop, serves on 127.0.0.1 and opens the desktop app on this computer. With several, such
    /// as `lairport dev ios android`, the apps share one server and one Vite.
    /// Other dev:* scripts that `npm run dev` starts, such as a scheduler, run too. When .env sets
    /// BROADCAST_CONNECTION=reverb with a local REVERB_HOST, also starts Reverb and points Echo at
    /// the same address.
    Dev(DevArgs),

    /// Build the app on this machine.
    ///
    /// Creates the Xcode or Gradle project in apps/native/gen if it is missing, generates every icon
    /// size from icon.source, applies lairport.toml, then runs `tauri <platform> build` with the project's @tauri-apps/cli. Release
    /// builds load server.url, so it must be your production URL. `build desktop` writes this
    /// computer's installers: .dmg and .app on macOS, .msi and -setup.exe on Windows, and .deb, .rpm,
    /// .AppImage, and a PKGBUILD for Arch's `makepkg -si` on Linux. A copy of each phone build stays in
    /// target/lairport/builds, where `lairport submit` finds it.
    Build(BuildArgs),

    /// Upload the latest release build to TestFlight or Google Play.
    ///
    /// Uploads the newest store build of the profile, production by default, from
    /// target/lairport/builds, where `build <platform> --release` keeps it with a record of its app
    /// ID, server, version, and commit. It shows that record first. iOS uses Xcode's altool
    /// with an App Store Connect API key (APPLE_API_KEY and APPLE_API_ISSUER). Android uses the
    /// Google Play Developer API with a service account key in ~/.lairport/google-play.json
    /// or GOOGLE_APPLICATION_CREDENTIALS, and releases to release.play_track.
    Submit(SubmitArgs),

    /// Regenerate the native files in apps/native from lairport.toml.
    ///
    /// Writes tauri.conf.json, capabilities/mobile.json and desktop.json, Info.ios.plist,
    /// PrivacyInfo.xcprivacy, path-configuration.json, and src/plugins.rs, and the plugin crates in
    /// apps/native/Cargo.toml. It also lets your server's pages call the commands you register with
    /// `tauri::generate_handler!`. Run it after editing lairport.toml or adding a command; dev runs
    /// it for you.
    ///
    /// When Cargo.lock has two versions of laravel-rust, which your server can't compile with, it
    /// also runs `cargo update -p lairport-laravel` to go back to one.
    Sync(SyncArgs),

    /// Move an app from an earlier release to this version of Lairport.
    ///
    /// Raises lairport-laravel in Cargo.toml and @lairport/core in package.json, regenerates the
    /// native files as sync does, then runs `cargo update` and your package manager's install.
    /// An exact version you set for either, and path or git dependencies, stay as they are.
    ///
    /// Workflows that install Lairport from crates.io install the version your app uses from then on.
    ///
    /// An app from before Lairport 0.5 also gets today's names: mobile.toml moves to lairport.toml,
    /// apps/mobile to apps/native, and resources/mobile to resources/native. It lists the old names
    /// in your own code by file and line, and exits with 1 until you rename them.
    Upgrade(UpgradeArgs),

    /// Say whether your changes need a store release.
    ///
    /// Compares your app as it is now, uncommitted changes included, with a release: the newest
    /// app-v* tag, or the commit or tag you name, such as `lairport diff origin/main`. Pages, your
    /// server, and [[rules]] reach installed apps when you deploy. The native app's own code,
    /// packages, and files, and the rest of lairport.toml, reach them only in a new build. It lists
    /// each change that needs one, and exits with 0 either way.
    Diff {
        /// The commit, branch, or tag to compare with, such as app-v1.2.0+42.
        #[arg(value_name = "COMMIT")]
        against: Option<String>,
    },

    /// Validate lairport.toml and print its schema or generated config.
    #[command(subcommand)]
    Config(ConfigCommand),

    /// List the simulators, emulators, and phones the app can run on (alpha).
    ///
    /// Shows booted and available iOS simulators on a Mac, connected Android phones and
    /// emulators, Android emulators you can start, and this computer for the desktop app.
    Devices,

    /// Create an Android emulator to run the app on.
    #[command(subcommand)]
    Emulator(EmulatorCommand),

    /// Print the script that completes lairport's commands, options, and device names in your shell.
    ///
    /// Add it to your shell once: `echo 'source <(lairport completions bash)' >> ~/.bashrc`, or for
    /// zsh, `echo 'source <(lairport completions zsh)' >> ~/.zshrc`, or for fish,
    /// `lairport completions fish > ~/.config/fish/completions/lairport.fish`.
    Completions {
        /// The shell to complete in.
        #[arg(value_enum)]
        shell: commands::completions::Shell,
    },

    /// Save a screenshot of the simulator, emulator, or phone the app is running on (alpha).
    ///
    /// Captures the screen as it is now, such as while `lairport dev android` runs, and prints
    /// the file's path.
    Screenshot(ScreenshotArgs),

    /// Open the app, visit its pages, and check and screenshot each one (alpha).
    ///
    /// Starts the Laravel Rust server, opens the app with `lairport dev`, and visits
    /// server.start_path and every tab's page, or the pages you pass with --path. Each page fails
    /// when it doesn't load, the server answers with an error, or it throws a JavaScript error.
    /// It warns when a page draws its own header, bottom bar, or Back under the app's, or a
    /// service worker serves it. The screenshots, server log, and results.json go to target/lairport/verify. With no
    /// simulator, emulator, or phone, `verify browser` opens the pages in Chrome as a phone instead.
    Verify(VerifyArgs),

    /// Read the docs for this app's version of Lairport.
    ///
    /// With no topic, lists the topics. With a topic, such as `lairport docs tabs`, prints that
    /// page as Markdown. The docs come with the lairport-laravel crate in Cargo.lock, so they match it.
    Docs(DocsArgs),

    /// Check your Lairport account on this machine.
    #[command(subcommand)]
    Auth(AuthCommand),

    /// Create and check the keys the app stores need, on this machine.
    #[command(subcommand)]
    Credentials(CredentialsCommand),

    /// List your app's cloud builds, follow one, or download it again.
    ///
    /// With no subcommand, lists the latest 50 with their number, platform, state, commit, and age.
    /// `follow` and `download` take that number. Downloads go to target/mobile-cloud. Needs
    /// `lairport login`.
    Builds(BuildsArgs),

    /// List and change your app's build profiles in Lairport Cloud.
    ///
    /// With no subcommand, lists production (lairport.toml itself), development (your tunnel), the
    /// dashboard's profiles, and those in lairport.toml, with the environment each pairs with. A profile
    /// changes keys of lairport.toml for the builds that name it, from `build --cloud --profile`,
    /// New build, or an automation, so it needs no commit. Needs `lairport login`, except
    /// `set production --url` and `set development --url`.
    Profiles(ProfilesArgs),

    /// List and change your app's environments in Lairport Cloud.
    ///
    /// With no subcommand, lists them. An environment's variables and secrets reach the cloud
    /// build machine as environment variables, with `build --cloud --environment`, or the
    /// environment named like the build's profile. Needs `lairport login`.
    Environments(EnvironmentsArgs),

    /// List and change your app's destinations in Lairport Cloud.
    ///
    /// A destination is a saved store target, such as Google Play internal testing, that
    /// `build --cloud --submit <name>` and `submit android --build <number> --to <name>` send to.
    /// Every destination uses the app's Google Play service account, which `credentials android
    /// setup` or `credentials android push` sends. With no subcommand, lists them with what was
    /// last sent to each. Needs `lairport login`.
    Destinations(DestinationsArgs),

    /// Release a version code already on Google Play to another destination, such as production.
    ///
    /// Lairport Cloud moves the release without building or uploading again, so the version
    /// testers tried on internal testing is the one that ships: `promote 42 --to production`.
    /// The version code must be one Lairport Cloud sent. Needs `lairport login`.
    Promote(PromoteArgs),

    /// Widen, halt, resume, or complete a staged rollout on Google Play.
    ///
    /// Start one with --rollout on `build --cloud --submit`, `submit`, or `promote`, then
    /// `rollout production 50%` widens it, --halt stops it for new users, --resume carries on,
    /// and --complete releases it to everyone. Needs `lairport login`.
    Rollout(RolloutArgs),

    /// Link your app to the GitHub repo Lairport Cloud builds it from.
    ///
    /// Takes the repo as owner/name, else `repo` under [cloud] in lairport.toml, else the checkout's
    /// origin remote. The dashboard's New build and automations then build its default branch, or
    /// the one --branch names. Lairport's GitHub App must be installed on the repo, and its
    /// lairport.toml must have this app's id.
    ///
    /// Without [cloud], link adds it, with the automations and environment names Lairport Cloud
    /// holds. With it, link creates the automations and environments it lists and asks for each
    /// missing value, hidden for secrets; it never removes what only Lairport Cloud has. A new
    /// automation starts with the paths your app is built from, so a push that only changes the
    /// website builds nothing. Link again to change the repo or branch. Needs `lairport login`.
    Link {
        /// The repo, such as acme/notes.
        repo: Option<String>,
        /// The branch to build, such as main.
        #[arg(long)]
        branch: Option<String>,
    },

    /// Unlink your app's GitHub repo from Lairport Cloud.
    ///
    /// `build --cloud` keeps working, since it uploads this checkout. Refused while an automation
    /// builds from the repo. Needs `lairport login`.
    Unlink,

    /// Work with the Lairport Cloud agent's runs for your app.
    #[command(subcommand)]
    Agent(AgentCommand),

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
pub enum AuthCommand {
    /// Show who is signed in, their plan, the credits left this month, and the paid plugins it
    /// includes.
    ///
    /// Reads LAIRPORT_CLOUD_TOKEN, or the token `lairport login` saved. Never prompts or opens a
    /// browser.
    Status,
}

#[derive(Debug, Subcommand)]
pub enum EmulatorCommand {
    /// Create an Android emulator: a Pixel 9 with the SDK's newest Google APIs system image.
    ///
    /// Uses avdmanager from the Android SDK, with 4 GB of memory, in the folder `lairport doctor`
    /// and `dev` look in. Then `lairport dev android --device emulator` starts it and opens the
    /// app on it. Without a Google APIs image it uses a default one, which can't receive push
    /// notifications. When the SDK has neither, prints the sdkmanager command that adds one.
    Create {
        /// The emulator's name.
        #[arg(default_value = "lairport_pixel")]
        name: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum AgentCommand {
    /// Write what an agent run applied into this checkout, as uncommitted changes.
    ///
    /// Takes the run's number from the dashboard, such as `pull 2` for Agent #2, or its ID.
    /// Adds and replaces the files the agent changed and deletes the ones it removed, relative to
    /// the app's directory. Merges them with the commits you made since the run started, and writes
    /// nothing when they conflict or when a file has uncommitted changes of yours, unless you pass
    /// --force. Review the result with `git diff`, then commit it. Needs `lairport login`.
    Pull {
        /// The agent run, such as 2.
        run: String,
        /// Replace your files with the agent's, uncommitted changes and later commits included.
        #[arg(long)]
        force: bool,
        /// Show the changes without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Args)]
pub struct BuildsArgs {
    /// Look only at this platform's builds.
    #[arg(long, value_enum)]
    pub platform: Option<Platform>,

    #[command(subcommand)]
    pub command: Option<BuildsCommand>,
}

#[derive(Debug, Subcommand)]
pub enum BuildsCommand {
    /// Show a build's log until it finishes, then download what it made.
    ///
    /// When the build goes to Google Play, also waits for Google Play's answer, and exits with 3
    /// when there is none after 20 minutes.
    Follow {
        /// The build's number, such as 12.
        number: u32,
    },

    /// Download a finished build again.
    Download {
        /// The build's number, such as 12.
        number: u32,
    },
}

#[derive(Debug, Args)]
pub struct ProfilesArgs {
    #[command(subcommand)]
    pub command: Option<ProfilesCommand>,
}

#[derive(Debug, Subcommand)]
pub enum ProfilesCommand {
    /// Set keys a profile changes, creating it, such as `set qa server.url=https://qa.acme.com`.
    ///
    /// Keys are written as in lairport.toml, and checked against it before they are saved.
    /// true, false, and numbers are saved as such, except for app.id, app.name, app.version,
    /// and server.url, which are always text.
    ///
    /// Three profiles are built in. `production` is lairport.toml itself: `set production --url`
    /// changes its server.url. `development` builds pick their server on the phone, so one build
    /// serves the whole team: `set development --url` saves the address they offer first as
    /// LAIRPORT_DEV_URL in .env, for you alone, and its other keys go to the dashboard.
    /// `staging` loads a server that deploys the `lairport/staging` branch: once `set staging --url`
    /// gives it one, each dashboard agent run pushes every step it applied to that branch and builds
    /// its APK with this profile, as `<app.id>.staging` and `<app.name> Staging` unless you set them.
    /// Its old name, `preview`, still works.
    Set {
        /// The profile, such as staging.
        name: String,
        /// Each key and its value.
        #[arg(required_unless_present = "url", value_name = "KEY=VALUE")]
        values: Vec<String>,
        /// The server the profile's builds load, the same as server.url=URL.
        #[arg(long, value_name = "URL")]
        url: Option<String>,
        /// With `set development --url`, also save the address as the app's dev URL in Lairport
        /// Cloud, so builds started from the dashboard offer it too.
        #[arg(long, requires = "url")]
        cloud: bool,
    },

    /// Stop a profile changing these keys.
    Unset {
        /// The profile, such as staging.
        name: String,
        /// The keys, such as app.name.
        #[arg(required = true, value_name = "KEY")]
        keys: Vec<String>,
    },

    /// Delete a profile from Lairport Cloud.
    Delete {
        /// The profile, such as staging.
        name: String,
        /// Delete it without asking, as in CI.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Args)]
pub struct EnvironmentsArgs {
    #[command(subcommand)]
    pub command: Option<EnvironmentsCommand>,
}

/// What goes out with a Google Play release besides the build: who gets it first, and what's new.
#[derive(Debug, Args, Default)]
pub struct ReleaseArgs {
    /// Release to this percent of users first, such as --rollout=10%, as a staged rollout.
    /// Widen it later with `lairport rollout`. Everyone gets it without this.
    #[arg(long, value_name = "PERCENT", value_parser = parse_percent)]
    pub rollout: Option<f64>,

    /// What's new in this release, shown in Google Play in your store listing's language.
    #[arg(long, value_name = "TEXT", conflicts_with = "notes_file")]
    pub notes: Option<String>,

    /// Read the release notes from this file, such as --notes-file=CHANGELOG-latest.md.
    #[arg(long, value_name = "FILE")]
    pub notes_file: Option<PathBuf>,
}

impl ReleaseArgs {
    /// The rollout and notes, with the notes read from --notes-file. 100% is everyone, as without --rollout.
    pub(crate) fn release(&self) -> miette::Result<play::Release> {
        let notes = match &self.notes_file {
            Some(path) => Some(std::fs::read_to_string(path).map_err(|error| {
                miette::miette!(
                    code = "submit::no_notes_file",
                    help = "check the path, or write the notes in the command with `--notes \"What's new\"`",
                    "cannot read the release notes in {}: {error}",
                    path.display()
                )
            })?),
            None => self.notes.clone(),
        };
        let notes = notes.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        if let Some(text) = &notes {
            let length = text.chars().count();
            if length > 500 {
                return Err(miette::miette!(
                    code = "submit::notes_too_long",
                    help = "shorten them, and link to a longer changelog from your store listing",
                    "Google Play takes release notes of up to 500 characters; these have {length}"
                ));
            }
        }
        Ok(play::Release { rollout: self.rollout.filter(|percent| *percent < 100.0), notes })
    }

    /// Whether any of these was given.
    pub(crate) fn is_set(&self) -> bool {
        self.rollout.is_some() || self.notes.is_some() || self.notes_file.is_some()
    }
}

/// A percent of users from 0.1 to 100, written as `10` or `10%`.
fn parse_percent(text: &str) -> Result<f64, String> {
    match text.trim().trim_end_matches('%').parse::<f64>() {
        Ok(percent) if percent > 0.0 && percent <= 100.0 => Ok(percent),
        _ => Err(format!("{text} isn't a percent of users; give one above 0 and up to 100, such as 10%")),
    }
}

#[derive(Debug, Args)]
pub struct PromoteArgs {
    /// The version code to release, such as 42. `lairport destinations` and the dashboard's
    /// Submissions page show each one sent.
    pub version_code: u64,

    /// The destination to release it to, such as "Google Play production", or a track.
    #[arg(long, value_name = "DESTINATION")]
    pub to: String,

    /// The build profile it was built with, such as staging. A release to production needs it for any
    /// profile but production, and so does a version code sent for more than one app ID.
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,

    #[command(flatten)]
    pub release: ReleaseArgs,

    /// Release to production without asking. Without it, a release to the production track asks
    /// first, or stops where nobody can answer, such as in CI.
    #[arg(long)]
    pub force: bool,

    /// Print what would change on Google Play, then exit.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("change").required(true).args(["percent", "halt", "resume", "complete"]))]
pub struct RolloutArgs {
    /// The destination whose staged rollout changes, such as "Google Play production", or a track.
    pub destination: String,

    /// The percent of users it reaches now, such as 50%.
    #[arg(value_parser = parse_percent)]
    pub percent: Option<f64>,

    /// The build profile of the release, such as staging, when the track has releases of more than
    /// one app ID.
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,

    /// Stop releasing it to more users. Those who have it keep it.
    #[arg(long)]
    pub halt: bool,

    /// Carry on a halted rollout at its percent.
    #[arg(long)]
    pub resume: bool,

    /// Release it to everyone.
    #[arg(long)]
    pub complete: bool,

    /// Release to production without asking. Without it, every change to the production track
    /// but --halt asks first, or stops where nobody can answer, such as in CI.
    #[arg(long)]
    pub force: bool,

    /// Print what would change on Google Play, then exit.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct DestinationsArgs {
    #[command(subcommand)]
    pub command: Option<DestinationsCommand>,
}

#[derive(Debug, Subcommand)]
pub enum DestinationsCommand {
    /// Save a destination, such as `create "QA testers" --track alpha`.
    Create {
        /// What you'll call it, such as "QA testers". Defaults to the track's name, such as
        /// "Google Play internal testing".
        name: Option<String>,
        /// The Google Play track it sends to.
        #[arg(long, default_value = "internal", value_parser = ["internal", "alpha", "beta", "production"])]
        track: String,
    },

    /// Delete a destination. What was sent there stays in its history.
    Delete {
        /// The destination, such as "QA testers".
        name: String,
        /// Delete it without asking, as in CI.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum EnvironmentsCommand {
    /// Set variables of an environment, creating it, such as `set staging API_URL=https://staging.acme.com`.
    ///
    /// With --secret, the values are sealed and never shown again. Give a secret's name alone,
    /// such as `SENTRY_AUTH_TOKEN`, to read its value from standard input, so it stays out of
    /// your shell history.
    Set {
        /// The environment, such as staging.
        name: String,
        /// Each variable and its value.
        #[arg(required = true, value_name = "NAME=VALUE")]
        values: Vec<String>,
        /// Save the values as secrets.
        #[arg(long)]
        secret: bool,
    },

    /// Remove variables or secrets from an environment.
    Unset {
        /// The environment, such as staging.
        name: String,
        /// The variables, such as API_URL.
        #[arg(required = true, value_name = "NAME")]
        keys: Vec<String>,
    },

    /// Delete an environment and all its values from Lairport Cloud.
    Delete {
        /// The environment, such as staging.
        name: String,
        /// Delete it without asking, as in CI.
        #[arg(long)]
        force: bool,
    },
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
    Check {
        /// Check the app this build profile makes, such as staging. Default: production.
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum AndroidCredentialsCommand {
    /// Create the upload key that signs release builds for Google Play.
    ///
    /// Writes a keystore and its password to ~/.lairport/keystores/<app.id>, outside the
    /// project, where `build android --release` finds them. Back both files up: Google Play needs
    /// the same key for every update.
    Create {
        /// Create the key for the app this build profile makes, such as staging. Default: production.
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,

        /// Print what would be created, then exit.
        #[arg(long)]
        dry_run: bool,

        /// Create the key in Lairport Cloud instead, where it never leaves the cloud and signs
        /// cloud builds. For an app Google Play has never seen. Needs `lairport login`.
        #[arg(long, conflicts_with = "dry_run")]
        cloud: bool,
    },

    /// Send this machine's upload key and Google Play service account to Lairport Cloud, so cloud
    /// builds are signed with the key and `build --cloud --submit` can upload to Google Play.
    ///
    /// Reads the key `create` wrote to ~/.lairport/keystores/<app.id>, and the service account's
    /// JSON key from ~/.lairport/google-play.json or GOOGLE_APPLICATION_CREDENTIALS, the same one
    /// `submit android` uses. Sends whichever this machine has. Needs `lairport login`.
    Push {
        /// Send the keys of the app this build profile makes, such as staging. Default: production.
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,
    },

    /// Set up the Google Play service account that `submit android` and `build --cloud --submit`
    /// upload with.
    ///
    /// Uses the gcloud CLI, signed in with `gcloud auth login`, to create a Google Cloud project,
    /// enable the Google Play Android Developer API, and create a service account whose JSON key
    /// it saves to ~/.lairport/google-play.json. Google lets only you invite the account in Play
    /// Console, so it then waits for that, checks the account can reach app.id, and sends the key
    /// to Lairport Cloud when you're signed in. Skips the steps already done.
    Setup {
        /// Set up the app this build profile makes, such as staging. Default: production.
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,

        /// Use this Google Cloud project instead of creating one.
        #[arg(long, value_name = "ID")]
        project: Option<String>,

        /// Keep this app's key in ~/.lairport/google-play/<app.id>.json instead of the key every app
        /// on this machine shares, for an app on another Play developer account.
        #[arg(long)]
        separate: bool,

        /// Print the gcloud commands it would run, then exit.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// The app's name, shown under its icon.
    #[arg(long)]
    pub name: Option<String>,

    /// The bundle ID and Android application ID, such as com.acme.receipts.
    #[arg(long)]
    pub id: Option<String>,

    /// The production URL the app loads, such as https://acme.com.
    #[arg(long)]
    pub url: Option<String>,

    /// Accept the defaults instead of prompting.
    #[arg(long, short)]
    pub yes: bool,

    /// Replace lairport.toml and the starter files in apps/native if they exist.
    ///
    /// Keeps the app's name, ID, and URL, and never writes in a crates/shared you have. In a
    /// terminal, init lists the files and asks first, unless you pass --yes. It stops when one of
    /// them has changes you haven't committed to Git. With --starter-kit, the kit also goes on an
    /// app that isn't new, and replaces the files they share.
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
    /// The features to add. Without any, lists them all.
    #[arg(value_enum, num_args = 0..)]
    pub features: Vec<commands::install::Feature>,

    /// Show the changes without writing anything.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct ScreenshotArgs {
    /// The platform whose screen to capture. Defaults to the only one running.
    #[arg(value_enum)]
    pub platform: Option<Platform>,

    /// The simulator, emulator, or phone: its name or ID from `lairport devices`.
    #[arg(long)]
    pub device: Option<String>,

    /// Where to save the PNG. Defaults to a new file in target/lairport/screenshots.
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Where to open the app. Defaults to a booted simulator or connected emulator or phone, and
    /// to the browser when there is none.
    #[arg(value_enum)]
    pub target: Option<commands::verify::Target>,

    /// A page to visit, such as /dashboard. Repeat it for more pages. Defaults to
    /// server.start_path and every tab's path.
    #[arg(long = "path", value_name = "PATH")]
    pub paths: Vec<String>,

    /// The simulator, emulator, or phone: its name or ID from `lairport devices`.
    #[arg(long)]
    pub device: Option<String>,

    /// Also screenshot every page in dark mode, on a phone or in Chrome.
    #[arg(long)]
    pub dark: bool,

    /// In Chrome, screenshot each page alone, without the stand-in header and tab bar around it.
    #[arg(long)]
    pub bare: bool,

    /// Log in first with this email, on the login page's form.
    #[arg(long, value_name = "EMAIL", requires = "password")]
    pub login: Option<String>,

    /// The path of the login page for --login.
    #[arg(long, value_name = "PATH", default_value = "/login")]
    pub login_path: String,

    /// The password for --login. Set LAIRPORT_VERIFY_PASSWORD instead to keep it out of the process
    /// list and your shell history.
    #[arg(long, env = "LAIRPORT_VERIFY_PASSWORD", hide_env_values = true)]
    pub password: Option<String>,

    /// The port the app loads pages from. The Laravel Rust server runs on the next one.
    #[arg(long, default_value_t = 8400)]
    pub port: u16,

    /// Where to write the screenshots and results.json, in a folder named after the target.
    /// Replaces the last run.
    #[arg(long, value_name = "DIR", default_value = commands::verify::OUTPUT)]
    pub output: PathBuf,
}

#[derive(Debug, Args)]
pub struct DocsArgs {
    /// The page to print, such as `tabs`, `push-notifications`, or `configuration`.
    pub topic: Option<String>,

    /// Print the folder the docs are in, for tools that read them as files.
    #[arg(long, conflicts_with = "topic")]
    pub path: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Check only this platform's toolchain.
    #[arg(value_enum)]
    pub platform: Option<Platform>,

    /// The platform as an option, as before 0.14. Lairport Cloud's build scripts still pass it.
    #[arg(long = "platform", value_enum, value_name = "PLATFORM", hide = true, conflicts_with = "platform")]
    pub platform_option: Option<Platform>,

    /// Also check what a store release needs: a production server.url, signing keys, and the
    /// store credentials `submit` uses. It asks your live server for a page and its link files, and
    /// builds your server to list its routes, so a first run can take minutes. `doctor desktop
    /// --release` on a Mac also checks your Developer ID and the notarization key.
    #[arg(long)]
    pub release: bool,

    /// With --release, check the app this build profile makes, such as staging. Default: production.
    #[arg(long, value_name = "NAME", requires = "release")]
    pub profile: Option<String>,

    /// Run the fix of each failure and warning that has one, asking before each, then check again.
    /// Without a terminal to ask in, it needs --yes. It lists the fixes you run yourself.
    #[arg(long)]
    pub fix: bool,

    /// With --fix, run the fixes without asking. The ones you run yourself still don't run.
    #[arg(long, short)]
    pub yes: bool,
}

impl DoctorArgs {
    /// The platform to check, as a word or as the old `--platform` option.
    pub fn platform(&self) -> Option<Platform> {
        self.platform.or(self.platform_option)
    }
}

#[derive(Debug, Args)]
pub struct DevArgs {
    /// Also build and launch the native app on these platforms, up to three.
    #[arg(value_enum, value_name = "PLATFORM", num_args = 0..=3)]
    pub platforms: Vec<Platform>,

    /// The simulator, emulator, or device to launch: its name or part of it, such as "iPhone 17
    /// Pro" or moto, or an adb serial from `adb devices`. `emulator` (or `simulator`) uses a
    /// running one, or starts one: `[dev] emulator`, or your only one. A stopped emulator's name
    /// starts it too, and dev stops what it started when it ends. With both ios and android, pass
    /// it once for each; `simulator` is then for iOS and `emulator` for Android.
    #[arg(long, requires = "platforms", add = clap_complete::engine::ArgValueCandidates::new(commands::completions::devices))]
    pub device: Vec<String>,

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
    #[arg(long, value_enum, value_name = "PROVIDER", conflicts_with = "host")]
    #[allow(clippy::option_option)]
    pub tunnel: Option<Option<crate::tunnel::Provider>>,

    /// Reach the app at your own tunnel's lasting HTTPS address, such as https://dev.acme.com,
    /// which forwards to the server's port. Starts no tunnel. Overrides dev.url. Alpha.
    #[arg(long, value_name = "URL", conflicts_with_all = ["host", "tunnel"])]
    pub url: Option<String>,

    /// Print the commands dev would run, then exit.
    #[arg(long)]
    pub dry_run: bool,

    /// Show all of Gradle's output and the device's whole log, not only the app's own logs and
    /// every warning and error.
    #[arg(long)]
    pub verbose: bool,
}

/// What `--build-number` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildNumber {
    /// One above the highest number in the store.
    Auto,
    Number(u32),
}

impl BuildNumber {
    /// The highest version code Google Play takes.
    pub const HIGHEST: u32 = 2_100_000_000;

    fn parse(text: &str) -> Result<Self, String> {
        if text == "auto" {
            return Ok(Self::Auto);
        }
        let number = text.parse().ok().filter(|number| (1..=Self::HIGHEST).contains(number));
        number.map(Self::Number).ok_or_else(|| format!("use a number in 1..={}, or auto", Self::HIGHEST))
    }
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
    /// release.android_targets. On a Mac, `build desktop --release` stops unless the app will be
    /// signed with your Developer ID and notarized, so that every Mac opens it.
    #[arg(long, conflicts_with_all = ["debug", "simulator", "apk"])]
    pub release: bool,

    /// Use this build number instead of app.build. Stores reject a number they have already seen.
    /// `auto` is one above the highest number in Google Play or App Store Connect, or app.build if
    /// that is higher. It reads the store with the key that `submit` uses. With --cloud, Lairport
    /// Cloud reads Google Play, for a bundle and with the service account you sent it; without
    /// them, it uses the number of the cloud build.
    #[arg(long, value_name = "NUMBER", value_parser = BuildNumber::parse)]
    pub build_number: Option<BuildNumber>,

    /// Build on Lairport Cloud instead of this machine, then download the build to
    /// target/mobile-cloud: Android's APK, or its AAB with --aab or --release, or the desktop's
    /// Linux and Windows installers (alpha), signed with the keys on the app's Signing page in the
    /// dashboard. An APK ends with a QR code that installs it
    /// on a phone. Asks first when the app has no upload key in the cloud. Needs `lairport login`.
    #[arg(long, conflicts_with_all = ["debug", "simulator", "tauri_args"])]
    pub cloud: bool,

    /// Desktop with --cloud: build installers only for this system, linux or windows. Repeat it
    /// for both, the default. macOS cloud builds are coming soon.
    #[arg(long, value_enum, requires = "cloud", value_name = "SYSTEM")]
    pub target: Vec<DesktopTarget>,

    /// Build with a profile, such as staging: its keys, such as server.url, app.id, and app.name,
    /// replace lairport.toml's own. `development` builds pick their server on the phone, offering
    /// LAIRPORT_DEV_URL and [dev] url first. Profiles are `[profiles.<name>]` in lairport.toml, or, with
    /// --cloud, also in your dashboard. A cloud build uses the dashboard environment of the same
    /// name, when there is one, unless --environment names another.
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,

    /// With --cloud: build with this environment's variables from the dashboard, such as staging.
    #[arg(long, requires = "cloud", value_name = "NAME")]
    pub environment: Option<String>,

    /// With --cloud: start the build and return, instead of following its log and downloading it.
    #[arg(long, requires = "cloud")]
    pub no_wait: bool,

    /// Android with --cloud: build an AAB and send it to Google Play once it's signed, to this
    /// destination, such as --submit="QA testers", or a track, or release.play_track (internal by
    /// default). Needs the app's upload key and a Play service account in Lairport Cloud;
    /// `lairport credentials android setup` or `push` sends them.
    #[arg(
        long,
        requires = "cloud",
        value_name = "DESTINATION",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with = "apk"
    )]
    pub submit: Option<Option<String>>,

    /// With --cloud: build files with uncommitted changes as they are. Without it, --submit asks
    /// first, or stops where nobody can answer, such as in CI.
    #[arg(long, requires = "cloud")]
    pub allow_dirty: bool,

    /// Android with --cloud: build even when the app has no upload key in the cloud. Google Play
    /// won't take the unsigned AAB. Without it, an AAB build asks first, or stops where nobody can
    /// answer, such as in CI.
    #[arg(long, requires = "cloud", conflicts_with = "submit")]
    pub allow_unsigned: bool,

    /// With --submit: release to production without asking. Without it, a release to
    /// the production track asks first, or stops where nobody can answer, such as in CI.
    #[arg(long, requires = "submit")]
    pub force: bool,

    /// With --submit: the staged rollout and release notes.
    #[command(flatten)]
    pub store_release: ReleaseArgs,

    /// Print the commands build would run, then exit. With --cloud, print each file it would upload
    /// and the size of the upload instead, and send nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Extra arguments passed to `tauri <platform> build`, after `--`.
    #[arg(last = true, value_name = "TAURI_ARGS")]
    pub tauri_args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct SubmitArgs {
    /// The store to upload to: ios for App Store Connect, android for Google Play.
    // Desktop is a platform too, but has no store, so the help doesn't list the values.
    #[arg(value_enum, hide_possible_values = true)]
    pub platform: Platform,

    /// The build profile to send, such as staging. Default: production. With --build, it confirms the
    /// profile that build was made with, which a release to production needs for any but production.
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,

    /// The .ipa or .aab to upload, instead of the profile's newest store build.
    #[arg(long, value_name = "FILE", conflicts_with = "build")]
    pub path: Option<PathBuf>,

    /// Android only: the Google Play track, instead of release.play_track.
    #[arg(long, value_parser = ["internal", "alpha", "beta", "production"], conflicts_with = "to")]
    pub track: Option<String>,

    /// Android only: have Lairport Cloud send this cloud build, by its number, without
    /// downloading it. Needs `lairport login`.
    #[arg(long, value_name = "NUMBER")]
    pub build: Option<u32>,

    /// With --build: the destination to send it to, such as "QA testers", or a track.
    #[arg(long, value_name = "DESTINATION", requires = "build")]
    pub to: Option<String>,

    /// Android only: the staged rollout and release notes.
    #[command(flatten)]
    pub release: ReleaseArgs,

    /// Android only: release to production without asking. Without it, a release to
    /// the production track asks first, or stops where nobody can answer, such as in CI.
    #[arg(long)]
    pub force: bool,

    /// iOS only: finish after the upload, and leave the build out of release.testflight_groups.
    /// Without it, submit waits up to an hour for Apple to process the build, then adds it.
    #[arg(long)]
    pub no_wait: bool,

    /// After the upload, tag the commit the build is from in Git, such as app-v1.2.0+42, for
    /// `lairport diff` to compare with. It stops before the upload when it can't.
    #[arg(long, conflicts_with = "build")]
    pub tag: bool,

    /// Print what would be uploaded, then exit.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct UpgradeArgs {
    /// Update package.json without running `npm install`.
    #[arg(long)]
    pub no_install: bool,

    /// Show the changes and the commands to run without doing any of them.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Fail if a generated file is out of date, a profile has a problem, or part of the app is from
    /// another minor version of Lairport, without writing. For CI.
    #[arg(long)]
    pub check: bool,

    /// Remove the Xcode and Gradle projects in apps/native/gen, so the next dev or build makes
    /// them again, such as after an Xcode or Android SDK update. The Xcode project is kept in
    /// target/lairport/replaced.
    #[arg(long, conflicts_with = "check")]
    pub fresh: bool,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Check lairport.toml and report every problem.
    Check,
    /// Print the JSON Schema of lairport.toml, for editor completion.
    Schema,
    /// Print the path-configuration.json generated from lairport.toml.
    PathConfig,
    /// Set one key in lairport.toml, keeping its comments and layout.
    ///
    /// Name the key as the file does, dotted, such as `server.url` or `profiles.staging.app.name`.
    /// The value is text, a number, or true or false, whichever the key takes; write a list as
    /// TOML, such as `'["SENTRY_DSN"]'`. The file is checked afterwards, and left as it was if the
    /// value doesn't fit.
    Set {
        /// The key, such as server.url.
        key: String,
        /// Its new value.
        value: String,
    },
}

/// A system Lairport Cloud builds desktop installers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DesktopTarget {
    /// The .AppImage, .deb, and .rpm.
    Linux,
    /// The -setup.exe.
    Windows,
    /// The .dmg, which needs a Mac builder (coming soon).
    Macos,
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

/// Whether `command` works on the app it is run in. The others run anywhere, so an app that still
/// has the names from before Lairport 0.5 doesn't stop them.
fn needs_project(command: &Command) -> bool {
    match command {
        Command::Upgrade(_)
        | Command::RegistryToken
        | Command::Completions { .. }
        | Command::Config(ConfigCommand::Schema)
        | Command::Login
        | Command::Logout
        | Command::Auth(_)
        | Command::Devices
        | Command::Emulator(_)
        | Command::Docs(_) => false,
        Command::Init(_)
        | Command::Install(_)
        | Command::Doctor(_)
        | Command::Dev(_)
        | Command::Build(_)
        | Command::Submit(_)
        | Command::Sync(_)
        | Command::Diff { .. }
        | Command::Config(ConfigCommand::Check | ConfigCommand::PathConfig | ConfigCommand::Set { .. })
        | Command::Screenshot(_)
        | Command::Verify(_)
        | Command::Credentials(_)
        | Command::Builds(_)
        | Command::Profiles(_)
        | Command::Environments(_)
        | Command::Destinations(_)
        | Command::Promote(_)
        | Command::Rollout(_)
        | Command::Link { .. }
        | Command::Unlink
        | Command::Agent(_) => true,
    }
}

/// The parts of the release in alpha that `command` uses on `host`. Android builds and `submit
/// android` are stable, and the CLI on Linux and iOS are beta; push notifications on iOS, desktop,
/// other hosts, native screens, the newer paid plugins, and App Store submission are alpha. Only
/// `init` and `doctor` name the host. `push` is whether the app has push notifications.
fn alpha_parts(command: &Command, host: &str, push: bool) -> Vec<String> {
    use commands::install::Feature;
    use commands::starter_kit::StarterKit;

    let mut parts = Vec::new();
    let platform = match command {
        Command::Doctor(args) => args.platform(),
        Command::Dev(args) => {
            // It may run several.
            if push && args.platforms.contains(&Platform::Ios) {
                parts.push("push notifications on iOS".to_owned());
            }
            args.platforms.iter().copied().find(|platform| *platform == Platform::Desktop)
        }
        Command::Build(args) => Some(args.platform),
        Command::Submit(args) => Some(args.platform),
        Command::Credentials(CredentialsCommand::Ios(_)) => Some(Platform::Ios),
        Command::Screenshot(args) => args.platform,
        Command::Verify(args) => args.target.and_then(commands::verify::Target::platform),
        _ => None,
    };
    match platform {
        Some(Platform::Ios) if push => parts.push("push notifications on iOS".to_owned()),
        Some(Platform::Desktop) => parts.push("the desktop app".to_owned()),
        _ => {}
    }
    match command {
        Command::Submit(args) if args.platform == Platform::Ios => parts.push("store submission on iOS".to_owned()),
        Command::Doctor(args) if args.release && args.platform() != Some(Platform::Android) => {
            parts.push("the store release check".to_owned())
        }
        Command::Install(args) => {
            for feature in &args.features {
                match feature {
                    Feature::BiometricLogin | Feature::SecureStorage | Feature::PrivacyScreen => {
                        parts.push(feature.name().replace('-', " "))
                    }
                    Feature::Oauth => parts.push("OAuth sign-in".to_owned()),
                    Feature::NativeScreens => parts.push("native screens".to_owned()),
                    _ => {}
                }
            }
        }
        Command::Init(args) if args.starter_kit == Some(StarterKit::Native) => parts.push("native screens".to_owned()),
        Command::Devices => parts.push("`lairport devices`".to_owned()),
        Command::Screenshot(_) => parts.push("`lairport screenshot`".to_owned()),
        Command::Verify(_) => parts.push("`lairport verify`".to_owned()),
        _ => {}
    }
    // Last, so "the CLI on macOS, iOS" can't read as "the CLI on macOS and on iOS".
    if host != "Linux" && matches!(command, Command::Init(_) | Command::Doctor(_)) {
        parts.push(format!("the CLI on {host}"));
    }
    parts
}

/// Whether an iOS command's app has push notifications, which are still alpha on iOS.
fn ios_push(command: &Command, cwd: &std::path::Path) -> bool {
    let ios = match command {
        Command::Dev(args) => args.platforms.contains(&Platform::Ios),
        Command::Build(args) => args.platform == Platform::Ios,
        Command::Submit(args) => args.platform == Platform::Ios,
        _ => false,
    };
    ios && project::Project::find(cwd)
        .and_then(|project| project.config())
        .is_ok_and(|config| config.push_notifications())
}

/// One line naming everything alpha a command uses, such as "iOS and store submission are in
/// alpha, so expect rough edges."
fn alpha_warning(parts: &[String]) -> Option<String> {
    let (last, rest) = parts.split_last()?;
    let list = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
    let plural = ["push notifications", "native screens"].iter().any(|part| last.starts_with(part));
    let verb = if rest.is_empty() && !plural { "is" } else { "are" };
    let mut sentence = format!("{list} {verb} in alpha, so expect rough edges.");
    if !sentence.starts_with("iOS") && !sentence.starts_with('`') {
        sentence[..1].make_ascii_uppercase();
    }
    Some(sentence)
}

/// Runs the command and returns the process exit code.
pub fn run(cli: Cli) -> miette::Result<u8> {
    let cwd = match cli.working_dir {
        Some(dir) => std::path::absolute(&dir).map_err(|error| {
            miette::miette!(code = "cli::working_dir", "cannot use --working-dir {}: {error}", dir.display())
        })?,
        None => std::env::current_dir().map_err(|error| {
            miette::miette!(code = "cli::current_dir", "cannot read the current directory: {error}")
        })?,
    };
    if cli.json {
        ui::use_json();
    }
    // A program reading --json gets the result, not a warning about it.
    if !cli.json
        && let Some(warning) = alpha_warning(&alpha_parts(&cli.command, desktop_name(), ios_push(&cli.command, &cwd)))
    {
        ui::warn(warning);
    }
    if needs_project(&cli.command)
        && let Ok(project) = project::Project::find(&cwd)
    {
        project.require_current_names()?;
        if !cli.json
            && let Some(warning) = commands::upgrade::warning(&project)
        {
            ui::warn(warning);
        }
    }
    let result = match cli.command {
        Command::Init(args) => commands::init::run(&cwd, args),
        Command::Install(args) => commands::install::run(&cwd, args),
        Command::Doctor(args) => commands::doctor::run(&cwd, args),
        Command::Dev(args) => commands::dev::run(&cwd, args),
        Command::Build(args) => commands::build::run(&cwd, args),
        Command::Submit(args) => commands::submit::run(&cwd, args),
        Command::Sync(args) => commands::sync::run(&cwd, args),
        Command::Upgrade(args) => commands::upgrade::run(&cwd, args),
        Command::Diff { against } => commands::diff::run(&cwd, against),
        Command::Config(command) => commands::config::run(&cwd, command),
        Command::Credentials(command) => commands::credentials::run(&cwd, command),
        Command::Devices => commands::devices::run(),
        Command::Emulator(EmulatorCommand::Create { name }) => commands::emulator::create(&name),
        Command::Completions { shell } => commands::completions::run(shell),
        Command::Screenshot(args) => commands::screenshot::run(&cwd, args),
        Command::Verify(args) => commands::verify::run(&cwd, args),
        Command::Docs(args) => commands::docs::run(&cwd, args),
        Command::Auth(AuthCommand::Status) => commands::auth::status(),
        Command::Agent(AgentCommand::Pull { run, force, dry_run }) => commands::agent::pull(&cwd, &run, force, dry_run),
        Command::Builds(args) => commands::builds::run(&cwd, args),
        Command::Profiles(args) => commands::profiles::run(&cwd, args.command),
        Command::Environments(args) => commands::environments::run(&cwd, args.command),
        Command::Destinations(args) => commands::destinations::run(&cwd, args.command),
        Command::Promote(args) => commands::release::promote(&cwd, args),
        Command::Rollout(args) => commands::release::rollout(&cwd, args),
        Command::Link { repo, branch } => commands::link::link(&cwd, repo, branch),
        Command::Unlink => commands::link::unlink(&cwd),
        Command::Login => commands::login::login(),
        Command::Logout => commands::login::logout(),
        Command::RegistryToken => paid::registry_token(),
    };
    if let Ok(code) = &result
        && ui::json()
    {
        ui::print_json(*code == 0, None);
    }
    result
}

/// Prints an error the way the developer reads it: as a report in a terminal, with `ERROR` first
/// when redirected, and as the `error` of the JSON document with `--json`. Each lairport.toml
/// problem shows as its own report instead of nesting them.
pub fn report_error(report: &miette::Report) {
    use std::io::IsTerminal;

    use lairport_config::ConfigError;
    use owo_colors::{OwoColorize, Stream::Stderr};

    let config = report.downcast_ref::<ConfigError>();
    if ui::json() {
        let issues: Vec<serde_json::Value> = config
            .map(|error| {
                error
                    .issues()
                    .iter()
                    .map(|issue| {
                        serde_json::json!({
                            "code": issue.code(),
                            "path": issue.path(),
                            "line": issue.line(),
                            "message": issue.message(),
                            "help": issue.help_text(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let error = serde_json::json!({
            "code": report.code().map(|code| code.to_string()),
            "message": report.to_string(),
            "help": report.help().map(|help| help.to_string()),
            "issues": issues,
        });
        ui::print_json(false, Some(error));
    }
    let marker = if std::io::stderr().is_terminal() {
        "■".if_supports_color(Stderr, |t| t.red()).to_string()
    } else {
        "ERROR".to_owned()
    };
    match config {
        Some(error) => {
            ui::err_line(format_args!("{marker} {error}.\n"));
            for issue in error.issues() {
                ui::err_line(format_args!("{:?}", miette::Report::new(issue.clone())));
            }
        }
        None if std::io::stderr().is_terminal() => ui::err_line(format_args!("{report:?}")),
        None => ui::err_line(format_args!("{marker} {report:?}")),
    }
}

/// The words after `--device` up to the next option, quoted for the shell, when there are several,
/// as in `--device moto g play`.
fn unquoted_device(args: &[String]) -> Option<String> {
    let at = args.iter().position(|arg| arg == "--device")?;
    let words: Vec<&str> = args[at + 1..].iter().map(String::as_str).take_while(|arg| !arg.starts_with('-')).collect();
    let words = match words.last() {
        // A platform after the name isn't part of it.
        Some(&"ios" | &"android" | &"desktop") if words.len() > 2 => &words[..words.len() - 1],
        _ => &words[..],
    };
    (words.len() > 1).then(|| process::shell_quote(&words.join(" ")))
}

/// `args` with `--android`, `--ios`, or `--desktop` written as the platform word, such as
/// `lairport dev android`, when they hold one and the command then takes it. No command has those
/// flags, and some, such as `install`, take no platform.
fn platform_as_word(args: &[String]) -> Option<String> {
    let platforms = ["--android", "--ios", "--desktop"];
    if !args.iter().any(|arg| platforms.contains(&arg.as_str())) {
        return None;
    }
    let words: Vec<&str> = std::iter::once("lairport")
        .chain(args.iter().skip(1).map(String::as_str).filter(|arg| *arg != "--"))
        .map(|arg| if platforms.contains(&arg) { &arg[2..] } else { arg })
        .collect();
    Cli::try_parse_from(&words).ok()?;
    Some(words.into_iter().map(process::shell_quote).collect::<Vec<_>>().join(" "))
}

/// Runs the `lairport` command with this process's arguments.
pub fn main() -> ExitCode {
    // When the shell asks for completions, answer them and exit.
    clap_complete::CompleteEnv::with_factory(<Cli as clap::CommandFactory>::command).complete();
    miette::set_hook(Box::new(|_| {
        Box::new(miette::MietteHandlerOpts::new().terminal_links(false).context_lines(1).wrap_lines(false).build())
    }))
    .ok();

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        // A script that asked for JSON gets the usage error as JSON too.
        Err(error) if error.use_stderr() && std::env::args().any(|arg| arg == "--json") => {
            let text = error.render().to_string();
            let (message, help) = text.split_once('\n').unwrap_or((&text, ""));
            let output = serde_json::json!({
                "ok": false,
                "error": {
                    "code": "cli::invalid_arguments",
                    "message": message.trim_start_matches("error: "),
                    "help": help.trim(),
                },
                "messages": [],
                "next_steps": [],
            });
            ui::print_document(&output);
            return ExitCode::from(2);
        }
        Err(error) => {
            // clap's own tip for `dev --android` is `dev -- --android`, which fails again.
            let args: Vec<String> = std::env::args().collect();
            if let Some(quoted) = unquoted_device(&args)
                && error.kind() == clap::error::ErrorKind::UnknownArgument
            {
                ui::error(format!("Quote a device name with spaces: `--device {quoted}`."));
                std::process::exit(error.exit_code());
            }
            if let Some(fixed) = platform_as_word(&args) {
                ui::error(format!("The platform is a word, not an option. Run `{fixed}`."));
                let code = error.exit_code();
                std::process::exit(code);
            }
            error.exit()
        }
    };
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        // As an interrupt anywhere else ends a command, in signals.rs.
        Err(report) if ui::cancelled(&report) => {
            ui::info(report);
            ExitCode::from(130)
        }
        Err(report) => {
            report_error(&report);
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_platform_written_as_an_option_is_rewritten_as_a_word() {
        let args = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(super::platform_as_word(&args("lairport dev --android")).as_deref(), Some("lairport dev android"));
        assert_eq!(
            super::platform_as_word(&args("lairport dev -- --android")).as_deref(),
            Some("lairport dev android")
        );
        assert_eq!(
            super::platform_as_word(&args("lairport build --ios --release")).as_deref(),
            Some("lairport build ios --release")
        );
        assert_eq!(super::platform_as_word(&args("lairport dev androidd")), None);
        assert_eq!(
            super::platform_as_word(&args("lairport doctor --android")).as_deref(),
            Some("lairport doctor android")
        );
        assert_eq!(super::platform_as_word(&args("lairport install --ios")), None, "ios is no feature");
        let mut quoted = args("lairport dev --android --device");
        quoted.push("moto g".to_owned());
        assert_eq!(super::platform_as_word(&quoted).as_deref(), Some("lairport dev android --device 'moto g'"));
    }

    #[test]
    fn doctor_takes_the_platform_as_a_word_or_the_old_option() {
        let platform = |args: &[&str]| match Cli::try_parse_from([&["lairport", "doctor"], args].concat()) {
            Ok(Cli { command: Command::Doctor(args), .. }) => args.platform(),
            other => panic!("{other:?}"),
        };
        assert_eq!(platform(&["android"]), Some(Platform::Android));
        assert_eq!(platform(&["--platform", "android"]), Some(Platform::Android));
        assert_eq!(platform(&[]), None);
        assert!(Cli::try_parse_from(["lairport", "doctor", "ios", "--platform", "android"]).is_err());
    }

    use super::*;

    fn warning(host: &str, args: &[&str]) -> Option<String> {
        warning_with_push(host, args, false)
    }

    fn warning_with_push(host: &str, args: &[&str], push: bool) -> Option<String> {
        let cli = Cli::try_parse_from([&["lairport"], args].concat()).unwrap();
        alpha_warning(&alpha_parts(&cli.command, host, push))
    }

    #[test]
    fn only_alpha_parts_of_the_release_warn() {
        assert_eq!(warning("Linux", &["dev", "android"]), None);
        assert_eq!(warning("Linux", &["build", "android", "--release"]), None);
        assert_eq!(warning("Linux", &["credentials", "android", "create"]), None);
        assert_eq!(warning("Linux", &["install", "offline"]), None);
        // iOS is beta, except push notifications.
        assert_eq!(warning("Linux", &["build", "ios"]), None);
        assert_eq!(
            warning_with_push("Linux", &["build", "ios"], true).as_deref(),
            Some("Push notifications on iOS are in alpha, so expect rough edges.")
        );
        assert_eq!(warning_with_push("Linux", &["build", "android"], true), None);
        // Google Play submission is stable.
        assert_eq!(warning("Linux", &["submit", "android"]), None);
        assert_eq!(warning("Linux", &["doctor", "--platform", "android", "--release"]), None);
        assert_eq!(
            warning("Linux", &["install", "secure-storage"]).as_deref(),
            Some("Secure storage is in alpha, so expect rough edges.")
        );
        for args in [&["install", "native-screens"][..], &["init", "--starter-kit=native"]] {
            let expected = "Native screens are in alpha, so expect rough edges.";
            assert_eq!(warning("Linux", args).as_deref(), Some(expected), "{args:?}");
        }
        assert_eq!(warning("Linux", &["init", "--starter-kit"]), None, "the hybrid kit");
        assert_eq!(
            warning("macOS", &["submit", "ios"]).as_deref(),
            Some("Store submission on iOS is in alpha, so expect rough edges.")
        );
        // Only the commands that look at this computer say its CLI is alpha.
        for args in [
            &["completions", "zsh"][..],
            &["docs"],
            &["registry-token"],
            &["config", "check"],
            &["config", "schema"],
            &["build", "android"],
            &["dev"],
        ] {
            assert_eq!(warning("macOS", args), None, "{args:?}");
        }
        assert_eq!(
            warning("macOS", &["doctor"]).as_deref(),
            Some("The CLI on macOS is in alpha, so expect rough edges.")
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
