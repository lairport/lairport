# Paid plugins

The paid plugins come from the `lairport` Cargo registry, which needs `lairport login` with a Starter or Pro plan. `sqlite` and `offline` are in beta. `secure-storage`, `biometric-login`, `privacy-screen`, and `oauth` are in alpha: say so when you suggest one.

## Before you add one

- Run `lairport auth status --json`. `paid_plugins` says whether this machine can download them.
- Tell the user before you enable one with `lairport install <plugin>`.

## The app's own workspace

With a paid plugin on, `lairport sync` gives `apps/native` its own Cargo workspace and `Cargo.lock`, so the server builds without the registry. `lairport install` and `lairport upgrade` run it for you.

- Commit the changes to the root `Cargo.toml` and `Cargo.lock`, and all of `apps/native`, with its `Cargo.lock` and `.cargo/config.toml`.
- Run Cargo for the app in its folder: `cd apps/native && cargo check`, or `cargo test`. From the root, Cargo finds neither the package nor the registry. `cargo test -p shared` still runs at the root.
- `apps/native` can't use `workspace = true`, because it inherits nothing from the server's workspace.
- When something ties the two together, such as a `[patch]` in the root `Cargo.toml`, `sync` leaves `apps/native` where it is and warns why. The server's build then reads the registry too.

## Servers and CI

A machine that downloads the plugins without `lairport login` needs an API token with the `registry` scope, "Paid plugins only" in the dashboard. Ask the user to make it.

- In CI that has `lairport`, such as `.github/workflows/lairport.yml`, set it as the secret `LAIRPORT_CLOUD_TOKEN`.
- Where `lairport` isn't installed, such as on Laravel Cloud, set both of these. A server needs them only when `apps/native` stays in its workspace:
  - `CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token`
  - `CARGO_REGISTRIES_LAIRPORT_TOKEN`, the token

## Secure storage (Alpha)

`native.secureStorage` keeps secrets, such as API tokens, in the Keychain or the Android Keystore.

- Every script on your pages can read a secret without asking the user, and so can one someone injects. Keep long-lived tokens, such as refresh tokens, on your server. There is no option that asks for Face ID first: to keep a login behind it, use `native.biometricLogin`.
- On Android, `get` and `put` can reject with the code `keystore_unavailable` for a moment. The secret is kept, so try again, and don't treat the user as signed out.

## Biometric login (Alpha)

`native.biometricLogin` keeps a remember-me login behind Face ID or a fingerprint. It needs `permissions.biometrics`.

- `available()` is `false` on a phone with only a PIN, so offer it only when that is `true`.
- `enable()` works only after a login with remember me. Call it only when `remember` was checked, or check remember me by default in the app.
- Pass `enable(reason, { account: user.email })`, and show `account()` on the button, so people see whose login it is.
- Pass `login(reason, { verify: '/dashboard' })` a page that needs a login. A logout on another device can end this login too: on a `401` the app forgets it and `login` resolves `false`.
- `enableResult()` and `loginResult()` take the same arguments and say why it failed: `cancelled`, `notEnabled`, `notAvailable`, `lockedOut`, `rejected`, or `failed`.
- Call `disable()` when the user logs out for good, and `enable()` again when another user signs in.
- Keep a visible Sign in with Face ID or fingerprint button on `/login`, for when the user dismisses the prompt that opens with the page.

## SQLite

`native.db` is a SQLite database on the phone. It throws in a browser and in the desktop app, so call it only when `native.isMobile()` is `true`.

- The file is not encrypted, and every script on your pages can read it. Keep secrets out of it.
- When people share a phone, give each a database: ``await native.db.use(`user-${user.id}`)``, then `migrate()`, on each page load before any query. When `use` rejects, as in an older app, run no queries: the database from before is still open.
- `native.db.wipe()` deletes the current database, such as at logout. Migrate again before the next query.
- After you roll back a deploy, a phone can have migrations the page lacks. `migrate(migrations, { newer: 'throw' })` then rejects with a `NewerSchemaError`; by default it only warns in the console. So only add tables, and columns that are nullable or have a default.

## Offline requests

`native.offline` holds the requests of a page that is already open while the server can't take them, and sends them later, in order.

- Without a connection, a web page can't open: the app shows its offline page. A [native screen](device-apis.md#native-screens) with `save_offline = true` opens again, and its forms wait on the phone too. Don't promise the user more than that.
- Every caller of `native.offline.post()`, `put`, `patch`, and `delete` handles both results. `status: 'sent'` can be a refusal, such as a `422`, so check `response.ok`. For `status: 'queued'`, tell the user it will send later, never silently.
- A queued result's `reason` is `offline`, `signed-out` (ask the user to log in again), `server`, or `waiting`. The phone waits 15 seconds for an answer before it queues.
- Import `@lairport/core/react` or `@lairport/core/vue` in the app's entry file. Queued requests then go out by themselves, so don't call `native.offline.sync()` when a page mounts. Subscribe with `native.offline.onSync(...)`, whose return value unsubscribes, and reload the props with `router.reload()` once it synced.
- A request belongs to the user who made it, and is listed and sent only while they are signed in. The owner is the `auth.user.id` that the pages share. An app that shares the user another way calls `native.offline.as(user.id)` on each page load, and after each login and logout.
- List `failed` requests from `native.offline.queued()`, with a button for `retry(id)` and one for `forget(id)`. A request without an owner is listed as `failed` too.
- Before a logout, call `native.offline.clear()` only if the user agrees to lose what wasn't sent.
- Data with a `File` or `FormData` is refused. Send the text, then the file with `native.files.upload` while online. Don't queue passwords: the requests are not encrypted.
- Never call `router.reload()` or `router.visit()` after a `queued` result, only after `status: 'sent'` with `response.ok`. An Inertia request with no connection replaces the page with the offline page, which hides the queued message and its confirmation.
- For the same reason, a page that polls with `setInterval(() => router.reload(...))` skips the reload while `native.network.online()` is `false`.
- On the server, add `lairport::idempotent` to the web middleware, so a resent form runs once. A handler that can take longer than 15 seconds needs it, or a queued job, because the phone stops waiting then and sends the form again.
- Answer an offline request with JSON when you can. With `lairport::idempotent`, a redirect for a signed-in user counts as sent, so a handler or middleware that redirects to report a failure must answer `422` with the errors instead. Without the middleware, the page can't read a redirect: `response.ok` is `false`, or the queued request is `failed`, although the handler ran.
- A `failed` request whose `response.status` is 0 may have run on the server. Let the user decide before you call `native.offline.retry(id)`, which can save it twice.
- An app that logs in or out with its own `fetch` calls `native.offline.as(null)` before it, and after it `native.offline.as(user.id)`, or `as(null)` again when nobody is signed in. In between, requests wait on the phone with the reason `waiting`. An Inertia login needs none of this.

## Privacy screen (Alpha)

It needs `permissions.biometrics`, which `lairport install privacy-screen` adds.

- `native.privacyScreen.enable()` hides the app's pages in the app switcher, and in screenshots on Android.
- `lockAfter(seconds)` locks the app after that long away. `lockAfterIdle(seconds)` locks it after that long without a touch or keystroke while it stays open. The user unlocks it with Face ID, a fingerprint, or the passcode.
- Either lock also hides the app in the app switcher, and blocks screenshots on Android, without `enable()`.
- A lock needs a PIN or passcode on the phone. Without one, the app opens unasked.
- A locked app stays locked after a force quit. Passing `null` turns the locks off for the next time, but doesn't unlock an app that is locked.
- Call them once, such as after login. Pair `onUnlock` with `native.biometricLogin.login` when the session may have ended.

## OAuth (Alpha)

`native.oauth.signIn({ authorizeUrl, tokenUrl, clientId, scopes })` signs in with a provider such as Auth0 or Entra ID in the system's sign-in sheet, with PKCE.

- It resolves the tokens, or `null` outside the phone app, so keep the web sign-in as the fallback.
- It needs a scheme in `deep_links.schemes`. `lairport install oauth` adds the app ID when the app has none.
- The provider must list `<scheme>://lairport/oauth` (`native.oauth.redirectUri()`) in its allowed callback URLs. Tell the user to add it.
- Send the `idToken` to your server, which must verify it with `lairport::oauth::IdTokenVerifier` (the `oauth` feature of `lairport-laravel`) before it logs anyone in. A token that is only decoded lets anyone log in as anyone. Never trust it in the page.
- Make the nonce on the server, keep it in the session until a sign-in uses it, and pass it from the props as `params: { nonce }`. Refuse the sign-in when the session has none, because `verify` skips the check when it gets `None`. A nonce the page makes proves nothing.
- Call `native.oauth.pendingResult()` when the login page mounts, and send its tokens as after `signIn`. Android can close the app during a sign-in, and this gives the tokens once.
- `native.oauth.signOut({ clientId, revocationUrl, refreshToken, endSessionUrl, idToken })` revokes the refresh token, opens the provider's logout page, or both. It doesn't log the user out of your app, so post to your logout route too.
- For a provider that only takes https, pass `redirectUri: await native.oauth.redirectUri({ https: true })`. It needs a host in `deep_links.hosts`, and iOS 17.4.
