//! `laravel-mobile config`: check `mobile.toml` and print what it generates.

use std::path::Path;

use laravel_mobile_config::FILE_NAME;
use miette::Result;

use crate::ConfigCommand;
use crate::project::Project;
use crate::ui;

pub fn run(cwd: &Path, command: ConfigCommand) -> Result<u8> {
    match command {
        ConfigCommand::Schema => println!("{}", pretty(&laravel_mobile_config::json_schema())),
        ConfigCommand::PathConfig => {
            let config = Project::find(cwd)?.config()?;
            println!("{}", pretty(&config.path_configuration()));
        }
        ConfigCommand::Check => {
            let config = Project::find(cwd)?.config()?;
            ui::success(format!("{FILE_NAME} is valid."));
            let plugins: Vec<&str> = config.enabled_plugins().iter().map(|plugin| plugin.key).collect();
            let rows = [
                (
                    "App",
                    format!(
                        "{} ({}) {} build {}",
                        config.app.name, config.app.id, config.app.version, config.app.build
                    ),
                ),
                ("Server", format!("{}{}", config.server.url, config.server.start_path)),
                (
                    "Dev",
                    format!(
                        "host {}, port {}, Vite port {}",
                        config.dev.host,
                        config.dev.port.map_or("from SERVER_PORT, else 8000".into(), |port| port.to_string()),
                        config.dev.vite_port
                    ),
                ),
                ("Plugins", plugins.join(", ")),
                ("Tabs", if config.tabs.is_empty() { "none".into() } else { config.tabs.len().to_string() }),
            ];
            for (label, value) in rows {
                eprintln!("  {}  {value}", ui::dim(format!("{label:<8}")));
            }
        }
    }
    Ok(0)
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).expect("JSON values always serialize")
}
