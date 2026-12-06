//! `lairport:*` commands, which run the matching `lairport` command in the application's
//! directory, so `lairport:dev android` does what `lairport dev android` does. The `mobile:*`
//! names from before Lairport 0.5 still work, with a warning, until 0.6.

use std::process::Command as Process;

use laravel::console::{Commands, Console, clap};

/// Declares a command that hands its arguments to `lairport <verb>`, which prints its own
/// help for `--help`.
macro_rules! forward {
    ($name:ident, $command:literal, $verb:literal, $about:literal) => {
        #[doc = $about]
        #[derive(clap::Parser)]
        #[command(name = $command, about = $about, disable_help_flag = true)]
        struct $name {
            /// The arguments `lairport` takes; run with `--help` to list them.
            #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
            arguments: Vec<String>,
        }

        #[laravel::console::command]
        impl $name {
            async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
                run($verb, &self.arguments, console)
            }
        }
    };
}

/// Declares the `mobile:<verb>` name a command had before Lairport 0.5.
macro_rules! renamed {
    ($name:ident, $command:literal, $verb:literal) => {
        #[derive(clap::Parser)]
        #[command(
                    name = $command,
                    about = concat!("Renamed to lairport:", $verb, "; this name stops working in Lairport 0.6."),
                    disable_help_flag = true
                )]
        struct $name {
            #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
            arguments: Vec<String>,
        }

        #[laravel::console::command]
        impl $name {
            async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
                console.warn(concat!(
                    $command,
                    " is now lairport:",
                    $verb,
                    ". The old name stops working in Lairport 0.6."
                ));
                run($verb, &self.arguments, console)
            }
        }
    };
}

forward!(Init, "lairport:init", "init", "Add the iOS, Android, and desktop apps to this Laravel Rust application.");
forward!(Doctor, "lairport:doctor", "doctor", "Check this machine and lairport.toml for building the app.");
forward!(
    Dev,
    "lairport:dev",
    "dev",
    "Run the application with the app on a phone, simulator, emulator, or the desktop."
);
forward!(Sync, "lairport:sync", "sync", "Regenerate the native files in apps/native from lairport.toml.");
forward!(Build, "lairport:build", "build", "Build the app for a simulator, a device, the desktop, or the stores.");
forward!(Submit, "lairport:submit", "submit", "Upload the newest store build to App Store Connect or Google Play.");
forward!(Install, "lairport:install", "install", "Add optional features to the app, such as tabs or a plugin.");
forward!(Config, "lairport:config", "config", "Validate lairport.toml and print its schema or generated config.");
forward!(Credentials, "lairport:credentials", "credentials", "Create and check the keys the app stores need.");
forward!(Upgrade, "lairport:upgrade", "upgrade", "Move an app made before Lairport 0.5 to the new names.");
forward!(Login, "lairport:login", "login", "Sign in to your Lairport account on this machine.");
forward!(Logout, "lairport:logout", "logout", "Sign out of your Lairport account on this machine.");

renamed!(MobileInit, "mobile:init", "init");
renamed!(MobileDoctor, "mobile:doctor", "doctor");
renamed!(MobileDev, "mobile:dev", "dev");
renamed!(MobileSync, "mobile:sync", "sync");
renamed!(MobileBuild, "mobile:build", "build");
renamed!(MobileSubmit, "mobile:submit", "submit");

pub fn register(commands: &mut Commands) {
    commands.add::<Init>().add::<Doctor>().add::<Dev>().add::<Sync>().add::<Build>().add::<Submit>();
    commands.add::<Install>().add::<Config>().add::<Credentials>().add::<Upgrade>().add::<Login>().add::<Logout>();
    commands
        .add::<MobileInit>()
        .add::<MobileDoctor>()
        .add::<MobileDev>()
        .add::<MobileSync>()
        .add::<MobileBuild>()
        .add::<MobileSubmit>();
}

fn run(verb: &str, arguments: &[String], console: &mut Console) -> laravel::Result<u8> {
    let base_path = laravel::config().app.base_path.clone();
    match Process::new("lairport").arg(verb).args(arguments).current_dir(base_path).status() {
        Ok(status) => Ok(status.code().map_or(1, |code| u8::try_from(code).unwrap_or(1))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            console.error("The lairport CLI is not installed.");
            console.line("Install it with `cargo install lairport-cli`, then run this command again.");
            Ok(1)
        }
        Err(error) => Err(laravel::Error::msg(format!("cannot run lairport {verb}: {error}"))),
    }
}
