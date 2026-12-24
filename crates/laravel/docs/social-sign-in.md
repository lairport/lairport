# Social Sign-In

## Introduction

Phones have their own sheets to sign in with an Apple or a Google account, without a password or a browser page. Lairport has no key for them yet. These two recipes add them with community plugins, and your server verifies who signed in:

| | Sign in with Apple | Google |
| --- | --- | --- |
| Crate | [`tauri-plugin-siwa`](https://crates.io/crates/tauri-plugin-siwa) | [`tauri-plugin-google-auth`](https://crates.io/crates/tauri-plugin-google-auth) |
| Maintainer | [GavynStanley](https://github.com/GavynStanley/tauri-plugin-siwa) | [Choochmeque](https://github.com/Choochmeque/tauri-plugin-google-auth) |
| Version | `1.0.0` | `0.5.1` |
| Works on | iOS | iOS and Android |

Both are under the MIT license, and these were the latest stable releases on December 24, 2026.

> **Caution**
>
> Lairport has not tested this on a store account. We compiled the Android app and the server code, and ran the server code against made-up answers from Apple and Google. No one has signed in on a phone with it yet, so try each sign-in with your own accounts first.

For another provider, such as Auth0 or Entra ID, use the paid [`oauth`](/native-plugins/#oauth-sign-in) plugin instead. If your iPhone app offers Google, Apple's rules also ask for a more private choice, which Sign in with Apple is. [Offering a Private Way to Sign In](/app-store-readiness/#offering-a-private-way-to-sign-in) explains when.

## Preparing Your Server

Each sheet gives your page an ID token, and your page posts it to your server. Anyone can post one, so the server verifies it with `lairport::oauth::IdTokenVerifier`, as [Verifying a Provider's Sign-In](/auth-and-security/#verifying-a-providers-sign-in) explains. Turn on the `oauth` feature of `lairport-laravel`. The other crate signs your requests to Apple:

```toml title="Cargo.toml"
[dependencies]
lairport = { package = "lairport-laravel", version = "0.14", features = ["oauth"] }
jsonwebtoken = { version = "12", default-features = false, features = ["rust_crypto", "use_pem"] }
```

Your users need a place for the provider's ID, and for a token from Apple. If you added `provider_id` for another provider already, leave that line out:

```rust title="database/migrations/2026_12_24_000000_add_social_sign_in_to_users_table.rs"
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("provider_id").nullable().unique();
            table.text("apple_token").nullable();
        })
        .await
}
```

Add both to your `User` model, and run `laravel migrate`. The database keeps Apple's token encrypted:

```rust title="src/models/user.rs"
use laravel::crypt::Encrypted;

pub provider_id: Option<String>,
#[serde(skip)]
pub apple_token: Option<Encrypted<String>>,
```

## Sign in with Apple

### Setting Up Your Apple Account

In your [Apple developer account](https://developer.apple.com/account), open your App ID and turn on Sign in with Apple. Then create a key under Keys with Sign in with Apple turned on, and download its `.p8` file. Your server uses the key to end a sign-in when someone deletes their account:

```ini title=".env"
APPLE_TEAM_ID=ABCDE12345
APPLE_SIGN_IN_KEY_ID=ABC123DEFG
APPLE_SIGN_IN_KEY="-----BEGIN PRIVATE KEY-----
...
-----END PRIVATE KEY-----"
```

People may hide their email address. Apple then gives you one that ends in `@privaterelay.appleid.com` and forwards your emails, but only from senders you [register with Apple](https://developer.apple.com/help/account/capabilities/configure-private-email-relay-service).

### Adding the Apple Plugin

Add the plugin and the entitlement to `lairport.toml`, then run `lairport sync` and make a new build:

```toml title="lairport.toml"
[plugins.custom.siwa]
version = "=1.0.0"
permissions = ["siwa:allow-get-apple-id-credential"]
platforms = ["ios"]

[ios.entitlements]
"com.apple.developer.applesignin" = ["Default"]
```

Keep the `platforms` line, because the plugin has no Android code.

### Verifying Apple's Token

Read the key in a config section:

```rust title="src/config/services.rs"
use laravel::config::Section;

/// The key that ends a Sign in with Apple when a user deletes their account.
#[derive(Clone, Section)]
pub struct AppleSignIn {
    #[env("APPLE_TEAM_ID", default = "")]
    pub team_id: String,
    #[env("APPLE_SIGN_IN_KEY_ID", default = "")]
    pub key_id: String,
    #[env("APPLE_SIGN_IN_KEY", default = "")]
    pub key: String,
}
```

Next, add a module for the two calls to Apple, and declare it with `mod apple;` in `src/lib.rs`. Set `APP_ID` to your own `app.id`:

```rust title="src/apple.rs"
//! The tokens Apple keeps for people who signed in, which end when they delete their account.

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use laravel::http::client;
use serde_json::{Value, json};

use crate::config::services::AppleSignIn;

/// `app.id` in `lairport.toml`.
pub const APP_ID: &str = "com.acme.receipts";

/// Trades the code of a sign-in for a token that `revoke` takes. A code works once, for 5 minutes.
pub async fn token(code: &str) -> laravel::Result<String> {
    let answer: Value = client::post("https://appleid.apple.com/auth/token")
        .form([
            ("client_id", APP_ID),
            ("client_secret", &client_secret()?),
            ("grant_type", "authorization_code"),
            ("code", code),
        ])
        .ensure_successful()
        .send()
        .await?
        .json()?;

    Ok(answer["refresh_token"].as_str().unwrap_or_default().to_owned())
}

/// Ends the sign-in at Apple.
pub async fn revoke(token: &str) -> laravel::Result<()> {
    client::post("https://appleid.apple.com/auth/revoke")
        .form([
            ("client_id", APP_ID),
            ("client_secret", &client_secret()?),
            ("token", token),
            ("token_type_hint", "refresh_token"),
        ])
        .ensure_successful()
        .send()
        .await?;

    Ok(())
}

fn client_secret() -> laravel::Result<String> {
    let config = laravel::config();
    let apple = config.section::<AppleSignIn>();
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(apple.key_id.clone());
    let now = get_current_timestamp();
    let claims = json!({
        "iss": apple.team_id, "sub": APP_ID, "aud": "https://appleid.apple.com",
        "iat": now, "exp": now + 300,
    });

    Ok(encode(
        &header,
        &claims,
        &EncodingKey::from_ec_pem(apple.key.as_bytes())?,
    )?)
}
```

Then write the handlers. `create` makes a nonce, a random value that ties Apple's token to this session. `apple` verifies the token and logs the user in:

```rust title="src/http/handlers/social_sign_ins.rs"
use lairport::oauth::{IdTokenClaims, IdTokenVerifier};
use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::apple;
use crate::http::handlers::dashboard;
use crate::models::User;

/// The sign-in page, with a nonce that ties Apple's token to this session.
pub async fn create(session: Session) -> Page {
    let nonce = session
        .get::<String>("apple_nonce")
        .unwrap_or_else(|| laravel::str::random(40));
    session.put("apple_nonce", &nonce);

    inertia::render("auth/Social", props! { nonce })
}

/// Finds or makes the user of a verified token.
async fn user_for(provider: &str, claims: &IdTokenClaims, name: Option<&str>) -> laravel::Result<User> {
    // The provider's ID never changes. An email address can.
    let provider_id = format!("{provider}:{}", claims.sub);
    if let Some(user) = User::query().filter(User::provider_id.eq(&provider_id)).first().await? {
        return Ok(user);
    }

    let Some(email) = claims.email.as_ref().map(|email| email.to_lowercase()) else {
        invalid!(id_token => "Your account has no email address.");
    };

    // The address alone doesn't prove that both accounts belong to one person.
    if User::query().filter(User::email.eq(&email)).exists().await? {
        invalid!(id_token => "You already have an account with this email address. Log in the way you did before.");
    }

    create!(User {
        name: name.unwrap_or(&email),
        email: &email,
        email_verified_at: claims.email_verified.unwrap_or(false).then(laravel::now),
        password: laravel::str::random(40),
        provider_id: &provider_id,
    })
    .await
}

#[laravel::input]
#[validate(anyone)]
pub struct AppleCredential {
    #[validate(required)]
    id_token: String,
    #[validate(required)]
    code: String,
    #[validate(max_length(255))]
    name: Option<String>,
}

/// Logs in with what the Apple sheet gave to the page.
pub async fn apple(
    session: Session,
    auth: Auth<User>,
    Valid(input): Valid<AppleCredential>,
) -> laravel::Result<Redirect> {
    // Without a nonce, stop here: `verify` does not check the nonce when it gets `None`.
    let nonce = session
        .get::<String>("apple_nonce")
        .ok_or_else(|| laravel::abort_with(401, "The sign-in has expired. Load the page again."))?;

    let claims = IdTokenVerifier::new(
        "https://appleid.apple.com",
        apple::APP_ID,
        "https://appleid.apple.com/auth/keys",
    )
    .verify(&input.id_token, Some(&nonce))
    .await?;

    let mut user = user_for("apple", &claims, input.name.as_deref()).await?;
    if user.apple_token.is_none() {
        let token = apple::token(&input.code).await?;
        update!(user { apple_token: token }).await?;
    }
    auth.login(&user).remember(true).await?;
    session.forget("apple_nonce");

    Ok(Redirect::intended(dashboard::show, ()))
}
```

The audience of Apple's token is your `app.id`. The plugin gives the nonce to Apple as it is, without hashing it, and Apple puts the same value in the token. So pass the page the nonce itself, not a hash of it.

Declare the file with `pub mod social_sign_ins;` in `src/http/handlers/mod.rs`, and add the routes next to your login routes:

```rust title="src/routes/web.rs"
route.get("/auth/social", social_sign_ins::create);
route.post("/auth/apple", social_sign_ins::apple);
```

### Showing the Apple Sheet

The page asks for a name and an email address, and posts what the sheet gives it:

```tsx title="resources/js/pages/auth/Social.tsx"
import { router, usePage } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useState } from 'react';

type AppleCredential = {
    identityToken: string | null;
    authorizationCode: string;
    givenName: string | null;
    familyName: string | null;
};

export default function Social({ nonce }: { nonce: string }) {
    const { errors } = usePage().props;
    const [message, setMessage] = useState('');

    async function withApple() {
        const apple = await native.invoke<AppleCredential>('plugin:siwa|get_apple_id_credential', {
            payload: { scope: ['fullName', 'email'], nonce },
        });

        router.post('/auth/apple', {
            id_token: apple.identityToken,
            code: apple.authorizationCode,
            name: [apple.givenName, apple.familyName].filter(Boolean).join(' ') || null,
        });
    }

    function start(signIn: () => Promise<void>) {
        setMessage('');
        signIn().catch((error) => {
            console.error(error);
            setMessage("The sign-in didn't finish. Try again, or log in another way.");
        });
    }

    return (
        <>
            {native.supports('siwa') && <button onClick={() => start(withApple)}>Sign in with Apple</button>}
            {(errors.id_token || message) && <p>{errors.id_token || message}</p>}
        </>
    );
}
```

Apple reviews how the button looks, so follow its [design guidelines](https://developer.apple.com/design/human-interface-guidelines/sign-in-with-apple).

A few things work differently from what you may expect:

- **Apple sends the name once**, the first time someone signs in to your app. It isn't in the token, so the server can't verify it: use it only to greet people. To get it again while you test, remove your app under Sign in with Apple in the iPhone's Settings.
- **A cancel has no code.** The plugin rejects with a sentence in the phone's language, the same as for a failure. So the page shows one calm message for both.
- **There is no Apple button on Android.** Someone who joined with Apple on an iPhone needs another way in there. They may set a password with your password reset page.

### Deleting an Apple Account

Apple asks you to [revoke its token](https://developer.apple.com/documentation/signinwithapplerestapi/revoke-tokens) when someone deletes their account. In the handler that deletes the user, do so first:

```rust
if let Some(token) = &user.apple_token {
    crate::apple::revoke(token).await?;
}
```

The starter kits ask for the password before they delete an account. People who joined with Apple or Google never chose one, so for them, leave out the password and ask them to confirm in another way.

## Sign in with Google

### Creating the Client IDs

In the [Google Cloud console](https://console.cloud.google.com/), set up the consent screen, then create three OAuth clients in one project:

| Client | What it needs | Where you use it |
| --- | --- | --- |
| Web application | Nothing else | In the page on Android, and on your server |
| Android | Your `app.id`, and the SHA-1 fingerprint of the key that signs the app | Nowhere, but Google refuses an app without one |
| iOS | Your `app.id` | In the page on iOS, on your server, and in `lairport.toml` |

Create an Android client for each key that signs your app: your debug key, your upload key, and for an app on Google Play, Google's own app signing key, which the Play Console shows. If a key is missing, the sign-in fails only in the builds that it signs.

### Adding the Google Plugin

Add the plugin to `lairport.toml`. On iOS, Google returns to an address that starts with your iOS client ID, written backwards:

```toml title="lairport.toml"
[plugins.custom.google-auth]
version = "=0.5.1"
permissions = ["google-auth:allow-sign-in"]

[ios.info_plist]
CFBundleURLTypes = [{ CFBundleURLSchemes = ["com.googleusercontent.apps.1234567890-ios"] }]
```

Then run `lairport sync`, and make a new build.

### Verifying Google's Token

Add a handler for Google to the same file. It shares `user_for` with Apple's:

```rust title="src/http/handlers/social_sign_ins.rs"
/// The client IDs from the Google Cloud console.
const GOOGLE_WEB: &str = "1234567890-web.apps.googleusercontent.com";
const GOOGLE_IOS: &str = "1234567890-ios.apps.googleusercontent.com";

#[laravel::input]
#[validate(anyone)]
pub struct GoogleCredential {
    #[validate(required)]
    id_token: String,
    #[validate(required, one_of(["android", "ios"]))]
    platform: String,
}

/// Logs in with the ID token that Google gave to the page.
pub async fn google(auth: Auth<User>, Valid(input): Valid<GoogleCredential>) -> laravel::Result<Redirect> {
    // On Android, Google makes the token for your server, so it names the web client.
    let client_id = if input.platform == "ios" {
        GOOGLE_IOS
    } else {
        GOOGLE_WEB
    };

    // `None`, because the plugin has no option for a nonce.
    let claims = IdTokenVerifier::new(
        "https://accounts.google.com",
        client_id,
        "https://www.googleapis.com/oauth2/v3/certs",
    )
    .verify(&input.id_token, None)
    .await?;

    let user = user_for("google", &claims, claims.name.as_deref()).await?;
    auth.login(&user).remember(true).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}
```

> **Caution**
>
> The plugin has no option for a nonce, so your server can't tell whether a token was made for this sign-in. Someone who gets hold of a token can log in with it until it expires, about an hour after Google made it. Never write these tokens to a log.

Add its route next to Apple's:

```rust title="src/routes/web.rs"
route.post("/auth/google", social_sign_ins::google);
```

### Showing the Google Sheet

Add a second function to the page. Each phone needs its own client ID:

```ts title="resources/js/pages/auth/Social.tsx"
const GOOGLE_WEB = '1234567890-web.apps.googleusercontent.com';
const GOOGLE_IOS = '1234567890-ios.apps.googleusercontent.com';

async function withGoogle() {
    const platform = native.platform();
    const google = await native.invoke<{ idToken: string }>('plugin:google-auth|sign_in', {
        payload: {
            clientId: platform === 'ios' ? GOOGLE_IOS : GOOGLE_WEB,
            scopes: ['openid', 'email', 'profile'],
        },
    });

    router.post('/auth/google', { id_token: google.idToken, platform });
}
```

Then show its button beside Apple's, following Google's [branding guidelines](https://developers.google.com/identity/branding-guidelines):

```tsx nocheck title="resources/js/pages/auth/Social.tsx"
{native.supports('google-auth') && <button onClick={() => start(withGoogle)}>Sign in with Google</button>}
```

Know these limits of version `0.5.1`:

- **A cancel has no code**, only a message in English. On Android, a wrong client ID can look like a cancel too, so keep the `console.error` while you set this up.
- **On Android, it needs a Google account on the phone.** Without one, the plugin rejects with `No Google account found`.
- **On iOS, it opens Google's page in the system's sign-in window**, not a sheet of the phone. That part comes from another package, `SimpleGoogleSignIn`, which the `=` in `lairport.toml` doesn't pin. A later build may get a newer 1.x release of it.

## Next Steps

Read [Authentication and Security](/auth-and-security/) for sessions, logging out, and lost phones, and [App Store Readiness](/app-store-readiness/) for Apple's rules about logins and deleting accounts. [Writing Your Own Plugins](/custom-plugins/#using-a-community-plugin) has more on community plugins.
