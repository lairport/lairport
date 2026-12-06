//! `lairport auth status`: who is signed in to Lairport Cloud on this machine, and whether their
//! plan includes the paid plugins. It never prompts, so an agent can check before it installs one.

use miette::{Result, miette};
use serde_json::{Value, json};
use ureq::Agent;

use crate::commands::login;
use crate::ui;

pub fn status() -> Result<u8> {
    let saved: Value = login::settings_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let url = login::api_url(&saved)?;
    let from_env = std::env::var("LAIRPORT_CLOUD_TOKEN").is_ok_and(|token| !token.is_empty());
    let source = if from_env { "LAIRPORT_CLOUD_TOKEN" } else { "~/.lairport/cloud.json" };
    ui::data("url", &url);

    let Some(token) = crate::paid::token() else {
        ui::data("signed_in", false);
        ui::warn(
            "You are not signed in to Lairport Cloud on this machine. Run `lairport login`, or set LAIRPORT_CLOUD_TOKEN to a token from the dashboard.",
        );
        return Ok(1);
    };
    ui::data("token_from", source);

    let agent: Agent = Agent::config_builder().http_status_as_error(false).build().into();
    let mut response =
        agent.get(format!("{url}/v1/me")).header("Authorization", &format!("Bearer {token}")).call().map_err(
            |error| {
                miette!(
                    code = "auth::unreachable",
                    help = "check your connection, or LAIRPORT_CLOUD_URL if you set it",
                    "couldn't reach {url}: {error}"
                )
            },
        )?;
    if response.status() == 401 {
        ui::data("signed_in", false);
        ui::warn(format!(
            "The token in {source} is no longer valid: it was revoked or has expired. Run `lairport login` to sign in again."
        ));
        return Ok(1);
    }
    if !response.status().is_success() {
        return Err(miette!(
            code = "auth::refused",
            help = "try again in a minute",
            "{url} answered {} when asked who is signed in",
            response.status()
        ));
    }
    let me: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    let plan = me["account"]["plan"].as_str().unwrap_or("free").to_owned();
    let paid_plugins = plan != "free";
    let who = me["user"]["login"].as_str().or(me["account"]["name"].as_str()).unwrap_or("an API token").to_owned();
    ui::data("signed_in", true);
    ui::data(
        "account",
        json!({ "login": me["user"]["login"], "name": me["account"]["name"], "plan": plan, "plan_until": me["account"]["plan_until"] }),
    );
    ui::data("paid_plugins", paid_plugins);
    ui::data("balance", &me["balance"]);

    let host = url.trim_start_matches("https://").trim_start_matches("http://");
    ui::success(format!("Signed in to {host} as {who}, on the {} plan, with the token from {source}.", title(&plan)));
    if paid_plugins {
        ui::info("Your plan includes the paid plugins, so Cargo can download them on this machine.");
    } else {
        ui::warn(format!(
            "Paid plugins come with the Starter and Pro plans. Upgrade in the dashboard at {url} before you install one."
        ));
    }
    Ok(0)
}

/// `pro` as `Pro`.
fn title(plan: &str) -> String {
    let mut chars = plan.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}
