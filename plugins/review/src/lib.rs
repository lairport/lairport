//! The store's review prompt for Lairport apps: Google Play's in-app review card on Android, and
//! StoreKit's review prompt on iOS.
//!
//! Pages call it through `native.review` in `@lairport/core`. The command runs in the native code
//! under `android/` and `ios/`.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_review);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `review = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("lairport-review")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin("app.lairport.review", "ReviewPlugin")?;
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_lairport_review)?;
            Ok(())
        })
        .build()
}
