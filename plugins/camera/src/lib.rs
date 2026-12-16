//! Photos and videos for Lairport apps: the phone's camera, and its photo library through the
//! system picker, which needs no permission.
//!
//! Pages call it through `native.camera` and `native.gallery` in `@lairport/core`. The native
//! code under `android/` and `ios/` opens the camera or the picker and saves what the user chose
//! in the app's cache. `read` then hands each file to the page once, as bytes, and deletes it.
//! `save` goes the other way: it puts a photo or video from the page in the photo library.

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
        .invoke_handler(tauri::generate_handler![
            phone::take_photo,
            phone::record_video,
            phone::pick,
            phone::read,
            phone::save
        ])
        .setup(|app, api| {
            use tauri::Manager;

            #[cfg(target_os = "android")]
            let native = api.register_android_plugin("app.lairport.camera", "CameraPlugin")?;
            #[cfg(target_os = "ios")]
            let native = api.register_ios_plugin(init_plugin_camera)?;
            app.manage(phone::Native(native));
            app.manage(phone::Waiting::default());

            // Files an earlier launch was saving to the library when the app closed.
            if let Ok(cache) = app.path().app_cache_dir() {
                let _ = std::fs::remove_dir_all(cache.join(phone::SAVING));
            }
            Ok(())
        });

    builder.build()
}

/// The photo and video types the photo library takes, by file extension.
const LIBRARY_TYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("m4v", "video/x-m4v"),
    ("webm", "video/webm"),
    ("3gp", "video/3gpp"),
];

/// The name and type a file keeps in the photo library: the page's type when the library takes
/// it, else the one its extension names. The name gets the type's extension, so the library
/// reads it right, and `photo` or `video` when it has none. Anything else is refused.
#[cfg_attr(not(mobile), allow(dead_code))]
fn library_file(name: &str, given_type: &str) -> Result<(String, String), String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let (stem, written) = last.rsplit_once('.').unwrap_or((last, ""));
    let extension = written.to_ascii_lowercase();
    let known = |mime: &str| LIBRARY_TYPES.iter().any(|(_, known)| *known == mime);
    let mime = if known(given_type) {
        given_type.to_owned()
    } else if let Some((_, mime)) = LIBRARY_TYPES.iter().find(|(known, _)| *known == extension) {
        (*mime).to_owned()
    } else {
        let what = if last.is_empty() { given_type } else { last };
        return Err(format!("Only photos and videos can be saved to the photo library, and \"{what}\" is neither."));
    };
    let extension = if LIBRARY_TYPES.contains(&(extension.as_str(), mime.as_str())) {
        written.to_owned()
    } else {
        LIBRARY_TYPES
            .iter()
            .find(|(_, known)| *known == mime)
            .map(|(extension, _)| (*extension).to_owned())
            .unwrap_or_default()
    };
    let stem = match stem.trim() {
        "" if mime.starts_with("video/") => "video",
        "" => "photo",
        stem => stem,
    };
    Ok((format!("{stem}.{extension}"), mime))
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

    /// The folder in the app's cache that a file from the page waits in while it is saved to the library.
    pub const SAVING: &str = "lairport-camera-saving";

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

    /// A photo or video for the library: the bytes of a `File` or `Blob` from the page, or a file
    /// the app has, such as one `native.files.download` saved.
    #[derive(Deserialize)]
    pub struct ToSave {
        #[serde(default)]
        name: String,
        #[serde(default, rename = "type")]
        mime_type: String,
        /// The file's bytes, in base64, as Android's WebView can't send raw bytes.
        data: Option<String>,
        path: Option<PathBuf>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeSave {
        path: PathBuf,
        name: String,
        mime_type: String,
    }

    /// Where the photo or video went: a `content://` URI on Android, and the asset's local
    /// identifier on iOS. No `id` when the user didn't allow the photo library.
    #[derive(Deserialize, Serialize)]
    pub struct InLibrary {
        id: Option<String>,
        name: Option<String>,
    }

    /// Saves a photo or video to the photo library, resolving where it went, or `null` when the
    /// user doesn't allow it.
    #[tauri::command]
    pub async fn save<R: Runtime>(app: AppHandle<R>, file: ToSave) -> Result<Option<InLibrary>, String> {
        let named = match (&file.path, file.name.is_empty()) {
            (Some(path), true) => path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            _ => file.name.clone(),
        };
        let (name, mime_type) = super::library_file(&named, &file.mime_type)?;

        let (path, temporary) = match (file.data, file.path) {
            (Some(data), _) => {
                let next = app.state::<Waiting>().next.fetch_add(1, Ordering::Relaxed);
                let extension = name.rsplit('.').next().unwrap_or_default();
                let folder = app.path().app_cache_dir().map_err(|error| error.to_string())?.join(SAVING);
                let path = folder.join(format!("{next}.{extension}"));
                let written = path.clone();
                tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
                    use base64::Engine;
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(&data)
                        .map_err(|error| format!("The file could not be read: {error}"))?;
                    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
                    std::fs::write(&written, bytes).map_err(|error| format!("The file could not be saved: {error}"))
                })
                .await
                .map_err(|error| error.to_string())??;
                (path, true)
            }
            (None, Some(path)) if path.is_file() => (path, false),
            (None, Some(path)) => return Err(format!("There is no file at {} to save.", path.display())),
            (None, None) => return Err("Pass a File, a Blob, or the path of a file the app saved.".to_owned()),
        };

        let native = app.state::<Native<R>>();
        let saved: Result<InLibrary, String> = native
            .0
            .run_mobile_plugin_async("save", NativeSave { path: path.clone(), name: name.clone(), mime_type })
            .await
            .map_err(|error| error.to_string());
        if temporary {
            let _ = std::fs::remove_file(&path);
        }
        let saved = saved?;
        Ok(saved.id.is_some().then_some(InLibrary { id: saved.id, name: Some(name) }))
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

#[cfg(test)]
mod tests {
    use super::library_file;

    fn kept(name: &str, mime_type: &str) -> (String, String) {
        library_file(name, mime_type).unwrap()
    }

    #[test]
    fn keeps_the_name_and_type_of_a_photo_or_video() {
        assert_eq!(kept("receipt.jpg", "image/jpeg"), ("receipt.jpg".into(), "image/jpeg".into()));
        assert_eq!(kept("Clip 2.MOV", "video/quicktime"), ("Clip 2.MOV".into(), "video/quicktime".into()));
    }

    #[test]
    fn reads_the_type_from_the_extension_when_the_page_gives_none() {
        // A path from native.files.download, and a File the browser couldn't type.
        assert_eq!(kept("/data/files/tour.mp4", ""), ("tour.mp4".into(), "video/mp4".into()));
        assert_eq!(kept("scan.HEIC", "application/octet-stream"), ("scan.HEIC".into(), "image/heic".into()));
    }

    #[test]
    fn gives_the_name_the_extension_its_type_has() {
        // A Blob has no name, and a canvas export's name may not match its type.
        assert_eq!(kept("", "image/png"), ("photo.png".into(), "image/png".into()));
        assert_eq!(kept("", "video/mp4"), ("video.mp4".into(), "video/mp4".into()));
        assert_eq!(kept("chart.jpg", "image/png"), ("chart.png".into(), "image/png".into()));
        assert_eq!(kept("selfie", "image/jpeg"), ("selfie.jpg".into(), "image/jpeg".into()));
    }

    #[test]
    fn refuses_what_the_photo_library_does_not_take() {
        let error = library_file("report.pdf", "application/pdf").unwrap_err();
        assert!(error.contains("\"report.pdf\" is neither"), "{error}");
        assert!(library_file("logo.svg", "image/svg+xml").is_err());
        assert!(library_file("", "").is_err());
    }
}
