// Written by `UPDATE_DOCS=1 cargo test -p lairport-config --test guards`.
pub fn logged(line: &tauri_plugin_log::log::Metadata) -> bool {
    use tauri_plugin_log::{WEBVIEW_TARGET, log::Level};
    let own = line.level() <= Level::Info && line.target() != "sqlx::query";
    own || line.target().starts_with(WEBVIEW_TARGET)
}

pub mod vaults {
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex, PoisonError};

    use tauri::{AppHandle, Manager as _, Runtime};
    use tauri_plugin_stronghold::kdf::KeyDerivation;

    /// The file with the salt of every vault. Without it, no vault opens again.
    static SALT: LazyLock<Mutex<PathBuf>> = LazyLock::new(Mutex::default);

    /// The folder of the vaults, which the guard on `stronghold` can't look up during a call.
    pub struct Folder(pub PathBuf);

    /// Finds the folder of the vaults and their salt, before a page can open one.
    pub fn prepare<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
        let folder = app.path().app_local_data_dir()?;
        let _ = std::fs::create_dir_all(&folder);
        *SALT.lock().unwrap_or_else(PoisonError::into_inner) = folder.join("salt.txt");
        app.manage(Folder(folder));
        Ok(())
    }

    /// Makes one key at a time, or two first vaults could each write a salt.
    pub fn key(password: &str) -> Vec<u8> {
        let salt = SALT.lock().unwrap_or_else(PoisonError::into_inner);
        let salt: &Path = &salt;
        if !needs_salt(salt) {
            return argon2(password, salt);
        }
        // `argon2` makes a salt where there is none. It gets its name once all of it is on the disk,
        // because a write that stops partway would leave a salt that never works.
        let new = salt.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let key = argon2(password, &new);
        if key.is_empty() || keep(&new, salt).is_err() {
            return Vec::new();
        }
        key
    }

    /// When the salt can't be read or written, the plugin panics, and the page would wait forever. No
    /// key is an error instead.
    fn argon2(password: &str, salt: &Path) -> Vec<u8> {
        std::panic::catch_unwind(|| KeyDerivation::argon2(password, salt)).unwrap_or_default()
    }

    /// Whether there is no salt yet, or only a damaged one that no vault was made with.
    fn needs_salt(salt: &Path) -> bool {
        match std::fs::read(salt) {
            Ok(bytes) => bytes.len() != 32 && !salt.parent().is_some_and(has_vault),
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }

    /// Whether `folder` has a vault, or can't be read to find out.
    fn has_vault(folder: &Path) -> bool {
        let Ok(mut files) = std::fs::read_dir(folder) else {
            return true;
        };
        files.any(|file| file.map_or(true, |file| file.path().extension().is_some_and(is_hold)))
    }

    fn is_hold(extension: &std::ffi::OsStr) -> bool {
        extension == "hold"
    }

    fn keep(new: &Path, salt: &Path) -> std::io::Result<()> {
        use std::fs::OpenOptions;
        OpenOptions::new().append(true).open(new)?.sync_all()?;
        std::fs::rename(new, salt)
    }
}

pub mod guarded {
    use std::error::Error;

    use serde_json::Value;
    use tauri::http::HeaderMap;
    use tauri::ipc::{Invoke, InvokeBody};
    use tauri::plugin::Plugin;
    use tauri::webview::PageLoadPayload;
    use tauri::{AppHandle, RunEvent, Runtime, Url, Webview, Window};

    /// Looks at a page's call to a plugin: the page's WebView, the command, its arguments, and
    /// the request's headers. An error refuses the call, and is what the page gets back.
    pub type Check<R> = fn(&Webview<R>, &str, &InvokeBody, &HeaderMap) -> Result<(), String>;

    /// A plugin that pages can call only as its check allows. The app's own Rust isn't limited.
    pub struct Guarded<P, R: Runtime>(P, Check<R>);

    pub fn guarded<P: Plugin<R>, R: Runtime>(plugin: P, check: Check<R>) -> Guarded<P, R> {
        Guarded(plugin, check)
    }

    impl<P: Plugin<R>, R: Runtime> Plugin<R> for Guarded<P, R> {
        fn name(&self) -> &'static str {
            self.0.name()
        }

        fn initialize(&mut self, app: &AppHandle<R>, config: Value) -> Result<(), Box<dyn Error>> {
            self.0.initialize(app, config)
        }

        fn window_created(&mut self, window: Window<R>) {
            self.0.window_created(window);
        }

        fn webview_created(&mut self, webview: Webview<R>) {
            self.0.webview_created(webview);
        }

        fn on_navigation(&mut self, webview: &Webview<R>, url: &Url) -> bool {
            self.0.on_navigation(webview, url)
        }

        fn on_page_load(&mut self, webview: &Webview<R>, payload: &PageLoadPayload<'_>) {
            super::guards::page_loads(webview, payload.url());
            self.0.on_page_load(webview, payload);
        }

        fn on_event(&mut self, app: &AppHandle<R>, event: &RunEvent) {
            self.0.on_event(app, event);
        }

        fn extend_api(&mut self, invoke: Invoke<R>) -> bool {
            let call = &invoke.message;
            let webview = call.webview_ref();
            match (self.1)(webview, call.command(), call.payload(), call.headers()) {
                Ok(()) => self.0.extend_api(invoke),
                Err(reason) => {
                    invoke.resolver.reject(reason);
                    true
                }
            }
        }
    }
}

/// What pages may ask of plugins that have no limits of their own, or limits with a gap.
#[cfg_attr(mobile, allow(dead_code))]
pub mod guards {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, PoisonError};

    use serde_json::Value;
    use tauri::{Runtime, Url};

    type Answer = Result<(), String>;

    /// `network.hosts`: the servers that pages reach besides their own.
    #[rustfmt::skip]
    const NETWORK_HOSTS: &[&str] = &["api.acme.com"];

    pub fn fs<R: Runtime>(
        _webview: &tauri::Webview<R>,
        _command: &str,
        body: &tauri::ipc::InvokeBody,
        headers: &tauri::http::HeaderMap,
    ) -> Answer {
        let arguments = match body {
            tauri::ipc::InvokeBody::Json(arguments) => Some(arguments),
            tauri::ipc::InvokeBody::Raw(_) => None,
        };
        check_files(arguments, headers.get("path").map(|path| path.as_bytes()))
    }

    pub fn global_shortcut<R: Runtime>(
        _webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        let arguments = arguments(body)?;
        if command != "register" {
            return Ok(());
        }
        check_shortcuts(&arguments["shortcuts"])
    }

    pub fn http<R: Runtime>(
        webview: &tauri::Webview<R>,
        command: &str,
        _body: &tauri::ipc::InvokeBody,
        headers: &tauri::http::HeaderMap,
    ) -> Answer {
        if command != "fetch" {
            return Ok(());
        }
        let options = headers.get("client-config").map(|value| value.as_bytes());
        let page = page(webview);
        check_request(options.unwrap_or_default(), page.as_ref(), NETWORK_HOSTS)
    }

    pub fn shell<R: Runtime>(
        _webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        let arguments = arguments(body)?;
        if !matches!(command, "execute" | "spawn") {
            return Ok(());
        }
        check_options(&arguments["options"])
    }

    pub fn sql<R: Runtime>(
        _webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        check_query(command, arguments(body)?)
    }

    pub fn stronghold<R: Runtime>(
        webview: &tauri::Webview<R>,
        _command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        use tauri::Manager as _;
        let path = &arguments(body)?["snapshotPath"];
        let path = path.as_str().unwrap_or_default();
        check_vault(path, &webview.state::<super::vaults::Folder>().0)
    }

    pub fn updater<R: Runtime>(
        _webview: &tauri::Webview<R>,
        _command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        check_update(arguments(body)?)
    }

    pub fn websocket<R: Runtime>(
        webview: &tauri::Webview<R>,
        command: &str,
        body: &tauri::ipc::InvokeBody,
        _headers: &tauri::http::HeaderMap,
    ) -> Answer {
        let arguments = arguments(body)?;
        if command != "connect" {
            return Ok(());
        }
        let address = arguments["url"].as_str().unwrap_or_default();
        check_socket(address, page(webview).as_ref(), NETWORK_HOSTS)
    }

    /// The page that each WebView shows, by the WebView's label.
    static PAGES: Mutex<BTreeMap<String, Url>> = Mutex::new(BTreeMap::new());

    /// Keeps the address of a page that starts to load, for [`page`].
    pub fn page_loads<R: Runtime>(webview: &tauri::Webview<R>, url: &Url) {
        let mut pages = PAGES.lock().unwrap_or_else(PoisonError::into_inner);
        pages.insert(webview.label().to_owned(), url.clone());
    }

    /// The address of the page that calls. On Android the WebView can't be asked during a call:
    /// the thread that answers can be waiting for the call to end.
    fn page<R: Runtime>(webview: &tauri::Webview<R>) -> Option<Url> {
        let pages = PAGES.lock().unwrap_or_else(PoisonError::into_inner);
        let page = pages.get(webview.label()).cloned();
        if cfg!(target_os = "android") {
            return page;
        }
        // A desktop window's first page can load before any plugin hears of it.
        page.or_else(|| webview.url().ok())
    }

    /// The arguments of a call. Only `fs` and `http` take raw bytes instead.
    fn arguments(body: &tauri::ipc::InvokeBody) -> Result<&Value, String> {
        let tauri::ipc::InvokeBody::Json(arguments) = body else {
            return Err("This plugin takes no raw bytes from a page.".to_owned());
        };
        Ok(arguments)
    }

    /// The bytes of a header, which a page sends percent-encoded.
    fn decoded(header: &[u8]) -> Vec<u8> {
        let digit = |byte: &u8| char::from(*byte).to_digit(16);
        let hex = |at: usize| header.get(at).and_then(digit);
        let mut bytes = Vec::with_capacity(header.len());
        let mut at = 0;
        while at < header.len() {
            let (byte, length) = match (header[at], hex(at + 1), hex(at + 2)) {
                (b'%', Some(high), Some(low)) => ((high * 16 + low) as u8, 3),
                (byte, ..) => (byte, 1),
            };
            bytes.push(byte);
            at += length;
        }
        bytes
    }

    /// On phones the plugin opens a URL such as `content://` without looking at its scope.
    fn check_path(path: &str) -> Answer {
        // As the plugin tells them apart: `C:` is a drive, and `notes:2024.txt` is a file name.
        let is_url = |url: Url| url.scheme().len() != 1 && !url.cannot_be_a_base();
        if !Url::parse(path).is_ok_and(is_url) {
            return Ok(());
        }
        let hint = "On a phone, use a file input to pick one.";
        Err(format!("Files are opened by path, not by URL. {hint}"))
    }

    /// Checks the paths in the arguments of a call, and the one that a write has in a header.
    fn check_files(arguments: Option<&Value>, header: Option<&[u8]>) -> Answer {
        let arguments = arguments.and_then(Value::as_object);
        for path in arguments.into_iter().flat_map(|all| all.values()) {
            check_path(path.as_str().unwrap_or_default())?;
        }
        let header = decoded(header.unwrap_or_default());
        check_path(&String::from_utf8_lossy(&header))
    }

    /// Whether a page may reach `url`: on the page's own host, or on one of `hosts` over a secure
    /// connection. Pages without a server, such as the connect page, have no host of their own.
    fn check_host(url: &Url, page: Option<&Url>, hosts: &[&str]) -> Answer {
        let host = url.host_str().unwrap_or_default();
        let page = page.filter(|page| matches!(page.scheme(), "http" | "https"));
        let own = page.filter(|page| page.host_str() == Some(host));
        let listed = hosts.iter().any(|allowed| {
            let (name, port) = match allowed.split_once(':') {
                Some((name, port)) => (name, port.parse().ok()),
                None => (*allowed, Some(443)),
            };
            let same = match name.strip_prefix('*') {
                Some(domain) => host.ends_with(&domain.to_ascii_lowercase()),
                None => host.eq_ignore_ascii_case(name),
            };
            same && Some(url.port().unwrap_or(443)) == port
        });
        if own.is_none() && !listed {
            let port = url.port().map(|port| format!(":{port}"));
            let server = format!("{host}{}", port.unwrap_or_default());
            return Err(format!("{server} isn't in network.hosts in lairport.toml."));
        }
        // Only a page that came over http itself, as under `lairport dev`, may go on without TLS.
        let secure = matches!(url.scheme(), "https" | "wss");
        if secure || own.is_some_and(|page| page.scheme() == "http") {
            return Ok(());
        }
        Err(format!("Use {}s:// to reach {host}.", url.scheme()))
    }

    /// Checks the options of a request, which are JSON in a header.
    fn check_request(header: &[u8], page: Option<&Url>, hosts: &[&str]) -> Answer {
        // The plugin also reads a list, where the proxy has a place and no name.
        let options = serde_json::from_slice::<Value>(&decoded(header)).ok();
        let Some(options) = options.filter(Value::is_object) else {
            return Err("The options of a request must be an object.".to_owned());
        };
        if !options["proxy"].is_null() {
            return Err("A page can't set a proxy.".to_owned());
        }
        if !options["danger"].is_null() {
            return Err("A page can't turn off the check of a server's certificate.".to_owned());
        }
        let address = options["url"].as_str().unwrap_or_default();
        let url = Url::parse(address).map_err(|_| format!("`{address}` isn't a URL."))?;
        // A `data:` URL holds its own answer, so it reaches no server.
        if url.scheme() == "data" {
            return Ok(());
        }
        check_host(&url, page, hosts)
    }

    /// Checks the address of a socket. The plugin doesn't read it with `Url`, and the two disagree on
    /// the host when there is a `\` or a user name, so those are refused.
    fn check_socket(address: &str, page: Option<&Url>, hosts: &[&str]) -> Answer {
        let (scheme, rest) = address.split_once("://").unwrap_or_default();
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let plain = |c: char| c.is_ascii_alphanumeric() || ".-_:[]".contains(c);
        let clear = matches!(scheme, "ws" | "wss") && !host.is_empty() && host.chars().all(plain);
        let example = "wss://acme.com/updates";
        match Url::parse(address) {
            Ok(url) if clear => check_host(&url, page, hosts),
            _ => Err(format!("`{address}` isn't an address such as {example}.")),
        }
    }

    /// Whether `name` is letters, digits, `-`, and `_` only, so it can't lead to another folder.
    fn is_plain(name: &str) -> bool {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        !name.is_empty() && name.chars().all(plain)
    }

    /// Checks the database of a call, and its query if it has one.
    fn check_query(command: &str, arguments: &Value) -> Answer {
        let database = &arguments["db"];
        let name = database.as_str();
        let name = name.and_then(|name| name.strip_prefix("sqlite:"));
        let name = name.and_then(|name| name.strip_suffix(".db"));
        // Closing without a name closes every database.
        let closes_all = command == "close" && database.is_null();
        if !closes_all && !name.is_some_and(is_plain) {
            return Err("A database is named like notes.db, with no folder.".to_owned());
        }
        if opens_a_file(arguments["query"].as_str().unwrap_or_default()) {
            return Err("ATTACH and VACUUM are not allowed from a page.".to_owned());
        }
        Ok(())
    }

    /// Whether `query` has the word ATTACH or VACUUM, which can open or write a file anywhere, outside
    /// strings, quoted names, and comments. It has to find where each of those ends exactly as SQLite
    /// does, in `sqlite3GetToken`, or a query could hide the word from it.
    fn opens_a_file(query: &str) -> bool {
        let mut rest = query;
        while let Some(first) = rest.chars().next() {
            let after = &rest[first.len_utf8()..];
            rest = match first {
                '\'' | '"' | '`' => after_next(after, &first.to_string()),
                '[' => after_next(after, "]"),
                '-' if after.starts_with('-') => after_next(after, "\n"),
                '/' if after.starts_with('*') => after_next(&after[1..], "*/"),
                '$' | '@' | ':' | '#' => after_variable(after),
                // A byte order mark is a space here, and a letter inside a word.
                '\u{FEFF}' => after,
                _ if in_word(first) => {
                    let (word, after) = rest.split_at(word_end(rest));
                    let banned = ["attach", "vacuum"];
                    if banned.iter().any(|name| word.eq_ignore_ascii_case(name)) {
                        return true;
                    }
                    after
                }
                _ => after,
            };
        }
        false
    }

    fn after_next<'a>(text: &'a str, end: &str) -> &'a str {
        text.split_once(end).map_or("", |(_, after)| after)
    }

    fn in_word(c: char) -> bool {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '$') || !c.is_ascii()
    }

    fn word_end(text: &str) -> usize {
        text.find(|c| !in_word(c)).unwrap_or(text.len())
    }

    /// What follows the name of a bound value. `$list(key)` and `$a::b` are names too, and any
    /// character but a space may be the key, even a quote.
    fn after_variable(text: &str) -> &str {
        let mut rest = text;
        let mut named = false;
        loop {
            let end = word_end(rest);
            named |= end > 0;
            rest = &rest[end..];
            if let Some(after) = rest.strip_prefix("::") {
                rest = after;
            } else if named && rest.starts_with('(') {
                let space = |c| matches!(c, ' ' | '\t'..='\r');
                let end = rest.find(|c| c == ')' || space(c)).unwrap_or(rest.len());
                return rest[end..].strip_prefix(')').unwrap_or(&rest[end..]);
            } else {
                return rest;
            }
        }
    }

    /// Checks that a vault is directly in `folder`, the app's local data folder. The plugin opens any
    /// path as given.
    fn check_vault(path: &str, folder: &std::path::Path) -> Answer {
        let path = std::path::Path::new(path);
        let name = path.file_name().and_then(|name| name.to_str());
        let name = name.and_then(|name| name.strip_suffix(".hold"));
        if name.is_some_and(is_plain) && path.parent() == Some(folder) {
            return Ok(());
        }
        Err("A vault is named like secrets.hold, with no folder.".to_owned())
    }

    /// Checks the shortcuts a page registers. Without a modifier, a page could take over plain letters
    /// and read what the user types in other apps.
    fn check_shortcuts(shortcuts: &Value) -> Answer {
        let allowed = |shortcut: &Value| {
            let shortcut = shortcut.as_str().unwrap_or_default().to_uppercase();
            let mut keys = shortcut.split('+').map(str::trim);
            let last = keys.next_back().unwrap_or_default();
            let number = last.strip_prefix('F').and_then(|rest| rest.parse().ok());
            let function = number.is_some_and(|number: u8| (1..=24).contains(&number));
            let media = ["MEDIA", "VOLUME", "AUDIOVOLUME"];
            function || media.iter().any(|media| last.starts_with(media)) || keys.any(is_modifier)
        };
        let shortcuts = shortcuts.as_array();
        if shortcuts.is_some_and(|all| all.iter().all(allowed)) {
            return Ok(());
        }
        Err("A shortcut needs Ctrl, Alt, Cmd, or Super, or a function key.".to_owned())
    }

    fn is_modifier(key: &str) -> bool {
        // Such as `CmdOrCtrl`.
        let either = key.split_once("OR");
        matches!(key, "CTRL" | "CONTROL" | "ALT" | "OPTION")
            || matches!(key, "CMD" | "COMMAND" | "SUPER")
            || matches!(either, Some(("CMD" | "COMMAND", "CTRL" | "CONTROL")))
    }

    /// Checks that a page changes nothing about an update but `timeout`. The rest of these say which
    /// update the call is about.
    fn check_update(arguments: &Value) -> Answer {
        let known = ["timeout", "rid", "updateRid", "bytesRid", "onEvent"];
        let allowed = |name: &String| known.contains(&name.as_str());
        let arguments = arguments.as_object();
        if arguments.is_some_and(|all| all.keys().all(allowed)) {
            return Ok(());
        }
        Err("A page can only set the timeout of an update check.".to_owned())
    }

    /// Checks the options of a command. Only `encoding` is safe: even `env: null` changes the
    /// environment, by clearing it. The plugin also reads a list, where the options have no names.
    fn check_options(options: &Value) -> Answer {
        let is_safe = |name: &String| name == "encoding";
        let options = options.as_object();
        if options.is_some_and(|all| all.keys().all(is_safe)) {
            return Ok(());
        }
        Err("A page can't set the environment or the folder of a command.".to_owned())
    }
}

#[cfg(target_os = "android")]
use queued::queued;

/// Answers a plugin's calls from pages on a thread of its own, one after the other. The first call
/// looks for the folders of the plugin's scope on the main thread, which a page that has just loaded
/// can keep waiting for the call to end.
#[cfg(target_os = "android")]
mod queued {
    use std::error::Error;
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex, PoisonError};

    use serde_json::Value;
    use tauri::ipc::Invoke;
    use tauri::plugin::Plugin;
    use tauri::{AppHandle, Runtime};

    /// The plugin's name, the plugin, and the way its calls go to its thread.
    pub struct Queued<P, R: Runtime>(&'static str, Arc<Mutex<P>>, Sender<Invoke<R>>);

    pub fn queued<P: Plugin<R> + 'static, R: Runtime>(plugin: P) -> Queued<P, R> {
        let name = plugin.name();
        let plugin = Arc::new(Mutex::new(plugin));
        let (calls, waiting) = mpsc::channel::<Invoke<R>>();
        let answers = plugin.clone();
        std::thread::spawn(move || {
            for invoke in waiting {
                let command = invoke.message.command().to_owned();
                let resolver = invoke.resolver.clone();
                let mut plugin = answers.lock().unwrap_or_else(PoisonError::into_inner);
                if !plugin.extend_api(invoke) {
                    resolver.reject(format!("Command {command} not found"));
                }
            }
        });
        Queued(name, plugin, calls)
    }

    /// The plugin does nothing else on Android, such as when a page loads.
    impl<P: Plugin<R>, R: Runtime> Plugin<R> for Queued<P, R> {
        fn name(&self) -> &'static str {
            self.0
        }

        fn initialize(&mut self, app: &AppHandle<R>, config: Value) -> Result<(), Box<dyn Error>> {
            let mut plugin = self.1.lock().unwrap_or_else(PoisonError::into_inner);
            plugin.initialize(app, config)
        }

        fn extend_api(&mut self, invoke: Invoke<R>) -> bool {
            if let Err(unsent) = self.2.send(invoke) {
                let stopped = format!("The {} plugin stopped.", self.0);
                unsent.0.resolver.reject(stopped);
            }
            true
        }
    }
}
