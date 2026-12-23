//! The system share sheet for Lairport apps: text, links, and files such as a photo or a PDF.
//!
//! Pages call it through `native.share` in `@lairport/core`. A file the page holds arrives as base64
//! pieces, as Android's WebView can't send raw bytes, and one on the phone by its path. Each is copied
//! to the app's cache under its own name, so the app it's shared to sees `receipt.pdf`, not a random
//! name. The native code under `android/` and `ios/` opens the sheet and says whether the user shared.

#[cfg(any(mobile, test))]
use serde::{Deserialize, Serialize};
#[cfg(any(mobile, test))]
use serde_json::{json, Value};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(any(mobile, test))]
mod files;
#[cfg(any(mobile, test))]
mod folders;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_share);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `share = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-share");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::share, phone::write]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.share", "SharePlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_lairport_share)?;
        app.manage(phone::Native(native));

        if let Ok(cache) = app.path().app_cache_dir() {
            std::thread::spawn(move || files::sweep(&cache.join(phone::FOLDER)));
        }
        Ok(())
    });

    builder.build()
}

/// What a refused call rejects with: a message to show, and a code for the page to match, which the
/// guest package lists as `ShareErrorCode`.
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
            "Another screen is already open over the app, such as the photo picker. Try again once your user closes it.",
        ),
        Some("ORIGIN_UNAVAILABLE") => refusal("closed", "The app's screen closed while the share sheet was open."),
        _ => refusal(code.unwrap_or("unavailable"), message.unwrap_or_else(|| "The share sheet failed.".to_owned())),
    }
}

/// The words to share, as the page gives them and as the native code takes them.
#[cfg(any(mobile, test))]
#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
struct Words {
    title: Option<String>,
    text: Option<String>,
    url: Option<String>,
}

#[cfg(any(mobile, test))]
impl Words {
    /// The words that aren't empty. A title only names what is shared, so without text, a url, or
    /// files the call is refused.
    fn given(self, files: usize) -> Result<Self, Value> {
        let filled = |word: Option<String>| word.filter(|word| !word.is_empty());
        let words = Self { title: filled(self.title), text: filled(self.text), url: filled(self.url) };

        if words.text.is_none() && words.url.is_none() && files == 0 {
            return Err(refusal("nothingToShare", "Pass text, a url, or files to share."));
        }
        Ok(words)
    }
}

/// Whether the copies stay after the sheet's answer, for the app that got them may still be reading.
/// `closed` says only that the app's screen is gone: the sheet may still be open, and the user may
/// yet choose an app.
#[cfg(any(mobile, test))]
fn copies_stay(answer: &Result<bool, Value>) -> bool {
    match answer {
        Ok(shared) => *shared,
        Err(refusal) => refusal["code"] == "closed",
    }
}

#[cfg(mobile)]
mod phone {
    use std::path::PathBuf;
    use std::time::Duration;

    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, Webview};

    use super::files::{self, NativeFile, Places, SharedFile};
    use super::{refusal, Words};

    /// The folder in the app's cache that shared files are copied to.
    pub const FOLDER: &str = "lairport-share";

    /// How long the copies stay when the user seems not to have shared. Android may say which app the
    /// user chose only after the sheet's result, and iOS can give a result with the sheet still open,
    /// when the user backs out of one app to choose another.
    const LATE: Duration = Duration::from_secs(60);

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    #[derive(Deserialize)]
    pub struct Share {
        #[serde(flatten)]
        words: Words,
        #[serde(default)]
        files: Vec<SharedFile>,
    }

    #[derive(Serialize)]
    struct NativeShare {
        #[serde(flatten)]
        words: Words,
        files: Vec<NativeFile>,
    }

    #[derive(Deserialize, Serialize)]
    pub struct Shared {
        shared: bool,
    }

    /// Adds a base64 piece to the file the page calls `id`, for `share` to share by that id. The page
    /// sends a large file this way, so it is never in memory whole.
    #[tauri::command]
    pub async fn write<R: Runtime>(app: AppHandle<R>, id: String, name: String, data: String) -> Result<(), Value> {
        let copies = app.path().app_cache_dir().map_err(unavailable)?.join(FOLDER);
        tauri::async_runtime::spawn_blocking(move || files::write(&copies, &id, &name, &data))
            .await
            .map_err(unavailable)?
    }

    /// Opens the share sheet, resolving whether the user shared.
    ///
    /// The call names its webview, so Tauri refuses it while another plugin's screen is open. A call
    /// without one would take that screen's result, and the other call would never settle.
    ///
    /// Upstream: https://github.com/tauri-apps/tauri/issues/16122. Remove when Tauri 3 has only contextual calls.
    #[tauri::command]
    pub async fn share<R: Runtime>(webview: Webview<R>, share: Share) -> Result<Shared, Value> {
        let words = share.words.given(share.files.len())?;
        let places = places(webview.app_handle())?;
        let (folder, files) = tauri::async_runtime::spawn_blocking(move || files::gather(&places, share.files))
            .await
            .map_err(unavailable)??;

        let native = webview.state::<Native<R>>();
        let answer = native
            .0
            .run_mobile_plugin_with_webview_async(&webview, "share", NativeShare { words, files })
            .await
            .map(|Shared { shared }| shared)
            .map_err(|error| match error {
                PluginInvokeError::InvokeRejected(error) => super::refused(error.code.as_deref(), error.message),
                other => unavailable(other),
            });

        // The first launch after a day deletes the copies that stay.
        if !super::copies_stay(&answer) {
            std::thread::spawn(move || {
                std::thread::sleep(LATE);
                let _ = std::fs::remove_dir_all(folder);
            });
        }
        answer.map(|shared| Shared { shared })
    }

    /// The folders whose files a page may share are the documents folder, `lairport-files` in the
    /// data and cache folders, and `lairport-microphone`, where older versions of the microphone
    /// plugin recorded.
    fn places<R: Runtime>(app: &AppHandle<R>) -> Result<Places, Value> {
        let path = app.path();
        let cache = path.app_cache_dir().map_err(unavailable)?;
        let recordings = if cfg!(target_os = "ios") { path.temp_dir().ok() } else { Some(cache.clone()) };
        let others: Vec<PathBuf> = [
            path.app_data_dir().ok().map(|data| data.join("lairport-files")),
            Some(cache.join("lairport-files")),
            recordings.map(|folder| folder.join("lairport-microphone")),
        ]
        .into_iter()
        .flatten()
        .collect();

        Ok(Places { copies: cache.join(FOLDER), documents: path.document_dir().unwrap_or_default(), others })
    }

    fn unavailable(error: impl std::fmt::Display) -> Value {
        refusal("unavailable", format!("The share sheet failed: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{copies_stay, refused, Words};

    #[test]
    fn gives_each_refusal_a_code_the_page_knows() {
        let busy = refused(Some("RESULT_PENDING"), Some("another request is pending".to_owned()));
        assert_eq!(busy["code"], "busy");
        assert!(busy["message"].as_str().unwrap().starts_with("Another screen is already open"), "{busy}");
        assert_eq!(refused(Some("ORIGIN_UNAVAILABLE"), None)["code"], "closed");
        assert_eq!(refused(Some("busy"), Some("No.".to_owned())), json!({ "message": "No.", "code": "busy" }));
        assert_eq!(refused(None, None)["code"], "unavailable");
    }

    #[test]
    fn keeps_the_copies_an_app_may_still_read() {
        assert!(copies_stay(&Ok(true)));
        // The sheet may still be open after the app's screen closed.
        assert!(copies_stay(&Err(refused(Some("ORIGIN_UNAVAILABLE"), None))));
        assert!(copies_stay(&Err(refused(Some("closed"), Some("Closed.".to_owned())))));

        assert!(!copies_stay(&Ok(false)));
        for code in [Some("RESULT_PENDING"), Some("unavailable"), None] {
            assert!(!copies_stay(&Err(refused(code, None))), "{code:?}");
        }
    }

    #[test]
    fn refuses_a_share_with_nothing_in_it() {
        let words = |words| serde_json::from_value::<Words>(words).unwrap();
        let nothing = json!({ "message": "Pass text, a url, or files to share.", "code": "nothingToShare" });

        for empty in [json!({}), json!({ "title": "Receipt" }), json!({ "title": "Receipt", "text": "", "url": "" })] {
            assert_eq!(words(empty).given(0), Err(nothing.clone()));
        }
        // An empty string counts as missing.
        assert_eq!(words(json!({ "title": "", "text": "", "url": "" })).given(1), Ok(Words::default()));
        assert_eq!(words(json!({ "text": "Hi", "url": "" })).given(0), Ok(words(json!({ "text": "Hi" }))));
        assert!(words(json!({ "url": "https://acme.com" })).given(0).is_ok());
    }
}
