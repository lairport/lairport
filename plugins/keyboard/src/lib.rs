//! The on-screen keyboard for Lairport apps: when it opens and closes, how tall it is, and hiding
//! it, plus the bar of arrows and Done above it on iOS.
//!
//! Pages call it through `native.keyboard` in `@lairport/core`. The commands run in the native
//! code under `android/` and `ios/`, which also set the `--keyboard-inset` CSS variable to how
//! much of the page the keyboard covers.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_keyboard);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `keyboard = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("keyboard")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin("app.lairport.keyboard", "KeyboardPlugin")?;
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_keyboard)?;
            Ok(())
        })
        .build()
}
