//! Photos and videos for Lairport apps: the phone's camera, and its photo library through the
//! system picker, which needs no permission.
//!
//! Pages call it through `native.camera` and `native.gallery` in `@lairport/core`. The native
//! code under `android/` and `ios/` opens the camera or the picker and saves what the user chose
//! in the app's cache. `read` then hands each file to the page once, as bytes, and deletes it,
//! while `keep` leaves it on the phone and gives the page its path, to upload or to save.
//! `save` goes the other way: it puts a photo or video from the page in the photo library.

#[cfg(any(mobile, test))]
use std::io::{Read, Seek};
#[cfg(any(mobile, test))]
use std::path::{Path, PathBuf};

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(any(mobile, test))]
use serde_json::{json, Value};

#[cfg(any(mobile, test))]
mod folders;
#[cfg(any(mobile, test))]
mod kind;
#[cfg(any(mobile, test))]
mod options;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_camera);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `camera = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-camera");

    #[cfg(mobile)]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            phone::take_photo,
            phone::record_video,
            phone::pick,
            phone::restored,
            phone::request_permissions,
            phone::read,
            phone::keep,
            phone::save
        ])
        .setup(|app, api| {
            use tauri::Manager;

            #[cfg(target_os = "android")]
            let native = api.register_android_plugin("app.lairport.camera", "CameraPlugin")?;
            #[cfg(target_os = "ios")]
            let native = api.register_ios_plugin(init_plugin_lairport_camera)?;
            app.manage(phone::Native(native));
            app.manage(phone::Waiting::default());
            app.manage(phone::Open::default());

            // Files an earlier launch was saving to the library when the app closed.
            if let Ok(cache) = app.path().app_cache_dir() {
                let _ = std::fs::remove_dir_all(cache.join(phone::SAVING));
                clear(&cache.join(phone::KEPT));
            }
            Ok(())
        });

    builder.build()
}

/// What a refused call rejects with: a message to show, and a code for the page to match, which the
/// guest package lists as `CameraErrorCode`.
#[cfg(any(mobile, test))]
fn refusal(code: &str, message: impl Into<String>) -> Value {
    json!({ "message": message.into(), "code": code })
}

/// The native code's refusal, with its code. One it didn't foresee has none, and counts as
/// unavailable. Tauri has codes of its own for a screen that is already open, and for one that is gone.
#[cfg(any(mobile, test))]
fn refused(code: Option<&str>, message: Option<String>) -> Value {
    match code {
        Some("RESULT_PENDING") => refusal(
            "busy",
            "Another screen is already open over the app, such as the share sheet. Try again once your user closes it.",
        ),
        Some("ORIGIN_UNAVAILABLE") => refusal(
            "closed",
            "The app's screen closed while the camera or photo picker was open. When the app opens again, restored() gives the photo or video the camera took.",
        ),
        _ => refusal(
            code.unwrap_or("unavailable"),
            message.unwrap_or_else(|| "The camera or photo picker failed.".to_owned()),
        ),
    }
}

/// A photo or video the native code could not save, and why.
#[cfg(any(mobile, test))]
#[derive(serde::Deserialize)]
struct Failed {
    name: String,
    message: String,
}

#[cfg(any(mobile, test))]
impl Failed {
    /// The whole sentence for the page, as the phone's own reason may not say which file it means.
    fn sentence(&self) -> String {
        format!("\"{}\" could not be saved: {}.", self.name, self.message.trim_end_matches('.'))
    }
}

/// The list entries for the files that could not be saved. When nothing was `saved`, the call is
/// refused instead, naming the first.
#[cfg(any(mobile, test))]
fn failures(saved: usize, failed: &[Failed]) -> Result<Vec<Value>, Value> {
    match failed.first() {
        Some(first) if saved == 0 => Err(refusal("unreadable", first.sentence())),
        _ => Ok(failed.iter().map(|file| json!({ "name": file.name, "error": file.sentence() })).collect()),
    }
}

/// The photo and video types the photo library takes, by file extension.
#[cfg(any(mobile, test))]
const LIBRARY_TYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("avif", "image/avif"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("m4v", "video/x-m4v"),
    ("webm", "video/webm"),
    ("3gp", "video/3gpp"),
];

/// A name's last part, as a page may give a whole path.
#[cfg(any(mobile, test))]
fn last_part(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or_default().trim()
}

/// The name a file of type `mime` keeps in the photo library. It gets the type's extension, so
/// the library reads it right, and `photo` or `video` when it has none.
#[cfg(any(mobile, test))]
fn library_name(name: &str, mime: &str) -> String {
    let last = last_part(name);
    let (stem, written) = last.rsplit_once('.').unwrap_or((last, ""));
    let fits = LIBRARY_TYPES.contains(&(written.to_ascii_lowercase().as_str(), mime));
    let extension = if fits {
        written
    } else {
        LIBRARY_TYPES.iter().find(|(_, known)| *known == mime).map_or("", |(extension, _)| extension)
    };
    let stem = match stem.trim() {
        "" if mime.starts_with("video/") => "video",
        "" => "photo",
        stem => stem,
    };
    format!("{stem}.{extension}")
}

/// The extensions of sound files.
#[cfg(any(mobile, test))]
const SOUNDS: &[&str] = &["m4a", "m4b", "aac", "mp3", "weba", "ogg", "wav"];

/// Whether a file's name has the extension of a sound file.
#[cfg(any(mobile, test))]
fn named_as_sound(name: &str) -> bool {
    let extension = last_part(name).rsplit_once('.').map_or("", |(_, extension)| extension);
    SOUNDS.contains(&extension.to_ascii_lowercase().as_str())
}

/// The type of the photo or video in `file`, named `name`. Any other file is refused. A WebM
/// recording of sound starts as a video does, so one the page or its name calls `sound` is refused too.
#[cfg(any(mobile, test))]
fn library_type(name: &str, sound: bool, mut file: impl Read + Seek) -> Result<&'static str, Value> {
    let sound = sound || named_as_sound(name);
    let mime = kind::of(&mut file).map_err(unreadable)?;
    mime.filter(|mime| !(sound && mime.starts_with("video/"))).ok_or_else(|| {
        let what = match last_part(name) {
            "" => "this file".to_owned(),
            last => format!("\"{last}\""),
        };
        refusal(
            "unsupported",
            format!("Only photos and videos can be saved to the photo library, and {what} is neither."),
        )
    })
}

#[cfg(any(mobile, test))]
fn unreadable(error: impl std::fmt::Display) -> Value {
    refusal("unreadable", format!("The file could not be read: {error}"))
}

/// The photo or video at a path from the page, which must be in one of the app's own `folders`,
/// with links resolved, and its type.
#[cfg(any(mobile, test))]
fn file_to_save(path: &Path, name: &str, folders: &[PathBuf]) -> Result<(PathBuf, &'static str), Value> {
    if !path.exists() {
        return Err(refusal("unreadable", format!("There is no file at {} to save.", path.display())));
    }
    let file = folders::within(path, folders).ok_or_else(|| {
        let message = format!("{} is outside the app's own folders, so the app can't reach it.", path.display());
        refusal("unreadable", message)
    })?;
    let opened = std::fs::File::open(&file).map_err(unreadable)?;
    // The page may give a name of its own, so the file's own name counts too.
    let mime = library_type(name, named_as_sound(&file.to_string_lossy()), opened)?;
    Ok((file, mime))
}

/// Moves a photo or video to `folder`, giving its new path and size. The name starts with its
/// `id`, and ends at random, as the ids start again with each launch.
#[cfg(any(mobile, test))]
fn move_to(folder: &Path, file: &Path, id: &str) -> std::io::Result<(PathBuf, u64)> {
    use std::hash::{BuildHasher, Hasher, RandomState};

    let random = RandomState::new().build_hasher().finish();
    let mut kept = folder.join(format!("{id}-{random:016x}"));
    if let Some(extension) = file.extension() {
        kept.set_extension(extension);
    }
    std::fs::create_dir_all(folder)?;
    std::fs::rename(file, &kept)?;
    let size = kept.metadata()?.len();
    Ok((kept, size))
}

/// Deletes the files an earlier launch left in `folder`. They are listed before the page can add
/// one of its own, and deleted on a thread, so the app doesn't wait.
#[cfg(any(mobile, test))]
fn clear(folder: &Path) -> std::thread::JoinHandle<()> {
    let left: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
    std::thread::spawn(move || {
        for file in left {
            let _ = std::fs::remove_file(file.path());
        }
    })
}

#[cfg(mobile)]
mod phone {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    use serde::de::DeserializeOwned;
    use serde::{Deserialize, Serialize};
    use serde_json::{json, Value};
    use tauri::async_runtime::Mutex as AsyncMutex;
    use tauri::ipc::Response;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, State, Webview};

    use super::options::{self, PhotoOptions, PickOptions, VideoOptions};
    use super::{refusal, unreadable, Failed};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// Held while a permission prompt, the camera or the picker is open, and let go when the call
    /// settles. Tauri keeps one permission callback for the app, so a second prompt would take the
    /// first call's answer.
    ///
    /// Upstream: not reported yet. Remove when each permission request in Tauri keeps its own callback.
    #[derive(Default)]
    pub struct Open(AsyncMutex<()>);

    /// The folder in the app's cache that a file from the page waits in while it is saved to the library.
    pub const SAVING: &str = "lairport-camera-saving";

    /// The folder in the app's cache for the files the page keeps, which last until the next
    /// launch. It is in `lairport-files`, the part of the cache whose files a page may upload.
    pub const KEPT: &str = "lairport-files/camera";

    /// The files saved for the page and not read or kept yet, by id. The page can ask only for
    /// these, and not for any other file on the phone.
    #[derive(Default)]
    pub struct Waiting {
        files: Mutex<HashMap<String, SavedFile>>,
        next: AtomicU64,
    }

    impl Waiting {
        fn take(&self, id: &str) -> Option<SavedFile> {
            self.files.lock().unwrap().remove(id)
        }
    }

    /// What the native code saved, and what it could not: two empty lists when the user cancelled.
    #[derive(Deserialize)]
    struct Saved {
        files: Vec<SavedFile>,
        #[serde(default)]
        failed: Vec<Failed>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SavedFile {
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

    /// A file the page keeps on the phone, by its path.
    #[derive(Serialize)]
    pub struct Kept {
        path: PathBuf,
        name: String,
        #[serde(rename = "type")]
        mime_type: String,
        size: u64,
    }

    #[tauri::command]
    pub async fn take_photo<R: Runtime>(webview: Webview<R>, options: Value) -> Result<Vec<Value>, Value> {
        run(&webview, "takePhoto", PhotoOptions::read(&options), options::failures(&options)).await
    }

    #[tauri::command]
    pub async fn record_video<R: Runtime>(webview: Webview<R>, options: Value) -> Result<Vec<Value>, Value> {
        run(&webview, "recordVideo", VideoOptions::read(&options), options::failures(&options)).await
    }

    #[tauri::command]
    pub async fn pick<R: Runtime>(webview: Webview<R>, options: Value) -> Result<Vec<Value>, Value> {
        run(&webview, "pick", PickOptions::read(&options), options::failures(&options)).await
    }

    /// The photo or video the camera took while Android ended the app behind it, once, and nothing
    /// otherwise. iOS shows the camera inside the app, so there is never one there.
    #[tauri::command]
    pub async fn restored<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Value>, Value> {
        // An open call gives its own photo.
        if cfg!(target_os = "ios") || app.state::<Open>().0.try_lock().is_err() {
            return Ok(Vec::new());
        }
        let saved = app.state::<Native<R>>().0.run_mobile_plugin_async("restored", ()).await.map_err(rejected)?;
        list(&app, saved, false)
    }

    /// Asks for the camera without opening it.
    #[tauri::command]
    pub async fn request_permissions<R: Runtime>(webview: Webview<R>) -> Result<Value, Value> {
        open(&webview, "requestPermissions", ()).await
    }

    /// The bytes of a file `take_photo`, `record_video`, or `pick` saved. Each file is read once,
    /// then deleted, so the cache doesn't fill up with photos.
    #[tauri::command]
    pub async fn read(waiting: State<'_, Waiting>, id: String) -> Result<Response, Value> {
        let SavedFile { path, .. } = waiting.take(&id).ok_or_else(|| {
            refusal("unreadable", format!("There is no photo or video \"{id}\" to read. Each one can be read once."))
        })?;

        tauri::async_runtime::spawn_blocking(move || {
            let bytes = std::fs::read(&path).map_err(unreadable);
            let _ = std::fs::remove_file(&path);
            bytes.map(Response::new)
        })
        .await
        .map_err(unavailable)?
    }

    /// Keeps a file `take_photo`, `record_video`, or `pick` saved, without reading it, and gives
    /// its path. It is deleted when the app next starts.
    #[tauri::command]
    pub async fn keep<R: Runtime>(app: AppHandle<R>, waiting: State<'_, Waiting>, id: String) -> Result<Kept, Value> {
        let folder = app.path().app_cache_dir().map_err(unavailable)?.join(KEPT);
        let SavedFile { path, name, mime_type } = waiting.take(&id).ok_or_else(|| {
            let message = format!("There is no photo or video \"{id}\" to keep. Each one can be read or kept once.");
            refusal("unreadable", message)
        })?;

        tauri::async_runtime::spawn_blocking(move || {
            let (path, size) = super::move_to(&folder, &path, &id).map_err(|error| {
                let _ = std::fs::remove_file(&path);
                refusal("unreadable", format!("The file could not be kept: {error}"))
            })?;
            Ok(Kept { path, name, mime_type, size })
        })
        .await
        .map_err(unavailable)?
    }

    /// The app's own folders, whose files a page may save by path: the documents folder,
    /// `lairport-files` in the data and cache folders, and `lairport-microphone`, where older
    /// versions of the microphone plugin recorded.
    /// One the phone doesn't have, such as when its storage is not mounted, is left out.
    fn own_folders<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
        let path = app.path();
        let recordings = if cfg!(target_os = "ios") { path.temp_dir() } else { path.app_cache_dir() };
        [
            path.document_dir(),
            path.app_data_dir().map(|data| data.join("lairport-files")),
            path.app_cache_dir().map(|cache| cache.join("lairport-files")),
            recordings.map(|folder| folder.join("lairport-microphone")),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// A photo or video for the library: the bytes of a `File` or `Blob` from the page, or a file
    /// the app has, such as one `native.files.download` saved. Its type comes from its bytes.
    #[derive(Deserialize)]
    pub struct ToSave {
        #[serde(default)]
        name: String,
        /// The type the page gives a `File` or `Blob`, which only tells sound from video.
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
        mime_type: &'static str,
    }

    /// Where the photo or video went: a `content://` URI on Android, and the asset's local
    /// identifier on iOS.
    #[derive(Serialize)]
    pub struct InLibrary {
        id: String,
        name: String,
    }

    /// What the native code answers once the library has the photo or video. Without an `id`, the
    /// user has to allow it first, on Android 9 and earlier.
    #[derive(Deserialize)]
    struct Added {
        id: Option<String>,
    }

    /// Saves a photo or video to the photo library, resolving where it went.
    #[tauri::command]
    pub async fn save<R: Runtime>(webview: Webview<R>, file: ToSave) -> Result<InLibrary, Value> {
        let app = webview.app_handle();
        let next = app.state::<Waiting>().next.fetch_add(1, Ordering::Relaxed);
        let saving = app.path().app_cache_dir().map_err(unavailable)?.join(SAVING);
        let folders = own_folders(app);

        let (path, name, mime_type, temporary) =
            tauri::async_runtime::spawn_blocking(move || match (file.data, file.path) {
                (Some(data), _) => {
                    use base64::Engine;
                    let bytes = base64::engine::general_purpose::STANDARD.decode(&data).map_err(unreadable)?;
                    let sound = file.mime_type.starts_with("audio/");
                    let mime_type = super::library_type(&file.name, sound, std::io::Cursor::new(&bytes))?;
                    let name = super::library_name(&file.name, mime_type);
                    let path = saving.join(format!("{next}.{}", name.rsplit('.').next().unwrap_or_default()));
                    std::fs::create_dir_all(&saving)
                        .and_then(|()| std::fs::write(&path, bytes))
                        .map_err(|error| refusal("unavailable", format!("The file could not be saved: {error}")))?;
                    Ok((path, name, mime_type, true))
                }
                (None, Some(path)) => {
                    let named = if file.name.is_empty() { path.to_string_lossy().into_owned() } else { file.name };
                    let (path, mime_type) = super::file_to_save(&path, &named, &folders)?;
                    Ok((path, super::library_name(&named, mime_type), mime_type, false))
                }
                (None, None) => {
                    Err(refusal("invalidOption", "Pass a File, a Blob, or the path of a file the app saved."))
                }
            })
            .await
            .map_err(unavailable)??;

        let added = add(&webview, &NativeSave { path: path.clone(), name: name.clone(), mime_type }).await;
        if temporary {
            let _ = std::fs::remove_file(&path);
        }
        Ok(InLibrary { id: added?, name })
    }

    /// Adds the file to the library, giving its id there. This runs off the phone's UI thread, as a
    /// call that names its webview would not, and names one only to ask for permission.
    async fn add<R: Runtime>(webview: &Webview<R>, file: &NativeSave) -> Result<String, Value> {
        let native = webview.state::<Native<R>>();
        let mut added: Added = native.0.run_mobile_plugin_async("save", file).await.map_err(rejected)?;
        if added.id.is_none() {
            // Waits for a prompt that is already open, such as another save's, rather than refuse.
            let open = webview.state::<Open>();
            let asking = open.0.lock().await;
            let _: Value =
                native.0.run_mobile_plugin_with_webview_async(webview, "allowSaving", ()).await.map_err(rejected)?;
            drop(asking);
            added = native.0.run_mobile_plugin_async("save", file).await.map_err(rejected)?;
        }
        added.id.ok_or_else(|| unavailable("the photo library gave no id"))
    }

    fn rejected(error: PluginInvokeError) -> Value {
        match error {
            PluginInvokeError::InvokeRejected(error) => super::refused(error.code.as_deref(), error.message),
            other => unavailable(other),
        }
    }

    fn unavailable(error: impl std::fmt::Display) -> Value {
        refusal("unavailable", format!("The camera or photo picker failed: {error}"))
    }

    /// Runs a command that opens something over the app, unless this plugin has something open.
    ///
    /// The call names its webview, so Tauri refuses it while another plugin's screen is open. A call
    /// without one would take that screen's result, and the other call would never settle.
    ///
    /// Upstream: https://github.com/tauri-apps/tauri/issues/16122. Remove when Tauri 3 has only contextual calls.
    async fn open<R: Runtime, T: DeserializeOwned>(
        webview: &Webview<R>,
        command: &str,
        options: impl Serialize,
    ) -> Result<T, Value> {
        let open = webview.state::<Open>();
        let Ok(_open) = open.0.try_lock() else {
            return Err(refusal("busy", "The camera or photo picker is already open."));
        };
        let native = webview.state::<Native<R>>();
        native.0.run_mobile_plugin_with_webview_async(webview, command, options).await.map_err(rejected)
    }

    /// Opens the camera or the picker with the options the page gave, unless one is wrong, and
    /// answers what the user took or picked. The native code logs those that failed either way.
    async fn run<R: Runtime>(
        webview: &Webview<R>,
        command: &str,
        options: Result<impl Serialize, String>,
        failures: Result<bool, String>,
    ) -> Result<Vec<Value>, Value> {
        let invalid = |message| refusal("invalidOption", message);
        let (options, failures) = (options.map_err(invalid)?, failures.map_err(invalid)?);
        list(webview.app_handle(), open(webview, command, options).await?, failures)
    }

    /// A `Picked` for each file, then an entry with an `error` for each that failed, when the page
    /// asked for `failures`.
    fn list<R: Runtime>(app: &AppHandle<R>, saved: Saved, failures: bool) -> Result<Vec<Value>, Value> {
        let failed = super::failures(saved.files.len(), &saved.failed)?;
        let waiting = app.state::<Waiting>();
        let mut files = waiting.files.lock().unwrap();

        let picked = saved.files.into_iter().map(|file| {
            let id = waiting.next.fetch_add(1, Ordering::Relaxed).to_string();
            let picked = json!(Picked { id: id.clone(), name: file.name.clone(), mime_type: file.mime_type.clone() });
            files.insert(id, file);
            picked
        });
        Ok(picked.chain(failed.into_iter().filter(|_| failures)).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde_json::{json, Value};

    use super::{clear, failures, file_to_save, library_name, move_to, refused, Failed};

    fn library_type(name: &str, sound: bool, bytes: &[u8]) -> Result<&'static str, Value> {
        super::library_type(name, sound, std::io::Cursor::new(bytes))
    }

    /// A temporary folder, deleted when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!("lairport-camera-{}-{number}", std::process::id()));
            fs::create_dir_all(folder.join("documents")).unwrap();
            Self(folder.canonicalize().unwrap())
        }

        /// Writes a file at `path` in this folder.
        fn write(&self, path: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(path);
            fs::write(&path, bytes).unwrap();
            path
        }

        /// What saving `path` by path gives, when only `documents` belongs to the app.
        fn save(&self, path: &Path) -> Result<(PathBuf, &'static str), Value> {
            file_to_save(path, &path.to_string_lossy(), &[self.0.join("missing"), self.0.join("documents")])
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const PHOTO: &[u8] = include_bytes!("../tests/fixtures/square.jpg");

    #[test]
    fn names_the_files_that_failed_and_refuses_when_all_did() {
        let failed: Vec<Failed> = serde_json::from_value(json!([
            { "name": "a.jpg", "message": "the photo could not be decoded" },
            { "name": "b.heic", "message": "The file is not available." },
        ]))
        .unwrap();
        let first = "\"a.jpg\" could not be saved: the photo could not be decoded.";

        let entries = failures(1, &failed).unwrap();
        assert_eq!(entries[0], json!({ "name": "a.jpg", "error": first }));
        assert_eq!(entries[1]["error"], "\"b.heic\" could not be saved: The file is not available.");
        assert_eq!(failures(0, &failed), Err(json!({ "message": first, "code": "unreadable" })));
        // The user cancelled.
        assert_eq!(failures(0, &[]), Ok(vec![]));
    }

    #[test]
    fn gives_tauri_s_own_refusals_a_code_the_page_knows() {
        let busy = refused(Some("RESULT_PENDING"), Some("another request is pending".to_owned()));
        assert_eq!(busy["code"], "busy");
        assert!(busy["message"].as_str().unwrap().starts_with("Another screen is already open"), "{busy}");
        let closed = refused(Some("ORIGIN_UNAVAILABLE"), None);
        assert_eq!(closed["code"], "closed");
        assert!(closed["message"].as_str().unwrap().contains("restored()"), "{closed}");
        assert_eq!(refused(Some("noReason"), Some("No.".to_owned())), json!({ "message": "No.", "code": "noReason" }));
        assert_eq!(refused(None, None)["code"], "unavailable");
    }

    #[test]
    fn keeps_the_name_of_a_photo_or_video() {
        assert_eq!(library_name("receipt.jpg", "image/jpeg"), "receipt.jpg");
        assert_eq!(library_name("Clip 2.MOV", "video/quicktime"), "Clip 2.MOV");
        assert_eq!(library_name("/data/files/tour.mp4", "video/mp4"), "tour.mp4");
    }

    #[test]
    fn gives_the_name_the_extension_its_type_has() {
        // A Blob has no name, and a canvas export's name may not match its type.
        assert_eq!(library_name("", "image/png"), "photo.png");
        assert_eq!(library_name("", "video/mp4"), "video.mp4");
        assert_eq!(library_name("chart.jpg", "image/png"), "chart.png");
        assert_eq!(library_name("selfie", "image/jpeg"), "selfie.jpg");
        assert_eq!(library_name("beach.jpg", "image/avif"), "beach.avif");
    }

    #[test]
    fn refuses_what_the_photo_library_does_not_take() {
        for (name, bytes, what) in [("report.pdf", &b"%PDF-1.4"[..], "\"report.pdf\""), ("", b"", "this file")] {
            let message = format!("Only photos and videos can be saved to the photo library, and {what} is neither.");
            assert_eq!(library_type(name, false, bytes), Err(json!({ "message": message, "code": "unsupported" })));
        }
    }

    const MP4: &[u8] = include_bytes!("../tests/fixtures/clip.mp4");
    const WEBM: &[u8] = b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm";

    #[test]
    fn refuses_sound_that_starts_as_a_video_does() {
        // A Blob from MediaRecorder has a type and no name.
        assert_eq!(library_type("", true, WEBM).unwrap_err()["code"], "unsupported");
        assert_eq!(library_type("", true, MP4).unwrap_err()["code"], "unsupported");
        assert_eq!(library_type("voice.M4A", false, MP4).unwrap_err()["code"], "unsupported");
        assert_eq!(library_type("", false, WEBM), Ok("video/webm"));
        assert_eq!(library_type("tour.mp4", false, MP4), Ok("video/mp4"));
        // Only a video can be sound by mistake.
        assert_eq!(library_type("cover.mp3", true, PHOTO), Ok("image/jpeg"));
    }

    #[test]
    fn refuses_a_recording_by_its_path_whatever_name_the_page_gives() {
        let root = Folder::new();
        let recording = root.write("documents/voice.m4a", MP4);
        assert_eq!(root.save(&recording).unwrap_err()["code"], "unsupported");
        let renamed = file_to_save(&recording, "tour.mp4", &[root.0.join("documents")]);
        assert_eq!(renamed.unwrap_err()["code"], "unsupported");
    }

    #[test]
    fn refuses_an_mp4_with_only_sound_whatever_its_name_says() {
        let sound = include_bytes!("../tests/fixtures/sound.mp4");
        assert_eq!(library_type("tour.mp4", false, sound).unwrap_err()["code"], "unsupported");

        let root = Folder::new();
        let error = root.save(&root.write("documents/tour.mp4", sound)).unwrap_err();
        assert_eq!(error["code"], "unsupported");
        let clip = root.write("documents/clip.mp4", MP4);
        assert_eq!(root.save(&clip), Ok((clip, "video/mp4")));
    }

    #[test]
    fn saves_a_photo_in_the_app_folders_by_its_path() {
        let root = Folder::new();
        // The type comes from the bytes, whatever the name says.
        for name in ["a.jpg", "a.png", "a.txt"] {
            let photo = root.write(&format!("documents/{name}"), PHOTO);
            assert_eq!(root.save(&photo), Ok((photo, "image/jpeg")));
        }
    }

    #[test]
    fn refuses_a_text_file_named_as_a_photo() {
        let root = Folder::new();
        let error = root.save(&root.write("documents/x.jpg", b"token=secret")).unwrap_err();
        assert!(error["message"].as_str().unwrap().contains("\"x.jpg\" is neither"), "{error}");
    }

    #[test]
    fn refuses_a_path_outside_the_app_folders() {
        let root = Folder::new();
        let outside = root.write("outside.jpg", PHOTO);
        for path in [outside, root.0.join("documents/../outside.jpg"), root.0.join("documents")] {
            let message = format!("{} is outside the app's own folders, so the app can't reach it.", path.display());
            assert_eq!(root.save(&path), Err(json!({ "message": message, "code": "unreadable" })));
        }
        let missing = root.0.join("documents/missing.jpg");
        let message = format!("There is no file at {} to save.", missing.display());
        assert_eq!(root.save(&missing), Err(json!({ "message": message, "code": "unreadable" })));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_link_out_of_the_app_folders() {
        let root = Folder::new();
        let link = root.0.join("documents/link.jpg");
        std::os::unix::fs::symlink(root.write("outside.jpg", PHOTO), &link).unwrap();
        let error = root.save(&link).unwrap_err();
        assert!(error["message"].as_str().unwrap().contains("is outside the app's own folders"), "{error}");
    }

    #[test]
    fn moves_a_kept_file_until_the_next_launch() {
        let root = Folder::new();
        let kept = root.0.join("lairport-files/camera");
        // The ids start again with each launch, and two files never share a name.
        let (first, size) = move_to(&kept, &root.write("a.mp4", b"video"), "1").unwrap();
        let (second, _) = move_to(&kept, &root.write("a.mp4", b"video"), "1").unwrap();

        assert_eq!((fs::read(&first).unwrap().as_slice(), size), (&b"video"[..], 5));
        assert!(!root.0.join("a.mp4").exists());
        assert_ne!(first, second);
        let name = first.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("1-") && name.ends_with(".mp4"), "{name}");
        assert!(move_to(&kept, &root.0.join("missing.mp4"), "2").is_err());

        clear(&kept).join().unwrap();
        assert!(!first.exists() && !second.exists());
        clear(&root.0.join("missing")).join().unwrap();
    }
}
