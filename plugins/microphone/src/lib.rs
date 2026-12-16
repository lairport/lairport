//! Microphone recording for Lairport apps: start, pause, resume, and stop a recording, with the
//! sound's level for a meter, as AAC in an `.m4a` file.
//!
//! Pages call it through `native.microphone` in `@lairport/core`. `start`, `pause`, and `resume`
//! run in the native code under `android/` and `ios/`, which also reports the level and a phone
//! call or another app taking the microphone. `stop` resolves where the recording was saved, and
//! `read` hands its bytes to the page.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_microphone);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `microphone = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("microphone");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::stop, phone::read]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.microphone", "MicrophonePlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_microphone)?;
        app.manage(phone::Native(native));
        app.manage(phone::Recordings::default());
        Ok(())
    });

    builder.build()
}

#[cfg(mobile)]
mod phone {
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use serde::{Deserialize, Serialize};
    use serde_json::{json, Value};
    use tauri::ipc::Response;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, State};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// The recordings this plugin saved. `read` reads only these, so the page can't ask for any
    /// other file on the phone.
    #[derive(Default)]
    pub struct Recordings(Mutex<HashSet<PathBuf>>);

    /// A finished recording, as the native code saved it.
    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Recording {
        path: PathBuf,
        name: String,
        #[serde(rename = "type")]
        mime_type: String,
        /// Seconds of sound, leaving out the time it was paused.
        duration: f64,
        size: u64,
    }

    /// Stops the recording, resolving where it was saved. A refusal keeps the native code's
    /// `code`, such as `notRecording`, as `start`, `pause`, and `resume` do.
    #[tauri::command]
    pub async fn stop<R: Runtime>(app: AppHandle<R>) -> Result<Recording, Value> {
        let native = app.state::<Native<R>>();
        let recording: Recording =
            native.0.run_mobile_plugin_async("stop", json!({})).await.map_err(|error| match error {
                PluginInvokeError::InvokeRejected(refusal) => {
                    json!({ "message": refusal.message, "code": refusal.code })
                }
                other => json!({ "message": other.to_string() }),
            })?;
        app.state::<Recordings>().0.lock().unwrap().insert(recording.path.clone());

        Ok(recording)
    }

    /// The bytes of a recording `stop` saved. The file stays where it is, for `native.files.upload`.
    #[tauri::command]
    pub async fn read(recordings: State<'_, Recordings>, path: PathBuf) -> Result<Response, String> {
        if !recordings.0.lock().unwrap().contains(&path) {
            return Err(format!("\"{}\" is not a recording this app made.", path.display()));
        }

        tauri::async_runtime::spawn_blocking(move || {
            std::fs::read(&path).map(Response::new).map_err(|error| format!("The recording could not be read: {error}"))
        })
        .await
        .map_err(|error| error.to_string())?
    }
}
