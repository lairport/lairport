---
name: building-mobile-apps
description: Builds and configures this app's native iOS, Android, and desktop apps with lairport, the Laravel way. Use when changing mobile.toml, adding native plugins, permissions, tab bars, deep links, Info.plist or manifest entries, or secure storage, writing code in apps/mobile or crates/shared, or running lairport commands.
---

# Building mobile apps

This app ships to iOS and Android, and as a desktop app for macOS, Windows, and Linux, with lairport. The app is a small Tauri v2 shell that loads the same Inertia pages the browser does, so most mobile work is ordinary Laravel Rust work. Keep it that way: reach for native code only for what a web page cannot do.

## Consult the installed docs

The `lairport` crate bundles the Markdown docs for the exact version this app depends on. Check the relevant guide before changing `mobile.toml`, native plugins, or builds, rather than guessing from Capacitor, Expo, or plain Tauri. Find the docs:

```sh
.agents/skills/building-mobile-apps/scripts/docs-path.sh
```

Start with `<docs>/documentation.md`, or open the guide you need:

| Topic | Guide |
| --- | --- |
| Every `mobile.toml` key, with types and defaults | `configuration.md` |
| Every command and option | `cli-reference.md` |
| Running on phones, simulators, and emulators | `running.md`, `requirements.md` |
| Plugins and permissions | `native-plugins.md` |
| Device APIs from pages | `js-adapter.md` |
| Push notifications, from the phone and from Laravel | `push-notifications.md` |
| Sessions, CSRF, links, and deep links | `auth-and-security.md` |
| Building and releasing | `building.md`, `app-store-readiness.md` |
| Shared Rust | `shared-rust.md` |
| Fixing problems | `troubleshooting.md` |

`lairport <command> --help` describes the installed CLI, which may be newer than the docs.

## Where things go

- `mobile.toml`: the only mobile configuration. App name and ID, `server.url`, permissions, plugins, tabs, and navigation rules. Run `lairport config check` after editing it; errors point at the line and suggest the fix.
- `apps/mobile/src/lib.rs`: your own Tauri commands and plugin setup. Keep it small.
- `crates/shared`: Rust that the server and the app both need, so they cannot disagree. It starts empty; add to it only when a second place needs something (see "Sharing Rust" below). To use it, add `shared = { path = "crates/shared" }` under `[dependencies]` in the root `Cargo.toml` for the server, or `shared = { path = "../../crates/shared" }` in `apps/mobile/Cargo.toml` for the app. Add it only where you call it; Cargo warns about a dependency nothing uses. It also compiles for phones, so never add `laravel-rust` or other server-only crates to it.
- `resources/mobile/icon.png`: the 1024×1024 app icon. Every platform size is generated from it.
- `resources/mobile/offline.html`: optional. Your own page for when the server cannot be reached. Without it, the app shows a generated one.
- Generated, never edit: `apps/mobile/tauri.conf.json`, `build.rs`, `capabilities/`, `permissions/app-commands.toml`, `Info.ios.plist`, `Info.plist` (macOS), `path-configuration.json`, `src/plugins.rs`, `ios/LairportPlugin.swift`, `offline.html`, `mobile.schema.json`, `icons/`, and everything in `apps/mobile/gen/`. Change `mobile.toml` instead, then run `lairport sync`.

## Commands

- `lairport dev` serves the app on your network and prints a QR code; `lairport dev ios`, `dev android`, or `dev desktop` runs the native app with live reload. `dev --tunnel` reaches a phone on another network (see `running.md`).
- `lairport build ios --simulator`, `build ios`, or `build android` builds on this machine. `build desktop` builds this computer's installers: `.dmg` and `.app` on macOS, `.msi` and `-setup.exe` on Windows, and `.deb`, `.rpm`, `.AppImage`, and an Arch `PKGBUILD` on Linux. Linux menus show `app.description` under the name and file the app under `app.category`, and packages list `app.license`. The installers are unsigned: the macOS app is signed ad-hoc, so people allow it once in Privacy & Security, and Windows SmartScreen asks once too; `APPLE_SIGNING_IDENTITY` signs it with a Developer ID. Share those yourself; `submit` uploads to the phone stores only.
- `lairport build android --cloud` (beta) builds on Lairport Cloud instead, with the account `lairport login` signed in to, and downloads the APK, or the AAB with `--aab` or `--release`, to `target/mobile-cloud`. It needs no Android SDK on this machine and uses the account's build credits, so ask the user before you run it. `credentials android create --cloud` or `credentials android push` stores the upload key that signs these builds. iOS cloud builds and cloud submission are not available yet.
- `lairport doctor` checks the toolchain and prints each fix; `--fix` runs them, including `rustup component add llvm-tools` when Xcode 27 needs it.
- `lairport sync --check` fails when generated files are stale. Run it in CI.
- To release: `lairport doctor --release` checks the keys and store credentials, `credentials android create` makes the Android upload key, `credentials ios check` checks the App Store Connect key, team, and app record, `build ios --release` or `build android --release` builds for the stores, and `submit ios` or `submit android` uploads the build. Google Play requires `[android] target_sdk = 36` or higher for a new upload; set it in `mobile.toml` and run `lairport sync`.
- Android built with the CLI on Linux is the beta. iOS, desktop, the CLI on macOS and Windows, biometric login, secure storage, and everything after the build (`submit`, `credentials ios`, `doctor --release`) are alpha, and the CLI prints one warning line when a command uses them. When you suggest an alpha feature, say it is in alpha.

## Conventions

- Optional features come from `lairport install <feature>`, never by hand: `tabs`, `offline-page` (your own `resources/mobile/offline.html`), `push-notifications`, and the paid `biometric-login`, `secure-storage`, `offline`, and `sqlite`. It updates `mobile.toml` without touching your comments, adds files only where you have none, and runs `sync`. `init --with tabs,sqlite` adds them at the start. On a new `laravel new --rust` app only, `init --starter-kit` (Alpha) also adds login, registration, settings, and shadcn's interface, with the native tab bar in place of its sidebar and the native `[header]` in place of its web header (turned off on the login and registration pages); it refuses an app that has pages of its own. A native starter kit, with SwiftUI and Compose screens, is coming soon; init refuses `--starter-kit=native` until apps can open native screens.
- Push notifications: `lairport install push-notifications`, then `mobile.push.register()` on the phone and the `lairport::push::Push` notification channel (`#[via(Push)]`) on the server. Add a `#[listener]` for `lairport::push::DeviceGone` that deletes the device, and delete the phone's device on logout. Read `push-notifications.md` in the docs for the Firebase and APNs setup, the `.env` keys, and the notification icon.

- Configure, don't code. A permission, plugin, tab, or deep link is a `mobile.toml` change, not Swift, Kotlin, or JSON. For example, the camera:

  ```toml
  [permissions]
  camera = "Scan receipts to attach them to expenses."

  [plugins]
  barcode-scanner = true
  ```

- Scan barcodes with `mobile.scanner.scan()`, on a page with a transparent background and a Cancel button that calls `mobile.scanner.cancel()`. It scans behind the page, because the full-screen scanner covers it and the Back button does not close it, so a scan that finds no code would trap the user.
- On Android the page shrinks when the keyboard opens, so it stays above it, and `100vh` and `100dvh` shrink with it. Use `100lvh` for a section that should keep the full screen height.
- Permission text is the sentence iOS shows the user. Say why the app needs it, in plain words.
- A setting that `mobile.toml` has no key for goes in `[ios.info_plist]` or `[android.meta_data]`, never in the generated plist or manifest. `[ios.info_plist]` takes any TOML value, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]`. A key that `mobile.toml` already sets, such as `CFBundleVersion`, is rejected with the key to use instead. `[android.meta_data]` values may read `${NAME}` from the environment or `.env`, so an API key stays out of `mobile.toml`; `sync` stops when the variable is not set. `[android] target_sdk` and `compile_sdk` override Tauri's SDK levels; Google Play needs `target_sdk` 36 or higher.
- Native setup that comes with a plugin, such as a receiver or service with its own `<meta-data>`, belongs in the plugin: its Android library's `AndroidManifest.xml`, which Gradle merges into the app, and its `build.rs`, which can call `tauri_plugin::mobile::update_android_manifest`, `update_info_plist`, and `update_entitlements`. `sync` keeps what those write.
- The native tab bar from `[[tabs]]` shows only on pages under a tab's path, so a login page under no tab hides it. Tapping the current tab reloads it. Pull to refresh is on for every page; set `pull_to_refresh = false` in the `[[rules]]` entry that matches a page where a reload would lose input.
- `[header]` adds a native header with the page's `<Head title>`, a back button below a tab's own page, and the links in `[[menu]]`. Hide it on pages with their own branding, such as the login page, with `header = false` in `[[rules]]`. When the app draws a header or tabs, `mobile.chrome.header` and `mobile.chrome.tabs` are `true`, so hide the web layout's own header and navigation then, never on `mobile.is_app` alone.
- When the server cannot be reached, the app shows its offline page and checks the server every two seconds, returning as soon as it answers.
- `secure-storage`, `biometric-login`, `sqlite`, `offline`, and the Alpha `privacy-screen` and `oauth` are paid plugins from the `lairport` Cargo registry, which needs `lairport login` with a paid cloud account. Tell the user before you enable one, with `lairport install <plugin>`. `mobile.secureStorage` keeps secrets such as API tokens in the Keychain or the Android Keystore. `mobile.biometricLogin` keeps a remember-me login behind Face ID or a fingerprint, and needs `permissions.biometrics`; its `available()` is `false` on a phone with only a PIN, so offer it only when that is `true`. `mobile.db` is a local SQLite database, and `mobile.offline` queues form requests while the phone is offline. `privacy-screen` needs `permissions.biometrics`, which `install` adds. `mobile.privacyScreen.enable()` hides the app's pages in the app switcher (and in screenshots on Android), and `lockAfter(seconds)` locks the app after that long away until the user unlocks it with Face ID, a fingerprint, or the passcode; call both once, such as after login, and pair `onUnlock` with `mobile.biometricLogin.login` when the session may have ended. `mobile.oauth.signIn({ authorizeUrl, tokenUrl, clientId, scopes })` signs in with a provider such as Auth0 or Entra ID in the system's sign-in sheet, with PKCE, and resolves the tokens, or `null` outside the phone app, so keep the web sign-in as the fallback. It needs a scheme in `deep_links.schemes`, and the provider must list `<scheme>://lairport/oauth` (`mobile.oauth.redirectUri()`) in its allowed callback URLs; tell the user to add it. Send the `idToken` to your server to log the user in, never trust it in the page.
- Keep one Inertia frontend. Call device APIs through `@lairport/core`: `mobile.haptics`, `mobile.biometrics`, `mobile.storage`, `mobile.clipboard`, `mobile.location`, `mobile.scanner`, `mobile.network`, `mobile.notifications`, `mobile.share`, and, with their paid plugins, `mobile.secureStorage` and `mobile.biometricLogin` (`useMobile()` in React or Vue). In a browser they use the matching web API or do nothing, and during server-side rendering they do nothing, so the same page works everywhere. Use `mobile.invoke` only for your own commands in `apps/mobile/src/lib.rs`; `sync` allows every command you register with `tauri::generate_handler!` for your server's pages, and Tauri refuses the rest. Branch on `mobile.isNative()` only when the experience must differ.
- Requests from the phone app end their user agent with `Lairport/<app.version> (ios; …)` or `(android; …)`, followed by `header` and `tabs` when the app draws them, or `none`, so the server can tell the app from a browser. Read it through the `mobile` prop (`is_app`, `platform`, `chrome`), never by parsing the user agent yourself. The desktop app sends no marker, so the server gives it what a browser gets, such as a sidebar instead of the native tab bar.
- The desktop app runs the same pages in a resizable window. Phone-only features do nothing there, as in a browser: `mobile.haptics`, `mobile.biometrics` (`available()` is `false`, so fall back to `confirm()`), and `mobile.scanner`. `mobile.isDesktop()` and `mobile.platform()` (`'macos'`, `'windows'`, or `'linux'`) tell it apart. Links to other hosts open in the browser, and `deep_links.schemes` open the app.
- When a link opens in the browser during `lairport dev`, the output says so; add the host to `server.allowed_hosts` if it should stay in the app.
- Don't build a separate mobile API. Handlers, validation, auth, and sessions stay the same; the app is another browser for your Laravel Rust server.
- Write the Rust in `apps/mobile` and `crates/shared` the way the rest of this app is written: expressive names, short functions, no speculative layers, comments only for a non-obvious why.
- Leave `server.url` as the production URL. `lairport dev` points the app at this machine for you.

## Reviewing an app for mobile

When asked to review the app for mobile, read its routes, layouts, and pages, then suggest features as a short list: what each gives this app, and the command that adds it. Run a command only once the developer agrees, and never add a feature by hand.

- Tabs: when the app has a main navigation, such as a sidebar, suggest `lairport install tabs`, then set `[[tabs]]` to its top destinations (2 to 5) and hide the web navigation in the app. In React, `useNativeChrome()` from `@lairport/core/react` says whether the app draws the tab bar (`tabs`) and header (`header`), and `<AppOnly>` and `<WebOnly>` show their children in one place only, all read from the `mobile` prop so nothing flashes.
- Offline page: suggest `lairport install offline-page`, then restyle `resources/mobile/offline.html` with the app's name, colors, and dark mode. It shows when the server cannot be reached, so it cannot be an Inertia page: keep it one HTML file with inline styles, no server assets, and keep its script that returns to the app.
- Push notifications: when the app sends notifications (`#[notification]` impls), suggest `lairport install push-notifications` and a `#[via(Push)]` method on the notifications people should get on their phone.
- Biometric login (paid): when the app has a login, suggest `biometric-login` to sign people back in with Face ID or a fingerprint.
- Secure storage (paid): when pages keep tokens or secrets in `localStorage`, suggest `secure-storage`.
- Offline forms and SQLite (paid): when people fill in forms where the network is poor, such as in the field, suggest `offline`; for data that must live on the phone, `sqlite`.
- Permissions: for each device API a page calls, check `[permissions]` has a reason that says what this app uses it for.

Say which suggestions are paid. Finish by running `lairport doctor` and `lairport sync --check`. `lairport install --help` lists every feature, and which are paid.

### Suggestions only

When asked for suggestions only, such as by a dashboard that shows them to the developer, change nothing: no file edits, no `lairport install`, and no package installs. The one file you write is the suggestions, at the path you were given or `mobile-suggestions.json` at the project root, in this format:

```json
{
  "version": 1,
  "suggestions": [
    {
      "id": "tabs",
      "title": "Native tab bar",
      "adds": "Dashboard, Notes, and Settings tabs from your sidebar, so the app opens on them like a native app.",
      "command": "lairport install tabs",
      "paid": false,
      "recommended": true,
      "follow_up": ["Set [[tabs]] to /dashboard, /notes, and /settings/profile", "Hide the Flux sidebar when mobile.is_app is true"]
    }
  ]
}
```

- `id` is the feature's name in `lairport install --help`, or `permissions` for permission reasons, which have no command (`command` is then `null`).
- `adds` says what the feature gives this app, in one or two sentences that name its pages, not the feature in general.
- `recommended` is `true` for what this app clearly benefits from, and `false` for what fits only if the developer wants it.
- `follow_up` lists the edits that complete the feature after its command runs, in plain words that can be shown as they are.
- Each `id` appears once. `version` stays `1` when a field is added, and becomes `2` when one is renamed, removed, or changes meaning.

### Applying chosen suggestions

When asked to apply chosen suggestions by `id`, such as "apply mobile suggestions tabs, push-notifications", run each one's `command`, then make its `follow_up` edits. Run nothing that wasn't chosen. Finish with `lairport doctor` and `lairport sync --check`. Then write what happened next to the suggestions, as `mobile-applied.json`:

```json
{
  "version": 1,
  "results": [
    { "id": "tabs", "status": "applied", "reason": "", "files": ["mobile.toml", "resources/js/layouts/AppLayout.tsx"] }
  ]
}
```

`status` is `applied`, `failed` (its command or a check failed; say why in `reason` and undo its edits), or `skipped` (say why). `files` lists every file the suggestion changed.

## Calling the device from a page

Import `mobile` from `@lairport/core` in any page. In the app it reaches the device; in a browser and during server-side rendering every call does nothing, so the page needs no branch:

```tsx
import { mobile } from '@lairport/core';

function remove(log: SymptomLog) {
    if (confirm('Remove this symptom log?')) {
        void mobile.haptics.impact('light');
        router.delete(`/symptoms/${log.id}`);
    }
}
```

Enable the plugin first (`haptics = true` under `[plugins]` in `mobile.toml`).

## Sharing Rust

Share a rule when the server and a page would otherwise each keep a copy. Put it in `crates/shared/src/lib.rs`:

```rust
pub fn severity_label(severity: u8) -> &'static str {
    match severity {
        0..=3 => "Mild",
        4..=6 => "Moderate",
        _ => "Severe",
    }
}
```

Add `shared = { path = "crates/shared" }` to the root `Cargo.toml`'s `[dependencies]`, then call it where the server builds the page's props, such as `label: shared::severity_label(log.severity)`, and have the page render `log.label` instead of its own thresholds. Don't add code nothing calls yet.
