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

/// The native code's refusal, with its code. One it didn't foresee has none, and counts as
/// unavailable. Tauri has codes of its own for a screen that is already open, and for one that is gone.
#[cfg_attr(not(mobile), allow(dead_code))]
fn refused(code: Option<&str>, message: Option<String>) -> Value {
    match code {
        Some("RESULT_PENDING") => refusal(
            "busy",
            "Another screen is already open over the app, such as an in-app browser page. Try again once your user closes it.".to_owned(),
        ),
        Some("ORIGIN_UNAVAILABLE") => {
            refusal("closed", "The app's screen closed while the in-app browser was open.".to_owned())
        }
        _ => refusal(
            code.unwrap_or("unavailable"),
            message.unwrap_or_else(|| "The in-app browser failed.".to_owned()),
        ),
    }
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
    use tauri::{Manager, Runtime, Webview};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    #[derive(Serialize)]
    struct Open<'a> {
        url: &'a str,
    }

    #[derive(Deserialize)]
    struct Closed {}

    /// Opens `url` over the app, resolving once the user closes it.
    ///
    /// The call names its webview, so Tauri refuses it while another plugin's screen is open. A call
    /// without one would take that screen's result, and the other call would never settle.
    ///
    /// Upstream: https://github.com/tauri-apps/tauri/issues/16122. Remove when Tauri 3 has only contextual calls.
    #[tauri::command]
    pub async fn open<R: Runtime>(webview: Webview<R>, url: String) -> Result<(), Value> {
        let url = super::web_page(&url)?;
        webview
            .state::<Native<R>>()
            .0
            .run_mobile_plugin_with_webview_async::<Closed>(&webview, "open", Open { url })
            .await
            .map(|_| ())
            .map_err(rejected)
    }

    fn rejected(error: PluginInvokeError) -> Value {
        match error {
            PluginInvokeError::InvokeRejected(error) => super::refused(error.code.as_deref(), error.message),
            other => super::refused(None, Some(format!("The in-app browser failed: {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{refused, web_page};

    #[test]
    fn gives_tauri_s_own_refusals_a_code_the_page_knows() {
        let busy = refused(Some("RESULT_PENDING"), Some("another request is pending".to_owned()));
        assert_eq!(busy["code"], "busy");
        assert!(busy["message"].as_str().unwrap().starts_with("Another screen is already open"), "{busy}");
        assert_eq!(refused(Some("ORIGIN_UNAVAILABLE"), None)["code"], "closed");
        assert_eq!(refused(Some("notAllowed"), Some("No.".to_owned()))["message"], "No.");
        assert_eq!(refused(None, None)["code"], "unavailable");
    }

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
