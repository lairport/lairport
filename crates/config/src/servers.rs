// The servers that open together with one the user picks on the connect page, for `open_server` in
// the app's `src/plugins.rs`.
use url::Url;

/// The addresses that get native access when the user opens `url`: its own, its `https` form, and
/// the same two with or without `www.`, since `acme.com` often redirects to `www.acme.com`.
fn opened_with(url: &Url) -> Result<Vec<Url>, String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("{url} isn't an http or https address."));
    }
    let host = url.host_str().unwrap_or_default();
    // Tauri reads other characters, such as `*`, as a pattern that more than one host matches.
    let plain = |c: char| c.is_ascii_alphanumeric() || "-._[:]".contains(c);
    if host.is_empty() || !host.chars().all(plain) {
        let hint = "Use one such as acme.com.";
        return Err(format!("{host} isn't the name of one server. {hint}"));
    }
    let mut hosts = vec![host.to_owned()];
    if let Some(domain) = url.domain().filter(|domain| domain.contains('.')) {
        hosts.push(match domain.strip_prefix("www.") {
            Some(bare) => bare.to_owned(),
            None => format!("www.{domain}"),
        });
    }
    let mut servers = Vec::new();
    for host in &hosts {
        for scheme in [url.scheme(), "https"] {
            let mut server = url.clone();
            let changed = server.set_host(Some(host)).is_ok();
            if changed && server.set_scheme(scheme).is_ok() && !servers.contains(&server) {
                servers.push(server);
            }
        }
    }
    Ok(servers)
}

/// The pattern for every page of `server`.
fn pages_of(server: &Url) -> String {
    let port = server.port().map(|port| format!(":{port}"));
    format!("{}{}/*", without_port(server), port.unwrap_or_default())
}

/// The pattern for `server` on any port, as the `http` plugin takes it.
fn any_port_of(server: &Url) -> String {
    format!("{}:*", without_port(server))
}

/// The colons of an IPv6 address are escaped, because a pattern reads `:a1` as a name.
fn without_port(server: &Url) -> String {
    let host = server.host_str().unwrap_or_default().replace(':', "\\:");
    format!("{}://{host}", server.scheme())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(url: &str) -> Vec<String> {
        opened_with(&Url::parse(url).unwrap()).unwrap().iter().map(pages_of).collect()
    }

    #[test]
    fn a_server_opens_with_its_https_form_and_www() {
        assert_eq!(opened("https://acme.com/login?next=/a"), ["https://acme.com/*", "https://www.acme.com/*"]);
        assert_eq!(opened("https://www.acme.com"), ["https://www.acme.com/*", "https://acme.com/*"]);
        assert_eq!(
            opened("http://acme.test:8000/"),
            [
                "http://acme.test:8000/*",
                "https://acme.test:8000/*",
                "http://www.acme.test:8000/*",
                "https://www.acme.test:8000/*"
            ]
        );
    }

    #[test]
    fn a_server_on_this_network_has_no_www() {
        assert_eq!(opened("http://192.168.1.20:8000"), ["http://192.168.1.20:8000/*", "https://192.168.1.20:8000/*"]);
        assert_eq!(opened("http://localhost:8000"), ["http://localhost:8000/*", "https://localhost:8000/*"]);
        assert_eq!(opened("https://[fe80::a1]"), [r"https://[fe80\:\:a1]/*"]);
        assert_eq!(any_port_of(&Url::parse("http://192.168.1.20:8000/a").unwrap()), "http://192.168.1.20:*");
    }

    #[test]
    fn only_one_web_server_opens() {
        for refused in [
            "file:///etc/passwd",
            "tauri://localhost",
            "https://*/",
            "https://*.acme.com",
            "https://(.+)/",
            "https://{a}.com",
        ] {
            let url = Url::parse(refused).unwrap();
            assert!(opened_with(&url).is_err(), "{refused}");
        }
    }
}
