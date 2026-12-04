//! `mobile:*` commands, which run the matching `laravel-mobile` command in the application's
//! directory, so `mobile:dev android` does what `laravel-mobile dev android` does.

use std::process::Command as Process;

use laravel::console::{Commands, Console, clap};

/// Declares a command that hands its arguments to `laravel-mobile <verb>`, which prints its own
/// help for `--help`.
macro_rules! forward {
    ($name:ident, $command:literal, $verb:literal, $about:literal) => {
        #[doc = $about]
        #[derive(clap::Parser)]
        #[command(name = $command, about = $about, disable_help_flag = true)]
        struct $name {
            /// The arguments `laravel-mobile` takes; run with `--help` to list them.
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

forward!(Init, "mobile:init", "init", "Add the iOS and Android app to this Laravel Rust application.");
forward!(Doctor, "mobile:doctor", "doctor", "Check this machine and mobile.toml for building the app.");
forward!(Dev, "mobile:dev", "dev", "Run the application with the app on a phone, simulator, or emulator.");
forward!(Sync, "mobile:sync", "sync", "Regenerate the native files in apps/mobile from mobile.toml.");
forward!(Build, "mobile:build", "build", "Build the app for a simulator, a device, or the stores.");
forward!(Submit, "mobile:submit", "submit", "Upload the newest store build to App Store Connect or Google Play.");

pub fn register(commands: &mut Commands) {
    commands.add::<Init>().add::<Doctor>().add::<Dev>().add::<Sync>().add::<Build>().add::<Submit>();
}

fn run(verb: &str, arguments: &[String], console: &mut Console) -> laravel::Result<u8> {
    let base_path = laravel::config().app.base_path.clone();
    match Process::new("laravel-mobile").arg(verb).args(arguments).current_dir(base_path).status() {
        Ok(status) => Ok(status.code().map_or(1, |code| u8::try_from(code).unwrap_or(1))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            console.error("The laravel-mobile CLI is not installed.");
            console.line("Install it with `cargo install laravel-mobile-cli`, then run this command again.");
            Ok(1)
        }
        Err(error) => Err(laravel::Error::msg(format!("cannot run laravel-mobile {verb}: {error}"))),
    }
}
