# Configuration

## Introduction

You configure your iOS, Android, and desktop apps in one file, `lairport.toml`, at the root of your project. Only `[app]` and `[server]` are required; every other key has a default that suits most apps, listed next to it below.

You never edit the native files by hand. `lairport sync` generates `tauri.conf.json`, the files in `capabilities`, `Info.ios.plist`, `PrivacyInfo.xcprivacy`, the Android manifest permissions, `path-configuration.json`, and the plugin registrations in `apps/native` from this file, and `dev` and `build` sync for you.

To check your file, run `lairport config check`. It reports every problem at once, each with its line and a suggested fix. Your editor completes keys too: `init` points `lairport.toml` at `apps/native/lairport.schema.json`. This page follows the latest release of the CLI, the version on crates.io; the [changelog](/changelog/) lists what isn't released yet.

## Example Configuration

Here is a `lairport.toml` file that sets the most common keys, so you can see how they fit together:

```toml title="lairport.toml"
[app]
name = "Acme"
id = "com.acme.receipts"
version = "1.2.0"
build = 7
description = "Expenses for teams that travel."
category = "finance"
license = "MIT"
orientation = "portrait"

[server]
url = "https://acme.com"
start_path = "/dashboard"
allowed_hosts = ["auth.acme.com"]

[dev]
host = "auto"
port = 8000
vite_port = 5173

[ios]
minimum_version = "15.0"
team_id = "ABCDE12345"

[android]
min_sdk = 26

[icon]
source = "resources/native/icon.png"

[splash]
background = "#FFFFFF"
dark_background = "#0B0B0F"

[deep_links]
schemes = ["acme"]
hosts = ["acme.com"]
android_fingerprints = ["14:6D:E9:83:C5:73:06:50:D8:EE:B9:95:2F:34:FC:64:16:A0:83:42:E6:1D:BE:A8:8A:04:96:B2:3F:CF:44:E5"]

[permissions]
camera = "Scan receipts to attach them to expenses."
biometrics = "Unlock Acme with Face ID & Touch ID."
notifications = true

[plugins]
haptics = true
biometric = true

[[tabs]]
title = "Home"
path = "/dashboard"
icon = "home"

[[tabs]]
title = "Settings"
path = "/settings"
icon = "settings"
sf_symbol = "gear"

[[rules]]
patterns = ["/new$", "/edit$"]
presentation = "modal"
```

## `[app]`

The app's name, identifier, and version. Required.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `name` | string | required | The name shown under the app icon, 1 to 30 characters. |
| `id` | string | required | The reverse-DNS bundle ID and Android application ID, such as `com.acme.receipts`. Each segment starts with a letter and uses only letters and digits, because Android rejects `-` and Tauri rejects `_`. A segment can't be a Java keyword, such as `new`, and the ID can't end in `java` or `kotlin`. |
| `version` | string | `"1.0.0"` | The version users see, as `MAJOR.MINOR.PATCH`. |
| `minimum_version` | string | unset | The oldest version of the app your server still serves, such as `1.2.0`, on routes with the `lairport::minimum_version` middleware. Older apps get a page that asks the user to update. A deploy changes it. Raise it only when every store offers that version to everyone, staged rollouts included. Without it, your server serves every version. For the oldest iOS version, use `[ios] minimum_version`. |
| `build` | integer | `1` | The build number. Raise it for every store upload. |
| `description` | string | unset | One line about the app, at most 80 characters, such as `Keep every receipt with a photo.` Linux shows it under the app's name in menus and package managers. |
| `category` | `business`, `developer-tool`, `education`, `entertainment`, `finance`, `game`, `graphics-and-design`, `healthcare-and-fitness`, `lifestyle`, `medical`, `music`, `news`, `photography`, `productivity`, `reference`, `social-networking`, `sports`, `travel`, `utility`, `video`, `weather` | `"productivity"` | Where the desktop app is filed: the Linux menu section and the macOS app category. |
| `license` | string | unset | The app's license as an SPDX expression, such as `MIT` or `LicenseRef-Proprietary`. Linux packages list it, and list `unknown` without it. |
| `orientation` | `portrait`, `landscape`, `any` | `"any"` | Which way the app turns on a phone: `portrait`, `landscape`, or `any`, which turns with the phone. iPads always turn with the iPad, as iPadOS expects. A page can lock it further with `native.screen.lock()`, within the ways this allows. |

## `[server]`

The Laravel Rust server the app loads. Required.

Only pages on `url`, and on `next_url` while you move your site, can use your app's plugins and commands. Pages on `allowed_hosts` open inside the app without them. [Native Access From Remote Pages](/auth-and-security/#native-access-from-remote-pages) lists the exceptions.

Once your site has moved, keep redirecting the old address to the new one, because installed apps still open the old one. Your users need to log in again, and `deep_links.hosts` needs the new host too. [Moving to a New Domain](/updating-installed-apps/#moving-to-a-new-domain) shows the order.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `url` | string | required | The production URL the app loads. Must use `https`, except `localhost`. |
| `next_url` | string | unset | The address your site is moving to, such as `https://acme.io`. Must use `https`. Its pages stay in the app and may call native code, as `url`'s do. Release a build with it, wait until your users have that build, and only then move the site. Leave it out when you aren't moving. A profile with another `url` doesn't take it from `[server]`. |
| `start_path` | string | `"/"` | The first page the app opens, such as `/dashboard`. |
| `allowed_hosts` | array of strings | `[]` | Hosts whose pages open inside the app besides `url`'s host, such as `auth.acme.com`, or `*.acme.com` for every subdomain. Links to every other host open in the system browser, and `mailto:` and `tel:` links in the mail and phone apps. Pages of these hosts can't call the app's plugins or commands. For a macOS or Linux app, also list hosts that pages embed in iframes, such as `*.stripe.com` or `www.youtube.com`. If a form posts to another host, such as a payment page, list that host too, because the browser opens the address without what the form sent. A change needs a new build, so release that build before your site uses a new host. |
| `blocked_commands` | array of strings | `[]` | Your own commands, from `generate_handler!`, that pages may not call, such as `reset_cache`. Pages can call every other one, so check its input as you would a request's. Defaults to none. |
| `preview` | boolean | `false` | Lets the app open any server, over plain http too, and gives each one the user opens the app's plugins and commands. Leave it off in an app for your own server. It is for an app such as Lairport Preview, which opens other developers' apps. The app takes the server's `[[rules]]` from its `/.well-known/lairport/path-configuration.json`, but keeps its own tabs and header. Defaults to `false`. |

## `[dev]`

How `lairport dev` serves the app to phones and simulators.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `host` | string | `"auto"` | The address phones use to reach this machine. `auto` picks a private address on Wi-Fi or Ethernet over container bridges, VPNs, and link-local addresses, and `dev` names the interface it chose. If your phone cannot reach it, set an IP or hostname here or pass `--host`. With one Android phone plugged in over USB, `dev android` uses `127.0.0.1`. |
| `port` | integer | unset | The Laravel Rust server's port. Defaults to `SERVER_PORT` in `.env`, else 8000. |
| `vite_port` | integer | `5173` | The Vite dev server's port. |
| `url` | string | unset | Your own tunnel's lasting HTTPS address, such as `https://dev.acme.com` from a Cloudflare named tunnel, Tailscale Funnel, or an ngrok static domain, forwarding to the server's port. `dev` loads the app from it and starts no tunnel; `--url` overrides it. Unlike a quick tunnel's, the address stays the same, so a build may load it too. Alpha. |
| `emulator` | string | unset | The Android emulator `dev android --device emulator` starts when none is running, by its AVD name, such as `lairport_pixel`. Without it, `dev` starts your only emulator, or asks which one. |

## `[ios]`

iOS settings.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `minimum_version` | string | `"15.0"` | The oldest iOS version the app runs on, as `MAJOR.MINOR`. Defaults to `15.0`, the oldest version current Xcode builds for. Tailwind CSS 4 needs `16.4`. |
| `team_id` | string | unset | The 10-character Apple Developer team ID. Needed to run on a device. |
| `app_store_id` | string | unset | The app's Apple ID in App Store Connect, such as `123456789`, under App Information. The page that asks users of an old version to update links to the App Store with it. Without it, the page has no link on iOS. |
| `info_plist` | table | unset | Extra `Info.plist` entries, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]` or `UIBackgroundModes = ["audio"]`. Strings, numbers, booleans, arrays, and tables all work. The app's name, ID, version, and `[permissions]` set their own keys. |
| `ipad` | boolean | `true` | Whether the app fills the screen of an iPad, `true` by default. With `false`, it is an iPhone app, which an iPad shows in a small window. Choose before your first release: once a version for iPad is in the App Store, Apple refuses an update that drops it. |
| `entitlements` | table | unset | Extra entitlements, such as `"com.apple.security.application-groups" = ["group.com.acme.receipts"]`. Strings, numbers, booleans, arrays, and tables all work. `plugins.push-notifications` and `deep_links.hosts` set their own. Turn on the matching capability for your App ID at [https://developer.apple.com/account](https://developer.apple.com/account). |
| `privacy` | table | unset | What the app's privacy manifest, `PrivacyInfo.xcprivacy`, tells Apple. Lairport already declares the APIs that it and its plugins use, so add only what your own app does. |

### `[ios.privacy]`

The app's own entries in its iOS privacy manifest. Names are Apple's, without the `NSPrivacy...` prefix, such as `DiskSpace` for `NSPrivacyAccessedAPICategoryDiskSpace`.

[The Privacy Manifest](/app-store-readiness/#the-privacy-manifest) lists what Lairport declares for you, and shows an example.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `tracking` | boolean | `false` | Whether the app tracks people across other companies' apps and websites, `false` by default. Needs `tracking_domains`. |
| `tracking_domains` | array of strings | unset | The domains the app tracks people with, such as `ads.acme.com`. iOS blocks them until the person allows tracking. |
| `accessed_apis` | table | unset | Why your own Swift code or libraries use the APIs Apple asks a reason for, by category, such as `DiskSpace = ["E174.1"]`. The categories are `FileTimestamp`, `SystemBootTime`, `DiskSpace`, `ActiveKeyboards`, and `UserDefaults`. |
| `collected_data` | array of tables | unset | The data the app or its server collects, one `[[ios.privacy.collected_data]]` for each type. Give the same answers under App Privacy in App Store Connect. |

### `[[ios.privacy.collected_data]]`

One type of data the app collects.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `type` | string | required | Apple's name for the data, such as `EmailAddress` or `CrashData`. |
| `linked` | boolean | `false` | Whether the data is linked to the person's identity, such as their account. `false` by default. |
| `tracking` | boolean | `false` | Whether the data is used to track the person. `false` by default. |
| `purposes` | array of strings | required | Why the app collects it: `AppFunctionality`, `Analytics`, `ProductPersonalization`, `DeveloperAdvertising`, `ThirdPartyAdvertising`, or `Other`. |

## `[android]`

Android settings.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `min_sdk` | integer | `24` | The oldest Android API level the app runs on, at least 24. Device features also need a recent Android System WebView. On a phone with an old one your pages still work, and the app asks the user to update it. |
| `target_sdk` | integer | unset | The Android API level the app targets. Google Play requires a recent one for new uploads (36 since 2026-08-31). Without it, the app uses Tauri's, which `doctor --release` checks. |
| `compile_sdk` | integer | unset | The Android API level the app compiles against, at least `target_sdk` and 36, which Tauri's Android libraries need. Without it, the app uses Tauri's. |
| `required_features` | array of strings | unset | What a device must have to run the app, such as `android.hardware.camera`. Google Play hides the app from devices without it. Empty by default: Google Play then offers the app to devices without a camera, microphone, or GPS too, even when `[permissions]` asks for them. |
| `photo_library` | boolean | `false` | Whether the app may ask to read every photo on the phone, for a plugin of your own that lists them. Google Play allows it only for an app whose main purpose needs it often, such as a photo editor, and asks you to declare why. Picking photos with `native.gallery` or a file input needs no permission. |
| `meta_data` | table | unset | `<meta-data>` entries for the app's manifest, such as `"com.google.android.geo.API_KEY" = "${GOOGLE_MAPS_KEY}"`. `${NAME}` comes from the environment, then `.env`, so keys stay out of `lairport.toml`. A value starting with `@`, such as `@xml/config`, refers to a resource. |

## `[desktop]`

The desktop app's window, and how its Windows installer is signed.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `width` | integer | `1200` | The width of the window when the app first starts, at least 360. |
| `height` | integer | `800` | The height of the window when the app first starts, at least 480. |
| `windows` | table | unset | How `lairport build desktop` signs the Windows app and its installer: with a certificate on your machine, or with a command. Without either, Windows warns people who install the app. |

### `[desktop.windows]`

How `lairport build desktop` signs the Windows app and its installer: with a certificate on your machine, or with a command. Without either, Windows warns people who install the app.

Set `certificate_thumbprint` or `sign_command`, but not both. [Signing the Windows App](/desktop-apps/#signing-the-windows-app) shows an example of each.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `certificate_thumbprint` | string | unset | The SHA-1 thumbprint of the code signing certificate, from the certificate's details in Windows' certificate store. |
| `timestamp_url` | string | unset | The timestamp server of the certificate's issuer, which keeps the signature valid after the certificate expires. Goes with `certificate_thumbprint`. |
| `sign_command` | array of strings | unset | A command that signs one file, in place of `certificate_thumbprint`, for a certificate in the cloud: the program, then each argument. The argument `%1` becomes the file's path. |

## `[icon]`

The app icon.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `source` | string | `"resources/native/icon.png"` | A square PNG of at least 1024×1024, relative to the project root. |

## `[splash]`

The launch screen shown while the first page loads.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `background` | string | `"#FFFFFF"` | The launch screen color, as `#RRGGBB`. On Android it also colors the tab bar and the strips behind the status and navigation bars. |
| `dark_background` | string | unset | The launch screen color in dark mode, as `#RRGGBB`, and the header's, tab bar's, and Android strips'. Without it, the launch screen keeps `background` in dark mode, and the header, tab bar, and strips take the system's dark colors. |

## `[deep_links]`

Custom URL schemes and universal or app links that open the app.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `schemes` | array of strings | `[]` | Custom URL schemes, such as `acme` for `acme://` links. The app opens `acme://receipts/42` on `/receipts/42` of `server.url`. |
| `hosts` | array of strings | `[]` | Hosts whose `https` links open the app (iOS universal links, Android app links), on the link's path of `server.url`. |
| `android_fingerprints` | array of strings | `[]` | SHA-256 fingerprints of the keys that sign the Android app, such as `14:6D:E9:…`, from Play Console under Test and release, App integrity. The Laravel package serves them in `/.well-known/assetlinks.json`, which Android checks before `hosts` links open the app and before the app's pages sign in with the site's passkeys. List only the keys of your release builds: an app signed with any key here, such as a debug key, may use the site's passkeys and saved passwords too. |
| `credentials` | boolean | `true` | Lets the Android app use the site's passkeys and saved passwords. With `false`, `/.well-known/assetlinks.json` only lets `hosts` links open the app. An iOS app with the `oauth` plugin may always use the site's saved passwords, because iOS returns a sign-in over `https` only to such an app. Defaults to `true`. |

## `[permissions]`

Device permissions the app asks for.

Each text permission is the reason iOS shows in its permission prompt. Setting one also adds the matching Android permission.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `camera` | string | unset | Why the app uses the camera. |
| `microphone` | string | unset | Why the app uses the microphone. |
| `photos` | string | unset | Why the app reads the photo library, which iOS shows. An app that only lets the user pick photos needs no permission. On Android, set `android.photo_library` too. |
| `save_photos` | string | unset | Why the app saves photos and videos to the photo library, with `native.gallery.save`. iOS asks only to add, so the app never sees the user's other photos. Android 9 and earlier ask for storage, and later versions ask for nothing. |
| `location` | string | unset | Why the app uses the device's location while it is open. |
| `contacts` | string | unset | Why the app reads contacts. No built-in plugin does, so set it only for a command or a custom plugin of your own. |
| `biometrics` | string | unset | Why the app uses Face ID or fingerprint unlock. |
| `nfc` | string | unset | Why the app reads and writes NFC tags. |
| `notifications` | boolean | `false` | Whether the app shows notifications (POST_NOTIFICATIONS on Android). |

## `[plugins]`

Plugins to install, such as `haptics = true`.

Plugins to install. Set one to `true`; `lairport sync` adds its crate, registers it, and grants its permissions.

[Available Plugins](/native-plugins/#available-plugins) lists who maintains each plugin, its stage, and its platforms.

The `store` plugin opens only `.json` files in the app's own data folder.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `autostart` | boolean | `false` | Opens the desktop app when the user signs in to their computer, for `native.autostart`. It stays off until your page turns it on, so ask the user first. Alpha. |
| `barcode-scanner` | boolean | `false` | QR and barcode scanning. Needs `permissions.camera`. |
| `biometric` | boolean | `false` | Face ID, Touch ID, and fingerprint prompts. Needs `permissions.biometrics`. |
| `biometric-login` | boolean | `false` | Signs users back in with Face ID, Touch ID, or a fingerprint after their session ends, for `native.biometricLogin`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. |
| `browser` | boolean | `false` | An in-app browser for `native.browser`: web pages such as your terms open over the app, in a Custom Tab on Android and a Safari view on iOS. Alpha. |
| `camera` | boolean | `false` | Photos and videos from the camera and the photo library, for `native.camera` and `native.gallery`. The camera needs `permissions.camera`, and recording video on iOS also `permissions.microphone`. Picking from the photo library needs no permission, and saving to it needs `permissions.save_photos`. Alpha. |
| `cli` | boolean | `false` | The options the desktop app was opened with, such as `--open /receipts`, for `native.cli`. Name them under `[[cli.args]]`. Alpha. |
| `clipboard-manager` | boolean | `false` | Read and write the clipboard. |
| `deep-link` | boolean | `false` | Handle deep links. Installed automatically when `[deep_links]` is set. |
| `device` | boolean | `false` | The device for `native.device`: an ID for this install, the model, the battery's level and charging, the flashlight, and opening the app's page in Settings. Needs no permission. Alpha. |
| `dialog` | boolean | `false` | The system's alert and confirm dialogs, for `native.dialog`. Every app has it, so you needn't set it. |
| `fs` | boolean | `false` | Reading and writing files in the app's own folder, for `native.files`, and on phones in its documents folder. On the desktop, also the files the user picks with `native.dialog`. Alpha. |
| `geolocation` | boolean | `false` | The device's location. Needs `permissions.location`. |
| `global-shortcut` | boolean | `false` | Keyboard shortcuts that work while another app is in front, on the desktop, for `native.shortcuts`. Each needs Ctrl, Alt, Cmd, or Super, unless it is a function or media key. Alpha. |
| `haptics` | boolean | `false` | Vibration and haptic feedback. |
| `http` | boolean | `false` | Requests that the app sends itself, so the browser's cross-origin rules don't apply, for `native.http`. Pages reach their own server and `network.hosts`. Alpha. |
| `keyboard` | boolean | `false` | The on-screen keyboard for `native.keyboard`: when it opens and closes, its height, hiding it, and the bar above it on iOS. Alpha. |
| `log` | boolean | `false` | A log file on the device for what your pages and the app report, for `native.log`. Alpha. |
| `media` | boolean | `false` | Audio that keeps playing in the background, such as podcasts, music, and audiobooks, for `native.media`, with play, pause, and seek on the lock screen and in the notification. Adds the `audio` background mode to the iOS app. Needs no permission. Alpha. |
| `microphone` | boolean | `false` | Microphone recording for `native.microphone`: start, pause, resume, and stop, with the sound's level for a meter, saved as AAC in an `.m4a` file. Needs `permissions.microphone`. Alpha. |
| `nfc` | boolean | `false` | Reading and writing NFC tags on phones, for `native.nfc`. Needs `permissions.nfc`, and on iOS the NFC Tag Reading capability on your App ID. Alpha. |
| `notification` | boolean | `false` | Local notifications your page shows at once, with `native.notifications`. Push (APNs and FCM) is not included. Needs `permissions.notifications`. |
| `push-notifications` | boolean | `false` | Push notifications through Firebase on Android and APNs on iOS, for `native.push`. Needs `permissions.notifications`, and on Android your Firebase project's `resources/native/google-services.json`. |
| `offline` | boolean | `false` | Requests made offline wait on the phone and are sent once it is back online, for `native.offline`. A paid plugin, from the `lairport` Cargo registry. |
| `oauth` | boolean | `false` | Sign-in with an OAuth provider in the system's sign-in sheet, for `native.oauth`. The provider sends people back to `<scheme>://lairport/oauth`, so it needs `deep_links.schemes`. A paid plugin, from the `lairport` Cargo registry. |
| `opener` | boolean | `false` | Open links in other apps, for `native.opener`. Every app has it, so you needn't set it. |
| `os` | boolean | `false` | The operating system's version and architecture, and the user's locale, for `native.os`. Every app has it, so you needn't set it. |
| `persisted-scope` | boolean | `false` | Keeps the files the user picked open to `fs` after the desktop app restarts. Needs `fs`. Alpha. |
| `positioner` | boolean | `false` | Moving the desktop app's window to a corner, an edge, or the center of the screen, for `native.window`. Alpha. |
| `privacy-screen` | boolean | `false` | Hides the app in the app switcher, and on Android in screenshots, and locks it after time away until Face ID, a fingerprint, or the passcode unlocks it, for `native.privacyScreen`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. |
| `process` | boolean | `false` | Quitting and restarting the desktop app, for `native.process`. Alpha. |
| `review` | boolean | `false` | The store's own review prompt, for `native.review`: Google Play's in-app review on Android and StoreKit's on iOS. Needs no permission. Alpha. |
| `secure-storage` | boolean | `false` | Secrets such as API tokens, kept in the iOS Keychain and the Android Keystore for `native.secureStorage`. Any script on your app's pages can read a plain secret, so keep long-lived tokens on your server where you can. A paid plugin, from the `lairport` Cargo registry. |
| `share` | boolean | `false` | The system share sheet for text, links, and files, for `native.share`. Without it, `native.share` still shares text and links. Alpha. |
| `shell` | boolean | `false` | Running the programs named under `[shell.commands]` on the user's computer, for `native.shell`. Every script on your pages can run them. Desktop only. Alpha. |
| `sql` | boolean | `false` | Local SQLite databases that aren't encrypted, for `native.sql`. For migrations and transactions, see the paid `sqlite`. Alpha. |
| `sqlite` | boolean | `false` | A local SQLite database with migrations, for `native.db`. It goes with the app's backups. A paid plugin, from the `lairport` Cargo registry. |
| `store` | boolean | `false` | A persistent key-value store. |
| `stronghold` | boolean | `false` | Encrypted files of small values, for `native.vault`. Your page supplies the password, so a vault protects a lost or copied disk, but not against a script on your pages. Alpha. |
| `transfer` | boolean | `false` | Downloads to a file and uploads from one, with progress, cancel and resume, for `native.files`. Alpha. |
| `updater` | boolean | `false` | Updates the desktop app from your own server, for `native.updates`. Needs `updater.public_key`, which `lairport install updater` writes. Phones update through their stores. Alpha. |
| `websocket` | boolean | `false` | WebSocket connections that the app opens itself, so a page can send headers, for `native.websocket`. Pages reach their own server and `network.hosts`. Alpha. |
| `custom` | table | unset | Plugins without a key of their own: a community plugin, or one you wrote in Swift and Kotlin. Name each table after the plugin, such as `[plugins.custom.hello]`, and pages call it with `native.invoke('plugin:hello\|greet')`. Every script on your pages may use the permissions you list, and Lairport doesn't check what they send. |

### `[plugins.custom.<name>]`

A plugin that has no key under `[plugins]`. Get its crate from one of `version`, `path`, and `git`. An entry with only `permissions` serves a plugin you register in `src/lib.rs`, or one more of Tauri's own permissions, such as `core:window:allow-set-title`.

[Writing Your Own Plugins](/custom-plugins/) shows how to add a community plugin and how to write one.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `crate` | string | unset | The plugin's crate. Defaults to `tauri-plugin-` and the entry's name. |
| `version` | string | unset | The crate's version on crates.io. Pin a community crate with `=`, so your app never gets a release you haven't tested. |
| `path` | string | unset | The crate's folder, relative to the project root, for a plugin you wrote. |
| `git` | string | unset | The crate's Git repository. Needs `rev` or `tag`, so a build can't change by itself. |
| `rev` | string | unset | The commit to use from `git`. |
| `tag` | string | unset | The tag to use from `git`. |
| `features` | array of strings | unset | The crate's Cargo features to turn on. |
| `init` | string | unset | The Rust code that builds the plugin. Defaults to the crate's `init()`, such as `tauri_plugin_hello::init()`. |
| `permissions` | array of strings or tables | unset | The permissions your pages get, such as `hello:default`. To limit one, write it as `{ identifier = "hello:allow-open", allow = [{ path = "$APPDATA/*" }] }`, with the `allow` and `deny` entries that the plugin documents. |
| `platforms` | array of `ios`, `android`, `macos`, `windows`, `linux` | `["ios","android"]` | The systems the plugin runs on: `ios`, `android`, `macos`, `windows`, and `linux`. Defaults to the phones. The plugin is left out of the app on the others. |
| `config` | table | unset | The plugin's settings, which go under `plugins` in `tauri.conf.json`. A plugin that takes no settings stops the app at launch when it gets some. |

## `[network]`

The servers that pages reach through the `http` and `websocket` plugins.

[Network Requests](/network-requests/#choosing-the-hosts) shows how to choose the hosts.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `hosts` | array of strings | `[]` | Hosts that pages reach besides their own, over `https` and `wss`, such as `api.acme.com`, or `*.acme.dev` for every subdomain. Add a port as `api.acme.com:8443`. Defaults to none: the page's own host always works. |

## `[shell]`

The programs that pages run through the `shell` plugin, on the desktop.

Set `shell = true` under `[plugins]` too, then add a table for each program.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `commands` | table | unset | Each program that pages may run, in a table named after it, such as `[shell.commands.convert]`. Pages run it by that name, with `native.shell.run('convert')`. Defaults to none, so pages can run nothing. |

### `[shell.commands.<name>]`

A program that pages may run.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `program` | string | required | The program, by its name or its full path. It must be installed on the user's computer. |
| `args` | array of strings or tables | unset | The arguments the program gets, in order. Text is always sent as written, and `{ pattern = "[a-z]+" }` takes an argument from the page. Defaults to none. |

## `[cli]`

The command line options that the desktop app reads through the `cli` plugin.

Set `cli = true` under `[plugins]` too, then add a `[[cli.args]]` table for each option.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `args` | array of tables | unset | The options, each under its own `[[cli.args]]`. Pages read them with `native.cli.matches()`. Defaults to none. |

### `[[cli.args]]`

An option of the desktop app's command line, such as `--open /receipts`.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `name` | string | required | The option's name, without the dashes: `open` for `--open`. |
| `short` | string | unset | One letter or digit that also sets the option: `o` for `-o`. |
| `takes_value` | boolean | `false` | Whether a value follows the option, as in `--open /receipts`. Defaults to `false`. |
| `description` | string | unset | What the option does, for the app's `--help`. |

## `[updater]`

Where the desktop app gets its updates, for the `updater` plugin. Phones update through their stores.

Run `lairport install updater` to turn the plugin on and make the key. [Updating Installed Apps](/desktop-apps/#updating-installed-apps) shows how to publish an update.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `public_key` | string | unset | The public half of the key that signs your updates. `lairport install updater` writes it. |
| `url` | string | unset | The address of the file that describes the newest version. The app fills in `{{target}}`, such as `windows`, and `{{arch}}`, such as `x86_64`. Must use `https`, except `localhost` in a debug build. Defaults to `/updates/{{target}}-{{arch}}.json` on `server.url`. |

## `[[tabs]]`

The native tab bar: none, or 2 to 5 tabs. It shows on pages under a tab's path, and hides on others, such as the login page, and while the keyboard is open. A change needs a new build. Installed apps keep the tabs they came with, so once you release a tab, keep its path: the route must still show the page there. A redirect to a new path hides the tab bar in those apps.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | string | required | The tab's label. |
| `path` | string | required | The page the tab opens, such as `/dashboard`. The tab shows on this page and the pages under it. A segment in braces, such as `/{household}/lists`, is a route parameter: it matches any value, and the tab opens with the value from the last page that had one. When two tabs match a page, the one with more segments wins, then the one with fewer parameters, then the first. |
| `icon` | one of the icons below | required | A built-in icon that maps to an SF Symbol on iOS and a Material Symbol on Android. |
| `sf_symbol` | string | unset | An SF Symbol name that overrides `icon` on iOS. |
| `material_icon` | string | unset | A Material Symbols name that overrides `icon` on Android. Only the names of the built-in icons ship with the app, so another name shows `icon` instead, and `sync` warns. |

> **Tip**
>
> Use one short word for each label, such as `Home` or `Alerts`. With a large system font, Android cuts a longer label short, so `Notifications` can show as `Notificatio…`.

Built-in icons: `bell`, `book`, `bookmark`, `calendar`, `camera`, `cart`, `chart`, `chat`, `check`, `edit`, `filter`, `folder`, `heart`, `home`, `inbox`, `list`, `map`, `money`, `plus`, `search`, `settings`, `share`, `star`, `trash`, `user`, `wallet`.

## `[header]`

The native header: a title bar above each page, with the page's `<Head title>` and a back button on pages below a tab's own page. `[header]` alone turns it on; turn it off for some pages with `header = false` in `[[rules]]`. A change to `[header]` needs a new build.

The native header. It has no settings yet: its title comes from each page, and its colors from `[splash]`.

## `[[menu]]`

Links in the native header's menu, such as Help or Settings. Needs `[header]`. A change needs a new build. Installed apps keep the links they came with, so keep each released path working.

A link in the native header's menu.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | string | required | The link's label. |
| `path` | string | required | The page it opens, such as `/help`. |
| `icon` | one of the icons below | required | A built-in icon, the same names as `[[tabs]]`. |

## `[[rules]]`

Navigation rules, applied in order. A page takes each key from the last matching rule that sets it, then from the key's default, the way CSS cascades, so a rule that only sets `pull_to_refresh = false` keeps the header an earlier rule turned off. Apps ask your server for the rules, so a deploy changes them in installed apps too.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `patterns` | array of strings | required | Regular expressions matched against the URL path, such as `/edit$`, in the syntax that iOS and Android share. |
| `presentation` | `push`, `modal`, `native` | `"push"` | How matching pages open: `push`, the default; `modal`, which opens them in a sheet over the page before, such as a form for a new record; or `native`, which shows the app's own SwiftUI or Compose screen for the page. |
| `pull_to_refresh` | boolean | `true` | Whether pulling down reloads matching pages. |
| `header` | boolean | `true` | Whether matching pages show the native header from `[header]`. Set `false` for pages with their own branding, such as the login page. |
| `large_title` | boolean | `false` | iOS only: show matching pages' titles large, as the top page of an iOS app does. |
| `save_offline` | boolean | `false` | Whether the phone keeps the props of matching `native` pages, so their screens open without a connection. It keeps the last 50 pages for 7 days at most, and deletes them when the user logs out. Props can hold private data, so set `true` only for pages that need it. |
| `minimum_version` | string | unset | The oldest version of the app that gets this rule, such as `1.2.0`, for a page that needs something new in the app, such as a native screen. Your server leaves the rule out for older versions. Without it, every version gets the rule. |

- `push`: Push onto the navigation stack.
- `modal`: Open in a sheet that slides up over the page before it. Close, a swipe down on iOS, or Back
on Android goes back to that page, and a page that isn't `modal`, such as where the sheet's
form redirects, closes the sheet and opens under it.
- `native`: Show the app's own SwiftUI or Compose screen for the page's Inertia component, with the
page's props, in place of the web page. Register the screen in
`apps/native/ios/Screens/Screens.swift` and `apps/native/android/screens/Screens.kt`, which
`lairport install native-screens` creates. A component with no screen opens as a web page.

## `[release]`

How `lairport build --release` builds for the stores. Secrets never go here.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `android_targets` | array of `aarch64`, `armv7`, `i686`, `x86_64` | `["aarch64","armv7"]` | The Android CPU architectures in a release bundle. Fewer architectures build faster; `aarch64` and `armv7` cover nearly every phone on Google Play. |
| `play_track` | `internal`, `alpha`, `beta`, `production` | `"internal"` | The Google Play track `lairport submit android` uploads to. |
| `testflight_groups` | array of strings | `[]` | TestFlight groups that get each build `lairport submit ios` uploads. |

## `[cloud]`

Lairport Cloud's settings for this app: the GitHub repo it builds, its automations, and the names of each environment's variables. `lairport link` writes it, and a push to the linked branch applies it. Dashboard changes come back as a pull request, and this file wins when the two disagree. Values and secrets never go here: set them in the dashboard or with `lairport environments set`.

[Keeping Settings in lairport.toml](/cloud-services/#keeping-settings-in-lairporttoml) shows an example.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `repo` | string | required | The GitHub repo Lairport Cloud builds the app from, as `owner/name`, such as `acme/notes`. |
| `branch` | string | unset | The branch whose pushes apply this section and that the dashboard's builds use. Defaults to the repo's default branch. |
| `automations` | array of tables | unset | Builds Lairport Cloud starts on each push to a matching branch, or from its trigger URL. |
| `environments` | table | unset | Lairport Cloud environments, such as `[cloud.environments.staging]`, with the names of the variables and secrets each build gets. A build uses the environment named like its profile. |

### `[[cloud.automations]]`

Builds Lairport Cloud starts on each push to a matching branch, or from its trigger URL.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `name` | string | required | The name the dashboard shows, such as `Staging builds`. Each automation has its own. |
| `branch` | string | required | The branch whose pushes start a build. `*` matches anything, as in `release/*`. |
| `platform` | `android`, `desktop` | unset | What it builds: `android` (the default) or `desktop`. |
| `format` | string | unset | `apk` (the default) or `aab` for Android; `linux`, `windows`, or `linux,windows` (the default) for the desktop. |
| `profile` | string | unset | The build profile: one under `[profiles]`, or the built-in `development` or `staging`. |
| `environment` | string | unset | The environment whose values the build gets. Defaults to the one named like the profile. |
| `paths` | array of strings | unset | The files whose changes start a build, such as `apps/native/**`: `*` matches inside one folder, and `**` matches any depth. A push that changes none of them starts nothing. Defaults to every push. The trigger URL always builds. Up to 100 patterns, with 10,000 characters together. |
| `ignore_paths` | array of strings | unset | Files that never start a build, written like `paths`, such as `**/*.md`. Defaults to none. Up to 100 patterns, with 10,000 characters together. |

### `[cloud.environments.<name>]`

Lairport Cloud environments, such as `[cloud.environments.staging]`, with the names of the variables and secrets each build gets. A build uses the environment named like its profile.

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `variables` | array of strings | unset | Names of the variables a build gets, such as `["SENTRY_DSN"]`. Set their values in the dashboard or with `lairport environments set`. |
| `secrets` | array of strings | unset | Names of the secrets a build gets, such as `["STRIPE_SECRET"]`. Their values are sealed in Lairport Cloud and never read back. |

## `[profiles.<name>]`

Build profiles, such as `[profiles.staging]`. Each changes any of the keys above for the builds that name it with `--profile`, such as `server.url`, `app.id`, and `app.name`, so a staging app installs beside the production one. Name them in lowercase letters, digits, and dashes.

```toml
[profiles.staging]
app.id = "com.acme.receipts.staging"
app.name = "Acme Staging"
server.url = "https://staging.acme.com"
```

## Next Steps

Read [Building Your App](/building/) to build with a profile, and [Updating Installed Apps](/updating-installed-apps/) to see which changes need a new build.
