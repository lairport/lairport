//! Audio that keeps playing in the background for Lairport apps, such as podcasts, music, and
//! audiobooks, with controls on the lock screen and in the notification.
//!
//! Pages call it through `native.media` in `@lairport/core`. `play` passes through here, which
//! checks the address first: https://, http:// on localhost or the page's own server, and files
//! in the app's own folders. The player itself is the native code under `android/` (Media3) and
//! `ios/` (AVPlayer), which also runs `pause`, `resume`, `stop`, `seek`, and `state`, and tells
//! the page when playback starts, pauses, ends, moves on, or is interrupted.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(any(mobile, test))]
mod folders;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_media);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `media = true` is
/// under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-media");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::play]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.media", "MediaPlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_lairport_media)?;
        app.manage(phone::Native(native));
        Ok(())
    });

    builder.build()
}

#[cfg(mobile)]
mod phone {
    use serde::{Deserialize, Serialize};
    use serde_json::{json, Value};
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, Webview};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// What to play, and what the lock screen and notification show while it plays.
    #[derive(Serialize, Deserialize)]
    pub struct Item {
        url: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artist: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        album: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artwork: Option<String>,
    }

    /// Starts playing `item`, replacing what was playing. The native code plays only addresses
    /// [`super::address::check`] allows, made absolute, so a relative URL plays from the page's
    /// own server. A refusal keeps the native code's `code`, as the other commands do.
    #[tauri::command]
    pub async fn play<R: Runtime>(app: AppHandle<R>, webview: Webview<R>, item: Item) -> Result<(), Value> {
        let page = webview.url().ok();
        let folders = own_folders(&app)
            .map_err(|error| json!({ "message": format!("The app's folders could not be found: {error}") }))?;
        let refused = |message: String| json!({ "message": message, "code": "notAllowed" });
        let url = super::address::check(&item.url, page.as_ref(), &folders).map_err(refused)?;
        let artwork = match &item.artwork {
            Some(artwork) => Some(super::address::check(artwork, page.as_ref(), &folders).map_err(refused)?),
            None => None,
        };
        let item = Item { url: url.to_string(), artwork: artwork.map(|artwork| artwork.to_string()), ..item };

        app.state::<Native<R>>().0.run_mobile_plugin_async::<Value>("play", item).await.map_err(
            |error| match error {
                PluginInvokeError::InvokeRejected(refusal) => {
                    json!({ "message": refusal.message, "code": refusal.code })
                }
                other => json!({ "message": other.to_string() }),
            },
        )?;

        Ok(())
    }

    /// The app's own folders that pages may play from.
    fn own_folders<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Vec<std::path::PathBuf>> {
        let path = app.path();
        let cache = path.app_cache_dir()?;
        // The microphone plugin records in the cache folder on Android, and the temporary one on iOS.
        #[cfg(target_os = "ios")]
        let recordings = path.temp_dir()?;
        #[cfg(not(target_os = "ios"))]
        let recordings = cache.clone();

        Ok(super::address::folders(path.document_dir()?, &path.app_data_dir()?, &cache, &recordings))
    }
}

#[cfg(any(mobile, test))]
mod address {
    use std::path::{Path, PathBuf};

    use tauri::Url;

    use crate::folders::within;

    /// The folders a page may play a file from: the documents folder, `lairport-files` in the data
    /// and cache folders, and the microphone's recordings. The rest of the data and cache folders
    /// holds cookies, preferences, and databases, so it is left out.
    pub fn folders(documents: PathBuf, data: &Path, cache: &Path, recordings: &Path) -> Vec<PathBuf> {
        vec![
            documents,
            data.join("lairport-files"),
            cache.join("lairport-files"),
            recordings.join("lairport-microphone"),
        ]
    }

    /// The URL to play `address` from, or why it may not be played. An address may be https://,
    /// http:// on localhost or the page's own server (such as `lairport dev` on the network), or a
    /// file in one of `folders`, by its path or a file:// URL. Any other path is relative to
    /// `page`, such as `/storage/episodes/1.mp3`.
    pub fn check(address: &str, page: Option<&Url>, folders: &[PathBuf]) -> Result<Url, String> {
        if address.starts_with('/') {
            if let Some(file) = within(Path::new(address), folders) {
                return Url::from_file_path(file).map_err(|_| not_playable(address));
            }
        }

        let url = match Url::parse(address) {
            Ok(url) => url,
            Err(_) => page.and_then(|page| page.join(address).ok()).ok_or_else(|| not_playable(address))?,
        };

        match url.scheme() {
            "https" => Ok(url),
            "http" if is_local(&url) || is_same_server(&url, page) => Ok(url),
            "http" => Err(format!(
                "\"{address}\" can't be played over http://. Play it from an https:// address, or from localhost while you develop."
            )),
            "file" => url
                .to_file_path()
                .ok()
                .and_then(|path| within(&path, folders))
                .and_then(|file| Url::from_file_path(file).ok())
                .ok_or_else(|| {
                    format!(
                        "\"{address}\" isn't a file in the app's own folders. Play a file the app saved, such as a recording or a download."
                    )
                }),
            _ => Err(not_playable(address)),
        }
    }

    fn not_playable(address: &str) -> String {
        format!("\"{address}\" can't be played. Play an https:// address, or a file the app saved.")
    }

    fn is_local(url: &Url) -> bool {
        matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
    }

    fn is_same_server(url: &Url, page: Option<&Url>) -> bool {
        page.is_some_and(|page| matches!(page.scheme(), "http" | "https") && page.host_str() == url.host_str())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn page() -> Url {
            Url::parse("http://192.168.1.20:8000/episodes").unwrap()
        }

        #[test]
        fn https_and_local_http_play_as_they_are() {
            for address in ["https://cdn.acme.com/1.mp3", "http://localhost:8000/1.mp3", "http://127.0.0.1/1.mp3"] {
                assert_eq!(check(address, None, &[]).unwrap().as_str(), address);
            }
        }

        #[test]
        fn relative_urls_and_http_play_from_the_page_server_only() {
            let page = page();
            assert_eq!(
                check("/storage/1.mp3", Some(&page), &[]).unwrap().as_str(),
                "http://192.168.1.20:8000/storage/1.mp3"
            );
            assert!(check("http://192.168.1.20:8000/2.mp3", Some(&page), &[]).is_ok());
            assert!(check("http://cdn.acme.com/1.mp3", Some(&page), &[]).unwrap_err().contains("https://"));
            assert!(check("ftp://acme.com/1.mp3", Some(&page), &[]).is_err());
        }

        #[test]
        fn files_play_only_from_the_app_folders() {
            let root = std::env::temp_dir().join(format!("lairport-media-{}", std::process::id()));
            let own = root.join("own");
            let other = root.join("other");
            std::fs::create_dir_all(&own).unwrap();
            std::fs::create_dir_all(&other).unwrap();
            std::fs::write(own.join("a.m4a"), b"a").unwrap();
            std::fs::write(other.join("b.m4a"), b"b").unwrap();
            let folders = [own.clone()];

            let inside = own.join("a.m4a").canonicalize().unwrap();
            let played = check(inside.to_str().unwrap(), None, &folders).unwrap();
            assert_eq!(played.to_file_path().unwrap(), inside);
            assert!(check(played.as_str(), None, &folders).is_ok());

            let escape = format!("{}/../other/b.m4a", own.display());
            assert!(check(&escape, None, &folders).is_err());
            let outside = Url::from_file_path(other.join("b.m4a")).unwrap();
            assert!(check(outside.as_str(), None, &folders).unwrap_err().contains("the app's own folders"));

            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn the_rest_of_the_data_and_cache_folders_is_refused() {
            let root = std::env::temp_dir().join(format!("lairport-media-folders-{}", std::process::id()));
            let save = |path: &str| {
                let file = root.join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, b"a").unwrap();
                file
            };
            let folders = folders(root.join("documents"), &root.join("data"), &root.join("cache"), &root.join("cache"));

            for path in [
                "documents/1.mp3",
                "data/lairport-files/2.mp3",
                "data/lairport-files/recordings/3.m4a",
                "cache/lairport-files/4.mp3",
                "cache/lairport-microphone/5.m4a",
            ] {
                let file = save(path);
                assert!(check(file.to_str().unwrap(), None, &folders).is_ok(), "{path}");
                assert!(check(Url::from_file_path(&file).unwrap().as_str(), None, &folders).is_ok(), "{path}");
            }
            for path in ["data/shared_prefs/app.xml", "data/lairport.json", "cache/1.mp3", "cache/WebView/Cookies"] {
                let file = save(path);
                assert!(check(file.to_str().unwrap(), None, &folders).is_err(), "{path}");
                assert!(check(Url::from_file_path(&file).unwrap().as_str(), None, &folders).is_err(), "{path}");
            }

            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
