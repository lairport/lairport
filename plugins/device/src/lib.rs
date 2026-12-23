//! The device for Lairport apps: an ID for this install, the model, the battery's level and
//! whether it's charging, the flashlight, and opening the app's page in the phone's Settings.
//!
//! Pages call it through `native.device` in `@lairport/core`. The commands run in the native code
//! under `android/` and `ios/`.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_device);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `device = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("lairport-device")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin("app.lairport.device", "DevicePlugin")?;
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_lairport_device)?;
            Ok(())
        })
        .build()
}
