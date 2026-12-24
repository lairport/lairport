# Native Plugins

## Introduction

Native features like haptics, Face ID, and notifications are provided by Tauri v2 plugins. Adding one to your app doesn't require any Swift, Kotlin, or JSON; you simply enable it in the `plugins` section of your `lairport.toml` file:

```toml title="lairport.toml"
[plugins]
haptics = true
biometric = true

[permissions]
biometrics = "Unlock Acme with Face ID & Touch ID."
```


The next time you run `lairport sync`, or `dev` or `build`, the plugin's crate is added to `apps/native/Cargo.toml`, registered in `src/plugins.rs`, and granted its default permissions.

You may skip the edit for any feature. `lairport install <feature>` adds the `[plugins]` line for you, adds a `[permissions]` entry with a default sentence when the feature needs one, and runs `sync`. Change that sentence to tell your users why your app needs the permission.

## Installing Features

The `install` command adds a feature to your app. Run it with no name to list every feature, grouped by what it does:

```sh
lairport install
```

The groups are these:

| Group | Features |
| --- | --- |
| Navigation | `tabs`, `header`, `offline-page` |
| Notifications | `push-notifications`, `notification` |
| Camera and microphone | `camera`, `barcode-scanner`, `microphone` |
| Sign-in | `biometric` |
| Sharing and links | `share`, `browser`, `clipboard-manager`, `transfer`, `review` |
| Device | `haptics`, `geolocation`, `keyboard`, `device`, `store`, `media` |
| Paid, with a Starter plan | `biometric-login`, `privacy-screen`, `oauth`, `secure-storage`, `sqlite`, `offline` |

To add more than one feature at a time, name them all, such as `lairport install camera share`.

### Choosing Features During Setup

When you run `lairport init` in a terminal, it asks whether to add six features that most apps want: `tabs`, `header`, `push-notifications`, `camera`, `share`, and `biometric`. Press the space bar to pick a feature, and Enter to go on. The `--with` option takes any feature from the list, so `lairport init --with tabs,camera` adds two of them without a prompt.

## Available Plugins

The following official plugins are available today:

| Plugin | Provides |
| --- | --- |
| `barcode-scanner` | QR and barcode scanning. |
| `biometric` | Face ID, Touch ID, and fingerprint prompts. |
| `browser` | Web pages over your app, in a Custom Tab or a Safari view. See [In-App Browser](/in-app-browser/). Alpha |
| `camera` | Photos and videos from the camera and the photo library. See [Camera and Photos](/camera/). Alpha |
| `clipboard-manager` | Reading and writing the clipboard. |
| `deep-link` | Handling deep links. |
| `device` | An ID for this install, the model, the battery, the flashlight, and your app's page in Settings. See [The Device](/device/). Alpha |
| `dialog` | The system's alert and confirm dialogs, for `native.dialog`. Every app has it. |
| `geolocation` | The device's location. |
| `haptics` | Vibration and haptic feedback. |
| `keyboard` | Hearing the keyboard open and close, and hiding it. See [The Keyboard](/keyboard/). Alpha |
| `media` | Audio that keeps playing in the background, such as podcasts and music, with controls on the lock screen and in the notification. See [Playing Media](/media/). Alpha |
| `microphone` | Recording from the microphone, with pause, resume, and a level meter. Needs `permissions.microphone`. See [The Microphone](/microphone/). Alpha |
| `notification` | Local notifications. For remote push through APNs or Firebase, see [Push Notifications](/push-notifications/). |
| `opener` | Opening links in other apps, for `native.opener`. Every app has it. |
| `os` | The operating system's version, architecture, and locale, for `native.os`. Every app has it. |
| `review` | The store's own review prompt: Google Play's in-app review on Android and StoreKit's on iOS. See [Store Reviews](/reviews/). Alpha |
| `share` | Sharing files through the system share sheet. See [Sharing](/sharing/). Alpha |
| `store` | A persistent key-value store. |
| `transfer` | Downloads and uploads with progress, through Tauri's upload plugin. See [Uploads and Downloads](/transfers/). Alpha |

The [configuration](/configuration/#plugins) documentation describes each of them in detail. To call them from your pages, use the [JavaScript adapter](/js-adapter/).

Three of these plugins come with every app, so you never add a `[plugins]` line for them: `dialog`, `opener`, and `os`. Use them with `native.dialog.alert()` and `native.dialog.confirm()`, `native.opener.open()`, and `native.os.version()`, `native.os.arch()`, and `native.os.locale()`.

The `browser`, `camera`, `device`, `keyboard`, `media`, `microphone`, `review`, and `share` plugins are free. They are licensed under MIT or Apache-2.0, at your option, like Tauri's own plugins. That license applies from `0.1.0-alpha.2` of each plugin, which ships with 0.6.1. Earlier releases keep the Lairport Source License, as described in [Licensing](/licensing/).

Any Tauri 2 app may use the `browser`, `camera`, `keyboard`, `media`, `microphone`, `review`, and `share` plugins without Lairport. Each has its own JavaScript package for that, such as `@lairport/plugin-camera`, and its README on crates.io shows how to add it. In a Lairport app, you need none of them: `@lairport/core` already calls every plugin.

## Adding a Plugin to a Released App

A plugin is part of the build, so the apps people already have don't get it when you deploy. Release the new build first, and check for the plugin in your pages until the older versions are gone:

```js
if (native.supports('review')) {
    await native.review.request();
}
```

The [Updating Installed Apps](/updating-installed-apps/) guide explains the order, and what the check answers in apps built before Lairport 0.14.

## Plugin Permissions

Some plugins, such as `biometric`, `barcode-scanner`, `geolocation`, and `notification`, need a matching entry in the `permissions` section. Each permission's text is the sentence iOS shows your users when it asks, so you should explain plainly why your app needs it:

```toml title="lairport.toml"
[permissions]
camera = "Scan receipts to attach them to expenses."
```

If you forget a permission, don't worry. The `config check` command will tell you exactly which one is missing:

```sh
lairport config check
```

## Using the Camera

The `camera` plugin takes photos and videos, and picks them from the photo library, handing each one to your page as a `File` you may upload with an Inertia form:

```js
const photo = await native.camera.takePhoto({ maxSize: 2000 });
```

The [Camera and Photos](/camera/) guide covers it in full.

If you only need a quick photo, a file input with the `capture` attribute also opens the phone's camera, with no plugin at all:

```html
<input type="file" accept="image/*" capture="environment" />
```

For a live preview, such as a custom scanner view, you may use `navigator.mediaDevices.getUserMedia` instead. It works in release builds, but not in `dev`, because `dev` loads your pages over plain `http://`. See [running your app](/running/) for details.

Either way, add a `camera` entry to the `permissions` section. On iOS, its text is the prompt your users see. On Android, `lairport sync` also declares the camera intents the app needs; without them, Android 11 and later open the photo picker instead of the camera.

## The Native Tab Bar

Every app has a native tab bar on iOS and Android, which you define with `[[tabs]]` in your `lairport.toml` file. The tab bar shows only on pages under a tab's path, so it stays hidden on pages such as the login page. Tapping the current tab reloads it, and on Android it hides while the keyboard is open.

To start with a tab bar, run `lairport install tabs`. It adds a Home tab at `/dashboard` and a Settings tab at `/settings`, and you point each tab's `path` at a page your app has.

## The Native Header

The native header is a title bar that the app draws above each page, in the splash screen's colors. It shows the page's title, which you set with Inertia's `<Head title>`, and a back button on a page you reached from another page. A tab's own page has no back button.

To turn the header on, add a `[header]` table to `lairport.toml`. The table has no keys yet, so an empty one is enough. Rules hide the header on individual pages, such as the login page, which has its own branding:

```toml
[header]

[[rules]]
patterns = ["^/login$"]
header = false
```

Rules apply in order, so a later rule overrides an earlier one. On iOS, `large_title = true` in a rule shows that page's title large, as the top page of an iOS app does.

To add links to the header's menu, such as Help, add a `[[menu]]` table for each one. Each link needs a `title`, a `path` to a page, and an `icon` from the same built-in icons that `[[tabs]]` uses. On Android the first links show as icons when they fit, and the rest open from the overflow menu. On iOS they open from a menu button. The menu needs `[header]`:

```toml
[[menu]]
title = "Help"
path = "/help"
icon = "chat"
```

The app tells your server that it draws the header, so a layout can leave out its own. [Using the Native Chrome](/js-adapter/#using-the-native-chrome) shows how to read that in your pages.

The header is stable on Android. On iOS it is beta. Your server needs `lairport` 0.2.1 or newer to read `[header]` and `[[menu]]`.

## Premium Plugins

Six paid plugins add features that the free plugins don't cover. They come with a [Lairport Cloud](/cloud-services/) plan: Starter includes all of them, and the free plan includes none of them. Biometric login, secure storage, the privacy screen, and OAuth are in alpha, and offline and SQLite are in beta. Try them in a test app first, and expect their settings to change before they are stable.

| Plugin | Provides | Stage |
| --- | --- | --- |
| `biometric-login` | Signs people back in with Face ID, Touch ID, or a fingerprint. | Alpha |
| `secure-storage` | Keeps tokens and secrets in the iOS Keychain and the Android Keystore. | Alpha |
| `offline` | Holds requests made offline on the phone, and sends them once it's back online. | Beta |
| `sqlite` | A local SQLite database, with migrations. | Beta |
| `oauth` | Signs people in with an OAuth provider, such as Auth0, Cognito, or Entra ID, in the system browser. | Alpha |
| `privacy-screen` | Hides the app in the app switcher, and locks it after time away or idle. | Alpha |

> **Caution**
>
> The premium plugins come with the Starter plan, which you can buy in the dashboard once Lairport Cloud billing is open. Until then, the steps below show how each plugin works.

To use one, sign in with your cloud account, then enable the plugin. `lairport login` prints a code to approve at app.lairport.app/activate, and saves the token in `~/.lairport/cloud.json`, readable only by you. `lairport logout` revokes the token in Lairport Cloud and deletes that file. If the cloud can't be reached, it still deletes the file and warns you that the token stays valid until you revoke it in the dashboard.

```sh
lairport login
lairport install offline
```

The `install` command turns the plugin on in `lairport.toml`, and `sync` writes the plugin's registry into your app's `.cargo/config.toml`. Your sign-in gives your machine the token Cargo needs. Then run `dev` or `build` as usual. In CI, set `LAIRPORT_CLOUD_TOKEN` to an API token from your dashboard instead of signing in.

Cargo reads the registry for your whole workspace, so your server's own build needs it too, even though the server never uses the plugin. A host that builds your server without `lairport` installed, such as Laravel Cloud, can't run `lairport registry-token`, so give Cargo the token directly. Create a read-only API token in your dashboard, then add both of these variables to the server's environment:

```sh
CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token
CARGO_REGISTRIES_LAIRPORT_TOKEN=lrm_...
```

The token alone isn't enough: the `credential-provider` in `.cargo/config.toml` wins over it until the first variable replaces it.

Biometric login needs a fingerprint or a face enrolled on the phone, so a phone with only a PIN can't use it. Show the option only when `available()` on `native.biometricLogin` returns `true`.

### Secure Storage

The `secure-storage` plugin keeps secrets in the Keychain and the Android Keystore. Store a token once, then read it back on the next launch, using the `native.secureStorage` methods:

```ts
import { native } from '@lairport/core';

await native.secureStorage.put('api_token', { value: token });

const saved = await native.secureStorage.get<{ value: string }>('api_token');

await native.secureStorage.forget('api_token');
```

### Biometric Login

The `biometric-login` plugin signs people back in with Face ID, Touch ID, or a fingerprint. Offer it after a login with "remember me", and check `available()` first, since a phone with only a PIN can't use it:

```ts
// After a login with "remember me":
if (await native.biometricLogin.available()) {
    await native.biometricLogin.enable('Use Face ID to log in to Acme');
}

// On the login page:
if (await native.biometricLogin.login('Log in to Acme')) {
    router.visit('/dashboard');
}

// When the user logs out:
await native.biometricLogin.disable();
```

### Privacy Screen

The `privacy-screen` plugin hides the app in the app switcher, and locks it after time away or idle. Turn it on, choose how long the app may be away before it locks, and listen for the unlock:

```ts
await native.privacyScreen.enable();
await native.privacyScreen.lockAfter(5 * 60);

const stop = native.privacyScreen.onUnlock(() => router.reload());

// Later, such as when the page unmounts:
stop();
```

If you would also like the app to lock while it stays open, after a while without a touch or a keystroke, pass the number of seconds to `lockAfterIdle`. The time keeps counting while the app is away, so it locks when it comes back after that long too:

```ts
await native.privacyScreen.lockAfterIdle(10 * 60);
```

### OAuth Sign-In

The `oauth` plugin signs people in with a provider such as Auth0, Cognito, or Entra ID, in the system browser. Name the provider's endpoints and your client ID, then send the identity token to your server. Add a scheme under `[deep_links]` in `lairport.toml` first, so the provider can send people back to the app:

```ts
const tokens = await native.oauth.signIn({
    authorizeUrl: 'https://acme.us.auth0.com/authorize',
    tokenUrl: 'https://acme.us.auth0.com/oauth/token',
    clientId: 'k3Yb…',
    scopes: ['openid', 'profile', 'email', 'offline_access'],
});

if (tokens) {
    router.post('/auth/mobile', { id_token: tokens.idToken });
}
```

The provider's endpoints must use `https`. Plain `http` works only for `127.0.0.1` and `localhost` on the phone itself.

### SQLite

The `sqlite` plugin gives the phone a local database. Describe each schema change as a named migration, which runs once, then query the database with the `native.db` methods:

```ts
await native.db.migrate({
    '2026_12_04_000000_create_drafts': 'CREATE TABLE drafts (id INTEGER PRIMARY KEY, title TEXT NOT NULL)',
});

const id = await native.db.insert('INSERT INTO drafts (title) VALUES (?)', ['Lunch']);
const draft = await native.db.selectOne<{ id: number; title: string }>('SELECT * FROM drafts WHERE id = :id', { id });
const drafts = await native.db.select('SELECT * FROM drafts ORDER BY id DESC');
```

Pages can't attach other database files or write SQLite's own schema tables, so make every schema change with `migrate`.

### Sending Requests Offline

The `offline` plugin holds the requests your pages make while the phone is offline, and sends them once it's back online. Send a request with `native.offline.post` or `put`, then check whether it went out or was queued. Call `sync()` once when the app starts, to send anything still waiting from the last launch:

```ts
native.offline.sync();

const result = await native.offline.post('/drafts', { title: 'Lunch' });

if (result.status === 'queued') {
    native.toast('Saved. It will sync when you are back online.');
} else if (result.response.ok) {
    router.reload({ only: ['drafts'] });
}

const stop = native.offline.onSync(({ failed }) => {
    if (failed > 0) router.visit('/drafts/failed');
});
```

Only reload the page after a request was sent. An Inertia request made while the phone is offline can't reach your server, so the app shows its offline page in place of yours, hiding the message that the request was saved. For the same reason, a page that refreshes itself on a timer should skip the refresh while `native.network.online()` returns `false`:

```ts
setInterval(() => {
    if (native.network.online()) router.reload({ only: ['messages'] });
}, 4000);
```

### Offline Requests

The `offline` plugin holds the requests your pages make while the phone is offline, and sends them once it's back online. A request whose response was lost may be sent twice, so your server should run it once. Add the free `idempotent` middleware to the `web` group in `src/app.rs`:

```rust
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(lairport::idempotent);
    });
})
```

The middleware runs a request that carries an `Idempotency-Key` header once. A key belongs to the session that sent it, or, for a request without a session, to its `Authorization` header, so one user never gets another user's response; a request with neither runs as usual. The first successful (`2xx`) response to a `POST`, `PUT`, `PATCH`, or `DELETE` request is kept for 24 hours, and a retry with the same key, method, path, and query string gets it back, with an `Idempotent-Replayed: true` header, instead of running your handler again. Sending the same key with a different body returns a `422`, so always send a new key with each new request. A retry that arrives while the first attempt is still running gets a `409`, which the offline plugin retries later. Redirects and error responses are not kept, so a retry runs again. `lairport install offline` prints the middleware line as a next step.

Turnkey premium plugins, such as in-app purchases with RevenueCat, Apple Pay and Google Pay, and background geolocation, are planned for a later release.

## Writing Your Own Plugins

When the built-in plugins don't cover what you need, you may write your own Tauri plugin with Swift and Kotlin. Custom native code requires Xcode or Android Studio on your machine.
