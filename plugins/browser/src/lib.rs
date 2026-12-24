//! An in-app browser for Lairport apps: a web page over the app, such as your terms or a help
//! article, that the user closes to come straight back.
//!
//! Pages call it through `native.browser` in `@lairport/core`. Android opens a Custom Tab and iOS
//! a Safari view, so the page has the browser's own cookies, password autofill, and reader mode,
//! and the app never sees what the user types there. The call resolves once the page closes.

use serde::Serialize;
use serde_json::{json, Value};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Runtime, Url};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_browser);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `browser = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-browser");

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![phone::open, phone::close]).setup(|app, api| {
        use tauri::Manager;

        #[cfg(target_os = "android")]
        let native = api.register_android_plugin("app.lairport.browser", "BrowserPlugin")?;
        #[cfg(target_os = "ios")]
        let native = api.register_ios_plugin(init_plugin_lairport_browser)?;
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

/// The address of a web page the browser can show, encoded as the phones need it: before iOS 17,
/// `URL(string:)` refuses one with a space or a `|`. Other schemes, such as `javascript:` or
/// `file:`, would run in or read from the app rather than show a page.
#[cfg_attr(not(mobile), allow(dead_code))]
fn web_page(url: &str) -> Result<String, Value> {
    match Url::parse(url) {
        Ok(page) if ["http", "https"].contains(&page.scheme()) && page.has_host() => Ok(encoded(page).into()),
        _ => Err(refusal("notAllowed", format!("The in-app browser opens http and https pages, not \"{url}\"."))),
    }
}

/// The address with only the characters RFC 3986 allows. `Url` follows the browsers' rules instead,
/// and leaves some others as they are, such as `|`, `{`, and a `%` that encodes nothing.
#[cfg_attr(not(mobile), allow(dead_code))]
fn encoded(mut page: Url) -> Url {
    let path = percent_encode(page.path());
    let query = page.query().map(percent_encode);
    let fragment = page.fragment().map(percent_encode);
    page.set_path(&path);
    page.set_query(query.as_deref());
    page.set_fragment(fragment.as_deref());
    page
}

#[cfg_attr(not(mobile), allow(dead_code))]
fn percent_encode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut encoded = String::with_capacity(part.len());
    for (at, &byte) in bytes.iter().enumerate() {
        let allowed = match byte {
            b'%' => bytes.get(at + 1..at + 3).is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit)),
            _ => byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/?".contains(&byte),
        };
        if allowed {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// The browser's colors around the page. A key this version doesn't know is ignored, as a page may
/// be newer than the app, and `null` counts as missing.
#[cfg_attr(not(mobile), allow(dead_code))]
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Look {
    #[serde(skip_serializing_if = "Option::is_none")]
    toolbar_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color_scheme: Option<&'static str>,
}

#[cfg_attr(not(mobile), allow(dead_code))]
impl Look {
    fn read(options: &Value) -> Result<Self, Value> {
        let toolbar_color = match &options["toolbarColor"] {
            Value::Null => None,
            color => Some(color.as_str().and_then(hex_color).ok_or_else(|| {
                refusal(
                    "notAllowed",
                    format!("The toolbarColor option must be a hex color such as \"#0f172a\", but it was {color}."),
                )
            })?),
        };
        let color_scheme = match &options["colorScheme"] {
            Value::Null => None,
            scheme => Some(*["light", "dark", "system"].iter().find(|known| scheme == **known).ok_or_else(|| {
                refusal(
                    "notAllowed",
                    format!("The colorScheme option must be \"light\", \"dark\", or \"system\", but it was {scheme}."),
                )
            })?),
        };
        Ok(Self { toolbar_color, color_scheme })
    }
}

/// `#rgb` or `#rrggbb`, as the `#rrggbb` that both phones read.
#[cfg_attr(not(mobile), allow(dead_code))]
fn hex_color(color: &str) -> Option<String> {
    let digits = color.strip_prefix('#').filter(|digits| digits.chars().all(|digit| digit.is_ascii_hexdigit()))?;
    match digits.len() {
        3 => Some(format!("#{}", digits.chars().flat_map(|digit| [digit, digit]).collect::<String>())),
        6 => Some(color.to_owned()),
        _ => None,
    }
}

#[cfg(mobile)]
mod phone {
    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime, Webview};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    #[derive(Serialize)]
    struct Open {
        url: String,
        #[serde(flatten)]
        look: super::Look,
    }

    #[derive(Deserialize)]
    struct Close {
        closed: bool,
    }

    /// Opens `url` over the app, resolving once the user or `close` closes it.
    ///
    /// The call names its webview, so Tauri refuses it while another plugin's screen is open. A call
    /// without one would take that screen's result, and the other call would never settle.
    ///
    /// Upstream: https://github.com/tauri-apps/tauri/issues/16122. Remove when Tauri 3 has only contextual calls.
    #[tauri::command]
    pub async fn open<R: Runtime>(webview: Webview<R>, url: String, options: Option<Value>) -> Result<(), Value> {
        let page = Open { url: super::web_page(&url)?, look: super::Look::read(&options.unwrap_or_default())? };
        webview
            .state::<Native<R>>()
            .0
            // iOS answers nothing and Android an empty object.
            .run_mobile_plugin_with_webview_async::<Value>(&webview, "open", page)
            .await
            .map(|_| ())
            .map_err(rejected)
    }

    /// Closes the open page, answering whether it did. Android has no call that closes a Custom Tab.
    #[tauri::command]
    pub async fn close<R: Runtime>(app: AppHandle<R>) -> Result<bool, Value> {
        if cfg!(target_os = "android") {
            return Ok(false);
        }
        let native = app.state::<Native<R>>();
        native.0.run_mobile_plugin_async::<Close>("close", ()).await.map(|page| page.closed).map_err(rejected)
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
    use serde_json::json;

    use super::{refused, web_page, Look};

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
        for (url, page) in [
            ("https://acme.com/terms?a=1#b", "https://acme.com/terms?a=1#b"),
            (" HTTP://acme.com ", "http://acme.com/"),
            ("https://acme.com/a b", "https://acme.com/a%20b"),
            ("https://acme.com/a%20b", "https://acme.com/a%20b"),
            ("https://acme.com/café", "https://acme.com/caf%C3%A9"),
            ("https://acme.com/a|b[1]^", "https://acme.com/a%7Cb%5B1%5D%5E"),
            ("https://acme.com/?q=a|b&f={\"x\":1}", "https://acme.com/?q=a%7Cb&f=%7B%22x%22:1%7D"),
            ("https://acme.com/?ids[]=1^2`\\", "https://acme.com/?ids%5B%5D=1%5E2%60%5C"),
            ("https://acme.com/#a|{b}^`\\#c", "https://acme.com/#a%7C%7Bb%7D%5E%60%5C%23c"),
            ("https://acme.com/100%?a=5%&b=%zz&c=%7c#%", "https://acme.com/100%25?a=5%25&b=%25zz&c=%7c#%25"),
            (
                "https://acme.com/a;b=1,2/@me?a=b/c?d+e'(f)*!$~#g/h?i",
                "https://acme.com/a;b=1,2/@me?a=b/c?d+e%27(f)*!$~#g/h?i",
            ),
            ("http://[::1]:8000/a|b", "http://[::1]:8000/a%7Cb"),
        ] {
            assert_eq!(web_page(url).as_deref(), Ok(page));
        }
    }

    #[test]
    fn refuses_anything_that_is_not_a_web_page() {
        for url in [
            "javascript:alert(1)",
            "file:///data/data/app/secrets.xml",
            "acme.com",
            "/terms",
            "https://",
            "",
            "intent://x",
        ] {
            let error = web_page(url).expect_err(url);
            assert_eq!(error["code"], "notAllowed");
            assert!(error["message"].as_str().unwrap().contains("http and https"), "{error}");
        }
    }

    #[test]
    fn reads_the_color_and_the_scheme() {
        let look = Look::read(&json!({ "toolbarColor": "#0F172a", "colorScheme": "dark" })).unwrap();
        assert_eq!(json!(look), json!({ "toolbarColor": "#0F172a", "colorScheme": "dark" }));
        assert_eq!(Look::read(&json!({ "toolbarColor": "#1af" })).unwrap().toolbar_color.unwrap(), "#11aaff");

        for none in [json!(null), json!({}), json!({ "toolbarColor": null, "colorScheme": null, "title": "Terms" })] {
            assert_eq!(json!(Look::read(&none).unwrap()), json!({}));
        }
    }

    #[test]
    fn refuses_a_color_or_scheme_the_phones_cannot_show() {
        for (name, value) in [
            ("toolbarColor", json!("red")),
            ("toolbarColor", json!("0f172a")),
            ("toolbarColor", json!("#0f172a80")),
            ("toolbarColor", json!("#ggg")),
            ("toolbarColor", json!("#é0")),
            ("toolbarColor", json!(255)),
            ("colorScheme", json!("Dark")),
            ("colorScheme", json!(true)),
        ] {
            let error = Look::read(&json!({ name: value })).expect_err(name);
            assert_eq!(error["code"], "notAllowed");
            let message = error["message"].as_str().unwrap();
            assert!(message.contains(name) && message.contains(&value.to_string()), "{message}");
        }
    }
}
