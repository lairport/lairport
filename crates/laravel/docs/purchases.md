# Purchases

## Introduction

When people buy something digital in your app, such as a premium feature or a subscription, Apple and Google want the sale to go through their stores. Lairport has no key for this yet. This recipe sells a one-time unlock, Acme Pro, with a community plugin and a check on your server:

| | |
| --- | --- |
| Crate | [`tauri-plugin-iap`](https://crates.io/crates/tauri-plugin-iap), under the MIT license |
| Maintainer | [Choochmeque](https://github.com/Choochmeque/tauri-plugin-iap) |
| Version | `0.9.1`, the latest stable release on December 24, 2026 |
| Uses | StoreKit 2 on iOS 15 and later, and Google Play Billing 8.3 |

> **Caution**
>
> Lairport has not tested this on a store account. We compiled the Android app and the server code, and ran the server code against made-up answers from the stores. Read [Known Faults](#known-faults) first, then buy, restore, and refund a product with your own test accounts.

## When You Need In-App Purchase

Apple's [guideline 3.1.1](https://developer.apple.com/app-store/review/guidelines/#in-app-purchase) asks for in-app purchase whenever people unlock features or content inside your app: subscriptions, credits, premium content, or the full version. Physical goods, and services used outside the app, must be paid another way, such as with a card. [Selling in Your App](/app-store-readiness/#selling-in-your-app) covers the exceptions, the rules for the United States, and Google Play's policy.

People who already bought Acme Pro on your website may use it in the app. Apple asks only that they can buy it in the app as well.

## Setting Up the Stores

First, create the product in both stores, with the same ID. This guide uses `com.acme.receipts.pro`:

- In App Store Connect, add a non-consumable in-app purchase to your app. Your account also needs a signed agreement for paid apps.
- In the Play Console, add a one-time product to your app. Google offers products only to an app it knows, so upload a build to a test track first.

Your server needs a key from each store to look up a purchase. In App Store Connect, open Users and Access, then Integrations, and create an In-App Purchase key. For Google, turn on the Google Play Android Developer API in a Google Cloud project, and create a service account with a JSON key. Then invite the service account in the Play Console, and let it view financial data and manage orders.

Put the keys in your server's `.env` file. The quotes let a value span several lines:

```ini title=".env"
APP_STORE_ISSUER_ID=57246542-96fe-1a63-e053-0824d011072a
APP_STORE_KEY_ID=2X9R4HXF34
APP_STORE_KEY="-----BEGIN PRIVATE KEY-----
...
-----END PRIVATE KEY-----"
PLAY_CREDENTIALS='{"client_email": "...", "private_key": "..."}'
```

## Adding the Plugin

Add the plugin to `lairport.toml`, with only the commands that your page calls:

```toml title="lairport.toml"
[plugins.custom.iap]
version = "=0.9.1"
permissions = ["iap:allow-get-products", "iap:allow-purchase", "iap:allow-restore-purchases"]
```

Then sync your app, and make a new build:

```sh
lairport sync
```

The plugin brings Android's billing permission itself, and in-app purchase needs no entitlement on iOS. [Using a Community Plugin](/custom-plugins/#using-a-community-plugin) explains the table and the pinned version.

## Checking a Purchase on Your Server

Your page tells your server about a purchase, and so can anyone else. So the server takes only the purchase's ID, and asks the store for the rest. It gives the user the product when the store says three things: the purchase is paid, it's for your app, and it was made for this user.

The last one works because your page passes an ID for the user to the store, which keeps it with the purchase. Without it, one real purchase would unlock Acme Pro for everyone who sends its ID.

Add these crates to your server's `Cargo.toml`. They sign the requests to the stores and make the user's ID:

```toml title="Cargo.toml"
[dependencies]
jsonwebtoken = { version = "12", default-features = false, features = ["rust_crypto", "use_pem"] }
uuid = { version = "1", features = ["v5"] }
```

### Saving Purchases

Create a table for the purchases. The store's ID is unique, so a purchase counts once:

```rust title="database/migrations/2026_12_24_000001_create_purchases_table.rs"
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchases", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("store");
            table.string("product_id");
            table.string("transaction_id").unique();
            table.timestamps();
        })
        .await
}
```

```rust title="src/models/purchase.rs"
use laravel::model::model;
use laravel::time::Timestamp;

/// Something a user bought in the App Store or on Google Play.
#[model]
pub struct Purchase {
    pub id: i64,
    pub user_id: i64,
    pub store: String,
    pub product_id: String,
    pub transaction_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

Export the model from `src/models/mod.rs`, and run `laravel migrate`.

### Asking the Stores

Read the keys in a config section:

```rust title="src/config/services.rs"
use laravel::config::Section;

/// The keys that look up a purchase at Apple and Google.
#[derive(Clone, Section)]
pub struct Stores {
    #[env("APP_STORE_ISSUER_ID", default = "")]
    pub app_store_issuer_id: String,
    #[env("APP_STORE_KEY_ID", default = "")]
    pub app_store_key_id: String,
    #[env("APP_STORE_KEY", default = "")]
    pub app_store_key: String,
    #[env("PLAY_CREDENTIALS", default = "")]
    pub play_credentials: String,
}
```

Next, add a module that looks up a purchase in each store, and declare it with `mod stores;` in `src/lib.rs`. Set `APP_ID` to your own `app.id`:

```rust title="src/stores.rs"
//! Asks Apple and Google about a purchase, so nobody can make one up.

use jsonwebtoken::dangerous::insecure_decode;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use laravel::http::client;
use laravel::validation::invalid;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::config::services::Stores;

/// `app.id` in `lairport.toml`.
const APP_ID: &str = "com.acme.receipts";
const PLAY: &str = "https://androidpublisher.googleapis.com/androidpublisher/v3/applications";

/// A purchase that the store says is paid.
pub struct Bought {
    /// Stays the same when the user restores the purchase.
    pub id: String,
    pub product_id: String,
    /// The account that the page gave to the store.
    pub account: Option<Uuid>,
    /// Google refunds a purchase that nobody acknowledges within three days.
    pub acknowledged: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppStoreTransaction {
    bundle_id: String,
    product_id: String,
    original_transaction_id: String,
    app_account_token: Option<Uuid>,
    revocation_date: Option<i64>,
}

/// Finds a purchase in the App Store by its transaction ID.
pub async fn app_store(id: &str) -> laravel::Result<Bought> {
    let config = laravel::config();
    let stores = config.section::<Stores>();
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(stores.app_store_key_id.clone());
    let now = get_current_timestamp();
    let claims = json!({
        "iss": stores.app_store_issuer_id, "aud": "appstoreconnect-v1", "bid": APP_ID,
        "iat": now, "exp": now + 300,
    });
    let key = EncodingKey::from_ec_pem(stores.app_store_key.as_bytes())?;
    let token = encode(&header, &claims, &key)?;

    // TestFlight and App Review buy in the sandbox, with the build that your customers get.
    for host in ["api.storekit.apple.com", "api.storekit-sandbox.apple.com"] {
        let response = client::get("https://{host}/inApps/v1/transactions/{id}")
            .url_parameters([("host", host), ("id", id)])
            .token(&token)
            .send()
            .await?;
        if matches!(response.status().as_u16(), 400 | 404) {
            continue;
        }

        // The answer comes from Apple over HTTPS, so its signature needs no check of its own.
        let answer: Value = response.ensure_successful()?.json()?;
        let signed = answer["signedTransactionInfo"].as_str().unwrap_or_default();
        let bought = insecure_decode::<AppStoreTransaction>(signed)?.claims;
        if bought.bundle_id != APP_ID || bought.revocation_date.is_some() {
            break;
        }

        return Ok(Bought {
            id: bought.original_transaction_id,
            product_id: bought.product_id,
            account: bought.app_account_token,
            acknowledged: true,
        });
    }

    invalid!(token => "The App Store doesn't have this purchase.")
}

/// Finds a purchase on Google Play by its token.
pub async fn google_play(token: &str) -> laravel::Result<Bought> {
    let response = client::get(format!("{PLAY}/{APP_ID}/purchases/productsv2/tokens/{{token}}"))
        .url_parameters([("token", token)])
        .token(play_token().await?)
        .send()
        .await?;
    if matches!(response.status().as_u16(), 400 | 404 | 410) {
        invalid!(token => "Google Play doesn't have this purchase.");
    }

    let answer: Value = response.ensure_successful()?.json()?;
    let product_id = answer["productLineItem"][0]["productId"].as_str();
    let (Some(product_id), Some("PURCHASED")) = (product_id, answer["purchaseStateContext"]["purchaseState"].as_str())
    else {
        invalid!(token => "This purchase isn't paid yet.");
    };

    Ok(Bought {
        id: token.to_owned(),
        product_id: product_id.to_owned(),
        account: answer["obfuscatedExternalAccountId"]
            .as_str()
            .and_then(|id| id.parse().ok()),
        acknowledged: answer["acknowledgementState"] == "ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED",
    })
}

/// Tells Google Play that the user has what they paid for.
pub async fn acknowledge(bought: &Bought) -> laravel::Result<()> {
    client::post(format!(
        "{PLAY}/{APP_ID}/purchases/products/{{product}}/tokens/{{token}}:acknowledge"
    ))
    .url_parameters([("product", &bought.product_id), ("token", &bought.id)])
    .token(play_token().await?)
    .json(json!({}))
    .ensure_successful()
    .send()
    .await?;

    Ok(())
}

/// An access token for the Google Play Developer API.
async fn play_token() -> laravel::Result<String> {
    #[derive(Deserialize)]
    struct Credentials {
        client_email: String,
        private_key: String,
    }

    let config = laravel::config();
    let account: Credentials = serde_json::from_str(&config.section::<Stores>().play_credentials)?;
    let now = get_current_timestamp();
    let claims = json!({
        "iss": account.client_email, "scope": "https://www.googleapis.com/auth/androidpublisher",
        "aud": "https://oauth2.googleapis.com/token", "iat": now, "exp": now + 300,
    });
    let key = EncodingKey::from_rsa_pem(account.private_key.as_bytes())?;
    let assertion = encode(&Header::new(Algorithm::RS256), &claims, &key)?;

    let answer: Value = client::post("https://oauth2.googleapis.com/token")
        .form([
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", &assertion),
        ])
        .ensure_successful()
        .send()
        .await?
        .json()?;

    Ok(answer["access_token"].as_str().unwrap_or_default().to_owned())
}
```

TestFlight and App Review use Apple's sandbox, where nobody pays. The code accepts those purchases too, or App Review couldn't test yours. So your testers get Acme Pro for free on your production server.

### Giving the User Their Purchase

The first handler shows the page, and the second one checks and saves a purchase. Replace the namespace with your own, from `uuidgen`:

```rust title="src/http/handlers/purchases.rs"
use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use uuid::{Uuid, uuid};

use crate::models::{Purchase, User};
use crate::stores;

const PRO: &str = "com.acme.receipts.pro";

/// The same ID for a user each time, which says nothing about them. Make your own namespace once,
/// with `uuidgen`, and never change it.
fn account_of(user: &User) -> Uuid {
    const NAMESPACE: Uuid = uuid!("0b1c5f0e-6c0b-4d0e-9a55-3f0c7f1c2a11");

    Uuid::new_v5(&NAMESPACE, user.id.to_string().as_bytes())
}

/// The page that sells Acme Pro.
pub async fn create(user: Authenticated<User>) -> laravel::Result<Page> {
    let is_pro = Purchase::query()
        .filter(Purchase::user_id.eq(user.id))
        .filter(Purchase::product_id.eq(PRO))
        .exists()
        .await?;

    Ok(inertia::render(
        "Upgrade",
        props! { product => PRO, account => account_of(&user), is_pro },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePurchase {
    #[validate(required, one_of(["android", "ios"]))]
    store: String,
    #[validate(required, max_length(4096))]
    token: String,
}

/// Checks the purchase with its store, and gives it to the user.
pub async fn store(user: Authenticated<User>, Valid(input): Valid<StorePurchase>) -> laravel::Result<Redirect> {
    let bought = match input.store.as_str() {
        "ios" => stores::app_store(&input.token).await?,
        _ => stores::google_play(&input.token).await?,
    };

    // Without this, one purchase would work for everyone who sends its token.
    if bought.account != Some(account_of(&user)) {
        invalid!(token => "This purchase belongs to another account.");
    }

    // The page sends a purchase again when it missed the answer, and on every restore.
    if !Purchase::query()
        .filter(Purchase::transaction_id.eq(&bought.id))
        .exists()
        .await?
    {
        create!(Purchase {
            user_id: user.id,
            store: &input.store,
            product_id: &bought.product_id,
            transaction_id: &bought.id,
        })
        .await?;
    }
    if !bought.acknowledged {
        stores::acknowledge(&bought).await?;
    }

    Ok(redirect!(create))
}
```

The handler tells Google Play that it has the purchase only after it saved it. Google refunds a purchase that nobody acknowledges within three days, so a purchase that your server never saw doesn't cost the user anything.

Declare the file with `pub mod purchases;` in `src/http/handlers/mod.rs`, and add both routes to the ones that need a login:

```rust title="src/routes/web.rs"
route.get("/upgrade", purchases::create);
route.post("/purchases", purchases::store);
```

Wherever Acme Pro makes a difference, check the `purchases` table on your server, as `create` does. Never ask the phone.

## Selling on Your Page

The page shows the price from the store, starts the purchase, and posts it to your server:

```tsx title="resources/js/pages/Upgrade.tsx"
import { router, usePage } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect, useState } from 'react';

type Product = { productId: string; title: string; formattedPrice?: string };
type Purchase = { productId: string; purchaseToken: string; purchaseState: number };
type Props = { product: string; account: string; is_pro: boolean };

const PAID = 0;

function send(purchase: Purchase) {
    router.post('/purchases', { store: native.platform(), token: purchase.purchaseToken });
}

export default function Upgrade({ product, account, is_pro }: Props) {
    const { errors } = usePage().props;
    const [offer, setOffer] = useState<Product | null>(null);
    const [message, setMessage] = useState('');

    /** Sends a purchase that the store knows and your server may have missed. */
    async function restore() {
        const { purchases } = await native.invoke<{ purchases: Purchase[] }>('plugin:iap|restore_purchases', {
            payload: { productType: 'inapp' },
        });
        const paid = purchases.find((purchase) => purchase.productId === product && purchase.purchaseState === PAID);

        if (paid) send(paid);

        return paid !== undefined;
    }

    async function buy() {
        setMessage('');

        try {
            send(
                await native.invoke<Purchase>('plugin:iap|purchase', {
                    payload: {
                        productId: product,
                        productType: 'inapp',
                        appAccountToken: account, // For the App Store.
                        obfuscatedAccountId: account, // For Google Play.
                    },
                }),
            );
        } catch (error) {
            console.error(error);
            setMessage("The purchase didn't go through.");
        }
    }

    async function restoreByHand() {
        setMessage('');

        try {
            if (!(await restore())) setMessage('There is no purchase to restore.');
        } catch (error) {
            console.error(error);
            setMessage("The store didn't answer. Try again in a minute.");
        }
    }

    useEffect(() => {
        if (is_pro || !native.supports('iap')) return;

        native
            .invoke<{ products: Product[] }>('plugin:iap|get_products', {
                payload: { productIds: [product], productType: 'inapp' },
            })
            .then(({ products }) => setOffer(products[0] ?? null))
            .catch(console.error);
        restore().catch(console.error);
    }, [is_pro]);

    if (is_pro) return <p>You have Acme Pro.</p>;
    if (!native.supports('iap')) return <p>Update the app to buy Acme Pro.</p>;

    return (
        <>
            {offer ? (
                <button onClick={buy}>
                    {offer.title} for {offer.formattedPrice}
                </button>
            ) : (
                <p>Acme Pro isn't for sale right now.</p>
            )}
            <button onClick={restoreByHand}>Restore purchases</button>
            {(errors.token || message) && <p>{errors.token || message}</p>}
        </>
    );
}
```

The page looks for a missed purchase each time it opens. If the connection drops after the user paid, they come back to this page and get what they bought. Apple also asks for a way to restore purchases, which is what the second button is for.

In a browser, `native.supports('iap')` is `false`. Show your website's own way to pay there.

## Known Faults

We read version `0.9.1` of the plugin and its open issues on December 24, 2026:

- **iOS finishes a purchase before your server has seen it.** The plugin calls StoreKit's `finish()` itself, both in `purchase` and for purchases that arrive later. Apple means that call for after you delivered the purchase. If the reply to your page is lost, StoreKit doesn't offer the purchase again. The page above can still restore an unlock or a subscription, but not credits or anything else that is used up. Don't sell those with this version, unless your server also gets [Apple's notifications](https://developer.apple.com/documentation/appstoreservernotifications).
- **The product list can be empty on iOS.** [Issue 205](https://github.com/Choochmeque/tauri-plugin-iap/issues/205) reports it, and it is still open. The page then says that Acme Pro isn't for sale.
- **A cancel has no code.** The call rejects with the message `Purchase cancelled by user`, as it does for a real failure with another message.
- **A payment that takes time never answers on Android.** Some people pay in cash at a shop, for example. The promise then stays open until they do, so don't turn off your buttons while you wait. On iOS, a purchase that a parent must approve rejects with `Purchase is pending`. In both cases, the page picks up the purchase when the user opens it after the payment.
- **Some plan changes fail on Android.** [Issue 128](https://github.com/Choochmeque/tauri-plugin-iap/issues/128) reports that Google Play refuses to move a subscription to another plan with some replacement modes, including the plugin's default.

The recipe itself has two limits. It refuses a purchase made outside your app, such as with an offer code, because that one carries no user ID. It also doesn't hear about refunds. To take back a refunded purchase, listen to Apple's notifications and to Google's [Voided Purchases API](https://developers.google.com/android-publisher/voided-purchases).

## Selling Subscriptions

A subscription uses the same plugin and page, with `'subs'` as the `productType`. On Android, its price is in `subscriptionOfferDetails` instead of `formattedPrice`. Your server needs more, because a subscription renews, lapses, and ends while your app is closed:

- Save when it ends. Apple's transaction has an `expiresDate`. For Google, ask [`purchases.subscriptionsv2`](https://developers.google.com/android-publisher/api-ref/rest/v3/purchases.subscriptionsv2/get), and acknowledge it with [`purchases.subscriptions`](https://developers.google.com/android-publisher/api-ref/rest/v3/purchases.subscriptions/acknowledge).
- Listen for changes with [App Store Server Notifications](https://developer.apple.com/documentation/appstoreservernotifications) and Google's [real-time developer notifications](https://developer.android.com/google/play/billing/rtdn-reference). When one arrives, look up the purchase again as above, rather than trusting what the message says.

## Testing Purchases

Both stores have test accounts that pay nothing. On an iPhone, sign in with a [sandbox account](https://developer.apple.com/help/app-store-connect/test-in-app-purchases/overview-of-testing-in-sandbox/), or use TestFlight. For Android, add [license testers](https://developer.android.com/google/play/billing/test) in the Play Console, and install your app from a test track.

Try more than a purchase that works. Turn off the network right after you pay, then open the page again. Restore on a second phone. Log in as another user on the same phone, who must not get Acme Pro. Then deploy your server before you release the app, as [Updating Installed Apps](/updating-installed-apps/) explains.

## Next Steps

Read [App Store Readiness](/app-store-readiness/#selling-in-your-app) before you submit an app that sells something, and [Writing Your Own Plugins](/custom-plugins/) for more on community plugins.
