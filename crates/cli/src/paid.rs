//! How paid plugins reach an app: the dependency `sync` writes for them, and the notice the CLI
//! prints when one is added.

use laravel_mobile_config::PLUGINS;
use toml_edit::{InlineTable, Item, value};

use crate::ui;

/// The version of the paid plugins this CLI installs.
const VERSION: &str = "0.1";

/// A paid plugin's dependency, from the registry the app's `.cargo/config.toml` defines.
pub fn dependency(registry: &str) -> Item {
    let mut table = InlineTable::new();
    table.insert("version", VERSION.into());
    table.insert("registry", registry.into());
    value(table)
}

/// Tells the developer where a paid plugin's crate comes from, by its `[plugins]` key.
#[expect(dead_code, reason = "`laravel-mobile install` will call it")]
pub fn notice(key: &str) {
    let Some(plugin) = PLUGINS.iter().find(|plugin| plugin.key == key) else { return };
    let Some(registry) = plugin.registry else { return };
    ui::info(format!(
        "`{key}` is a paid plugin. Cargo downloads `{}` from the `{registry}` registry, so add that registry to \
         `.cargo/config.toml` with your licence before you build.",
        plugin.crate_name
    ));
}
