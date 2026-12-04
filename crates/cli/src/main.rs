use std::process::ExitCode;

use clap::Parser;
use laravel_mobile_cli::Cli;
use laravel_mobile_config::ConfigError;
use owo_colors::{OwoColorize, Stream::Stderr};

fn main() -> ExitCode {
    miette::set_hook(Box::new(|_| {
        Box::new(miette::MietteHandlerOpts::new().terminal_links(false).context_lines(1).wrap_lines(false).build())
    }))
    .ok();

    match laravel_mobile_cli::run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(report) => {
            // Show each mobile.toml problem as its own report instead of nesting them.
            match report.downcast_ref::<ConfigError>() {
                Some(error) => {
                    eprintln!("{} {error}.\n", "■".if_supports_color(Stderr, |t| t.red()));
                    for issue in error.issues() {
                        eprintln!("{:?}", miette::Report::new(issue.clone()));
                    }
                }
                None => eprintln!("{report:?}"),
            }
            ExitCode::from(1)
        }
    }
}
