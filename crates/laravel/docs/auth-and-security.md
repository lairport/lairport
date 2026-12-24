# Authentication and Security

## Introduction

Your app is simply another browser for your Laravel Rust server. It loads your pages over HTTPS, so your session authentication and CSRF protection keep working without any changes. This page covers the few things that are different on a phone.


## Allowed Hosts

Your `server.url` must use `https`, unless it points to `localhost`. Pages on that host stay inside your app, and so do pages on the hosts in `allowed_hosts`. If you run another host that belongs in your app, such as an account site, add it to the `allowed_hosts` option:

```toml title="lairport.toml"
[server]
url = "https://acme.com"
allowed_hosts = ["auth.acme.com"]
```

Every other `http` or `https` link opens in the system browser, including a link that a server redirect sends to another host, and an Inertia redirect to an external URL. Links with other schemes open in their apps, so `mailto:` opens the mail app and `tel:` opens the phone app. A wildcard such as `"*.acme.com"` matches subdomains only, so it doesn't match `acme.com` itself. List both if you need both.

List only hosts that you run. A sign-in provider's page belongs in the system browser, as [Choosing How People Sign In](#choosing-how-people-sign-in) explains.

### Embedding Other Sites

A page can embed content from other hosts in an iframe, such as a payment form or a video. On phones and on Windows, that needs no entry in `allowed_hosts`. macOS and Linux don't tell the app whether an iframe or the whole page is loading, so for a macOS or Linux app, also list the hosts your pages embed, such as `"*.stripe.com"` or `"www.youtube.com"`. Otherwise the embedded content opens in the browser.

### Forms That Post to Another Host

When a form posts to a host outside `allowed_hosts`, the browser opens that address without what the form sent. On Android, the other host has already received the form by then, so a payment could go through while your user sees an error. If your forms post to a payment page, add its host to `allowed_hosts`. You may also post to your own server, and redirect to the payment page from there with a `GET`.

## Native Access From Remote Pages

Only pages on `server.url` can call native code. `allowed_hosts` keeps a host's pages inside the app, and gives them no native access. `lairport sync` writes this rule to `capabilities/mobile.json` for phones and `capabilities/desktop.json` for computers.

There are three exceptions:

- **While you develop**, `lairport dev` also gives native access to the address it serves your app on, for that run.
- **While you move your site**, pages on [`server.next_url`](/configuration/#server) get the same access as `server.url`.
- **In a development build or Lairport Preview**, the server you open on the connect screen gets native access, until the app closes. Never send such a build to your users.

A development build counts your server's `https` address, and its address with or without `www.`, as the same server. If your server redirects to any other host, that page opens without native access, so open that host on the connect screen instead.

A link may also name the server for the connect screen, which asks before it opens it. Put the address after `#url=`, in a link with one of your `deep_links.schemes`:

```text
acme://open#url=https%3A%2F%2Fstaging.acme.com
```

## What a Script on Your Page Can Do

In a browser, a script that someone manages to put on your page can act as your user on your site. In your app, it can also use the device. Every script on `server.url` can use every plugin you enable and every command you register, including a script from another company, such as analytics.

You can't limit this to some of your pages, because a path is not a boundary. A script on `/blog` can open `/settings` in an iframe and act there, since both pages have the same origin. Only another host is a boundary.

This table shows what a script gets from each plugin, and how to limit it. The surest limit is to leave out a plugin you don't use:

| Plugin | What a script can do | How to limit it |
| --- | --- | --- |
| None: every app has this | List, copy, move, and delete the files in [the app's folders](/files/#which-files-your-pages-can-reach), such as downloads and recordings. | Delete private files once you no longer need them. |
| `secure-storage` | Read, change, and delete every secret, without asking the user. | Keep long-lived tokens on your server. |
| `biometric-login` | Ask for the saved login, with words of its own, and forget it. The user still has to confirm. | Call `disable()` at logout. |
| `biometric` | Show the prompt. It gives the script nothing else. | Don't use its answer as proof, as [Access Control](#access-control) explains. |
| `oauth` | Open the sign-in sheet, and read the tokens your page gets. | Ask for few scopes and short-lived tokens. [Verify the ID token](#verifying-a-providers-sign-in) on your server. |
| `offline` | Read, delete, and add waiting requests, whichever user they belong to. | Check each request on your server, as any other. Ask before logout whether to delete those that wait. |
| `sqlite`, `sql` | Read and change every row, whichever user it belongs to. | Keep secrets out, and delete a user's data at logout. |
| `store` | Read and change every value. | Keep secrets out. |
| `stronghold` | Read the password as your user types it, and every value while the vault is open. | Never write the password in your page's code. |
| `transfer` | Download files, send the files in [the app's folders](/files/#which-files-your-pages-can-reach) to any server, and reach devices on the user's network. | Delete private files once you no longer need them. |
| `fs` | Read and change files in the app's folders, and on the desktop, the files the user picked. | Leave out `persisted-scope`, which keeps picked files open after a restart. |
| `http`, `websocket` | Reach your server and each host in `network.hosts`, without the browser's cross-origin rules. | [Keep the list short](/network-requests/#keeping-the-list-short). |
| `shell` | Run the programs under `[shell.commands]` on the user's computer. | Name few programs, and fix their arguments. |
| `geolocation` | Follow the user's location, once they allow it. | Ask only on the page that needs it. |
| `microphone` | Record, once the user allows it, and read the recordings on the phone. | Delete each recording after its upload. |
| `camera` | Open the camera or the photo picker, where the user has to take or choose a photo. With `permissions.save_photos`, save to the photo library. | Leave out `save_photos` if you don't save photos. |
| `barcode-scanner` | Open the scanner, and read the code it sees. | Check the code on your server. |
| `nfc` | Read a tag the user holds to the phone, and write to it. | Lock tags that must not change. |
| `clipboard-manager` | Read and replace the text on the clipboard. | Leave it out if you don't need it. |
| `push-notifications` | Read the push token and each notification that arrives while the app is open, and stop them. | Keep private details out of notifications. |
| `notification` | Show notifications in your app's name, once the user allows them. | Ask only when you need them. |
| `privacy-screen` | Turn the lock off for the next time. It can't unlock a locked app. | Turn the lock on again when your app starts. |
| `deep-link` | Read the link that opened the app, with any code in it. | Use links that work once and expire soon. |
| `device`, `os` | Read the install ID, model, battery, system version, and language. | Don't treat the install ID as a login. |
| `log` | Add lines to the log, but not read them. | Don't rely on the log as evidence. |
| `browser`, `opener` | Open any website, or start an email or a call in the user's own app. | None is needed: a link can do the same. |
| `share`, `dialog` | Open the share sheet, or a dialog with any text. The user chooses what happens next. | None is needed. |
| `haptics`, `keyboard`, `media`, `review` | Vibrate, move the keyboard, play audio, or ask for a review. | None is needed. |
| `updater` | Install an update from your server. The app takes only one signed with your key. | Keep the key off your server. |
| `global-shortcut` | Hear the shortcuts it registers while another app is in front. Plain letters are refused. | Leave it out if you don't need it. |
| `autostart`, `cli`, `positioner`, `process` | Open the app at login, read the options it was opened with, move its window, or close it. | Leave out the ones you don't need. |

A plugin of your own, under [`[plugins.custom]`](/custom-plugins/), gives a script each permission you list for it.

### Keeping Other Scripts Out

Three habits keep a stranger's script away from the device:

- **Serve what your users upload from another host**, such as `files.acme-usercontent.com`, never from `server.url`. An uploaded HTML or JavaScript file then runs without native access. The same goes for embeds.
- **Keep admin and marketing pages on another subdomain**, such as `www.acme.com` beside an app on `app.acme.com`. A marketing page often loads many scripts, and none of them then reaches your app's secrets.
- **Send a Content Security Policy**, which tells the browser and the app which scripts may run.

### Sending a Content Security Policy

The `lairport::content_security_policy` middleware sends the policy for you. The starter kits already use it. In another app, add it to the `web` group in `src/app.rs`:

```rust title="src/app.rs"
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(lairport::content_security_policy);
    });
})
```

Each response then has this header, with a new nonce, a random value that marks your own scripts:

```text
Content-Security-Policy: script-src 'self' 'nonce-…'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'
```

The tags of `vite(...)` and `vite_react_refresh()` carry the nonce already. Give it to each inline script in your views yourself:

```html title="resources/views/app.html"
<script nonce="{{ csp_nonce() }}">
```

Attributes such as `onclick="..."` can't have a nonce, so they don't run. An app made with a starter kit before 0.14 has one on the font link in `resources/views/app.html`: `onload="this.media='all'"`. The policy blocks it, so your font never applies. When you add the middleware, remove the `onload` and put this script right after the link, which keeps its `media="print"`:

```html title="resources/views/app.html"
<script nonce="{{ csp_nonce() }}">
    (() => {
        const font = document.currentScript.previousElementSibling;
        const show = () => { font.media = 'all'; };
        font.sheet ? show() : font.addEventListener('load', show, { once: true });
    })();
</script>
```

While Vite's dev server runs, the middleware sends nothing. To try the policy, run `npm run build` and open your app without the dev server. Once it's deployed, `lairport doctor --release` checks that your live server sends it.

The policy doesn't replace escaping, so keep user content out of `dangerouslySetInnerHTML` and the `safe` filter. It also doesn't stop a script that does run from sending data to another server.

### Allowing Scripts From Another Host

If you load a script from a CDN or from Stripe, send your own policy with the same nonce. The middleware keeps a `Content-Security-Policy` header that your app has already set:

```rust title="src/http/middleware/allow_stripe.rs"
use laravel::http::{Next, Request, Response, middleware};
use laravel::view;

#[middleware]
pub async fn allow_stripe(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    // There is no nonce while Vite's dev server runs.
    let Some(nonce) = view::csp_nonce() else {
        return response;
    };
    response.with_header(
        "content-security-policy",
        format!(
            "script-src 'self' 'nonce-{nonce}' https://js.stripe.com; \
             object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
        ),
    )
}
```

Then append it after Lairport's own:

```rust title="src/app.rs"
web.append(lairport::content_security_policy)
    .append(allow_stripe);
```

A script you allow this way can use the device as your own scripts can, so allow only companies you trust.

### Limiting Your Own Commands

A script can also call each Rust command you register with `tauri::generate_handler!`. So check every argument, as you check a request. If only your Rust code should call a command, list it under `blocked_commands`:

```toml title="lairport.toml"
[server]
url = "https://acme.com"
blocked_commands = ["reset_cache"]
```

`lairport sync` names each command that your pages can newly call, so you notice when the list grows.

## Access Control

Your server decides who may do what, as it does for your website. These checks help your pages, but they are not access control:

- **`lairport::native`** serves a route only to the app, and **`lairport::phone`** only to the app on a phone. They read the user agent, which anyone can send from any program, so they are [not authorization](/laravel-server/#limiting-a-route-to-the-app).
- **`native.biometrics.authenticate()`** asks for a face or a fingerprint, and answers in the page. A script can skip the question, and your server can't check the answer.

Put `auth` middleware and your policies on every route that needs them, also on the routes that only the app uses. To keep a login itself behind a face or a fingerprint, use [biometric login](/native-plugins/#biometric-login).

## Sessions and Cookies

Your app keeps cookies as a browser does. A cookie with an expiry stays on the phone after the app closes, and a cookie without one ends with the app. Laravel's remember cookie always has an expiry, and so does its session cookie, unless you set `SESSION_EXPIRE_ON_CLOSE=true`. With that setting, the session ends whenever the phone closes your app, which it may do at any time in the background, so leave it off.

On Android, the app saves its cookies after every visit and when it leaves the screen, so a fresh login survives the app being killed right after. On iOS, `WKWebView` saves them by itself, a moment after the login. We haven't tested yet whether a login survives a force quit in that moment on an iPhone.

### Session Lifetime and Remember Me

A session ends after 120 minutes without a request, which is the default of `SESSION_LIFETIME`. That suits a browser, but someone who opens your app the next morning would have to log in again. Laravel's "remember me" keeps them logged in for 400 days, so remember the people who register in the app:

```rust
use lairport::NativeRequest as _;

auth.login(&user).remember(form.request().is_native_app()).await?;
```

Here, `form` is a `ValidRequest`, which holds the request too. On your login page, tick "Remember me" from the start in the app. The starter kits already do both.

If 400 days is too long for your app, set a shorter time in the `with_auth` closure in `src/app.rs`, with `laravel::time::ToSpan` imported:

```rust
auth.remember_for(30.days());
```

## Choosing How People Sign In

Most apps need only the first of these, and you may combine them:

| What you want | What to use |
| --- | --- |
| An email address and a password | Your own login page and Laravel's session. It works in the app as it is. |
| An account at a provider, such as Auth0 or Entra ID | The system browser. Use the paid [`oauth`](/native-plugins/#oauth-sign-in) plugin, or your site's own OAuth flow with a [deep link](#oauth-and-deep-links) back to the app. |
| Coming back with Face ID or a fingerprint | The paid [`biometric-login`](/native-plugins/#biometric-login) plugin, after a login with "remember me". |
| Keeping a token on the phone | The paid [`secure-storage`](/native-plugins/#secure-storage) plugin. Your own login needs no token, because the session cookie does that work. |

Never show a provider's login page inside your app. [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252#section-8.12), the standard for OAuth in native apps, forbids it, because an app could read the password that people type there. Google refuses to sign anyone in on such a page. In the system browser, people see the real address, and are often signed in already.

Sign in with Apple and Google's own sign-in on Android use the phone's account sheet instead of a browser page, so the `oauth` plugin doesn't cover them. [Social Sign-In](/social-sign-in/) shows how to add both. If your iPhone app offers a social login, read [App Store Readiness](/app-store-readiness/) for Apple's rule about it.

## Verifying a Provider's Sign-In

The `oauth` plugin gives your page an ID token, which says who signed in. Your page posts it to your server, and so can anyone else, so your server must verify it before it logs anyone in. A token that is only decoded lets anyone log in as anyone.

`lairport::oauth::IdTokenVerifier` checks that the provider signed the token, for your app, and that it hasn't expired. Turn on the `oauth` feature of `lairport-laravel` in your server's `Cargo.toml`:

```toml title="Cargo.toml"
[dependencies]
lairport = { package = "lairport-laravel", version = "0.14", features = ["oauth"] }
```

Next, give your users a place for the provider's ID, with a migration:

```rust title="database/migrations/2026_12_24_000000_add_provider_id_to_users_table.rs"
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("provider_id").nullable().unique();
        })
        .await
}
```

Add the column to your `User` model too, as `pub provider_id: Option<String>`. Then write the two handlers. `create` makes a nonce, a random value that ties the token to this session, and `store` verifies the token and logs the user in:

```rust title="src/http/handlers/mobile_sign_ins.rs"
use lairport::oauth::{IdTokenClaims, IdTokenVerifier};
use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct SignIn {
    #[validate(required)]
    id_token: String,
}

/// The sign-in page, with a nonce that ties the provider's token to this session.
pub async fn create(session: Session) -> Page {
    let nonce = session
        .get::<String>("oauth_nonce")
        .unwrap_or_else(|| laravel::str::random(40));
    session.put("oauth_nonce", &nonce);

    inertia::render("auth/Mobile", props! { nonce })
}

/// Verifies the ID token, then logs its user in.
pub async fn store(session: Session, auth: Auth<User>, Valid(input): Valid<SignIn>) -> laravel::Result<Redirect> {
    // Without a nonce, stop here: `verify` does not check the nonce when it gets `None`.
    let nonce = session
        .get::<String>("oauth_nonce")
        .ok_or_else(|| laravel::abort_with(401, "The sign-in has expired. Load the page again."))?;

    let claims = IdTokenVerifier::new(
        "https://acme.us.auth0.com/",
        "k3Yb…",
        "https://acme.us.auth0.com/.well-known/jwks.json",
    )
    .verify(&input.id_token, Some(&nonce))
    .await?;

    let user = find_or_create(&claims).await?;
    auth.login(&user).remember(true).await?;

    // A token works once. Until then the nonce stays, so the page can try a failed sign-in again.
    session.forget("oauth_nonce");

    Ok(Redirect::intended(dashboard::show, ()))
}

/// Finds the user by the provider's ID, which never changes. An email address can.
async fn find_or_create(claims: &IdTokenClaims) -> laravel::Result<User> {
    if let Some(user) = User::query().filter(User::provider_id.eq(&claims.sub)).first().await? {
        return Ok(user);
    }

    let Some(email) = claims.email.as_ref().map(|email| email.to_lowercase()) else {
        invalid!(id_token => "Your account has no email address.");
    };

    // The address alone doesn't prove that both accounts belong to one person.
    if User::query().filter(User::email.eq(&email)).exists().await? {
        invalid!(id_token => "You already have an account. Log in with your password.");
    }

    create!(User {
        name: claims.name.as_deref().unwrap_or(&email),
        email: &email,
        email_verified_at: claims.email_verified.unwrap_or(false).then(laravel::now),
        password: laravel::str::random(40),
        provider_id: &claims.sub,
    })
    .await
}
```

The issuer, the client ID, and the address of the keys come from your provider. Its `/.well-known/openid-configuration` page lists the first and the last, and the issuer must match to the last slash. A user made this way gets a random password, and may set their own with your password reset page.

Add both routes next to your login routes:

```rust title="src/routes/web.rs"
route.get("/auth/mobile", mobile_sign_ins::create);
route.post("/auth/mobile", mobile_sign_ins::store);
```

Finally, the page passes the nonce to the provider, and posts the token. Android may close your app while the user is in the browser, so the page also asks for the result of a sign-in that finished in the meantime:

```tsx title="resources/js/pages/auth/Mobile.tsx"
import { router, usePage } from '@inertiajs/react';
import { native, type OAuthTokens } from '@lairport/core';
import { useEffect } from 'react';

function send(tokens: OAuthTokens | null) {
    if (tokens?.idToken) {
        router.post('/auth/mobile', { id_token: tokens.idToken });
    }
}

export default function Mobile({ nonce }: { nonce: string }) {
    const { errors } = usePage().props;

    useEffect(() => {
        native.oauth.pendingResult().then(send).catch(console.error);
    }, []);

    async function signIn() {
        send(
            await native.oauth.signIn({
                authorizeUrl: 'https://acme.us.auth0.com/authorize',
                tokenUrl: 'https://acme.us.auth0.com/oauth/token',
                clientId: 'k3Yb…',
                scopes: ['openid', 'profile', 'email'],
                params: { nonce },
            }),
        );
    }

    return (
        <>
            <button onClick={() => signIn().catch(console.error)}>Sign in with Acme</button>
            {errors.id_token && <p>{errors.id_token}</p>}
        </>
    );
}
```

## OAuth and Deep Links

When a sign-in flow leaves your app, it returns through a deep link. To enable deep links, add a custom scheme or the hosts of your universal links to the `deep_links` section of your `lairport.toml` file. The `deep-link` plugin is enabled for you automatically:

```toml title="lairport.toml"
[deep_links]
schemes = ["acme"]
hosts = ["acme.com"]
```

A link opens on the matching page of your app's server, keeping its query and fragment. `acme://receipts/42`, `acme:///receipts/42` and `https://acme.com/receipts/42` all open `/receipts/42`. Under `dev`, that page loads from the dev server on your machine. To send an OAuth provider's callback back to the app, point it at `acme://oauth/callback`, or at a path on one of your app-link hosts. A link that launches a closed app waits until the first page loads, so the sign-in completes even on a cold start.

Prefer a path on an app-link host for the callback. Any app can claim the `acme` scheme, so another app on the phone could receive the link, with the sign-in code in it. A link to your own host goes only to your app, because the phone checks with your server first. The `oauth` plugin protects the code with PKCE, so an app that receives the link can't use it.

We confirmed this round trip on a phone: the sign-in page opened, and the callback returned the user to the app, signed in.

`sync` doesn't write the app link intent filters into `apps/native/gen/AndroidManifest.xml`. Tauri adds them when it builds the app, so if they're missing from that file after `sync`, that's expected.

### Returning Over HTTPS

The `oauth` plugin comes back to `acme://lairport/oauth`. If your provider accepts only `https` addresses, pass the plugin's address on the first host in `deep_links.hosts` that has no wildcard instead, and add it to the provider's allowed callback URLs. On an iPhone, this needs iOS 17.4 or later:

```ts
const tokens = await native.oauth.signIn({
    ...provider,
    redirectUri: (await native.oauth.redirectUri({ https: true })) ?? undefined,
});
```

Your server needs `oauth = true` under `[plugins]` in its `lairport.toml` first, because `lairport-laravel` then serves the page at `/lairport/oauth` and the association file that iOS checks. So deploy your server first, and release the app that signs in over `https` after it.

## Links in Emails

Your app's users also get emails, such as to verify their address or reset their password. Without further setup, those links open in the phone's browser. That browser doesn't share your app's login, so a verification link asks the user to log in again.

To open these links in your app, list the host of your server, your Apple team ID, and the fingerprints of the keys that sign your Android app:

```toml title="lairport.toml"
[deep_links]
hosts = ["acme.com"]
android_fingerprints = ["63:FA:16:..."]

[ios]
team_id = "ABCDE12345"
```

The host must be the one in the links. That is the host your user is visiting, or the one in `APP_URL` when a queued job makes the link. For an app on Google Play, use Google's app signing key, not your upload key. [Linking to Your App](/releasing-to-the-stores/#linking-to-your-app) shows where to find it.

Phones ask your server whether the app may open its links. `lairport-laravel` serves the answer for Android once `android_fingerprints` is set, and for iOS once `ios.team_id` is set. Without it, that phone keeps opening the links in the browser. Deploy your server, release a new build, and check both files on your live server:

```sh
lairport doctor --release
```

Some people open their email on a computer, so the link can't always reach the app. Keep a button on your "verify your email" page that checks again, as the starter kits do.

## Logging Out

Logging out ends the session on your server, but the phone may still hold things for that user: its push token, a login behind Face ID, or files. Clear them in one place, and call it from every "Log out" button. Keep the lines for the plugins your app has:

```ts title="resources/js/lib/log-out.ts"
import { router } from '@inertiajs/react';
import { native } from '@lairport/core';

async function deleteFiles() {
    for (const file of await native.files.list()) {
        if (!file.folder) await native.files.delete(file.path);
    }
}

/** Logs the user out, and clears what this phone keeps for them. `device` is the phone's push token. */
export async function logOut(device: string | null) {
    if (native.isMobile()) {
        const waiting = await native.offline.queued().catch(() => []);
        const question = 'Delete the changes that were not sent yet?';

        if (waiting.length > 0 && (await native.dialog.confirm(question, { okLabel: 'Delete', cancelLabel: 'Keep' }))) {
            await native.offline.clear().catch(console.error);
        }

        // One that fails doesn't stop the others, or the logout.
        await Promise.allSettled([
            native.push.unregister(),
            native.biometricLogin.disable(),
            native.secureStorage.forget('api_token'),
            native.db.wipe(),
            deleteFiles(),
        ]);
    }

    router.post('/logout', { device });
}
```

Requests that the user keeps stay on the phone, and are sent only after the same user logs in again. `db.wipe()` deletes the current database, so run your migrations again before the next query. `files.list()` covers the downloads. Delete a file in another folder, such as a recording, by the path you kept.

Your logout handler deletes the row of the push token in `device`, then logs the user out. The [Push Notifications](/push-notifications/#logging-out) guide shows that handler, and how a layout keeps the token. If your app doesn't send push notifications, leave out `device`.

If your pages share `auth.user`, as the starter kits do, the app also forgets each tab's history and its saved [native screens](/native-screens/#opening-without-a-connection) when the user changes.

### Staying Logged In on Other Devices

`auth.logout()` also ends "remember me" on the user's other devices, so logging out on a laptop logs them out of the app once its session expires. If you would like the other devices to stay logged in, call `logout_current_device` instead, which needs `laravel-rust` 0.4 or later:

```rust
auth.logout_current_device().await?;
```

## Shared and Lost Phones

When several people use one phone, clear everything in the list above at each logout. A session can also end without a logout, so the next person may find what the last one left. Keep these three habits:

- Name what you store after its user, such as `native.db.use('user-1')` for their database.
- Call `native.biometricLogin.disable()` when someone else logs in with a password, or the button still logs in the last user.
- With the `oauth` plugin, pass `prompt: 'login'` in `params`, so the provider asks for a password instead of using the last person's session.

You can't clear a lost phone from your server, but you can end its login. When the user changes their password with `auth.update_password`, every other device is logged out. To do the same without a new password, such as from your admin pages, add a method to your `User` model:

```rust title="src/models/user.rs"
use laravel::auth::RememberToken;
use laravel::db;
use laravel::model::update;

use crate::models::Device;

impl User {
    /// Logs the user out on every phone and browser, and stops their push notifications.
    pub async fn log_out_everywhere(mut self) -> laravel::Result<()> {
        let id = self.id;
        Device::query().filter(Device::user_id.eq(id)).delete().await?;

        // The remember cookies first, or one of them could start a new session in between.
        update!(self {
            remember_token: None::<RememberToken>
        })
        .await?;
        db::query!("delete from sessions where user_id = {id}").delete().await?;

        Ok(())
    }
}
```

The `Device` rows are the phones from the push guide, so a lost phone gets no more of the user's notifications. Leave that line out if your app doesn't send any. Deleting the sessions needs `SESSION_DRIVER=database`, the default of a new application. With another driver, an open session ends when the password changes, or after 120 minutes without a request.

What the app saved on the phone stays there, so keep little of it. The paid [`privacy-screen`](/native-plugins/#privacy-screen) plugin can lock the app after time away.

## Next Steps

Read [Native Plugins](/native-plugins/#premium-plugins) for the sign-in plugins in full, [Push Notifications](/push-notifications/) to register phones, and [Releasing to the Stores](/releasing-to-the-stores/) for the signing keys that your links need.
