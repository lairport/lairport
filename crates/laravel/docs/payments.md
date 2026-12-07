# Taking Payments

## Introduction

Your app already has a server, so it can take payments the way your website does. This guide sells a one-time "Pro" upgrade with [Stripe Checkout](https://docs.stripe.com/payments/checkout): your page opens Stripe's checkout in the in-app browser, your user pays, and Stripe's webhook tells your server to unlock Pro. Apple Pay and Google Pay appear on Stripe's page by themselves, and no card details ever touch your app.

> **Caution**
>
> Apple and Google decide when an app may sell through the web. Physical goods and services, such as a delivery or a booking, may use Stripe anywhere. Digital goods, such as a subscription or a feature unlock, may link to web checkout in US apps on both stores, and in the EU through each store's link program, which charges its own fee. Elsewhere, both stores still require their own in-app purchases for digital goods. These rules changed several times in 2026, so read Apple's [App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/#payments) and Google's [Payments policy](https://support.google.com/googleplay/android-developer/answer/9858738) before you ship.

## Configuring Stripe

First, add your Stripe keys and the price of the upgrade to your `.env` file. The webhook's signing secret comes from the Stripe Dashboard, or from `stripe listen` while you work locally:

```ini title=".env"
STRIPE_SECRET=sk_test_...
STRIPE_WEBHOOK_SECRET=whsec_...
STRIPE_PRICE=price_...
```

Then give them a configuration section of their own:

```rust title="src/config/services.rs"
use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Stripe {
    #[env("STRIPE_SECRET")]
    pub secret: String,
    #[env("STRIPE_WEBHOOK_SECRET")]
    pub webhook_secret: String,
    #[env("STRIPE_PRICE")]
    pub price: String,
}
```

The examples below record the upgrade in a nullable `pro_at` timestamp on your `users` table. Add it with a migration, and add `pub pro_at: Option<Timestamp>` to your `User` model:

```rust title="database/migrations/2026_12_07_120000_add_pro_at_to_users_table.rs"
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.timestamp("pro_at").nullable();
        })
        .await
}
```

The webhook checks Stripe's signature with HMAC-SHA256, so add these crates to your server:

```shell
cargo add hmac@0.12 sha2@0.10 hex@0.4
```

## Opening Checkout

The in-app browser is the phone's own browser, so it doesn't share your app's session. Instead, your page hands it a signed URL that names the user and expires after 30 minutes. That route asks Stripe for a Checkout Session and sends the browser to it:

```rust title="src/http/handlers/checkout.rs"
use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::http::client;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::url;
use serde::Deserialize;

use crate::config::services::Stripe;
use crate::models::User;

#[derive(Deserialize)]
struct CheckoutSession {
    url: String,
}

/// The page that offers Pro, with a signed link to checkout for this user.
pub async fn pro(user: Authenticated<User>) -> laravel::Result<Page> {
    let checkout_url = url::temporary_signed_route(show, 30.minutes(), user.id)?;

    Ok(inertia::render("Pro", props! { checkout_url => checkout_url, pro => user.pro_at.is_some() }))
}

/// Starts Stripe Checkout for the user the signed link names.
pub async fn show(user: User, stripe: Section<Stripe>) -> laravel::Result<Redirect> {
    let user_id = user.id.to_string();
    let success_url = url::to("/checkout/done");
    let cancel_url = url::to("/pro");

    let session: CheckoutSession = client::post("https://api.stripe.com/v1/checkout/sessions")
        .token(&stripe.secret)
        .form([
            ("mode", "payment"),
            ("line_items[0][price]", stripe.price.as_str()),
            ("line_items[0][quantity]", "1"),
            ("client_reference_id", user_id.as_str()),
            ("customer_email", user.email.as_str()),
            ("success_url", success_url.as_str()),
            ("cancel_url", cancel_url.as_str()),
        ])
        .ensure_successful()
        .await?
        .json()?;

    Ok(Redirect::to(session.url).status(303))
}

/// Where Stripe sends your user after paying. It needs no login.
pub async fn done() -> Page {
    inertia::render("Checkout/Done", props! {})
}
```

Next, register the routes. The checkout route checks its signature with `ValidateSignature`, so a changed user ID gets a `403`:

```rust title="src/routes/web.rs"
use laravel::http::middleware::{PreventRequestForgery, ValidateSignature};

route.get("/checkout/{user}", checkout::show).middleware(ValidateSignature);
route.get("/checkout/done", checkout::done);
route
    .post("/webhooks/stripe", webhooks::stripe)
    .without_middleware::<PreventRequestForgery>();

route.middleware(Authenticate).group(|route| {
    route.get("/pro", checkout::pro);
});
```

Your page opens the link with `native.browser.open`, which resolves once your user closes the browser. Reload the page then, so it shows Pro as soon as the webhook has arrived:

```tsx title="resources/js/pages/Pro.tsx"
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

export default function Pro({ checkout_url, pro }: { checkout_url: string; pro: boolean }) {
    if (pro) {
        return <p>Thanks! Pro is unlocked.</p>;
    }

    async function upgrade() {
        await native.browser.open(checkout_url);
        router.reload({ only: ['pro'] });
    }

    return (
        <button type="button" onClick={upgrade}>
            Upgrade to Pro
        </button>
    );
}
```

In a browser, `native.browser.open` opens checkout in a new tab, so the same page works on your website.

## Unlocking Pro From the Webhook

Never unlock anything from the success page: anyone can open it. Stripe's webhook is the only place that knows a payment went through. It carries a `Stripe-Signature` header, an HMAC of the timestamp and the body made with your webhook's signing secret, so check it before you trust the event:

```rust title="src/http/handlers/webhooks.rs"
use hmac::{Hmac, Mac};
use laravel::config::Section;
use laravel::http::NoContent;
use laravel::prelude::*;
use serde::Deserialize;
use sha2::Sha256;

use crate::config::services::Stripe;
use crate::models::User;

#[derive(Deserialize)]
struct Event {
    r#type: String,
    data: EventData,
}

#[derive(Deserialize)]
struct EventData {
    object: serde_json::Value,
}

pub async fn stripe(stripe: Section<Stripe>, request: Request) -> laravel::Result<NoContent> {
    let payload = request.content().or_abort(400)?;
    let signature = request.header("stripe-signature").or_abort(400)?;
    laravel::abort_unless(signed_by_stripe(&payload, signature, &stripe.webhook_secret), 400)?;

    let event: Event = serde_json::from_slice(&payload).ok().or_abort(400)?;
    let session = &event.data.object;
    if event.r#type == "checkout.session.completed" && session["payment_status"] == "paid" {
        let user_id: u64 = session["client_reference_id"].as_str().and_then(|id| id.parse().ok()).or_abort(400)?;
        User::query()
            .filter(User::id.eq(user_id))
            .filter(User::pro_at.is_null())
            .update()
            .pro_at(laravel::now())
            .await?;
    }

    Ok(NoContent)
}

/// Checks the signature, and refuses events more than five minutes old.
fn signed_by_stripe(payload: &[u8], header: &str, secret: &str) -> bool {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.split_once('=') {
            Some(("t", value)) => timestamp = value.parse::<i64>().ok(),
            Some(("v1", value)) => signatures.push(value),
            _ => {}
        }
    }
    let Some(timestamp) = timestamp else { return false };
    if (laravel::now().timestamp().as_second() - timestamp).abs() > 300 {
        return false;
    }

    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(payload);
    signatures
        .iter()
        .any(|signature| hex::decode(signature).is_ok_and(|bytes| mac.clone().verify_slice(&bytes).is_ok()))
}
```

Stripe may send the same event more than once. Because the update only touches a user whose `pro_at` is still empty, a repeat changes nothing.

## Testing Payments

While you work locally, the [Stripe CLI](https://docs.stripe.com/stripe-cli) forwards your sandbox's webhooks to your server and prints the signing secret to put in `STRIPE_WEBHOOK_SECRET`:

```shell
stripe listen --forward-to localhost:8000/webhooks/stripe
```

In your tests, fake Stripe's API with Laravel's HTTP client fake, and sign the webhook body yourself with the test secret. Then assert that a wrong secret or an old timestamp gets a `400` and leaves `pro_at` empty, so a broken check fails your suite.

## Next Steps

Read the [In-App Browser](/in-app-browser/) guide for how `native.browser.open` behaves on each platform, and the [Laravel Server](/laravel-server/) guide for the rest of what your server does for the app. The [Status](/status/) page says when Lairport's own in-app purchases plugin arrives.
