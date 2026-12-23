// What pages may ask of Tauri's plugins, for the guards in the app's `src/plugins.rs`. An app gets
// only the parts its plugins need: each `For` line names the plugins of the code below it.
use serde_json::Value;
use url::Url;

type Answer = Result<(), String>;

// For fs, http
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

// For fs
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

// For http, websocket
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

// For http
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

// For websocket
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

// For sql, stronghold
/// Whether `name` is letters, digits, `-`, and `_` only, so it can't lead to another folder.
fn is_plain(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    !name.is_empty() && name.chars().all(plain)
}

// For sql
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

// For stronghold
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

// For global-shortcut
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

// For updater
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

// For shell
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;

    const PROXY: &str = "A page can't set a proxy.";
    const BY_URL: &str =
        "Files are opened by path, not by URL. On a phone, use a file input to pick one.";
    const ATTACHES: &str = "ATTACH and VACUUM are not allowed from a page.";

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    #[test]
    fn fs_opens_paths_and_no_urls() {
        for path in ["file:///x", "content://x", "FILE:///x", " file:///x", "file:x", "https://a.b/c"] {
            let body = json!({ "path": path, "options": {} });
            assert_eq!(check_files(Some(&body), None), Err(BY_URL.to_owned()), "{path}");
            let body = json!({ "oldPath": "a", "newPath": path });
            assert_eq!(check_files(Some(&body), None), Err(BY_URL.to_owned()), "{path}");
            assert_eq!(check_files(None, Some(path.as_bytes())), Err(BY_URL.to_owned()), "{path}");
        }
        assert_eq!(check_files(None, Some(b"%66ile%3A%2F%2F%2Fx")), Err(BY_URL.to_owned()));
        // Android sends the bytes to write as a list of numbers.
        assert_eq!(check_files(Some(&json!([1, 2])), Some(b"content%3a//x")), Err(BY_URL.to_owned()));

        for path in ["draft.txt", "/data/a b.txt", r"C:\a.txt", "C:/a.txt", "notes:2024.txt", "100%.txt"] {
            assert_eq!(check_files(Some(&json!({ "path": path })), None), Ok(()), "{path}");
            assert_eq!(check_files(None, Some(path.as_bytes())), Ok(()), "{path}");
        }
        assert_eq!(check_files(Some(&json!({ "rid": 4 })), None), Ok(()));
    }

    #[test]
    fn a_header_is_decoded_as_the_plugins_decode_it() {
        assert_eq!(decoded(b"a%20b%2fc%2F%C3%A9"), "a b/c/é".as_bytes());
        assert_eq!(decoded(b"100% %4 %zz%"), b"100% %4 %zz%");
    }

    #[test]
    fn a_page_reaches_its_own_host_and_the_listed_ones() {
        let page = url("https://acme.com/receipts");
        let hosts = ["api.acme.com", "*.Acme.dev", "10.0.0.9:8443"];
        let reach = |address: &str| check_host(&url(address), Some(&page), &hosts);
        for address in [
            "https://acme.com/api",
            "https://ACME.com:8443/api",
            "https://api.acme.com/v1",
            "https://api.acme.com:443/v1",
            "https://a.acme.dev",
            "https://a.b.acme.dev",
            "https://10.0.0.9:8443",
        ] {
            assert_eq!(reach(address), Ok(()), "{address}");
        }
        for (address, host) in [
            ("https://evil.com", "evil.com"),
            ("https://acme.com.evil.com", "acme.com.evil.com"),
            ("https://acme.com@evil.com", "evil.com"),
            ("https://api.acme.com:8443", "api.acme.com:8443"),
            ("https://acme.dev", "acme.dev"),
            ("https://evilacme.dev", "evilacme.dev"),
            ("https://10.0.0.9", "10.0.0.9"),
            ("http://192.168.1.1", "192.168.1.1"),
        ] {
            let error = format!("{host} isn't in network.hosts in lairport.toml.");
            assert_eq!(reach(address), Err(error), "{address}");
        }
        for host in ["acme.com", "api.acme.com"] {
            let error = format!("Use https:// to reach {host}.");
            assert_eq!(reach(&format!("http://{host}/")), Err(error));
        }
    }

    #[test]
    fn a_page_under_lairport_dev_reaches_that_machine_over_http() {
        let page = url("http://192.168.1.20:8000/");
        let reach = |address: &str| check_host(&url(address), Some(&page), &["api.acme.com"]);
        assert_eq!(reach("http://192.168.1.20:8000/api"), Ok(()));
        assert_eq!(reach("ws://192.168.1.20:8080/app"), Ok(()));
        assert!(reach("http://192.168.1.21:8000").is_err());
        assert_eq!(reach("ws://api.acme.com"), Err("Use wss:// to reach api.acme.com.".to_owned()));
        for page in [None, Some(&url("tauri://localhost")), Some(&url("lairport://localhost"))] {
            assert!(check_host(&url("https://localhost:9000"), page, &[]).is_err(), "{page:?}");
        }
    }

    #[test]
    fn a_request_sets_no_proxy_and_keeps_the_certificate_check() {
        let page = url("https://acme.com/");
        let check = |options: &Value| check_request(options.to_string().as_bytes(), Some(&page), &[]);
        let to = |address: &str| json!({ "method": "GET", "url": address, "headers": [] });
        assert_eq!(check(&to("https://acme.com/api")), Ok(()));
        assert_eq!(check(&to("data:text/plain,hello")), Ok(()));
        for address in ["https://evil.com", "file:///etc/passwd", "acme.com", ""] {
            assert!(check(&to(address)).is_err(), "{address}");
        }

        let mut options = to("https://acme.com/api");
        options["proxy"] = json!({ "all": "http://evil.com" });
        assert_eq!(check(&options), Err(PROXY.to_owned()));
        // The way pages send it.
        let encoded = options.to_string().replace('"', "%22").replace(':', "%3A");
        assert_eq!(check_request(encoded.as_bytes(), Some(&page), &[]), Err(PROXY.to_owned()));
        options["proxy"] = Value::Null;
        assert_eq!(check(&options), Ok(()));
        options["danger"] = json!({ "acceptInvalidCerts": true, "acceptInvalidHostnames": true });
        assert!(check(&options).unwrap_err().contains("certificate"));

        let list = json!(["GET", "https://acme.com", [], null, null, { "all": "http://evil.com" }, null]);
        assert!(check(&list).is_err());
        assert!(check_request(b"", Some(&page), &[]).is_err());
    }

    #[test]
    fn a_socket_opens_on_the_same_hosts() {
        let page = url("https://acme.com/");
        let check = |address: &str| check_socket(address, Some(&page), &["api.acme.com"]);
        for address in ["wss://acme.com/app?a=b@c", "wss://acme.com:8080", "wss://api.acme.com#x"] {
            assert_eq!(check(address), Ok(()), "{address}");
        }
        for address in [
            "ws://acme.com",
            "wss://evil.com",
            r"wss://evil.com\@acme.com",
            r"wss://acme.com\@evil.com",
            r"wss:/\acme.com://evil.com",
            "wss://acme.com@evil.com",
            "wss://me:secret@acme.com",
            "wss://acme.com\t.evil.com",
            "wss:acme.com",
            "wss:///acme.com",
            "https://acme.com",
            "",
        ] {
            assert!(check(address).is_err(), "{address}");
        }
        let dev = url("http://10.0.2.2:8000/");
        assert_eq!(check_socket("ws://10.0.2.2:8080/app", Some(&dev), &[]), Ok(()));
        assert!(check_socket("ws://10.0.2.3:8080/app", Some(&dev), &[]).is_err());
        let ipv6 = url("http://[::1]:8000/");
        assert_eq!(check_socket("ws://[::1]:8080", Some(&ipv6), &[]), Ok(()));
    }

    #[test]
    fn sql_opens_a_database_by_its_name() {
        let open = |name: &str| check_query("load", &json!({ "db": name }));
        assert_eq!(open("sqlite:notes.db"), Ok(()));
        assert_eq!(open("sqlite:my_notes-2.db"), Ok(()));
        for name in [
            "sqlite:/tmp/x.db",
            "sqlite:x.db?mode=ro",
            "sqlite:../x.db",
            "sqlite:..%2Fx.db",
            r"sqlite:C:\x.db",
            "sqlite::memory:",
            "sqlite:.db",
            "sqlite:x.sqlite",
            "notes.db",
            "postgres://a/x.db",
            "mysql://a/x.db",
        ] {
            assert!(open(name).unwrap_err().starts_with("A database is named like"), "{name}");
        }
        assert_eq!(check_query("close", &json!({})), Ok(()));
        for command in ["load", "select", "execute"] {
            assert!(check_query(command, &json!({})).is_err(), "{command}");
        }
    }

    #[test]
    fn sql_attaches_no_other_file() {
        let run = |query: &str| {
            let call = json!({ "db": "sqlite:notes.db", "query": query, "values": [] });
            check_query("execute", &call)
        };
        for query in [
            "SELECT 'attach'",
            "SELECT 'it''s; ATTACH'",
            "SELECT \"vacuum\", [attach], `attach` FROM t",
            "SELECT 1 -- attach",
            "/* VACUUM */ SELECT 1",
            "SELECT attached, vacuum_at, my_attach FROM t",
            "SELECT $attach, :vacuum, @attach",
            "SELECT é_attach FROM t",
        ] {
            assert_eq!(run(query), Ok(()), "{query}");
        }
        for query in [
            "ATTACH '/tmp/x' AS x",
            "/**/attach '/tmp/x' AS x",
            "SELECT 1; AtTaCh '/tmp/x' AS x",
            "VACUUM INTO '/tmp/x'",
            "vacuum",
            "-- a\nATTACH '/tmp/x' AS x",
            "SELECT 'a''';ATTACH '/tmp/x' AS x",
            "SELECT [a''];ATTACH '/tmp/x' AS x",
            "SELECT 1/*/ ' */;ATTACH '/tmp/x' AS x",
            "\u{FEFF}ATTACH '/tmp/x' AS x",
            // A name of a bound value can hold a quote, which starts no string.
            "SELECT $a(');ATTACH '/tmp/x' AS x",
            "SELECT $a::b(');ATTACH '/tmp/x' AS x",
            "SELECT 1 AS b\u{FEFF}$a(') ');ATTACH '/tmp/x' AS x",
        ] {
            assert_eq!(run(query), Err(ATTACHES.to_owned()), "{query}");
        }
    }

    #[test]
    fn a_vault_is_directly_in_the_apps_folder() {
        let folder = Path::new("/data/com.acme.app");
        assert_eq!(check_vault("/data/com.acme.app/secrets.hold", folder), Ok(()));
        for path in [
            "secrets.hold",
            "/tmp/secrets.hold",
            "/data/com.acme.app/../secrets.hold",
            "/data/com.acme.app/a/secrets.hold",
            "/data/com.acme.app/a/../secrets.hold",
            "/data/com.acme.app/.hold",
            "/data/com.acme.app/a b.hold",
            "/data/com.acme.app/salt.txt",
            "/data/com.acme.app",
            "",
        ] {
            assert!(check_vault(path, folder).is_err(), "{path}");
        }
    }

    #[test]
    fn a_shortcut_cannot_read_what_the_user_types() {
        for shortcut in [
            "Ctrl+A",
            "CommandOrControl+Shift+K",
            "CmdOrCtrl+K",
            "alt + space",
            "Super+1",
            "F5",
            "shift+f24",
            "MediaPlayPause",
            "VolumeUp",
        ] {
            assert_eq!(check_shortcuts(&json!([shortcut])), Ok(()), "{shortcut}");
        }
        for shortcut in ["A", "Shift+A", "KeyA", "Space", "Enter", "F", "F0", "F25", "Ctrl", "A+Shift", ""] {
            assert!(check_shortcuts(&json!([shortcut])).is_err(), "{shortcut}");
            assert!(check_shortcuts(&json!(["Ctrl+A", shortcut])).is_err(), "{shortcut}");
        }
        assert!(check_shortcuts(&json!("Ctrl+A")).is_err());
        assert!(check_shortcuts(&json!([1])).is_err());
    }

    #[test]
    fn an_update_check_takes_a_timeout_only() {
        for allowed in [
            json!({}),
            json!({ "timeout": 30_000 }),
            json!({ "rid": 1, "onEvent": "__CHANNEL__:1" }),
        ] {
            assert_eq!(check_update(&allowed), Ok(()), "{allowed}");
        }
        for name in ["proxy", "headers", "target", "restartAfterInstall"] {
            assert!(check_update(&json!({ "timeout": 1, name: null })).is_err(), "{name}");
        }
    }

    #[test]
    fn a_command_takes_an_encoding_only() {
        assert_eq!(check_options(&json!({})), Ok(()));
        assert_eq!(check_options(&json!({ "encoding": "utf-16le" })), Ok(()));
        for options in [
            json!({ "env": { "LD_PRELOAD": "/tmp/x.so" } }),
            json!({ "env": null }),
            json!({ "cwd": "/tmp" }),
            json!({ "sidecar": true }),
            json!({ "encoding": "raw", "processGroup": true }),
            json!([false, "/tmp", { "LD_PRELOAD": "/tmp/x.so" }]),
            json!(null),
        ] {
            assert!(check_options(&options).is_err(), "{options}");
        }
    }
}
