//! An in-app browser for Lairport apps: a web page over the app, such as your terms or a help
//! article, that the user closes to come straight back.
//!
//! Pages call it through `native.browser` in `@lairport/core`. Android opens a Custom Tab and iOS
//! a Safari view, so the page has the browser's own cookies, password autofill, and reader mode,
//! and the app never sees what the user types there. The call resolves once the user closes it.

use serde_json::{json, Value};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_browser);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `browser = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("browser");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::open]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.browser", "BrowserPlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_browser)?;
        app.manage(phone::Native(native));
        Ok(())
    });

    builder.build()
}

/// What a refused call rejects with: a message to show, and a code for the page to match, which the
/// guest package lists as `BrowserErrorCode`.
#[cfg_attr(not(mobile), allow(dead_code))]
fn refusal(code: &str, message: String) -> Value {
    json!({ "message": message, "code": code })
}

/// Checks `url` is a web page the browser can show. Other schemes, such as `javascript:` or
/// `file:`, would run in or read from the app rather than show a page.
#[cfg_attr(not(mobile), allow(dead_code))]
fn web_page(url: &str) -> Result<&str, Value> {
    let url = url.trim();
    match url.split_once("://") {
        Some((scheme, rest))
            if ["http", "https"].contains(&scheme.to_ascii_lowercase().as_str()) && !rest.is_empty() =>
        {
            Ok(url)
        }
        _ => Err(refusal("notAllowed", format!("The in-app browser opens http and https pages, not \"{url}\"."))),
    }
}

#[cfg(mobile)]
mod phone {
    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime};

    use super::refusal;

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    #[derive(Serialize)]
    struct Open<'a> {
        url: &'a str,
    }

    #[derive(Deserialize)]
    struct Closed {}

    /// Opens `url` over the app, resolving once the user closes it.
    #[tauri::command]
    pub async fn open<R: Runtime>(app: AppHandle<R>, url: String) -> Result<(), Value> {
        let url = super::web_page(&url)?;
        app.state::<Native<R>>()
            .0
            .run_mobile_plugin_async::<Closed>("open", Open { url })
            .await
            .map(|_| ())
            .map_err(refused)
    }

    /// The native code's refusal, with its code. One it didn't foresee has none, and counts as unavailable.
    fn refused(error: PluginInvokeError) -> Value {
        let (code, message) = match error {
            PluginInvokeError::InvokeRejected(refused) => (refused.code, refused.message),
            other => (None, Some(format!("The in-app browser failed: {other}"))),
        };
        refusal(
            code.as_deref().unwrap_or("unavailable"),
            message.unwrap_or_else(|| "The in-app browser failed.".to_owned()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::web_page;

    #[test]
    fn opens_web_pages() {
        assert_eq!(web_page("https://acme.com/terms"), Ok("https://acme.com/terms"));
        assert_eq!(web_page(" HTTP://acme.com "), Ok("HTTP://acme.com"));
    }

    #[test]
    fn refuses_anything_that_is_not_a_web_page() {
        for url in
            ["javascript:alert(1)", "file:///data/data/app/secrets.xml", "acme.com", "https://", "", "intent://x"]
        {
            let error = web_page(url).expect_err(url);
            assert_eq!(error["code"], "notAllowed");
            assert!(error["message"].as_str().unwrap().contains("http and https"), "{error}");
        }
    }
}
