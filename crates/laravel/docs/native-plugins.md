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
| Navigation | `tabs`, `header`, `offline-page`, `native-screens` |
| Notifications | `push-notifications`, `notification` |
| Camera and microphone | `camera`, `barcode-scanner`, `microphone` |
| Sign-in | `biometric` |
| Sharing and links | `share`, `browser`, `clipboard-manager`, `transfer`, `review` |
| Device | `haptics`, `geolocation`, `keyboard`, `device`, `store`, `media`, `log`, `fs`, `sql`, `stronghold`, `nfc` |
| Network | `http`, `websocket` |
| Desktop | `autostart`, `cli`, `global-shortcut`, `persisted-scope`, `positioner`, `process`, `shell`, `updater` |
| Paid, with a Starter or Pro plan | `biometric-login`, `privacy-screen`, `oauth`, `secure-storage`, `sqlite`, `offline` |

To add more than one feature at a time, name them all, such as `lairport install camera share`.

### Choosing Features During Setup

When you run `lairport init` in a terminal, it asks whether to add six features that most apps want: `tabs`, `header`, `push-notifications`, `camera`, `share`, and `biometric`. Press the space bar to pick a feature, and Enter to go on. The `--with` option takes any feature from the list, so `lairport init --with tabs,camera` adds two of them without a prompt.

## Available Plugins

The following plugins are available today:


| Key | Provides | Maintained by | Stage | License | Platforms |
| --- | --- | --- | --- | --- | --- |
| `autostart` | Opens the desktop app when the user signs in to their computer, for `native.autostart`. It stays off until your page turns it on, so ask the user first. See [Opening the App at Login](/desktop-plugins/#opening-the-app-at-login). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `barcode-scanner` | QR and barcode scanning. Needs `permissions.camera`. See [Scanning Barcodes](/js-adapter/#scanning-barcodes). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `biometric` | Face ID, Touch ID, and fingerprint prompts. Needs `permissions.biometrics`. See [Access Control](/auth-and-security/#access-control). | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS |
| `biometric-login` | Signs users back in with Face ID, Touch ID, or a fingerprint after their session ends, for `native.biometricLogin`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. See [Biometric Login](#biometric-login). | Lairport | Alpha | Proprietary | iOS, Android |
| `browser` | An in-app browser for `native.browser`: web pages such as your terms open over the app, in a Custom Tab on Android and a Safari view on iOS. See [In-App Browser](/in-app-browser/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `camera` | Photos and videos from the camera and the photo library, for `native.camera` and `native.gallery`. The camera needs `permissions.camera`, and recording video on iOS also `permissions.microphone`. Picking from the photo library needs no permission, and saving to it needs `permissions.save_photos`. See [Camera and Photos](/camera/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `cli` | The options the desktop app was opened with, such as `--open /receipts`, for `native.cli`. Name them under `[[cli.args]]`. See [Reading Command Line Options](/desktop-plugins/#reading-command-line-options). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `clipboard-manager` | Read and write the clipboard. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `deep-link` | Handle deep links. Installed automatically when `[deep_links]` is set. See [OAuth and Deep Links](/auth-and-security/#oauth-and-deep-links). | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `device` | The device for `native.device`: an ID for this install, the model, the battery's level and charging, the flashlight, and opening the app's page in Settings. Needs no permission. See [The Device](/device/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `dialog` | The system's alert and confirm dialogs, for `native.dialog`. Every app has it, so you needn't set it. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `fs` | Reading and writing files in the app's own folder, for `native.files`, and on phones in its documents folder. On the desktop, also the files the user picks with `native.dialog`. See [Files](/files/#reading-and-writing-files). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `geolocation` | The device's location. Needs `permissions.location`. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android |
| `global-shortcut` | Keyboard shortcuts that work while another app is in front, on the desktop, for `native.shortcuts`. Each needs Ctrl, Alt, Cmd, or Super, unless it is a function or media key. See [Hearing Shortcuts in Other Apps](/desktop-plugins/#hearing-shortcuts-in-other-apps). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `haptics` | Vibration and haptic feedback. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android |
| `http` | Requests that the app sends itself, so the browser's cross-origin rules don't apply, for `native.http`. Pages reach their own server and `network.hosts`. See [Network Requests](/network-requests/). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `keyboard` | The on-screen keyboard for `native.keyboard`: when it opens and closes, its height, hiding it, and the bar above it on iOS. See [The Keyboard](/keyboard/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `log` | A log file on the device for what your pages and the app report, for `native.log`. See [Logging](/logging/). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `media` | Audio that keeps playing in the background, such as podcasts, music, and audiobooks, for `native.media`, with play, pause, and seek on the lock screen and in the notification. Adds the `audio` background mode to the iOS app. Needs no permission. See [Playing Media](/media/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `microphone` | Microphone recording for `native.microphone`: start, pause, resume, and stop, with the sound's level for a meter, saved as AAC in an `.m4a` file. Needs `permissions.microphone`. See [The Microphone](/microphone/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `nfc` | Reading and writing NFC tags on phones, for `native.nfc`. Needs `permissions.nfc`, and on iOS the NFC Tag Reading capability on your App ID. See [NFC Tags](/nfc/). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `notification` | Local notifications your page shows at once, with `native.notifications`. Push (APNs and FCM) is not included. Needs `permissions.notifications`. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `push-notifications` | Push notifications through Firebase on Android and APNs on iOS, for `native.push`. Needs `permissions.notifications`, and on Android your Firebase project's `resources/native/google-services.json`. See [Push Notifications](/push-notifications/). | Choochmeque (community) | Alpha | MIT | iOS, Android |
| `oauth` | Sign-in with an OAuth provider in the system's sign-in sheet, for `native.oauth`. The provider sends people back to `<scheme>://lairport/oauth`, so it needs `deep_links.schemes`. A paid plugin, from the `lairport` Cargo registry. See [OAuth Sign-In](#oauth-sign-in). | Lairport | Alpha | Proprietary | iOS, Android |
| `offline` | Requests made offline wait on the phone and are sent once it is back online, for `native.offline`. A paid plugin, from the `lairport` Cargo registry. See [Offline Requests](#offline-requests). | Lairport | Beta | Proprietary | iOS, Android |
| `opener` | Open links in other apps, for `native.opener`. Every app has it, so you needn't set it. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `os` | The operating system's version and architecture, and the user's locale, for `native.os`. Every app has it, so you needn't set it. | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `persisted-scope` | Keeps the files the user picked open to `fs` after the desktop app restarts. Needs `fs`. See [Keeping Picked Files Open](/files/#keeping-picked-files-open). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `positioner` | Moving the desktop app's window to a corner, an edge, or the center of the screen, for `native.window`. See [Moving the Window](/desktop-plugins/#moving-the-window). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `privacy-screen` | Hides the app in the app switcher, and on Android in screenshots, and locks it after time away until Face ID, a fingerprint, or the passcode unlocks it, for `native.privacyScreen`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. See [Privacy Screen](#privacy-screen). | Lairport | Alpha | Proprietary | iOS, Android |
| `process` | Quitting and restarting the desktop app, for `native.process`. See [Quitting and Restarting](/desktop-plugins/#quitting-and-restarting). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `review` | The store's own review prompt, for `native.review`: Google Play's in-app review on Android and StoreKit's on iOS. Needs no permission. See [Store Reviews](/reviews/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `secure-storage` | Secrets such as API tokens, kept in the iOS Keychain and the Android Keystore for `native.secureStorage`. Any script on your app's pages can read a plain secret, so keep long-lived tokens on your server where you can. A paid plugin, from the `lairport` Cargo registry. See [Secure Storage](#secure-storage). | Lairport | Alpha | Proprietary | iOS, Android |
| `share` | The system share sheet for text, links, and files, for `native.share`. Without it, `native.share` still shares text and links. See [Sharing](/sharing/). | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `shell` | Running the programs named under `[shell.commands]` on the user's computer, for `native.shell`. Every script on your pages can run them. Desktop only. See [Running Other Programs](/desktop-plugins/#running-other-programs). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `sql` | Local SQLite databases that aren't encrypted, for `native.sql`. For migrations and transactions, see the paid `sqlite`. See [Querying a Database](/local-databases/#querying-a-database). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `sqlite` | A local SQLite database with migrations, for `native.db`. It goes with the app's backups. A paid plugin, from the `lairport` Cargo registry. See [SQLite](#sqlite). | Lairport | Beta | Proprietary | iOS, Android |
| `store` | A persistent key-value store. See [Storing Small Values](/local-databases/#storing-small-values). | Tauri | Beta | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `stronghold` | Encrypted files of small values, for `native.vault`. Your page supplies the password, so a vault protects a lost or copied disk, but not against a script on your pages. See [Keeping Encrypted Values](/local-databases/#keeping-encrypted-values). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `transfer` | Downloads to a file and uploads from one, with progress, cancel and resume, for `native.files`. See [Files](/files/). | Tauri and Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `updater` | Updates the desktop app from your own server, for `native.updates`. Needs `updater.public_key`, which `lairport install updater` writes. Phones update through their stores. See [Updating Installed Apps](/desktop-apps/#updating-installed-apps). | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `websocket` | WebSocket connections that the app opens itself, so a page can send headers, for `native.websocket`. Pages reach their own server and `network.hosts`. See [Opening a WebSocket](/network-requests/#opening-a-websocket). | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |


The Maintained by column says who fixes a plugin when it breaks. Tauri's are the official plugins of the Tauri team, and Lairport's are our own. A community plugin comes from another author, so Lairport pins the version it has tested. The [Status](/status/) page explains the stages.

The [configuration](/configuration/#plugins) documentation describes the key of each one. To call them from your pages, use the [JavaScript adapter](/js-adapter/).

Three of these plugins come with every app, so you never add a `[plugins]` line for them: `dialog`, `opener`, and `os`. Use them with `native.dialog.alert()` and `native.dialog.confirm()`, `native.opener.open()`, and `native.os.version()`, `native.os.arch()`, and `native.os.locale()`.

The `browser`, `camera`, `device`, `keyboard`, `media`, `microphone`, `review`, `share`, and `transfer` plugins are Lairport's own, and they are free. For `transfer`, your app also gets Tauri's upload plugin, which older versions of `@lairport/core` call. They are licensed under MIT or Apache-2.0, at your option, like Tauri's own plugins. [Licensing](/licensing/) covers their first releases, and the plugins that other authors made.

Any Tauri 2 app may use the `browser`, `camera`, `device`, `keyboard`, `media`, `microphone`, `review`, and `share` plugins without Lairport. Each has its own JavaScript package for that, such as `@lairport/plugin-camera`, and its README on crates.io shows how to add it. In a Lairport app, you need none of them: `@lairport/core` already calls every plugin.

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

Your app shows a native tab bar on iOS and Android once you define `[[tabs]]` in your `lairport.toml` file. The tab bar shows only on pages under a tab's path, so it stays hidden on pages such as the login page. Tapping the current tab reloads it, and on Android it hides while the keyboard is open.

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

Six paid plugins, `biometric-login`, `secure-storage`, `privacy-screen`, `oauth`, `sqlite`, and `offline`, add features that the free plugins don't cover. They come with a [Lairport Cloud](/cloud-services/) plan: Starter includes all of them, and the free plan includes none of them. The table under [Available Plugins](#available-plugins) says what each one provides and its stage. Try them in a test app first, and expect their settings to change before they are stable.

> **Caution**
>
> The premium plugins come with the Starter plan, which you can buy in the dashboard once Lairport Cloud billing is open. Until then, the steps below show how each plugin works.

The paid plugins need Tauri 2.13 and Rust 1.92, or newer. To use one, sign in with your cloud account, then install the plugin:

```sh
lairport login
lairport install offline
```

`lairport login` prints a code to approve at app.lairport.app/activate. The `install` command checks that your plan includes the plugin before it changes your app, and stops with `paid::not_in_plan` when it doesn't. If you aren't signed in, or Lairport Cloud can't be reached, it warns you and goes on. It then turns the plugin on in `lairport.toml` and runs `sync`, and you run `dev` or `build` as usual.

If your plan ends after 12 months in a row, you keep every version published before that day, and Cargo can still download them. A shorter plan gives you 30 more days. [If Your Plan Ends](/licensing/#if-your-plan-ends) has the details.

### Keep the Server's Build Independent

Your server never uses a paid plugin, so its build shouldn't need the registry they come from. When you turn on your first paid plugin, `sync` therefore gives `apps/native` its own Cargo workspace:

- The root `Cargo.toml` lists `apps/native` under `exclude`, and no longer under `members`.
- `apps/native` gets its own `Cargo.lock`, with the versions your app already used.
- `apps/native/.cargo/config.toml` names the `lairport` registry, and keeps the build output in the `target` folder at the root.

Commit all of these files, including both `Cargo.lock` files. Your server then builds without a Lairport token, and so does everything else that only builds the server: Laravel Cloud, a Docker image, a pull request from a fork, and the machine of a web developer who has no Lairport account.

From then on, run your own Cargo commands for the app in its folder, where Cargo finds the registry:

```sh
cd apps/native && cargo test
```

Your server's tests, and `cargo test -p shared`, still run from the root. Turning the plugin off again keeps the two workspaces.

An app stays in one workspace when splitting it would break something. `sync` leaves it as it is and says why, in these cases:

- `apps/native/Cargo.toml` inherits a value with `workspace = true`. Replace each one with the value itself, and the next `sync` makes the split.
- The server's `Cargo.toml` has a `[patch]` or `[replace]` table, which works in one workspace only.
- The server's `members` also lists a crate inside `apps/native`.
- The server, or another crate in its workspace, uses the `lairport` registry itself.

To see which kind of app you have, run `lairport doctor`. Its `Server build` check says whether your server needs a token for the registry. If it does, and `lairport sync` can't make the split, give the server a token or vendor the plugins, as the next two sections explain.

### Tokens for Servers and CI

`lairport login` saves two tokens in `~/.lairport/cloud.json`, readable only by you: one for cloud builds, and one for Cargo that can only download paid plugins. Both end after 180 days, and then you sign in again. `lairport logout` revokes both and deletes the file. If the cloud can't be reached, it still deletes the file and warns you that the sign-in stays valid until you revoke it in the dashboard.

A server or a CI job can't approve a code, so it uses an API token instead. Create one on the dashboard's API tokens page with the "Paid plugins only" scope, which the CLI calls `registry`. It can download paid plugins and nothing else, and it doesn't end when it goes unused. Ask an owner of the account to create it: an owner's token belongs to the account, and stays when that person leaves. A token that a member creates ends when they leave.

#### In CI

In CI, only a job that compiles the native app needs the token. Save it as the secret `LAIRPORT_CLOUD_TOKEN`, and give it to the one step that downloads your crates, so that no other step or action can read it. This example is for GitHub Actions, in a job that has already installed `lairport`:

```yaml
- name: Download crates
  env:
      LAIRPORT_CLOUD_TOKEN: ${{ secrets.LAIRPORT_CLOUD_TOKEN }}
  run: cd apps/native && cargo fetch

- name: Check the app's Rust
  env:
      CARGO_NET_OFFLINE: 'true'
  run: cd apps/native && cargo check
```

The `.github/workflows/lairport.yml` file that `lairport init` writes already works this way. GitHub doesn't give your secrets to pull requests from forks. For those, and for Dependabot's, the workflow skips the steps that need the token and says so. To check Dependabot's pull requests too, add the token to your repository's Dependabot secrets as well.

#### On a Server With One Workspace

If your app stays in one workspace, the server's build reads the registry too. A host such as Laravel Cloud doesn't have `lairport`, so Cargo can't run `lairport registry-token` to get a token. Add both of these variables to the server's build environment, with a "Paid plugins only" token:

```sh
CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token
CARGO_REGISTRIES_LAIRPORT_TOKEN=lrm_...
```

The token alone isn't enough: the `credential-provider` in `.cargo/config.toml` wins over it until the first variable replaces it.

In a Dockerfile, pass the token as a build secret. An `ARG` or `ENV` would keep it in the image:

```dockerfile
RUN --mount=type=secret,id=lairport_token,env=CARGO_REGISTRIES_LAIRPORT_TOKEN \
    CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token \
    cargo build --release --locked
```

Then name the variable that holds the token when you build the image:

```sh
docker build --secret id=lairport_token,env=CARGO_REGISTRIES_LAIRPORT_TOKEN .
```

With one workspace, every web developer needs `lairport login` to build the server, a pull request from a fork can't build it at all, and one from Dependabot can only with the token in your Dependabot secrets. Vendoring the plugins solves all three.

### Vendoring the Paid Plugins

An app that stays in one workspace may keep a copy of the paid plugins in its own repository. Cargo then reads them from there, and the server builds without the registry or a token. The license lets you keep that copy in a private repository only, so don't do this in a public one.

First, on a machine that is signed in, list the crates that come from the registry:

```sh
grep -B 2 'registry.lairport.app' Cargo.lock
```

Next, let `cargo vendor` download the source of every crate your app uses, and keep only the folders of the crates in that list. This example is for an app with `offline`, which also uses `lairport-sqlite`:

```sh
cargo vendor target/vendor

rm -rf vendor && mkdir vendor
mv target/vendor/lairport-offline target/vendor/lairport-sqlite vendor/
rm -rf target/vendor
```

`cargo vendor` prints settings that replace each registry with the folder. Your app needs only the part for Lairport's registry, so add these lines to the `.cargo/config.toml` at the root, and keep the `[registries.lairport]` table that is already there:

```toml title=".cargo/config.toml"
[source.lairport-paid]
registry = "sparse+https://registry.lairport.app/cargo/index/"
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
```

Keep the name `lairport-paid`, which differs from the one Cargo prints. Lairport Cloud's builds use the same name, and Cargo refuses one registry under two names.

Cargo also refuses a vendored file that has changed, even in its line endings. New Laravel Rust apps ask Git to convert line endings, so turn that off for the folder in `.gitattributes`:

```text title=".gitattributes"
/vendor/** -text
```

Finally, commit the folder and the settings:

```sh
git add --force vendor
git add .cargo/config.toml .gitattributes Cargo.lock
git commit -m "Vendor the paid plugins"
```

If you build in Docker, copy `vendor` and `.cargo` into the image before `cargo build`. The `Server build` check of `lairport doctor` passes once the folder holds each paid plugin your server needs.

After an update to a paid plugin, Cargo says that it can't find the new version in `vendor`. Run the `cargo vendor` step again and commit the result.

If you would like a build that doesn't contact crates.io either, keep every folder that `cargo vendor` creates, and add the `[source.crates-io]` table it prints. The folder then takes about 1 GB.

### Secure Storage

The `secure-storage` plugin keeps small secrets on the phone, in the Keychain on iOS and encrypted with a key in the Android Keystore. Store a value once, then read it back on any later launch, using the `native.secureStorage` methods:

```ts
await native.secureStorage.put('door_code', '4821');

const code = await native.secureStorage.get<string>('door_code');

await native.secureStorage.forget('door_code');
```

This protects a secret from someone who copies the phone's files. It doesn't protect it from your own pages: every script on them can read a plain secret without asking the user, and so can a script that someone injects. Keep long-lived tokens, such as refresh tokens and API tokens, on your server. To keep a login behind Face ID, use [biometric login](#biometric-login) instead.

On Android, the Keystore can fail for a moment. `get` and `put` then reject with the code `keystore_unavailable`, and the stored secret is kept. Try again after a short wait, and don't treat the user as signed out:

```ts title="resources/js/lib/read-secret.ts"
import { native, NativeError } from '@lairport/core';

/** Reads a secret, and tries again when the phone can't read it for a moment. */
export async function readSecret(key: string, tries = 3): Promise<string | undefined> {
    try {
        return await native.secureStorage.get<string>(key);
    } catch (error) {
        if (tries <= 1 || !(error instanceof NativeError) || error.code !== 'keystore_unavailable') {
            throw error;
        }

        await new Promise((resolve) => setTimeout(resolve, 500));

        return readSecret(key, tries - 1);
    }
}
```

If the last try fails too, tell the user that the phone can't read the secret now, and offer a button that tries again.

### Biometric Login

The `biometric-login` plugin signs people back in with Face ID, Touch ID, or a fingerprint when their session has ended. It protects the login that "remember me" made, so offer it after a login with that box ticked. Without one, `enable()` rejects. A phone with only a PIN can't use it, so check `available()` first:

```ts
// After a login with "remember me". Someone else's login must not stay behind the button:
if ((await native.biometricLogin.account()) !== user.email) {
    await native.biometricLogin.disable();
}

if (await native.biometricLogin.available()) {
    await native.biometricLogin.enable('Use Face ID to log in to Acme', { account: user.email });
}
```

The phone keeps one login, and `account` says whose it is. On your login page, `account()` reads it back, so the button can say "Log in as taylor@example.com":

```tsx title="resources/js/components/biometric-login-button.tsx"
import { router } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function BiometricLoginButton() {
    const [enabled, setEnabled] = useState(false);
    const [account, setAccount] = useState<string | null>(null);
    const [message, setMessage] = useState<string>();

    useEffect(() => {
        native.biometricLogin.enabled().then(setEnabled).catch(console.error);
        native.biometricLogin.account().then(setAccount).catch(console.error);
    }, []);

    async function logIn() {
        const { ok, reason } = await native.biometricLogin.loginResult('Log in to Acme', { verify: '/dashboard' });

        if (ok) {
            router.visit('/dashboard');
            return;
        }

        if (reason === 'lockedOut') {
            setMessage('Too many tries. Log in with your password.');
        } else if (reason !== 'cancelled') {
            setMessage("That didn't work. Log in with your password.");
        }

        // A login that your server refused is forgotten, so the button goes away.
        setEnabled(await native.biometricLogin.enabled());
    }

    return (
        <>
            {enabled && (
                <button type="button" onClick={() => logIn().catch(console.error)}>
                    {account ? `Log in as ${account}` : 'Log in with Face ID or fingerprint'}
                </button>
            )}
            {message && <p>{message}</p>}
        </>
    );
}
```

The phone can't know that your server has ended a login. Pass `verify` with a page that needs a login, and the app asks your server before it answers. On a `401`, it forgets the login and gives the reason `rejected`. Without an answer, such as when the phone is offline, it keeps the login.

`loginResult()` and `enableResult()` say why a login did not go through. If you only need to know whether it did, `login()` and `enable()` take the same arguments and resolve `true` or `false`. These are the reasons:

| Reason | What happened |
| --- | --- |
| `cancelled` | The user closed the prompt. |
| `notEnabled` | No login is protected on this phone, or it was lost because a new face or fingerprint was enrolled. |
| `notAvailable` | The phone has no face or fingerprint enrolled, or this isn't the phone app. |
| `lockedOut` | Too many tries failed, so the phone refuses more for now. |
| `rejected` | Your server no longer accepts the login. Only `loginResult` with `verify` gives it. |
| `failed` | Anything else. `message` may hold the phone's own text. |

When the user logs out, forget the login on the phone before you post to your logout route:

```ts
await native.biometricLogin.disable();

router.post('/logout');
```

On your server, `auth.logout()` ends the remembered login on every device, so logging out on a laptop also ends the one behind Face ID on the phone. `auth.logout_current_device()` ends only the login of the device that asks. [Staying Logged In on Other Devices](/auth-and-security/#staying-logged-in-on-other-devices) shows how to use it.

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

Either lock also hides the app in the app switcher, without `enable()`. On Android, `enable()` and both locks block screenshots and screen recordings too, so your users can't take a screenshot of a receipt to send to someone.

A lock needs a PIN or passcode on the phone. Without one there is nothing to ask for, and the app opens unasked.

A locked app stays locked when the user force quits it and opens it again. Passing `null` to `lockAfter` and `lockAfterIdle` turns the locks off for the next time, but it doesn't unlock an app that is locked. Only the user does that. The lock covers the screen, and doesn't end the session on your server.

### OAuth Sign-In

The `oauth` plugin signs people in with an OAuth provider, in the system browser and with PKCE. Add a scheme under `[deep_links]` in `lairport.toml` first, so the provider can send people back to the app. Then add the address that `native.oauth.redirectUri()` gives, such as `acme://lairport/oauth`, to the provider's allowed callback URLs.

Name the provider's endpoints and your client ID, and post the ID token to your server. The `nonce` is a random value that your server made and shares with the page:

```ts
const tokens = await native.oauth.signIn({
    authorizeUrl: 'https://acme.us.auth0.com/authorize',
    tokenUrl: 'https://acme.us.auth0.com/oauth/token',
    clientId: 'k3Yb…',
    scopes: ['openid', 'profile', 'email'],
    params: { nonce },
});

if (tokens) {
    router.post('/auth/mobile', { id_token: tokens.idToken });
}
```

> **Caution**
>
> Anyone can post to that route. A token that your server decodes but doesn't verify lets anyone log in as anyone.

Your server checks the token with `lairport::oauth::IdTokenVerifier`, which needs the `oauth` feature of `lairport-laravel` in your `Cargo.toml`. It keeps the nonce in the session until a sign-in uses it, so the page can try again. [Verifying a Provider's Sign-In](/auth-and-security/#verifying-a-providers-sign-in) shows the feature, the full handler, and the page.

`signIn` resolves `null` when the user closes the sign-in page, and in a browser and the desktop app, where you sign people in on the web instead.

The provider's endpoints must use `https`. Plain `http` works only for `127.0.0.1` and `localhost` on the phone itself.

#### When the User Leaves the Sign-In

Some people leave the sign-in page to read a code in their email or an authenticator app. On Android, two things can happen then.

If they come back with a tap on your app's icon, Android closes the sign-in page, and the app opens it again from the start. The sign-in goes on, but a code they were sent for the first page may not work anymore.

If Android closes your app in the meantime, the page that called `signIn` is gone. The app finishes the sign-in when the provider sends the user back, up to 10 minutes after it began, and holds the tokens for `pendingResult()`. Call it when your login page mounts, and post the tokens in the same way:

```ts
useEffect(() => {
    native.oauth
        .pendingResult()
        .then((tokens) => {
            if (tokens) router.post('/auth/mobile', { id_token: tokens.idToken });
        })
        .catch(console.error);
}, []);
```

It gives the tokens once, and `null` when there are none. On an iPhone it always resolves `null`.

#### Coming Back Over HTTPS

Some providers accept only `https` callback URLs. Add your server's host to `hosts` under `[deep_links]`, then pass the address on that host as `redirectUri`:

```ts
const redirectUri = await native.oauth.redirectUri({ https: true });

if (redirectUri) {
    const tokens = await native.oauth.signIn({ ...provider, redirectUri });
}
```

The address is `https://acme.com/lairport/oauth`, on the first of your `hosts` that has no wildcard. Add it to the provider's allowed callback URLs. On an iPhone it needs iOS 17.4 or later, and `signIn` rejects with the code `https_redirect_unsupported` before that.

Deploy your server before a provider sends anyone to that address. It must run version 0.14 or later of `lairport-laravel`, with `oauth = true` under `[plugins]` in its `lairport.toml`. It then serves a page at `/lairport/oauth`, for a phone that opens the address in the browser instead of your app. The page has an "Open the app" link, which finishes the sign-in.

#### Signing Out

Logging out of your app doesn't log the user out at the provider, so the next sign-in may go through without a password. To end the provider's session too, open its logout page with `signOut`, then log out of your app:

```ts
await native.oauth
    .signOut({
        clientId: 'k3Yb…',
        endSessionUrl: 'https://acme.us.auth0.com/oidc/logout',
    })
    .catch(console.error);

router.post('/logout');
```

The logout page sends people back to the same address as the sign-in. Register it with the provider as an allowed logout URL as well, or the user stays on the provider's page. Pass `redirectUri` here too if you sign in over `https`, and `idToken` if your provider asks for it.

If the page holds a refresh token, pass it as `refreshToken` with the provider's `revocationUrl`, and `signOut` revokes it first. If that fails, it rejects, and the logout page doesn't open. It resolves `false` when the user closes the logout page.

On a phone that people share, don't rely on the logout alone. Ask the provider for the password at each sign-in, with `prompt`:

```ts
const tokens = await native.oauth.signIn({ ...provider, params: { nonce, prompt: 'login' } });
```

#### Which Providers Work

The plugin uses the authorization code flow with PKCE, for an app that is registered as a native or public client. We have tested it only against a small provider of our own, and have no recorded test with a real one yet. Try yours in a test app before you depend on it.

It doesn't work with Google directly on Android, because Google doesn't accept a custom scheme there and wants its own sign-in library. Put a broker between them, a provider that offers Google as one of its logins, or follow the Google recipe in [Social Sign-In](/social-sign-in/#sign-in-with-google).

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

The database files are not encrypted. They go with the phone's backups, and any script on your app's pages can read all of them, whichever user they belong to. Keep passwords, tokens, and other secrets out of them.

#### A Database for Each User

When people share a phone, give each of them a database of their own. Call `use` with a name, then `migrate`, because a new database is empty. The app goes back to the default database when it restarts, so do both on each page load, before any query:

```ts title="resources/js/lib/database.ts"
import { native } from '@lairport/core';

const migrations = {
    '2026_12_04_000000_create_drafts': 'CREATE TABLE drafts (id INTEGER PRIMARY KEY, title TEXT NOT NULL)',
};

/** Opens the user's database. Await it on each page before the first query. */
export async function openDatabase(user: { id: number }): Promise<void> {
    await native.db.use(`user-${user.id}`);
    await native.db.migrate(migrations);
}
```

If `use` rejects, such as in an app you released before Lairport 0.14, the database from before is still in use. Don't run any query then, or one user sees another's rows. `native.db.use(null)` goes back to the default database.

A name may have letters, digits, `-`, and `_`. Two names that differ only in case, such as `user-Ab` and `user-aB`, are one file on a disk that ignores case, as on most Macs, where the iOS Simulator keeps its files. So build names from an ID that doesn't depend on case.

To delete the current database with all its rows, such as at logout, call `wipe`. Rows that your server doesn't have yet are lost, so send them first. The next query opens a new, empty database, so migrate again before it:

```ts
await native.db.wipe();
```

#### Changing the Schema Later

Your pages change with each deploy, but the database stays on the phone. If you roll back a deploy, the older pages meet the newer database. So a migration should only add tables, or columns that are nullable or have a default, and the release before it still works. When a column is no longer used, drop it some releases later.

There is no down step. To undo a change, add another migration.

By default, `migrate` ignores migrations that the phone has and the page doesn't, and warns in the console. If your pages can't work with a newer database, pass `newer: 'throw'`, and ask the user to reload:

```ts
import { native, NewerSchemaError } from '@lairport/core';

export async function migrate(migrations: Record<string, string>): Promise<void> {
    try {
        await native.db.migrate(migrations, { newer: 'throw' });
    } catch (error) {
        if (error instanceof NewerSchemaError) {
            await native.toast('This page is out of date. Close the app and open it again.');
        }

        throw error;
    }
}
```

Foreign keys are on for your queries and off during a migration, so you may rebuild a table without losing the rows that point at it. Write the new table's `CREATE TABLE` in full, because `CREATE TABLE ... AS SELECT` doesn't copy the primary key. This also means that `ON DELETE CASCADE` does nothing in a migration. One that deletes a parent row must delete its child rows too, or it is rolled back.

### Offline Requests

The `offline` plugin holds the requests your pages make on the phone while your server can't take them, and sends them later, in order. Add the free `idempotent` middleware to the `web` group in `src/app.rs` first, so your server runs a request that is sent twice only once:

```rust
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(lairport::idempotent);
    });
})
```

Then import the adapter in your app's entry file, so every page sends what still waits, such as from the last launch. In a Vue app, import `@lairport/core/vue` instead:

```tsx title="resources/js/app.tsx"
import '@lairport/core/react';
```

Now send a request with `native.offline.post`, `put`, `patch`, or `delete`. The result says whether your server answered, or the request waits on the phone and why:

```ts
const result = await native.offline.post('/drafts', { title: 'Lunch' });

if (result.status === 'queued') {
    const messages = {
        offline: "Saved. It will send when you're back online.",
        'signed-out': 'Saved. Log in again to send it.',
        server: "Saved. The server can't take it now, so it will send later.",
        waiting: 'Saved. It will send after the ones before it.',
    };

    native.toast(messages[result.reason]);
} else if (result.response.ok) {
    router.reload({ only: ['drafts'] });
} else {
    native.toast('The draft was not saved. Check it and try again.');
}
```

A `sent` result means that your server gave its final answer, which may be a refusal such as a `422`, so always check `response.ok`. A request that gets no answer within 15 seconds is queued with the reason `offline`. If your handler takes longer than that, move the work to a queued job.

Requests go out by themselves while the app is open: when it starts or comes back to the screen, when the connection returns, and while requests wait, first after 5 seconds and then less often, up to every 5 minutes. If your server sends a `Retry-After` header, the app follows it. You don't need to call `native.offline.sync()`, unless your app doesn't use Inertia; then call it once when the app starts. You may also call it from a "Send now" button. It resolves how many requests were `sent`, `failed`, and are still `pending`, and `blocked` holds the request that the others wait for, or `null`.

To refresh a page after its requests went out, listen with `onSync`. It calls you after every `sync()` your page makes, and after an automatic sync that sent a request or marked one as failed:

```ts
const stop = native.offline.onSync(({ sent, failed }) => {
    if (failed > 0) router.visit('/drafts/failed');
    else if (sent > 0) router.reload({ only: ['drafts'] });
});

// Later, such as when the page unmounts:
stop();
```

Only visit another page after a request was sent. A visit made while the phone is offline can't reach your server, so the app shows its offline page in place of yours, hiding the message that the request was saved. A `router.reload()` that fails leaves the page as it is, but a page that refreshes itself on a timer should still skip the refresh while `native.network.online()` returns `false`:

```ts
setInterval(() => {
    if (native.network.online()) router.reload({ only: ['messages'] });
}, 4000);
```

In a browser and in the desktop app nothing is queued, and each request is sent right away.

#### Shared Phones and Logging Out

A request belongs to the user who made it. It is listed and sent only while that user is signed in, so on a shared phone it never goes out as the next user. Lairport reads the user from the `auth.user.id` that your pages share, as the starter kits do.

If your app shares the user another way, name the user with `native.offline.as` on each page load, and again after each login and logout. It wins over `auth.user` until the next full page load:

```ts
native.offline.as(user.id);
```

An Inertia login needs nothing more. If you log people in with your own `fetch`, call `as(null)` before it, so nothing goes out while the session changes hands, then name the new user:

```ts
native.offline.as(null);

const response = await fetch('/login', { method: 'POST', headers, body: JSON.stringify(form) });

native.offline.as(response.ok ? (await response.json()).id : null);
```

When a user logs out, their requests stay on the phone until they log in again. If they would rather not keep them, call `clear()` before the logout request. It deletes the user's requests and those with no owner, and leaves other users' requests alone. The work is lost for good, so ask first. The confirmation needs `dialog = true` under `[plugins]`:

```ts
const waiting = await native.offline.queued();

if (waiting.length > 0 && (await native.dialog.confirm('Delete the changes that were not sent yet?', { okLabel: 'Delete', cancelLabel: 'Keep' }))) {
    await native.offline.clear();
}

router.post('/logout');
```

The requests are not encrypted on the phone, so don't queue passwords or other secrets.

#### When a Request Fails

A queued request that your server refuses, such as with a `422`, a `403`, or a `404`, is marked `failed`, and the next one goes out. A `401`, an expired CSRF token, a `409`, `426`, or `429`, and a server that is away with a `502`, `503`, or `504` are not refusals: the request waits, and so do the ones after it. Any other `5xx`, such as a `500`, also waits at first. After 8 in a row, over at least an hour, the request is marked `failed`, so one broken request can't block the rest.

A failed request stays on the phone until someone decides. List them with `queued()`, send one again with `retry(id)`, or drop it with `forget(id)`:

```tsx
import { native, type OfflineRequest } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function FailedRequests() {
    const [failed, setFailed] = useState<OfflineRequest[]>([]);

    async function refresh() {
        setFailed((await native.offline.queued()).filter(({ status }) => status === 'failed'));
    }

    useEffect(() => {
        void refresh();

        return native.offline.onSync(() => void refresh());
    }, []);

    return failed.map(({ id, data, response }) => (
        <div key={id}>
            <p>{JSON.stringify(data)}</p>
            {response?.status === 0 && <p>The server may have saved this already.</p>}
            <button onClick={() => native.offline.retry(id).then(refresh)}>Send Again</button>
            <button onClick={() => native.offline.forget(id).then(refresh)}>Delete</button>
        </div>
    ));
}
```

The `response` of a request holds your server's last answer. A `status` of `0` means the page couldn't read the answer: it was a redirect, or your handler took too long. The handler may have run, so let the user decide before you send the request again.

A request that was made while nobody was signed in, or before Lairport 0.14, has no `owner`. While a user is signed in it is listed as `failed` and is not sent, and `retry(id)` sends it as that user. If an older version sent it and got a redirect, your server may have saved it already, so a retry can save it twice.

#### What Works Without a Connection

A web page needs your server to open, so without a connection the app shows its offline page. A page that is already open keeps working, and its `native.offline` requests wait on the phone.

A [native screen](/native-screens/#opening-without-a-connection) with `save_offline = true` in its rule opens again without a connection, and with the `offline` plugin its forms wait on the phone too. The app says "Saved. It will send when you're back online.", and the form goes out when the app next opens a page of your server. Such a form belongs to the user you named with `native.offline.as`, or else to the page's `auth.user`. A form with files, or on a page that names no user, asks the user to connect first. These forms usually answer with a redirect, so their routes need `lairport::idempotent`.

`native.offline` sends JSON, so it refuses a `File`, a `Blob`, or a `FormData` anywhere in the data, in a browser too. Save the text offline, then upload the file with [`native.files.upload`](/files/#uploading-files) while the phone is online. It needs `transfer = true` under `[plugins]`:

```ts
const result = await native.offline.post('/receipts', { title });

if (result.status === 'sent' && result.response.ok) {
    const { id } = await result.response.json();
    await native.files.upload(`/receipts/${id}/photo`, photo, { field: 'photo' });
}
```

A request may arrive hours after it was made, and the last one to arrive wins. If someone else may have changed the record in the meantime, send the `updated_at` that the page showed, and refuse the request when the record has a newer one:

```rust title="src/http/handlers/drafts.rs"
use laravel::auth::Authenticated;
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Draft, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDraft {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    updated_at: Timestamp,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut draft: Draft,
    Valid(form): Valid<UpdateDraft>,
) -> laravel::Result<Json<Draft>> {
    laravel::abort_unless(draft.user_id == user.id, 403)?;

    if draft.updated_at != form.updated_at {
        invalid!(updated_at => "This draft was changed on another device.");
    }

    update!(draft { title: form.title }).await?;

    Ok(Json(draft))
}
```

The request is then marked `failed` with a `422`. Don't answer with a `409`, because the app would send the request again and again. Two edits of one draft that wait together carry the same `updated_at`, so the second is refused as well.

Phones may hold requests for days. When you change a route that receives them, keep the old path and its fields working for a few weeks. The [Updating Installed Apps](/updating-installed-apps/#keeping-old-paths-working) guide shows how.

#### Answering Offline Requests

Answer an offline request with JSON when you can. A page can't read a redirect, so when your handler answers a signed-in user with one, `lairport::idempotent` turns it into a `204` that counts as sent. Without the middleware the page can't tell what happened: `post()` resolves `sent` with a response that isn't `ok`, and a queued request is marked `failed`, although your handler ran.

This also means that a redirect which reports a failure would count as sent, and the user's work would be lost. Validation and `invalid!` already answer an offline request with a `422` and the errors as JSON. A handler that returns `redirect!(...).with_errors(errors)` doesn't, so return the errors themselves. Middleware of your own that redirects a signed-in user, such as to a billing page, must answer an offline request with JSON too:

```rust title="src/http/middleware/subscribed.rs"
use laravel::auth::Authenticated;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::http::handlers::billing;
use crate::models::User;

#[middleware]
pub async fn subscribed(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if user.subscribed {
        return Ok(next.run(request).await);
    }

    laravel::abort_if(request.expects_json(), 403)?;

    Ok(redirect!(billing::show).into_response())
}
```

Every attempt of a request carries the same `Idempotency-Key` header. The key belongs to the signed-in user, so it still works after they log in again. Without a user it belongs to the session, and without a session to the `Authorization` header. The first successful answer to an offline request is kept for 7 days, and a repeated request gets it back instead of running your handler again. Answers to requests with a key of your own, which don't come from `native.offline`, are kept for 24 hours. The [Laravel Server](/laravel-server/) guide describes the middleware in full.

## Writing Your Own Plugins

When the built-in plugins don't cover what you need, you may add a Rust command, a community plugin, or a plugin of your own in Swift and Kotlin. [Writing Your Own Plugins](/custom-plugins/) shows each of them.

In-app purchases, Sign in with Apple, and Google's own sign-in have no key yet. [Purchases](/purchases/) and [Social Sign-In](/social-sign-in/) add them with community plugins, and check them on your server.

## Next Steps

- [JavaScript Adapter](/js-adapter/) lists what each `native` method does in the app and in a browser.
- [App Store Readiness](/app-store-readiness/) names what each plugin adds to your store listing.
- [Configuration](/configuration/) lists every key under `[plugins]` and `[permissions]`.
