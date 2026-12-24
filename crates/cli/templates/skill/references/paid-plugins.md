# Paid plugins

`secure-storage`, `biometric-login`, `sqlite`, `offline`, and the Alpha `privacy-screen` and `oauth` come from the `lairport` Cargo registry, which needs `lairport login` with a Starter or Pro plan.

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

## Secure storage

`native.secureStorage` keeps secrets, such as API tokens, in the Keychain or the Android Keystore.

## Biometric login

`native.biometricLogin` keeps a remember-me login behind Face ID or a fingerprint. It needs `permissions.biometrics`.

- `available()` is `false` on a phone with only a PIN, so offer it only when that is `true`.
- `enable()` works only after a login with remember me. Call it only when `remember` was checked, or check remember me by default in the app.
- Keep a visible Sign in with Face ID or fingerprint button on `/login`, for when the user dismisses the prompt that opens with the page.

## SQLite

`native.db` is a SQLite database on the phone. It throws in a browser, so call it only when `native.isNative()` is `true`.

## Offline requests

`native.offline` queues form requests while the phone is offline.

- Every caller of `native.offline.post()`, `put`, `patch`, and `delete` handles both results: `status: 'sent'` as usual, and `status: 'queued'` by telling the user it will send once they're back online, never silently.
- Pages that queue call `native.offline.sync()` when they mount. They subscribe with `native.offline.onSync(...)`, whose return value unsubscribes, and reload their props with `router.reload()` once it synced.
- Never call `router.reload()` or `router.visit()` after a `queued` result, only after `status: 'sent'` with `response.ok`. An Inertia request with no connection replaces the page with the offline page, which hides the queued message and its confirmation.
- For the same reason, a page that polls with `setInterval(() => router.reload(...))` skips the reload while `native.network.online()` is `false`.
- On the server, add `lairport::idempotent` to the web middleware, so a resent form runs once. A handler that can take longer than 15 seconds needs it, or a queued job, because the phone stops waiting then and sends the form again.
- A `failed` request whose `response.status` is 0 may have run on the server. Let the user decide before you call `native.offline.retry(id)`, which can save it twice.
- An app that logs in or out with its own `fetch` calls `native.offline.as(null)` before it, and after it `native.offline.as(user.id)`, or `as(null)` again when nobody is signed in. In between, requests wait on the phone with the reason `waiting`. An Inertia login needs none of this.

## Privacy screen (Alpha)

It needs `permissions.biometrics`, which `lairport install privacy-screen` adds.

- `native.privacyScreen.enable()` hides the app's pages in the app switcher, and in screenshots on Android.
- `lockAfter(seconds)` locks the app after that long away. `lockAfterIdle(seconds)` locks it after that long without a touch or keystroke while it stays open. The user unlocks it with Face ID, a fingerprint, or the passcode.
- Call them once, such as after login. Pair `onUnlock` with `native.biometricLogin.login` when the session may have ended.

## OAuth (Alpha)

`native.oauth.signIn({ authorizeUrl, tokenUrl, clientId, scopes })` signs in with a provider such as Auth0 or Entra ID in the system's sign-in sheet, with PKCE.

- It resolves the tokens, or `null` outside the phone app, so keep the web sign-in as the fallback.
- It needs a scheme in `deep_links.schemes`. `lairport install oauth` adds the app ID when the app has none.
- The provider must list `<scheme>://lairport/oauth` (`native.oauth.redirectUri()`) in its allowed callback URLs. Tell the user to add it.
- Send the `idToken` to your server to log the user in. Never trust it in the page.
