//! `lairport config`: check `lairport.toml` and print what it generates.

use std::path::Path;

use miette::Result;

use crate::ConfigCommand;
use crate::project::Project;
use crate::ui;

pub fn run(cwd: &Path, command: ConfigCommand) -> Result<u8> {
    match command {
        ConfigCommand::Schema if ui::json() => ui::data("schema", lairport_config::json_schema()),
        ConfigCommand::Schema => println!("{}", pretty(&lairport_config::json_schema())),
        ConfigCommand::PathConfig => {
            let config = Project::find(cwd)?.config()?;
            match ui::json() {
                true => ui::data("path_configuration", config.path_configuration()),
                false => println!("{}", pretty(&config.path_configuration())),
            }
        }
        ConfigCommand::Check => {
            let project = Project::find(cwd)?;
            let config = project.config()?;
            ui::success(format!("{} is valid.", project.config_file()));
            for warning in config.material_icon_warnings() {
                ui::warn(warning);
            }
            ui::data("config", &config);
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
