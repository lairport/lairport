//! `lairport login` and `lairport logout`: the Lairport Cloud account that cloud builds and paid
//! plugins use on this machine. Login gets an API token through a code you approve in the dashboard, and
//! saves it with the API URL in ~/.lairport/cloud.json, where Cargo's registry token comes from.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use miette::{IntoDiagnostic, Result, miette};
use serde_json::{Value, json};
use ureq::Agent;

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
    let agent: Agent = Agent::config_builder().http_status_as_error(false).build().into();
    let post = |path: &str, body: Value| -> Result<(bool, Value)> {
        let mut response = agent.post(format!("{url}{path}")).send_json(body).map_err(|error| {
            miette!(
                code = "login::unreachable",
                help = "check your connection, or LAIRPORT_CLOUD_URL if you set it",
                "couldn't reach {url}: {error}"
            )
        })?;
        Ok((response.status().is_success(), response.body_mut().read_json().unwrap_or(Value::Null)))
    };

    let (ok, device) = post("/v1/auth/device", json!({ "client_name": format!("lairport on {}", host()) }))?;
    if !ok {
        return Err(miette!(
            code = "login::refused",
            "{url} didn't start a sign-in: {}",
            device["message"].as_str().unwrap_or("it gave no reason")
        ));
    }
    let code = device["device_code"].as_str().unwrap_or_default();
    ui::info(format!(
        "Open {} and enter the code {}.",
        ui::cyan(device["verification_uri"].as_str().unwrap_or_default()),
        ui::cyan(device["user_code"].as_str().unwrap_or_default())
    ));
    if let Some(complete) = device["verification_uri_complete"].as_str() {
        ui::info(format!("Or open {} to have the code filled in.", ui::cyan(complete)));
    }
    ui::step("Waiting for you to approve it...");

    let interval = Duration::from_secs(device["interval"].as_u64().unwrap_or(5));
    let expires = Instant::now() + Duration::from_secs(device["expires_in"].as_u64().unwrap_or(900));
    loop {
        std::thread::sleep(interval);
        let (ok, answer) = post("/v1/auth/device/token", json!({ "device_code": code }))?;
        if ok {
            let token = answer["token"].as_str().unwrap_or_default();
            save(&file, &json!({ "url": url, "token": token }))?;
            ui::success(format!(
                "Signed in to {}. Cloud builds and paid plugins use this account on this machine.",
                answer["account"].as_str().unwrap_or("your cloud account")
            ));
            return Ok(0);
        }
        match answer["error"].as_str() {
            Some("authorization_pending" | "slow_down") if Instant::now() < expires => {}
            Some("access_denied") => {
                return Err(miette!(
                    code = "login::denied",
                    help = "run `lairport login` again and approve the code",
                    "the sign-in was denied in the dashboard"
                ));
            }
            _ => {
                return Err(miette!(
                    code = "login::expired",
                    help = "run `lairport login` again",
                    "the sign-in code expired before it was approved"
                ));
            }
        }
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
            if let Some(token) = saved["token"].as_str().filter(|token| !token.is_empty()) {
                revoke(&saved, token);
            }
            std::fs::remove_file(file).into_diagnostic()?;
            ui::success("Signed out. This machine no longer starts cloud builds or downloads paid plugins.");
        }
        None => ui::info("You are not signed in on this machine."),
    }
    if std::env::var("LAIRPORT_CLOUD_TOKEN").is_ok_and(|token| !token.is_empty()) {
        ui::warn("LAIRPORT_CLOUD_TOKEN is still set, so Cargo keeps using it. Unset it to sign out fully.");
    }
    Ok(0)
}

/// Revokes `token` in the cloud, so a copy of cloud.json stops working too. Signing out still
/// goes ahead when the cloud can't be reached, with a warning that the token stays valid.
fn revoke(saved: &Value, token: &str) {
    let agent: Agent = Agent::config_builder().http_status_as_error(false).build().into();
    let revoked = api_url(saved).ok().and_then(|url| {
        let response =
            agent.delete(format!("{url}/v1/tokens/current")).header("Authorization", &format!("Bearer {token}")).call();
        // 401: the token was already revoked, or has expired.
        response.ok().map(|response| response.status().is_success() || response.status() == 401)
    });
    if revoked != Some(true) {
        ui::warn(
            "Couldn't revoke the token in Lairport Cloud, so it stays valid until you revoke it in the dashboard.",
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

/// Whether `url` names this machine: localhost, a `.localhost` name, or a loopback address.
fn on_this_machine(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    }
    .to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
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
        std::fs::create_dir_all(parent).into_diagnostic()?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).into_diagnostic()?;
    // The mode above applies only to a new file; an older one may be readable by others.
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).into_diagnostic()?;
    file.write_all(serde_json::to_string_pretty(settings).into_diagnostic()?.as_bytes()).into_diagnostic()
}
