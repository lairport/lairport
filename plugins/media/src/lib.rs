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
        let folders = own_folders(&app);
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

    /// The app's folders, without those the phone can't give, such as the documents folder while
    /// its storage isn't mounted.
    fn own_folders<R: Runtime>(app: &AppHandle<R>) -> super::address::Folders {
        let path = app.path();
        let cache = path.app_cache_dir().ok();
        // The microphone plugin records in the cache folder on Android, and the temporary one on iOS.
        #[cfg(target_os = "ios")]
        let recordings = path.temp_dir().ok();
        #[cfg(not(target_os = "ios"))]
        let recordings = cache.clone();

        super::address::Folders::new(path.document_dir().ok(), path.app_data_dir().ok(), cache, recordings)
    }
}

#[cfg(any(mobile, test))]
mod address {
    use std::path::{Path, PathBuf};

    use tauri::Url;

    use crate::folders::within;

    /// The app's folders on the phone.
    #[derive(Default)]
    pub struct Folders {
        /// Those a page may play a file from.
        playable: Vec<PathBuf>,
        /// Those that hold only the app's own files, which its server has no address for.
        private: Vec<PathBuf>,
    }

    impl Folders {
        /// A page may play from the documents folder, `lairport-files` in the data and cache folders,
        /// and the microphone's recordings. The rest of the data and cache folders holds cookies,
        /// preferences, and databases, so it is left out. So is a folder the phone doesn't have.
        pub fn new(
            documents: Option<PathBuf>,
            data: Option<PathBuf>,
            cache: Option<PathBuf>,
            recordings: Option<PathBuf>,
        ) -> Self {
            let inside = |folder: &Option<PathBuf>, name| folder.as_ref().map(|folder| folder.join(name));
            let playable = [
                documents.clone(),
                inside(&data, "lairport-files"),
                inside(&cache, "lairport-files"),
                inside(&recordings, "lairport-microphone"),
            ];

            Self {
                playable: playable.into_iter().flatten().collect(),
                private: [documents, data, cache, recordings].into_iter().flatten().collect(),
            }
        }

        /// Whether `path` is on the phone, and not an address on the page's server: a file that is
        /// there, or one in the app's folders that may be gone.
        fn has(&self, path: &Path) -> bool {
            path.is_file()
                || self.private.iter().any(|folder| {
                    path.starts_with(folder) || folder.canonicalize().is_ok_and(|folder| path.starts_with(folder))
                })
        }
    }

    /// The URL to play `address` from, or why it may not be played. An address may be https://,
    /// http:// on localhost or the page's own server (such as `lairport dev` on the network), or a
    /// file in one of the playable `folders`, by its path or a file:// URL. A path that isn't on the
    /// phone is relative to `page`, such as `/storage/episodes/1.mp3`.
    pub fn check(address: &str, page: Option<&Url>, folders: &Folders) -> Result<Url, String> {
        if address.starts_with('/') {
            let path = Path::new(address);
            if let Some(file) = within(path, &folders.playable) {
                return Url::from_file_path(file).map_err(|_| not_playable(address));
            }
            // The server must not be asked for it, as that tells it where the phone keeps its files.
            if folders.has(path) {
                return Err(not_own(address));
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
                .and_then(|path| within(&path, &folders.playable))
                .and_then(|file| Url::from_file_path(file).ok())
                .ok_or_else(|| not_own(address)),
            _ => Err(not_playable(address)),
        }
    }

    fn not_playable(address: &str) -> String {
        format!("\"{address}\" can't be played. Play an https:// address, or a file the app saved.")
    }

    fn not_own(address: &str) -> String {
        format!(
            "\"{address}\" isn't a file in the app's own folders. Play a file the app saved, such as a recording or a download."
        )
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
                assert_eq!(check(address, None, &Folders::default()).unwrap().as_str(), address);
            }
        }

        #[test]
        fn relative_urls_and_http_play_from_the_page_server_only() {
            let page = page();
            assert_eq!(
                check("/storage/1.mp3", Some(&page), &Folders::default()).unwrap().as_str(),
                "http://192.168.1.20:8000/storage/1.mp3"
            );
            assert!(check("http://192.168.1.20:8000/2.mp3", Some(&page), &Folders::default()).is_ok());
            assert!(check("http://cdn.acme.com/1.mp3", Some(&page), &Folders::default())
                .unwrap_err()
                .contains("https://"));
            assert!(check("ftp://acme.com/1.mp3", Some(&page), &Folders::default()).is_err());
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
            let folders = Folders { playable: vec![own.clone()], private: vec![] };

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
            let folder = |name| Some(root.join(name));
            let folders = Folders::new(folder("documents"), folder("data"), folder("cache"), folder("cache"));
            // An app always has a page, whose server must not get the path of a refused file.
            let page = page();
            let refused = |address: &str| {
                for page in [None, Some(&page)] {
                    let message = check(address, page, &folders).unwrap_err();
                    assert!(message.contains("the app's own folders"), "{message}");
                }
            };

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
                refused(file.to_str().unwrap());
                refused(Url::from_file_path(&file).unwrap().as_str());
            }
            // Files that are gone, and one outside the app.
            refused(root.join("cache/lairport-files/gone.mp3").to_str().unwrap());
            refused(root.join("data/gone.mp3").to_str().unwrap());
            refused(save("other/1.mp3").to_str().unwrap());

            std::fs::remove_dir_all(root).unwrap();
        }

        #[test]
        fn a_folder_the_phone_does_not_have_is_left_out() {
            let root = std::env::temp_dir().join(format!("lairport-media-missing-{}", std::process::id()));
            let file = root.join("lairport-files/1.mp3");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, b"a").unwrap();
            let folders = Folders::new(None, Some(root.clone()), None, None);

            assert!(check("https://cdn.acme.com/1.mp3", None, &folders).is_ok());
            assert!(check("/storage/1.mp3", Some(&page()), &folders).is_ok());
            assert!(check(file.to_str().unwrap(), None, &folders).is_ok());

            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
