//! Runs the guards that `src/plugins.rs` gets, with the calls that pages make. `guards/plugins.rs` is
//! that part of the file, and the modules here stand in for `tauri`, which this crate doesn't build.
//! They have nothing that waits for another thread, except `Webview::url`.
#![allow(unexpected_cfgs)]

extern crate self as tauri;

#[path = "guards/plugins.rs"]
mod plugins;

use std::cell::Cell;
use std::error::Error;

use http::HeaderMap;
use ipc::{Invoke, InvokeBody, Message, Resolver};
use lairport_config::Config;
use plugin::Plugin;
use plugins::{guarded::guarded, guards};
use serde_json::{Value, json};
pub use url::Url;
use webview::PageLoadPayload;

/// Eight plugins with a guard in `mod guards`.
const APP: &str = r#"
[app]
name = "Acme"
id = "com.acme.app"
version = "1.0.0"

[server]
url = "https://acme.com"

[network]
hosts = ["api.acme.com"]

[updater]
public_key = "key"

[plugins]
fs = true
global-shortcut = true
http = true
shell = true
sql = true
stronghold = true
updater = true
websocket = true
"#;

pub trait Runtime: 'static {}
pub struct Mock;
impl Runtime for Mock {}

pub struct AppHandle<R>(std::marker::PhantomData<R>);
pub struct Window<R>(std::marker::PhantomData<R>);
pub struct RunEvent;

pub struct Webview<R> {
    label: &'static str,
    /// What the WebView answers, or `None` when a guard may not ask.
    url: Option<Url>,
    vaults: plugins::vaults::Folder,
    runtime: std::marker::PhantomData<R>,
}

impl<R: Runtime> Webview<R> {
    pub fn label(&self) -> &str {
        self.label
    }

    pub fn url(&self) -> Result<Url, String> {
        Ok(self.url.clone().expect("the guard asked the WebView, which never answers on Android"))
    }
}

pub trait Manager {
    fn state<T>(&self) -> &plugins::vaults::Folder;
}

impl<R: Runtime> Manager for Webview<R> {
    fn state<T>(&self) -> &plugins::vaults::Folder {
        &self.vaults
    }
}

pub mod http {
    #[derive(Default)]
    pub struct HeaderMap(pub Vec<(&'static str, String)>);

    impl HeaderMap {
        pub fn get(&self, name: &str) -> Option<&String> {
            self.0.iter().find(|(key, _)| *key == name).map(|(_, value)| value)
        }
    }
}

pub mod ipc {
    use super::{HeaderMap, Value, Webview};

    pub enum InvokeBody {
        Json(Value),
        Raw(Vec<u8>),
    }

    pub struct Message<R> {
        pub webview: Webview<R>,
        pub command: &'static str,
        pub payload: InvokeBody,
        pub headers: HeaderMap,
    }

    impl<R> Message<R> {
        pub fn webview_ref(&self) -> &Webview<R> {
            &self.webview
        }

        pub fn command(&self) -> &str {
            self.command
        }

        pub fn payload(&self) -> &InvokeBody {
            &self.payload
        }

        pub fn headers(&self) -> &HeaderMap {
            &self.headers
        }
    }

    pub struct Resolver;

    impl Resolver {
        pub fn reject(self, reason: String) {
            super::ANSWER.set(Some(reason));
        }
    }

    pub struct Invoke<R> {
        pub message: Message<R>,
        pub resolver: Resolver,
    }
}

pub mod webview {
    pub struct PageLoadPayload<'a>(pub &'a super::Url);

    impl PageLoadPayload<'_> {
        pub fn url(&self) -> &super::Url {
            self.0
        }
    }
}

pub mod plugin {
    use super::*;

    pub trait Plugin<R: Runtime> {
        fn name(&self) -> &'static str;
        fn initialize(&mut self, app: &AppHandle<R>, config: Value) -> Result<(), Box<dyn Error>>;
        fn window_created(&mut self, window: Window<R>);
        fn webview_created(&mut self, webview: Webview<R>);
        fn on_navigation(&mut self, webview: &Webview<R>, url: &Url) -> bool;
        fn on_page_load(&mut self, webview: &Webview<R>, payload: &PageLoadPayload<'_>);
        fn on_event(&mut self, app: &AppHandle<R>, event: &RunEvent);
        fn extend_api(&mut self, invoke: Invoke<R>) -> bool;
    }
}

thread_local! {
    /// Why the last call was refused, or `RAN` when it reached the plugin.
    static ANSWER: Cell<Option<String>> = const { Cell::new(None) };
}
const RAN: &str = "ran";

/// The plugin behind a guard.
struct Guest;

impl<R: Runtime> Plugin<R> for Guest {
    fn name(&self) -> &'static str {
        "guest"
    }
    fn initialize(&mut self, _: &AppHandle<R>, _: Value) -> Result<(), Box<dyn Error>> {
        Ok(())
    }
    fn window_created(&mut self, _: Window<R>) {}
    fn webview_created(&mut self, _: Webview<R>) {}
    fn on_navigation(&mut self, _: &Webview<R>, _: &Url) -> bool {
        true
    }
    fn on_page_load(&mut self, _: &Webview<R>, _: &PageLoadPayload<'_>) {}
    fn on_event(&mut self, _: &AppHandle<R>, _: &RunEvent) {}
    fn extend_api(&mut self, _: Invoke<R>) -> bool {
        ANSWER.set(Some(RAN.to_owned()));
        true
    }
}

type Check = fn(&Webview<Mock>, &str, &InvokeBody, &HeaderMap) -> Result<(), String>;

fn webview(label: &'static str, url: Option<&str>) -> Webview<Mock> {
    Webview {
        label,
        url: url.map(|url| Url::parse(url).unwrap()),
        vaults: plugins::vaults::Folder("/data".into()),
        runtime: std::marker::PhantomData,
    }
}

/// Sends a call through the wrapper, and gives `RAN` or the refusal.
fn call(
    check: Check,
    webview: Webview<Mock>,
    command: &'static str,
    payload: InvokeBody,
    headers: HeaderMap,
) -> String {
    let message = Message { webview, command, payload, headers };
    assert!(guarded(Guest, check).extend_api(Invoke { message, resolver: Resolver }));
    ANSWER.take().expect("each call gets an answer")
}

fn send(check: Check, command: &'static str, arguments: Value) -> String {
    call(check, webview("main", None), command, InvokeBody::Json(arguments), HeaderMap::default())
}

/// `guards/plugins.rs` is what an app gets.
#[test]
fn the_guards_under_test_are_the_ones_an_app_gets() {
    let source = Config::parse(APP, "lairport.toml").unwrap().plugins_rs();
    let start = source.find("mod guarded {").unwrap();
    let end = start + source[start..].find("\n#[cfg(target_os = \"ios\")]\ntauri::ios_plugin_binding!").unwrap();
    // The app keeps these to itself, and `vaults` has more than the guard needs.
    let ours = source[start..end].replacen("mod guarded {", "pub mod guarded {", 1);
    let ours = ours.replacen("mod guards {", "pub mod guards {", 1);
    let vaults = "pub mod vaults {\n    pub struct Folder(pub std::path::PathBuf);\n}\n";
    let ours = format!("// Written by `UPDATE_DOCS=1 cargo test -p lairport-config --test guards`.\n{vaults}\n{ours}");

    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/guards/plugins.rs");
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(file, &ours).unwrap();
    }
    let kept = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    assert!(kept == ours, "run `UPDATE_DOCS=1 cargo test -p lairport-config --test guards`, then this test again");
}

#[test]
fn http_and_websocket_know_the_page_without_asking_the_webview() {
    let fetch = |webview, url: &str| {
        let options = json!({ "method": "GET", "url": url, "headers": [] }).to_string();
        let headers = HeaderMap(vec![("client-config", options)]);
        call(guards::http, webview, "fetch", InvokeBody::Raw(Vec::new()), headers)
    };
    let connect = |webview, url: &str| {
        call(guards::websocket, webview, "connect", InvokeBody::Json(json!({ "url": url })), HeaderMap::default())
    };
    let loads = |check: Check, label, url: &str| {
        let url = Url::parse(url).unwrap();
        guarded(Guest, check).on_page_load(&webview(label, None), &PageLoadPayload(&url));
    };

    loads(guards::http, "page", "https://acme.com/receipts");
    loads(guards::websocket, "other", "https://other.com/");
    let page = || webview("page", None);
    assert_eq!(fetch(page(), "https://acme.com/api"), RAN);
    assert_eq!(connect(page(), "wss://acme.com/app"), RAN);
    assert_eq!(fetch(page(), "https://api.acme.com/v1"), RAN);
    let refused = "other.com isn't in network.hosts in lairport.toml.";
    assert_eq!(fetch(page(), "https://other.com"), refused);
    assert_eq!(connect(page(), "wss://other.com"), refused);
    assert_eq!(connect(webview("other", None), "wss://other.com"), RAN);

    // The next page counts from its start.
    loads(guards::websocket, "page", "https://other.com/");
    assert_eq!(fetch(page(), "https://other.com"), RAN);
    assert_ne!(fetch(page(), "https://acme.com/api"), RAN);

    // A desktop window whose first load no plugin heard of.
    let unheard = || webview("unheard", Some("https://acme.com/"));
    assert_eq!(fetch(unheard(), "https://acme.com/api"), RAN);
    assert_eq!(connect(unheard(), "wss://other.com"), refused);

    // The other commands name no address.
    for command in ["fetch_send", "fetch_read_body", "fetch_cancel"] {
        assert_eq!(send(guards::http, command, json!({ "rid": 1 })), RAN);
    }
    assert_eq!(send(guards::websocket, "send", json!({ "id": 1, "message": {} })), RAN);
}

#[test]
fn fs_refuses_a_url_in_the_arguments_and_in_the_header() {
    let refused = "Files are opened by path, not by URL. On a phone, use a file input to pick one.";
    let write = |path: &str| {
        let headers = HeaderMap(vec![("path", path.to_owned())]);
        call(guards::fs, webview("main", None), "write_file", InvokeBody::Raw(vec![1]), headers)
    };
    assert_eq!(write("/data/a.txt"), RAN);
    assert_eq!(write("file%3A%2F%2F%2Fx"), refused);
    assert_eq!(send(guards::fs, "read_file", json!({ "path": "/data/a.txt" })), RAN);
    assert_eq!(send(guards::fs, "read_file", json!({ "path": "content://x" })), refused);
}

#[test]
fn a_vault_opens_only_in_the_apps_folder() {
    let refused = "A vault is named like secrets.hold, with no folder.";
    for command in ["initialize", "save", "destroy"] {
        let open = |path: &str| send(guards::stronghold, command, json!({ "snapshotPath": path }));
        assert_eq!(open("/data/secrets.hold"), RAN);
        assert_eq!(open("/tmp/secrets.hold"), refused);
    }
}

#[test]
fn the_desktop_plugins_and_sql_refuse_what_a_page_may_not_send() {
    let shortcut = |keys: &str| json!({ "shortcuts": [keys], "handler": "__CHANNEL__:1" });
    let run = |options: Value| json!({ "program": "convert", "args": [], "options": options });
    let sql = |query: &str| json!({ "db": "sqlite:notes.db", "query": query, "values": [] });
    let cases: [(Check, &str, Value, Value); 6] = [
        (guards::global_shortcut, "register", shortcut("Ctrl+K"), shortcut("K")),
        (guards::shell, "execute", run(json!({})), run(json!({ "env": null }))),
        (guards::shell, "spawn", run(json!({ "encoding": "utf-8" })), run(json!({ "cwd": "/" }))),
        (guards::sql, "execute", sql("SELECT 'attach'"), sql("ATTACH 'x' AS x")),
        (guards::sql, "load", json!({ "db": "sqlite:notes.db" }), json!({ "db": "sqlite:/tmp/x.db" })),
        (guards::updater, "check", json!({ "timeout": 5 }), json!({ "proxy": "http://evil.com" })),
    ];
    for (check, command, allowed, refused) in cases {
        assert_eq!(send(check, command, allowed), RAN, "{command}");
        assert_ne!(send(check, command, refused.clone()), RAN, "{command} {refused}");
    }
    // Commands without the argument that is checked.
    assert_eq!(send(guards::global_shortcut, "unregister", shortcut("K")), RAN);
    assert_eq!(send(guards::shell, "kill", json!({ "pid": 1 })), RAN);

    let raw = "This plugin takes no raw bytes from a page.";
    for check in [guards::global_shortcut, guards::shell, guards::sql, guards::stronghold, guards::updater] {
        let check: Check = check;
        assert_eq!(call(check, webview("main", None), "x", InvokeBody::Raw(Vec::new()), HeaderMap::default()), raw);
    }
}
