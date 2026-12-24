//! `lairport login` and `lairport logout`: the Lairport Cloud account that cloud builds and paid
//! plugins use on this machine. Login gets an API token through a code you approve in the dashboard, and
//! saves it in ~/.lairport/cloud.json with the API URL and Cargo's token, which only downloads paid
//! plugins.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use miette::{Result, miette};
use serde_json::{Value, json};

use crate::project::{cannot_remove, cannot_write, on_this_machine};
use crate::ui;

/// The dashboard and API, unless LAIRPORT_CLOUD_URL names another.
const DEFAULT_URL: &str = "https://app.lairport.app";

/// Where the sign-in is saved.
pub fn settings_file() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".lairport/cloud.json"))
}

pub fn login() -> Result<u8> {
    let file = settings_file()
        .ok_or_else(|| miette!(code = "login::no_home", "this machine has no home folder to save the sign-in in"))?;
    let saved: Value =
        std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    let url = api_url(&saved)?;
    let agent = crate::http::agent();
    let post = |path: &str, body: Value| -> Result<(u16, Value), ureq::Error> {
        let mut response = agent.post(format!("{url}{path}")).send_json(body)?;
        let text = response.body_mut().read_to_string()?;
        Ok((response.status().as_u16(), serde_json::from_str(&text).unwrap_or(Value::Null)))
    };
    let refused = |what: &str, answer: &Value| {
        miette!(
            code = "login::refused",
            help = "run `lairport login` again",
            "{url} {what}: {}",
            answer["message"].as_str().unwrap_or("it gave no reason").trim_end_matches('.')
        )
    };

    let (status, device) = post("/v1/auth/device", json!({ "client_name": format!("lairport on {}", host()) }))
        .map_err(|error| {
            miette!(
                code = "login::unreachable",
                help = "check your connection, or LAIRPORT_CLOUD_URL if you set it",
                "couldn't reach {url}: {error}"
            )
        })?;
    let code = match device["device_code"].as_str() {
        Some(code) if matches!(status, 200..=299) => code,
        _ => return Err(refused("didn't start a sign-in", &device)),
    };
    ui::info(format!(
        "Open {} and enter the code {}.",
        ui::cyan(device["verification_uri"].as_str().unwrap_or_default()),
        ui::cyan(device["user_code"].as_str().unwrap_or_default())
    ));
    if let Some(complete) = device["verification_uri_complete"].as_str() {
        ui::info(format!("Or open {} to have the code filled in.", ui::cyan(complete)));
    }
    ui::step("Waiting for you to approve it...");

    let mut interval = Duration::from_secs(device["interval"].as_u64().unwrap_or(5));
    let expires = Instant::now() + Duration::from_secs(device["expires_in"].as_u64().unwrap_or(900));
    let expired = |help: &str| {
        miette!(code = "login::expired", help = help.to_owned(), "the sign-in code expired before it was approved")
    };
    let mut warned = false;
    // Whether the last answer never arrived. The cloud gives the token out once, so it may be gone.
    let mut lost = false;
    loop {
        std::thread::sleep(interval);
        if Instant::now() >= expires {
            return Err(expired("run `lairport login` again"));
        }
        let (status, answer) = match post("/v1/auth/device/token", json!({ "device_code": code })) {
            Ok((status, answer)) if !crate::cloud::transient(status) => (status, answer),
            failed => {
                if !warned {
                    let reason =
                        failed.map_or_else(|error| error.to_string(), |(status, _)| format!("it answered {status}"));
                    ui::warn(format!("Couldn't reach {url} ({reason}). Still waiting for you to approve the code..."));
                }
                warned = true;
                lost = true;
                continue;
            }
        };
        if matches!(status, 200..=299) {
            let token = answer["token"].as_str().filter(|token| !token.is_empty()).ok_or_else(|| {
                miette!(
                    code = "login::no_token",
                    help = "run `lairport login` again",
                    "Lairport Cloud sent no token, so nothing was saved"
                )
            })?;
            let mut settings = json!({ "url": url, "token": token });
            // A cloud from before this token existed sends none, and Cargo then gets `token`.
            if let Some(registry_token) = answer["registry_token"].as_str().filter(|token| !token.is_empty()) {
                settings["registry_token"] = registry_token.into();
            }
            save(&file, &settings)?;
            revoke(&saved);
            ui::success(format!(
                "Signed in to {}. Cloud builds and paid plugins use this account on this machine.",
                answer["account"].as_str().unwrap_or("your cloud account")
            ));
            return Ok(0);
        }
        match answer["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += Duration::from_secs(5),
            Some("access_denied") => {
                return Err(miette!(
                    code = "login::denied",
                    help = "run `lairport login` again and approve the code",
                    "the sign-in was denied in the dashboard"
                ));
            }
            Some("expired_token") if lost => {
                return Err(expired(
                    "the connection dropped, so your approval may have been used without reaching this machine; run `lairport login` again",
                ));
            }
            Some("expired_token") => return Err(expired("run `lairport login` again")),
            _ => return Err(refused("refused the sign-in", &answer)),
        }
        lost = false;
    }
}

pub fn logout() -> Result<u8> {
    let file = settings_file();
    match file.as_deref().filter(|file| file.exists()) {
        Some(file) => {
            let saved: Value = std::fs::read_to_string(file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or(Value::Null);
            revoke(&saved);
            std::fs::remove_file(file).map_err(cannot_remove(file))?;
            ui::success("Signed out. This machine no longer starts cloud builds or downloads paid plugins.");
        }
        None => ui::info("You are not signed in on this machine."),
    }
    if std::env::var("LAIRPORT_CLOUD_TOKEN").is_ok_and(|token| !token.is_empty()) {
        ui::warn("LAIRPORT_CLOUD_TOKEN is still set, so Cargo keeps using it. Unset it to sign out fully.");
    }
    Ok(0)
}

/// Revokes the tokens of the sign-in `saved` in the cloud that gave them out, so a copy of
/// cloud.json stops working too. Without an answer from the cloud it only warns that they stay valid.
fn revoke(saved: &Value) {
    let mut tokens: Vec<&str> = ["token", "registry_token"]
        .iter()
        .filter_map(|key| saved[*key].as_str())
        .filter(|token| !token.is_empty())
        .collect();
    tokens.dedup();
    let agent = crate::http::agent();
    // Not LAIRPORT_CLOUD_URL: another cloud must not see these tokens.
    let url = saved["url"].as_str().map_or_else(|| api_url(saved), |url| checked(url.to_owned()));
    let revoked = |token: &str| {
        let Ok(url) = &url else { return false };
        let response =
            agent.delete(format!("{url}/v1/tokens/current")).header("Authorization", &format!("Bearer {token}")).call();
        // 401: the token was already revoked, or has expired.
        response.is_ok_and(|response| response.status().is_success() || response.status() == 401)
    };
    let left = tokens.into_iter().filter(|token| !revoked(token)).count();
    if left > 0 {
        ui::warn(
            "Couldn't revoke the saved sign-in in Lairport Cloud, so it stays valid until you revoke it in the dashboard.",
        );
    }
}

/// The API URL: LAIRPORT_CLOUD_URL, then the one saved at the last sign-in, then the default.
pub(crate) fn api_url(saved: &Value) -> Result<String> {
    let url = std::env::var("LAIRPORT_CLOUD_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .or_else(|| saved["url"].as_str().map(str::to_owned))
        .unwrap_or_else(|| DEFAULT_URL.to_owned());
    checked(url)
}

/// `url` without a slash at its end, when a token may be sent to it.
fn checked(url: String) -> Result<String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(miette!(
            code = "login::invalid_url",
            help = format!("set LAIRPORT_CLOUD_URL to a full URL, such as {DEFAULT_URL}, or unset it"),
            "LAIRPORT_CLOUD_URL is `{url}`, which isn't a URL"
        ));
    }
    // The token travels with every request, so plain HTTP is only for a cloud on this machine.
    if url.starts_with("http://") && !on_this_machine(&url) {
        return Err(miette!(
            code = "login::insecure_url",
            help = format!("use an https URL, such as {DEFAULT_URL}; plain http is only for localhost"),
            "the cloud URL `{url}` uses plain http, which would send your token unencrypted"
        ));
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// This machine's name, so the dashboard can tell sign-ins apart.
fn host() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this machine".to_owned())
}

/// Writes the sign-in so only this user can read it, since it holds a token.
fn save(path: &Path, settings: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(cannot_write(parent))?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(cannot_write(path))?;
    // The mode above applies only to a new file; an older one may be readable by others.
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(cannot_write(path))?;
    file.write_all(format!("{settings:#}").as_bytes()).map_err(cannot_write(path))
}
