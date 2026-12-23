// SPDX-License-Identifier: MIT OR Apache-2.0

//! The on-screen keyboard for Lairport apps: when it opens and closes, how tall it is, and hiding
//! it, plus the bar of arrows and Done above it on iOS.
//!
//! Pages call it through `native.keyboard` in `@lairport/core`. The commands run in the native
//! code under `android/` and `ios/`, which also set the `--keyboard-inset` CSS variable to how
//! much of the page the keyboard covers. On the desktop the commands answer with an error.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_keyboard);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `keyboard = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-keyboard");

    #[cfg(desktop)]
    let builder = builder.invoke_handler(tauri::generate_handler![desktop::hide, desktop::accessory_bar]);

    #[cfg(mobile)]
    let builder = builder
        .setup(|app, api| {
            use tauri::Manager;

            #[cfg(target_os = "android")]
            let native = api.register_android_plugin("app.lairport.keyboard", "KeyboardPlugin")?;
            #[cfg(target_os = "ios")]
            let native = api.register_ios_plugin(init_plugin_lairport_keyboard)?;
            app.manage(phone::Native(native));
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                phone::page_loaded(webview);
            }
        });

    builder.build()
}

#[cfg(desktop)]
mod desktop {
    const PHONES_ONLY: &str = "The keyboard plugin runs on iOS and Android only.";

    #[tauri::command]
    pub fn hide() -> Result<(), &'static str> {
        Err(PHONES_ONLY)
    }

    #[tauri::command]
    pub fn accessory_bar() -> Result<(), &'static str> {
        Err(PHONES_ONLY)
    }
}

#[cfg(mobile)]
mod phone {
    use tauri::plugin::PluginHandle;
    use tauri::{Manager, Runtime, Webview};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// Sets `--keyboard-inset` again, since a new document starts without it. Pages can't call
    /// `pageLoaded`: it has no permission.
    pub fn page_loaded<R: Runtime>(webview: &Webview<R>) {
        let app = webview.app_handle().clone();
        // The native code answers from the main thread, which this runs on, so don't wait here.
        tauri::async_runtime::spawn(async move {
            let _ = app.state::<Native<R>>().0.run_mobile_plugin_async::<()>("pageLoaded", ()).await;
        });
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::desktop;

    #[test]
    fn the_desktop_says_where_the_plugin_runs() {
        let message = Err("The keyboard plugin runs on iOS and Android only.");

        assert_eq!(desktop::hide(), message);
        assert_eq!(desktop::accessory_bar(), message);
    }
}
