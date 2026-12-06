//! The system share sheet for Lairport apps: text, links, and files such as a photo or a PDF.
//!
//! Pages call it through `native.share` in `@lairport/core`. Files arrive from the page as
//! base64, as Android's WebView can't send raw bytes, and are written to the app's cache under
//! their own names, so the app they're shared to sees `receipt.pdf`, not a random name. The native
//! code under `android/` and `ios/` opens the sheet and says whether the user shared.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_share);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `share = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("share");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::share]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.share", "SharePlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_share)?;
        app.manage(phone::Native(native));

        // Files shared at an earlier launch. The app they went to has read them by now.
        if let Ok(cache) = app.path().app_cache_dir() {
            let _ = std::fs::remove_dir_all(cache.join(phone::FOLDER));
        }
        Ok(())
    });

    builder.build()
}

/// `name` as a file name the receiving app can show: its last path component, without
/// characters file systems refuse, and never empty.
#[cfg_attr(not(mobile), allow(dead_code))]
fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if c.is_control() || ":*?\"<>|".contains(c) { '_' } else { c }).collect();
    match clean.trim().trim_start_matches('.') {
        "" => "file".to_owned(),
        trimmed => trimmed.to_owned(),
    }
}

#[cfg(mobile)]
mod phone {
    use std::sync::atomic::{AtomicU64, Ordering};

    use base64::Engine;
    use serde::{Deserialize, Serialize};
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime};

    /// The folder in the app's cache that shared files are written to.
    pub const FOLDER: &str = "lairport-share";

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    static NEXT: AtomicU64 = AtomicU64::new(0);

    #[derive(Deserialize)]
    pub struct Share {
        title: Option<String>,
        text: Option<String>,
        url: Option<String>,
        #[serde(default)]
        files: Vec<SharedFile>,
    }

    #[derive(Deserialize)]
    pub struct SharedFile {
        name: String,
        #[serde(rename = "type")]
        mime_type: String,
        /// The file's bytes, in base64.
        data: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeShare {
        title: Option<String>,
        text: Option<String>,
        url: Option<String>,
        files: Vec<NativeFile>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeFile {
        path: String,
        mime_type: String,
    }

    #[derive(Deserialize, Serialize)]
    pub struct Shared {
        shared: bool,
    }

    /// Opens the share sheet, resolving whether the user shared.
    #[tauri::command]
    pub async fn share<R: Runtime>(app: AppHandle<R>, share: Share) -> Result<Shared, String> {
        let folder = app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?
            .join(FOLDER)
            .join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());

        let files = share.files;
        let written = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<NativeFile>, String> {
            files
                .into_iter()
                .map(|file| {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(&file.data)
                        .map_err(|error| format!("The file \"{}\" could not be read: {error}", file.name))?;
                    // Each file in its own folder, so two files with the same name both arrive.
                    let path = folder
                        .join(NEXT.fetch_add(1, Ordering::Relaxed).to_string())
                        .join(super::file_name(&file.name));
                    std::fs::create_dir_all(path.parent().expect("a folder")).map_err(|error| error.to_string())?;
                    std::fs::write(&path, bytes)
                        .map_err(|error| format!("The file \"{}\" could not be saved: {error}", file.name))?;
                    Ok(NativeFile { path: path.to_string_lossy().into_owned(), mime_type: file.mime_type })
                })
                .collect()
        })
        .await
        .map_err(|error| error.to_string())??;

        let native = app.state::<Native<R>>();
        native
            .0
            .run_mobile_plugin_async(
                "share",
                NativeShare { title: share.title, text: share.text, url: share.url, files: written },
            )
            .await
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn keeps_the_name_the_receiving_app_shows() {
        assert_eq!(file_name("Receipt 42.pdf"), "Receipt 42.pdf");
        assert_eq!(file_name("café ✓.jpg"), "café ✓.jpg");
    }

    #[test]
    fn never_writes_outside_its_folder() {
        assert_eq!(file_name("../../shared_prefs/secrets.xml"), "secrets.xml");
        assert_eq!(file_name("C:\\Users\\ada\\photo.png"), "photo.png");
        assert_eq!(file_name(".."), "file");
        assert_eq!(file_name(".hidden"), "hidden");
        assert_eq!(file_name(""), "file");
    }

    #[test]
    fn replaces_characters_file_systems_refuse() {
        assert_eq!(file_name("a:b?c*.txt"), "a_b_c_.txt");
        assert_eq!(file_name("line\nbreak.txt"), "line_break.txt");
    }
}
