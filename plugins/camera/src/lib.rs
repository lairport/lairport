//! Photos and videos for Lairport apps: the phone's camera, and its photo library through the
//! system picker, which needs no permission.
//!
//! Pages call it through `native.camera` and `native.gallery` in `@lairport/core`. The native
//! code under `android/` and `ios/` opens the camera or the picker and saves what the user chose
//! in the app's cache. `read` then hands each file to the page once, as bytes, and deletes it.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_camera);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `camera = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("camera");

    #[cfg(mobile)]
    let builder = builder
        .invoke_handler(tauri::generate_handler![phone::take_photo, phone::record_video, phone::pick, phone::read])
        .setup(|app, api| {
            use tauri::Manager;

            #[cfg(target_os = "android")]
            let native = api.register_android_plugin("app.lairport.camera", "CameraPlugin")?;
            #[cfg(target_os = "ios")]
            let native = api.register_ios_plugin(init_plugin_camera)?;
            app.manage(phone::Native(native));
            app.manage(phone::Waiting::default());
            Ok(())
        });

    builder.build()
}

#[cfg(mobile)]
mod phone {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use tauri::ipc::Response;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, State};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// The files saved for the page and not read yet, by id. The page can read only these, so
    /// it can't ask for any other file on the phone.
    #[derive(Default)]
    pub struct Waiting {
        files: Mutex<HashMap<String, PathBuf>>,
        next: AtomicU64,
    }

    /// What the native code saved: an empty list when the user cancelled.
    #[derive(Deserialize)]
    struct Saved {
        files: Vec<SavedFile>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SavedFile {
        path: PathBuf,
        name: String,
        mime_type: String,
    }

    /// A file the page can read, named as it should be uploaded.
    #[derive(Serialize)]
    pub struct Picked {
        id: String,
        name: String,
        #[serde(rename = "type")]
        mime_type: String,
    }

    #[tauri::command]
    pub async fn take_photo<R: Runtime>(app: AppHandle<R>, options: Value) -> Result<Vec<Picked>, String> {
        run(&app, "takePhoto", options).await
    }

    #[tauri::command]
    pub async fn record_video<R: Runtime>(app: AppHandle<R>, options: Value) -> Result<Vec<Picked>, String> {
        run(&app, "recordVideo", options).await
    }

    #[tauri::command]
    pub async fn pick<R: Runtime>(app: AppHandle<R>, options: Value) -> Result<Vec<Picked>, String> {
        run(&app, "pick", options).await
    }

    /// The bytes of a file `take_photo`, `record_video`, or `pick` saved. Each file is read once,
    /// then deleted, so the cache doesn't fill up with photos.
    #[tauri::command]
    pub async fn read(waiting: State<'_, Waiting>, id: String) -> Result<Response, String> {
        let path = waiting
            .files
            .lock()
            .unwrap()
            .remove(&id)
            .ok_or_else(|| format!("There is no photo or video \"{id}\" to read. Each one can be read once."))?;

        tauri::async_runtime::spawn_blocking(move || {
            let bytes = std::fs::read(&path).map_err(|error| format!("The file could not be read: {error}"));
            let _ = std::fs::remove_file(&path);
            bytes.map(Response::new)
        })
        .await
        .map_err(|error| error.to_string())?
    }

    async fn run<R: Runtime>(app: &AppHandle<R>, command: &str, options: Value) -> Result<Vec<Picked>, String> {
        let native = app.state::<Native<R>>();
        let saved: Saved =
            native.0.run_mobile_plugin_async(command, options).await.map_err(|error| error.to_string())?;
        let waiting = app.state::<Waiting>();
        let mut files = waiting.files.lock().unwrap();

        Ok(saved
            .files
            .into_iter()
            .map(|file| {
                let id = waiting.next.fetch_add(1, Ordering::Relaxed).to_string();
                files.insert(id.clone(), file.path);
                Picked { id, name: file.name, mime_type: file.mime_type }
            })
            .collect())
    }
}
