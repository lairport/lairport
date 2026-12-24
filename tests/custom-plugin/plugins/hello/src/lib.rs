use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_hello);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("hello")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin("com.acme.hello", "HelloPlugin")?;
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_hello)?;
            Ok(())
        })
        .build()
}
