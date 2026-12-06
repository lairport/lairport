use std::process::ExitCode;

use clap::Parser;
use lairport_cli::Cli;

fn main() -> ExitCode {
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
            println!("{output:#}");
            return ExitCode::from(2);
        }
        Err(error) => error.exit(),
    };
    match lairport_cli::run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(report) => {
            lairport_cli::report_error(&report);
            ExitCode::from(1)
        }
    }
}
