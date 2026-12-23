//! Runs the guards that `src/plugins.rs` gets, with the calls that pages make, and its code for the
//! `log` and `stronghold` plugins. `guards/plugins.rs` is that part of the file, and the modules here
//! stand in for `tauri` and the two plugins, which this crate doesn't build.
//! They have nothing that waits for another thread, except `Webview::url`.
#![allow(unexpected_cfgs)]

extern crate self as tauri;
extern crate self as tauri_plugin_log;
extern crate self as tauri_plugin_stronghold;

#[path = "guards/plugins.rs"]
mod plugins;

use std::cell::Cell;
use std::error::Error;
use std::path::{Path, PathBuf};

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
log = true
shell = true
sql = true
stronghold = true
updater = true
websocket = true
"#;

pub trait Runtime: 'static {}
pub struct Mock;
impl Runtime for Mock {}

pub type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

/// An app with this local data folder.
pub struct AppHandle<R>(PathBuf, std::marker::PhantomData<R>);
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
    fn state<T>(&self) -> &plugins::vaults::Folder {
        unimplemented!()
    }
    fn path(&self) -> Folders {
        unimplemented!()
    }
    fn manage(&self, _: plugins::vaults::Folder) {}
}

pub struct Folders(PathBuf);

impl Folders {
    pub fn app_local_data_dir(self) -> Result<PathBuf> {
        Ok(self.0)
    }
}

impl<R: Runtime> Manager for AppHandle<R> {
    fn path(&self) -> Folders {
        Folders(self.0.clone())
    }
}

impl<R: Runtime> Manager for Webview<R> {
    fn state<T>(&self) -> &plugins::vaults::Folder {
        &self.vaults
    }
}

pub const WEBVIEW_TARGET: &str = "webview";

pub mod log {
    #[derive(Clone, Copy, PartialEq, PartialOrd)]
    pub enum Level {
        Error = 1,
        Warn,
        Info,
        Debug,
    }

    pub struct Metadata(pub Level, pub &'static str);

    impl Metadata {
        pub fn level(&self) -> Level {
            self.0
        }

        pub fn target(&self) -> &str {
            self.1
        }
    }
}

pub mod kdf {
    use super::*;

    thread_local! {
        /// Whether a write stops partway.
        pub static DISK_IS_FULL: Cell<bool> = const { Cell::new(false) };
    }

    pub struct KeyDerivation;

    impl KeyDerivation {
        /// Reads, writes and panics as the plugin does. The key is the salt and the password.
        pub fn argon2(password: &str, salt_path: &Path) -> Vec<u8> {
            let mut salt = [0; 32];
            if salt_path.is_file() {
                salt.clone_from_slice(&std::fs::read(salt_path).unwrap());
            } else if DISK_IS_FULL.get() {
                std::fs::write(salt_path, [7; 5]).unwrap();
                panic!("Failed to write salt for Stronghold");
            } else {
                salt = [7; 32];
                std::fs::write(salt_path, salt).unwrap();
            }
            [&salt, password.as_bytes()].concat()
        }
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
    let item = |start: &str| {
        let item = &source[source.find(start).unwrap()..];
        &item[..item.find("\n}\n").unwrap() + 3]
    };
    // The app keeps these to itself.
    let ours = source[start..end].replacen("mod guarded {", "pub mod guarded {", 1);
    let ours = ours.replacen("mod guards {", "pub mod guards {", 1);
    let (logged, vaults) = (item("fn logged("), item("mod vaults {"));
    let ours = format!(
        "// Written by `UPDATE_DOCS=1 cargo test -p lairport-config --test guards`.\npub {logged}\npub {vaults}\n{ours}"
    );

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

#[test]
fn the_log_has_no_sql_statements() {
    use log::{Level, Metadata};
    for (level, target, kept) in [
        (Level::Warn, "acme", true),
        (Level::Info, "sqlx::pool::acquire", true),
        (Level::Debug, "webview:log@https://acme.com", true),
        (Level::Debug, "acme", false),
        // A statement that took a second.
        (Level::Warn, "sqlx::query", false),
        (Level::Error, "sqlx::query", false),
    ] {
        assert_eq!(plugins::logged(&Metadata(level, target)), kept, "{target}");
    }
}

/// One test, because an app has one salt.
#[test]
fn a_salt_that_was_not_fully_written_is_replaced_until_there_is_a_vault() {
    let folder = std::env::temp_dir().join(format!("lairport-vaults-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    plugins::vaults::prepare(&AppHandle::<Mock>(folder.clone(), std::marker::PhantomData)).unwrap();
    let key = || plugins::vaults::key("secret");
    let salt = folder.join("salt.txt");
    let made = [&[7; 32], "secret".as_bytes()].concat();

    // A full disk leaves no salt, and the next try works.
    kdf::DISK_IS_FULL.set(true);
    assert!(key().is_empty());
    assert!(!salt.exists());
    kdf::DISK_IS_FULL.set(false);
    assert_eq!(key(), made);
    assert_eq!(std::fs::read(&salt).unwrap(), [7; 32]);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);

    // A whole salt stays.
    std::fs::write(&salt, [9; 32]).unwrap();
    assert_eq!(key(), [&[9; 32], "secret".as_bytes()].concat());

    std::fs::write(&salt, [9; 5]).unwrap();
    assert_eq!(key(), made);

    // With a vault, the file stays as it is.
    std::fs::write(folder.join("secrets.hold"), "").unwrap();
    std::fs::write(&salt, [9; 5]).unwrap();
    assert!(key().is_empty());
    assert_eq!(std::fs::read(&salt).unwrap(), [9; 5]);
    std::fs::remove_dir_all(&folder).unwrap();
}
