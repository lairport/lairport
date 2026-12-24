//! `lairport:*` commands, which run the matching `lairport` command in the application's
//! directory, so `lairport:dev android` does what `lairport dev android` does.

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
forward!(Upgrade, "lairport:upgrade", "upgrade", "Move an app from an earlier release to this version of Lairport.");
forward!(Login, "lairport:login", "login", "Sign in to your Lairport account on this machine.");
forward!(Logout, "lairport:logout", "logout", "Sign out of your Lairport account on this machine.");

pub fn register(commands: &mut Commands) {
    commands.add::<Init>().add::<Doctor>().add::<Dev>().add::<Sync>().add::<Build>().add::<Submit>();
    commands.add::<Install>().add::<Config>().add::<Credentials>().add::<Upgrade>().add::<Login>().add::<Logout>();
}

fn run(verb: &str, arguments: &[String], console: &mut Console) -> laravel::Result<u8> {
    let base_path = laravel::config().app.base_path.clone();
    match Process::new("lairport").arg(verb).args(arguments).current_dir(base_path).status() {
        Ok(status) => Ok(status.code().map_or(1, |code| u8::try_from(code).unwrap_or(1))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            console.error("The lairport CLI is not installed.");
            console.line("Install it with `cargo install lairport --locked`, then run this command again.");
            Ok(1)
        }
        Err(error) => Err(laravel::Error::msg(format!("cannot run lairport {verb}: {error}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::{Commands, register};

    #[test]
    #[ignore = "the guide lists six of the twelve commands until docs-p31 lands"]
    fn the_guide_lists_every_command() {
        let mut commands = Commands::default();
        register(&mut commands);
        // The registry's debug output is its list of names, and the only public way to read them.
        let names: Vec<String> = serde_json::from_str(&format!("{commands:?}")).unwrap();
        assert!(!names.is_empty());

        let guide = include_str!("../docs/laravel-server.md");
        let missing: Vec<_> = names.iter().filter(|name| !guide.contains(&format!("`{name}`"))).collect();
        assert!(missing.is_empty(), "docs/laravel-server.md does not list {missing:?}");
    }
}
