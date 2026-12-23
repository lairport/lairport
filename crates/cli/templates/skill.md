---
name: building-native-apps
description: Builds and configures this app's native iOS, Android, and desktop apps with lairport, the Laravel way. Use when building pages that should feel native, changing lairport.toml, adding native plugins, permissions, tab bars, headers, deep links, Info.plist or manifest entries, or secure storage, writing code in apps/native or crates/shared, running lairport commands, or checking the app works with lairport verify.
---

# Building native apps

This app ships to iOS and Android, and as a desktop app for macOS, Windows, and Linux, with lairport. The app is a small Tauri v2 shell that loads the same Inertia pages the browser does, so most mobile work is ordinary Laravel Rust work. Keep it that way: reach for native code only for what a web page cannot do.

## Consult the installed docs

The `lairport-laravel` crate bundles the Markdown docs for the exact version this app depends on. Check the relevant guide before changing `lairport.toml`, native plugins, or builds, rather than guessing from other mobile frameworks or plain Tauri:

```sh
lairport docs                     # list the guides
lairport docs configuration       # print one guide
lairport docs tabs                # print every section about a topic
lairport docs --path              # the folder, to read the files yourself
```

The guides:

| Topic | Guide |
| --- | --- |
| Every `lairport.toml` key, with types and defaults | `configuration.md` |
| Every command and option | `cli-reference.md` |
| Running on phones, simulators, and emulators | `running.md`, `requirements.md` |
| Plugins and permissions | `native-plugins.md` |
| Device APIs from pages | `js-adapter.md` |
| Push notifications, from the phone and from Laravel | `push-notifications.md` |
| Sessions, CSRF, links, and deep links | `auth-and-security.md` |
| Building and releasing | `building.md`, `app-store-readiness.md` |
| Shared Rust | `shared-rust.md` |
| Fixing problems | `troubleshooting.md` |

`lairport <command> --help` describes the installed CLI, which may be newer than the docs. `sync` keeps this skill in step with the installed CLI, in both `.agents/skills` and `.claude/skills`, so don't edit it: your changes are replaced.

## Where things go

- `lairport.toml`: the only native configuration. App name and ID, `server.url`, permissions, plugins, tabs, and navigation rules. Run `lairport config check` after editing it; errors point at the line and suggest the fix.
- `apps/native/src/lib.rs`: your own Tauri commands and plugin setup. Keep it small.
- `crates/shared`: Rust that the server and the app both need, so they cannot disagree. It starts empty; add to it only when a second place needs something (see "Sharing Rust" below). To use it, add `shared = { path = "crates/shared" }` under `[dependencies]` in the root `Cargo.toml` for the server, or `shared = { path = "../../crates/shared" }` in `apps/native/Cargo.toml` for the app. Add it only where you call it; Cargo warns about a dependency nothing uses. It also compiles for phones, so never add `laravel-rust` or other server-only crates to it.
- `resources/native/icon.png`: the 1024×1024 app icon. Every platform size is generated from it.
- `resources/native/offline.html`: optional. Your own page for when the server cannot be reached. Without it, the app shows a generated one.
- `resources/native/android/assets/`: optional. Files `sync` copies into the Android app's `assets` folder, such as Google Play's `adi-registration.properties`; deleting one removes its copy.
- Generated, never edit: `apps/native/tauri.conf.json`, `build.rs`, `capabilities/`, `permissions/app-commands.toml`, `Info.ios.plist`, `Info.plist` (macOS), `path-configuration.json`, `src/plugins.rs`, `ios/LairportPlugin.swift`, `offline.html`, `lairport.schema.json`, `icons/`, and everything in `apps/native/gen/`. Change `lairport.toml` instead, then run `lairport sync`.

## Commands

- `lairport dev` serves the app on your network and prints a QR code; `lairport dev ios`, `dev android`, or `dev desktop` runs the native app with live reload. `dev --tunnel` reaches a phone on another network (see `running.md`).
- `lairport build ios --simulator`, `build ios`, or `build android` builds on this machine. `build desktop` builds this computer's installers: `.dmg` and `.app` on macOS, `.msi` and `-setup.exe` on Windows, and `.deb`, `.rpm`, `.AppImage`, and an Arch `PKGBUILD` on Linux. Linux menus show `app.description` under the name and file the app under `app.category`, and packages list `app.license`. The installers are unsigned: the macOS app is signed ad-hoc, so people allow it once in Privacy & Security, and Windows SmartScreen asks once too; `APPLE_SIGNING_IDENTITY` signs it with a Developer ID. Share those yourself; `submit` uploads to the phone stores only.
- `lairport build android --cloud` (stable) builds on Lairport Cloud instead, with the account `lairport login` signed in to, and downloads the APK, or the AAB with `--aab` or `--release`, to `target/mobile-cloud`. It needs no Android SDK on this machine and uses the account's build credits, so ask the user before you run it. An APK build ends with a QR code that installs it on a phone; with `--json`, its link is `install.url`. `credentials android create --cloud` or `credentials android push` stores the upload key that signs these builds. Without one, the command warns before it builds (and asks, in a terminal), a test key signs an APK so it installs on phones but not Google Play, and an AAB is unsigned. `--profile <name>` builds a variant from `[profiles.<name>]` in `lairport.toml` (or, with `--cloud`, a profile from the dashboard), whose keys, such as `server.url`, `app.id`, and `app.name`, replace the file's own; use one for a staging app instead of editing `server.url`. `lairport profiles set <name> key=value...` and `lairport environments set <name> NAME=value...` (`--secret` reads a value given by name alone from stdin) manage the dashboard's profiles and environments headlessly; both list with no subcommand and take `--json`. Ask the user before you `delete` one, which needs `--force` without a terminal. `lairport agent pull <run>` writes what a dashboard agent run (Agent #2) applied into the checkout as uncommitted changes, for apps not linked to GitHub; it refuses to replace uncommitted work, so don't pass `--force` without asking the user, and review the result with `git diff`. `lairport link [owner/repo] [--branch <name>]` links the app to the GitHub repo that the dashboard's New build and automations build from, reading the `origin` remote when no repo is given; `lairport unlink` removes it, and `build --cloud` works either way; `link` also writes `[cloud]` to `lairport.toml` (the repo, `[[cloud.automations]]`, and `[cloud.environments.<name>]` with variable and secret names, never values), or creates what an existing `[cloud]` lists, and a push to the linked branch applies it, so change automations and environment names there rather than in the dashboard; `lairport config set <key> <value>` edits one key and keeps the file's comments; ask the user before linking when `build --cloud` suggests it. `build` warns when `server.url` is a quick tunnel from `dev --tunnel` (`*.trycloudflare.com`, `*.sharedwithexpose.com`), because the build stops working when `dev` stops; tell the user, and use a profile with a lasting server for builds they share. A store build (`--release`, `--aab`) refuses one. `[dev] url` (or `dev --url`, alpha) is the user's own tunnel's lasting address, such as a Cloudflare named tunnel: `dev` serves the app there without a quick tunnel, and a profile's `server.url` may use it. Three profiles are built in: `production` is lairport.toml itself (`lairport profiles set production --url https://…` sets `server.url`), and a `development` build loads no server of its own: it opens on a connect screen where each person scans their own `lairport dev` QR code, so one build serves the whole team, and it never goes to a store (`--release` and `--aab` stop with `build::development_for_stores`). The screen offers `LAIRPORT_DEV_URL` first (`lairport profiles set development --url https://…` saves it in `.env`; add `--cloud` to also set the dashboard's dev URL, which needs a sign-in), then `[dev] url`. Neither `set production` nor `set development` needs a sign-in. A `server.url` in `[profiles.development]` makes its builds load that server instead. And `staging` loads a staging server that deploys the `lairport/staging` branch: once `lairport profiles set staging --url https://…` gives it an address, each dashboard agent run pushes every step it applied there and builds its APK with it, as `<app.id>.staging` so it installs beside production. Its name through 0.10 was `preview`, which still works and means `staging`; don't confuse it with the Lairport Preview app. When `server.url` is localhost, `build android --cloud` makes a development build and says so; a store build stops with `build::local_server_url`, so ask the user for their production URL rather than guessing one. `lairport build desktop --cloud` (alpha) builds the Linux (.AppImage, .deb, .rpm) and Windows (-setup.exe, .msi) installers there and downloads them to `target/mobile-cloud/build-<number>/`; they're signed with the keys on the app's Signing page in the dashboard (a Windows code signing certificate or Azure Trusted Signing, and a GPG key that signs inside the .rpm and writes a .asc beside each Linux package), and unsigned for a system without one; `--target linux` or `--target windows` builds one system only. `lairport build android --cloud --submit` (alpha) builds an AAB and has Lairport Cloud upload it to a destination, a saved store target such as Google Play internal testing: `--submit="QA testers"` names one, or a track (`internal`, `alpha`, `beta`, `production`), and plain `--submit` uses `release.play_track`. `lairport submit android --build 9 --to "QA testers"` sends a cloud build already made, without downloading it. `lairport destinations` lists them with what was last sent; `destinations create "QA testers" --track alpha` and `destinations delete <name>` change them (ask before deleting, which needs `--force` without a terminal). Every destination uses the app's one Play service account and the upload key in Lairport Cloud: `credentials android setup` makes the account's key with the gcloud CLI, waits for the user to invite it in Play Console, and sends it, and `credentials android push` sends keys this machine already has. It publishes to the store, so ask the user before you run it; once the app exists in Play Console, its first bundle can go up this way too. `--rollout 10%` starts a staged rollout and `--notes` (or `--notes-file`) adds release notes, here and on `submit android`. `lairport promote 42 --to production` releases a version code the cloud sent on another destination without building again, and `lairport rollout production 50%` (or `--halt`, `--resume`, `--complete`) moves a staged rollout; both publish, so ask first. macOS and iOS cloud builds and TestFlight from the cloud are not available yet.
- `lairport doctor` checks the toolchain and prints each fix; `--fix --yes` runs them, including `rustup component add llvm-tools` when Xcode 27 needs it. Its fixes only install and add; it never deletes your files.
- `lairport devices` lists the simulators, emulators, and phones the app can run on, and which are running. `--device` takes a name, part of one (`--device moto`), or a serial; quote a name with spaces. `lairport dev android --device emulator` uses a running emulator or starts one (`[dev] emulator`, or the only one), waits for it to boot, and stops it when `dev` ends; `lairport emulator create` makes one. `dev` shows the app's own logs and every warning and error; `--verbose` shows Gradle's and the device's whole output. `lairport screenshot` saves what the running one shows, such as while `lairport dev android` runs.
- `lairport verify` (Alpha) opens the app and checks its pages. See "Checking your work" below.
- `lairport auth status` says who is signed in to Lairport Cloud, the plan credits and bonus Android builds left this month (`credits` with `--json`), and whether their plan includes the paid plugins. It never prompts. `lairport login` waits for a person to approve it in a browser, so ask the user to run it.
- `lairport sync --check` fails when generated files are stale. `init` adds `.github/workflows/lairport.yml` to an app that uses GitHub Actions, which runs it with `cargo test -p shared` and `cargo check -p native` on every push; keep those passing.
- To take the app to Google Play or TestFlight from nothing, load the `releasing-to-the-stores` skill. To release: `lairport doctor --release` checks the keys and store credentials, `credentials android create` makes the Android upload key, `credentials ios check` checks the App Store Connect key, team, and app record, `build ios --release` or `build android --release` builds for the stores, and `submit ios` or `submit android` uploads the build. Google Play requires `[android] target_sdk = 36` or higher for a new upload; set it in `lairport.toml` and run `lairport sync`.
- Every command takes `--json`: it prints one JSON document on stdout with `ok`, the command's data, its `messages`, `next_steps`, and on failure an `error` with a stable `code`, `help`, and every `lairport.toml` problem in `issues`, with its line. Nothing prompts under `--json`. Without it, messages go to stderr; when stderr isn't a terminal, each starts with `DONE`, `STEP`, `INFO`, `WARN`, or `ERROR`. Read every `WARN` line: each names its fix.
- Android builds, on Linux and on Lairport Cloud, are stable, and the CLI on Linux and iOS are beta. Push notifications on iOS, desktop, the CLI on macOS and Windows, biometric login, secure storage, and store submission on iOS (`submit ios`) are alpha. Uploading to Google Play with `submit android` is stable, and Destinations (`build android --cloud --submit`, `submit android --build`, `lairport destinations`, `promote`, `rollout`) are alpha but print no warning, and the CLI prints one warning line when a command uses them. When you suggest an alpha feature, say it is in alpha.

## Conventions

- Optional features come from `lairport install <feature>...`, never by hand. It takes several at once, such as `lairport install header haptics barcode-scanner`, and `--dry-run` shows the changes first. `lairport install` alone lists them all, grouped. The features: `tabs`, `header`, `offline-page` (your own `resources/native/offline.html`), `native-screens` (the SwiftUI and Compose screen registries), `push-notifications`, the free plugins `notification`, `camera`, `barcode-scanner`, `biometric`, `share`, `browser`, `clipboard-manager`, `transfer`, `review`, `microphone`, `haptics`, `geolocation`, `keyboard`, `device`, and `store`, and the paid `biometric-login`, `secure-storage`, `offline`, `sqlite`, `privacy-screen`, and `oauth`. It updates `lairport.toml` without touching your comments, adds the permission a plugin needs with a reason to reword, adds files only where you have none, and runs `sync`. `init --with tabs,sqlite` adds them at the start. On a new `laravel new --rust` app only, `init --starter-kit` (Alpha) also adds login, registration, settings, and shadcn's interface, with the native tab bar in place of its sidebar and the native `[header]` in place of its web header (turned off on the login and registration pages); it refuses an app that has pages of its own. `--starter-kit=native` is the same kit with the dashboard and login as SwiftUI and Compose screens.
- A native screen draws one page with SwiftUI and Compose from the page's own Inertia props: register it under the component name the handler renders, in `apps/native/ios/Screens/Screens.swift` and `apps/native/android/screens/Screens.kt`, and add a `[[rules]]` entry with `presentation = "native"` for its path. Don't write an API for it, and keep the web page, which the browser and older builds still use. The screen's `navigator` visits, posts forms (errors come back in `props["errors"]`), and goes back through the WebView, so sessions, redirects, and Back need nothing extra.
- For a bottom sheet in the starter kit, use `resources/js/components/ui/drawer.tsx`. Never put `fixed bottom-0` or `transition-transform` on `@ui-sdk/react`'s `DrawerContent`: on a phone the drawer places its content itself, and `bottom-0` squeezes it to its handle. Keep the drawer rules in `resources/css/app.css`.
- Push notifications: `lairport install push-notifications`, then `native.push.register()` on the phone after login, sending its token to your server, and the `lairport::push::Push` notification channel (`#[via(Push)]`) on the server, whose `PushMessage` can set `.url(...)` and `.badge(n)`. `native.push.onTap(callback)` runs when the user taps a notification and `onReceive(callback)` when one arrives while the app is open; both return a function that stops listening. Add a `#[listener]` for `lairport::push::DeviceGone` that deletes the device, and call `native.push.unregister()` and delete the phone's device on logout. Read `lairport docs push-notifications` for the Firebase and APNs setup, the `.env` keys, and the notification icon.

- Configure, don't code. A permission, plugin, tab, or deep link is a `lairport.toml` change, not Swift, Kotlin, or JSON. For example, the camera:

  ```toml
  [permissions]
  camera = "Scan receipts to attach them to expenses."

  [plugins]
  barcode-scanner = true
  ```

- To take a photo, a plain file input opens the camera on both phones and needs no plugin, only `[permissions] camera`: `<input type="file" accept="image/*" capture="environment">`. Submit it with an ordinary Inertia form.

- Scan barcodes with `native.scanner.scan()`, on a page with a transparent background and a Cancel button that calls `native.scanner.cancel()`. It scans behind the page, because the full-screen scanner covers it and the Back button does not close it, so a scan that finds no code would trap the user.
- On Android the page shrinks when the keyboard opens, so it stays above it, and `100vh` and `100dvh` shrink with it. Use `100lvh` for a section that should keep the full screen height.
- Permission text is the sentence iOS shows the user. Say why the app needs it, in plain words.
- A setting that `lairport.toml` has no key for goes in `[ios.info_plist]` or `[android.meta_data]`, never in the generated plist or manifest. `[ios.info_plist]` takes any TOML value, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]`. A key that `lairport.toml` already sets, such as `CFBundleVersion`, is rejected with the key to use instead. `[android.meta_data]` values may read `${NAME}` from the environment or `.env`, so an API key stays out of `lairport.toml`; `sync` stops when the variable is not set. `[android] target_sdk` and `compile_sdk` override Tauri's SDK levels; Google Play needs `target_sdk` 36 or higher.
- Native setup that comes with a plugin, such as a receiver or service with its own `<meta-data>`, belongs in the plugin: its Android library's `AndroidManifest.xml`, which Gradle merges into the app, and its `build.rs`, which can call `tauri_plugin::mobile::update_android_manifest`, `update_info_plist`, and `update_entitlements`. `sync` keeps what those write.
- The native tab bar from `[[tabs]]` shows only on pages under a tab's path, so a login page under no tab hides it. When the app's pages sit under a value from the URL, such as `/{household}/lists`, put that route parameter in the tab's path instead of a fixed value such as `/sunny-house/lists`: the tab fills it from the last page that had one. Tapping the current tab reloads it. Pull to refresh is on for every page; set `pull_to_refresh = false` in a `[[rules]]` entry that matches a page where a reload would lose input. Rules apply in order, the way CSS cascades: a page takes each key from the last matching rule that sets it, so a later rule changes only the keys it names. Put broad patterns first and exceptions after.
- `[header]` adds a native header with the page's `<Head title>`, a back button below a tab's own page, and the links in `[[menu]]`. Hide it on pages with their own branding, such as the login page, with `header = false` in `[[rules]]`. When the app draws a header or tabs, `native.chrome.header` and `native.chrome.tabs` are `true`, so hide the web layout's own header and navigation then, never on `native.is_app` alone. Hide every copy: a web header, a bottom navigation bar, and a page's own Back link all duplicate the native ones, and `lairport verify` warns about each. Give each page its own `<Head title>`, which the native header shows. If the app registers a service worker, as a PWA does, register it only when the `native` prop's `is_app` is false (`usePage().props.native?.is_app`), never inside the app: a service worker answers requests itself, so the server never sees the app's user agent and sends the web version of the page. Check the `native` prop rather than `native.isNative()`, which is `false` in `lairport verify browser`.
- When the server cannot be reached, the app shows its offline page and checks the server every two seconds, returning as soon as it answers.
- `secure-storage`, `biometric-login`, `sqlite`, `offline`, and the Alpha `privacy-screen` and `oauth` are paid plugins from the `lairport` Cargo registry, which needs `lairport login` with a Starter or Pro plan. Run `lairport auth status --json` first: `paid_plugins` says whether this machine can download them. Tell the user before you enable one, with `lairport install <plugin>`. Cargo then reads the registry for the whole workspace, so the server's own build needs it too: where `lairport` isn't installed, such as on Laravel Cloud, tell the user to set `CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token` and `CARGO_REGISTRIES_LAIRPORT_TOKEN` to a read-only API token from the dashboard in the server's environment, both of them, before they deploy. `native.secureStorage` keeps secrets such as API tokens in the Keychain or the Android Keystore. `native.biometricLogin` keeps a remember-me login behind Face ID or a fingerprint, and needs `permissions.biometrics`; its `available()` is `false` on a phone with only a PIN, so offer it only when that is `true`. `enable()` works only after a login with remember me, so call it only when `remember` was checked (or check remember me by default in the app), and keep a visible Sign in with Face ID or fingerprint button on `/login` for when the user dismisses the prompt that opens with the page. `native.db` is a local SQLite database, and `native.offline` queues form requests while the phone is offline. Every `native.offline.post()` (and `put`, `patch`, `delete`) caller handles both results: `status: 'sent'` as usual, and `status: 'queued'` by telling the user it will send once they're back online, never silently. Pages that queue call `native.offline.sync()` when they mount and subscribe with `native.offline.onSync(...)`, whose return value unsubscribes, to reload their props with `router.reload()` once it synced. Never call `router.reload()` or `router.visit()` after a `queued` result, only after `status: 'sent'` with `response.ok`: an Inertia request with no connection replaces the page with the offline page, hiding the queued message and its confirmation. For the same reason, a page that polls with `setInterval(() => router.reload(...))` skips the reload while `native.network.online()` is `false`. `privacy-screen` needs `permissions.biometrics`, which `install` adds. `native.privacyScreen.enable()` hides the app's pages in the app switcher (and in screenshots on Android), `lockAfter(seconds)` locks the app after that long away, and `lockAfterIdle(seconds)` after that long without a touch or keystroke while it stays open, until the user unlocks it with Face ID, a fingerprint, or the passcode; call them once, such as after login, and pair `onUnlock` with `native.biometricLogin.login` when the session may have ended. `native.oauth.signIn({ authorizeUrl, tokenUrl, clientId, scopes })` signs in with a provider such as Auth0 or Entra ID in the system's sign-in sheet, with PKCE, and resolves the tokens, or `null` outside the phone app, so keep the web sign-in as the fallback. It needs a scheme in `deep_links.schemes`, which `lairport install oauth` adds as the app ID when the app has none, and the provider must list `<scheme>://lairport/oauth` (`native.oauth.redirectUri()`) in its allowed callback URLs; tell the user to add it. Send the `idToken` to your server to log the user in, never trust it in the page.
- Keep one Inertia frontend. Call device APIs through `@lairport/core` (`useNative()` in React or Vue); "Device APIs" below lists them all. In a browser they use the matching web API or do nothing, and during server-side rendering they do nothing, so the same page works everywhere. Use `native.invoke` only for your own commands in `apps/native/src/lib.rs`; `sync` allows every command you register with `tauri::generate_handler!` for your server's pages, and Tauri refuses the rest. Branch on `native.isNative()` only when the experience must differ.
- On the server, `lairport::Native::from(request)` is the `native` prop `init` shares from `HandleInertiaRequests`, and `use lairport::NativeRequest as _;` adds `request.is_native_app()`, `native_platform()`, and `native_app_version()`. Add `.middleware(lairport::native)` to a route only the app should reach; a browser gets a 404. With the `offline` plugin, add `lairport::idempotent` to the web middleware so a resent form runs once.
- Requests from the phone app end their user agent with `Lairport/<app.version> (ios; …)` or `(android; …)`, followed by `header` and `tabs` when the app draws them, or `none`, so the server can tell the app from a browser. Read it through the `native` prop (`is_app`, `platform`, `chrome`), never by parsing the user agent yourself. The desktop app sends no marker, so the server gives it what a browser gets, such as a sidebar instead of the native tab bar.
- The desktop app runs the same pages in a resizable window. Phone-only features do nothing there, as in a browser: `native.haptics`, `native.biometrics` (`available()` is `false`, so fall back to `confirm()`), and `native.scanner`. `native.isDesktop()` and `native.platform()` (`'macos'`, `'windows'`, or `'linux'`) tell it apart. Links to other hosts open in the browser, and `deep_links.schemes` open the app.
- When a link opens in the browser during `lairport dev`, the output says so; add the host to `server.allowed_hosts` if it should stay in the app.
- Don't build a separate mobile API. Handlers, validation, auth, and sessions stay the same; the app is another browser for your Laravel Rust server.
- Write the Rust in `apps/native` and `crates/shared` the way the rest of this app is written: expressive names, short functions, no speculative layers, comments only for a non-obvious why.
- Leave `server.url` as the production URL. `lairport dev` points the app at this machine for you.
- An APK signed with a different key than the installed app, such as a cloud build over a local one, fails to install with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`. Run `adb uninstall <app.id>` once to switch, which deletes the app's data on the phone.
- An APK built for the production `server.url` has only the native changes (`lairport.toml`, `apps/native`). Page and server changes reach it once they are deployed there, so try them first with `lairport dev android`, or set the built-in `preview` profile's server so agent runs' APKs load it.

## Reviewing an app for mobile

When asked to review the app for mobile, read its routes, layouts, and pages, then suggest features as a short list: what each gives this app, and the command that adds it. Run a command only once the developer agrees, and never add a feature by hand.

- Tabs: when the app has a main navigation, such as a sidebar, suggest `lairport install tabs`, then set `[[tabs]]` to its top destinations (2 to 5) and hide the web navigation when the app draws the tab bar. Move anything only that navigation reached, such as Log out, onto a page a tab opens.
- Header: suggest `lairport install header` for a native title bar and back button, with `header = false` in `[[rules]]` for the login and registration pages. In React, `useNativeChrome()` from `@lairport/core/react` says whether the app draws the tab bar (`tabs`) and header (`header`), and `<AppOnly>` and `<WebOnly>` show their children in one place only, all read from the `native` prop so nothing flashes.
- Offline page: suggest `lairport install offline-page`, then restyle `resources/native/offline.html` with the app's name and dark mode. Take its colors from the CSS variables `sync` adds from `[splash]`: `--lairport-background`, `--lairport-text`, `--lairport-dark-background`, and `--lairport-dark-text`; change the colors in `[splash]`, never by reading the app's Tailwind theme. It shows when the server cannot be reached, so it cannot be an Inertia page: keep it one HTML file with inline styles, no server assets, and keep its script that returns to the app.
- Push notifications: when the app sends notifications (`#[notification]` impls), suggest `lairport install push-notifications` and a `#[via(Push)]` method on the notifications people should get on their phone.
- Biometric login (paid): when the app has a login, suggest `biometric-login` to sign people back in with Face ID or a fingerprint.
- Secure storage (paid): when pages keep tokens or secrets in `localStorage`, suggest `secure-storage`.
- Offline forms and SQLite (paid): when people fill in forms where the network is poor, such as in the field, suggest `offline`; for data that must live on the phone, `sqlite`.
- Downloads and uploads (Alpha): when pages download large files, such as reports or recordings, or upload videos, suggest `lairport install transfer` and `native.files.download()` and `.upload()` with an `onProgress` bar. Downloads carry no session cookie, so the page downloads its own routes through a `url::temporary_signed_route` URL behind `ValidateSignature`.
- Device (Alpha): when the app lists signed-in devices or sends device details with support requests, suggest `lairport install device` for `native.device.installId()` and `model()`; when a page handles a refused permission, `native.device.openSettings()` sends people to turn it back on.
- Microphone (Alpha): when pages take voice notes or spoken answers, suggest `lairport install microphone` and `native.microphone.start()`, `pause()`, `resume()`, `stop()`, with `onLevel(callback)` for a meter and `onInterrupt(callback)` to offer resuming after a phone call. `stop()` resolves `{ path, name, duration }`; post `await recording.file()` with Inertia, or `path` with `native.files.upload`. Pages that record with `getUserMedia` themselves still work in release builds, but not during `dev` on an iPhone.
- Background audio (Alpha): when pages play podcasts, music, audiobooks, or lessons people listen to with the screen off, suggest `lairport install media` and `native.media.play({ url, title, artist, artwork })`, with `onChange(callback)` for a progress bar. It keeps playing in the background with controls on the lock screen and in the notification, and pauses for phone calls. Video needs no plugin: a `<video>` element plays full screen.
- Store reviews (Alpha): when the app has a moment people are glad of, such as a finished order or a goal reached, suggest `lairport install review` and `native.review.request()` after that moment, never from a button: Apple and Google limit how often the prompt shows and never say whether it did.
- Permissions: for each device API a page calls, check `[permissions]` has a reason that says what this app uses it for.

Say which suggestions are paid. Finish by running `lairport doctor`, `lairport sync --check`, and `lairport verify`. `lairport install --help` lists every feature, and which are paid.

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
      "follow_up": ["Set [[tabs]] to /dashboard, /notes, and /settings/profile", "Hide the sidebar when useNativeChrome().tabs is true, and keep a Log out button on the Settings page"],
      "files": ["lairport.toml", "resources/js/layouts/AppLayout.tsx"]
    }
  ]
}
```

- `id` is the feature's name in `lairport install --help`, or `permissions` for permission reasons, which have no command (`command` is then `null`).
- `adds` says what the feature gives this app, in one or two sentences that name its pages, not the feature in general.
- `recommended` is `true` for what this app clearly benefits from, and `false` for what fits only if the developer wants it.
- `follow_up` lists the edits that complete the feature after its command runs, in plain words that can be shown as they are.
- `files` lists the app's files its `follow_up` edits change, as you found them, relative to the project root, so whoever applies it starts there instead of searching again.
- Each `id` appears once. `version` stays `1` when a field is added, and becomes `2` when one is renamed, removed, or changes meaning.

Then review every route in `src/routes/` (`web.rs`, `api.rs`), and add each page and form to a `routes` list next to `suggestions`, with the verdict that fits it and why:

```json
"routes": [
  { "method": "GET", "path": "/notes/create", "verdict": "sheet", "reason": "A form for a new note, which people close to go back to the list.", "files": ["resources/js/pages/notes/create.tsx"] },
  { "method": "GET", "path": "/dashboard", "verdict": "keep", "reason": "Shows today's numbers, which must be live.", "files": ["resources/js/pages/dashboard.tsx"] }
]
```

| `verdict` | When | What applying it does |
| --- | --- | --- |
| `sheet` | A create or edit page | `presentation = "modal"` in a `[[rules]]` entry, so it opens as a sheet |
| `no_header` | A page with its own branding, such as login or registration | `header = false` in a `[[rules]]` entry |
| `pull_to_refresh` | A list people check for new entries | Keeps `pull_to_refresh` on, which it is by default, against broader rules |
| `no_pull_to_refresh` | A long form, where a reload loses what was typed | `pull_to_refresh = false` in a `[[rules]]` entry |
| `offline` (paid) | A form people fill in where the network is poor | Sends it with `native.offline` |
| `sqlite` (paid) | A page whose data must read offline | Keeps its data on the phone with `sqlite` |
| `keep` | A page that needs live data, or is fine as it is | Nothing |
| `native_screen` | A good candidate for a future native SwiftUI or Compose screen, such as a map or camera view | Nothing; it's a note |

- Every route appears at least once. One that two verdicts fit appears once for each, and a JSON route in `api.rs` that no page posts to is `keep`.
- `path` is the route as `src/routes/` declares it, with its parameters, such as `/notes/{note}/edit`. `reason` names what the page does in this app, in one sentence.
- `files` lists the page and form files the verdict changes, relative to the project root.
- The rows the developer picks are applied as one suggestion of each kind: `rules` (with `command` `null`) for `sheet`, `no_header`, `pull_to_refresh`, and `no_pull_to_refresh`, and `offline` or `sqlite` for theirs, with one `follow_up` line for each row.

### Applying chosen suggestions

When asked to apply chosen suggestions by `id`, such as "apply mobile suggestions tabs, push-notifications", run each one's `command`, then make its `follow_up` edits, starting from its `files`. Run nothing that wasn't chosen. Before you finish each one, run the app's own checks as its `AGENTS.md` and `package.json` list them, such as `cargo fmt`, `npm run check:fix`, `npm run types:check`, and `cargo test`, and fix what your change broke; add a feature test for each route you add, and update the typed route helpers when the app has them. Finish with `lairport doctor`, `lairport sync --check`, and `lairport verify`. Then write what happened next to the suggestions, as `mobile-applied.json`:

```json
{
  "version": 1,
  "results": [
    { "id": "tabs", "status": "applied", "reason": "", "files": ["lairport.toml", "resources/js/layouts/AppLayout.tsx"] }
  ]
}
```

`status` is `applied`, `failed` (its command or a check failed; say why in `reason` and undo its edits), or `skipped` (say why). `files` lists every file the suggestion changed.

## Building pages that feel native

The app shows your Inertia pages, so a page feels native when it follows these rules. Check each new page against them.

- **Chrome.** When the app draws a header or tab bar, hide the page's own. `useNativeChrome()` from `@lairport/core/react` or `@lairport/core/vue` returns `{ header, tabs }` (a computed ref in Vue), and `<AppOnly>` and `<WebOnly>` show their children in one place only; all three read the `native` prop, so nothing flashes. Never hide chrome on `native.is_app` alone: an app without `[header]` still needs the page's title.
- **Titles.** The native header shows each page's `<Head title>`, so give every page a short one.
- **Touch targets.** Make buttons and fields at least 44 points tall in the app. A Tailwind variant scoped to the app does it without changing the web: add `{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %}` to the `<html>` tag in `resources/views/app.html`, so the server sets it and SSR pages have it from the first paint (not from `app.tsx`, which runs after an SSR page paints), add `@custom-variant app (&:where([data-app], [data-app] *));` to `app.css`, and use `app:h-11` next to `h-9`.
- **Safe areas and the keyboard.** The app keeps the page clear of the status bar, notch, and home indicator, and on Android shrinks it above the keyboard. If you add `viewport-fit=cover` to the viewport meta tag, pad fixed headers and footers with `env(safe-area-inset-top)` and `env(safe-area-inset-bottom)`. Use `100lvh`, not `100vh`, for a section that must keep the full screen height while the keyboard is open.
- **Dark mode.** Pages follow the phone's appearance like the browser's. Set `[splash] background` and `dark_background` to the pages' own background colors, so the launch screen and, on Android, the tab bar and the strips behind the system bars match them.
- **Feedback.** Call `native.haptics.impact('light')` on a tap that changes something, `success()` when a form saves, and `error()` when it fails. They do nothing in a browser.
- **Lists and forms.** Keep one column, full-width fields, and the primary action at the end of the form. Use `type="email"`, `inputmode="numeric"`, and `autocomplete` so the right keyboard opens.
- **Links.** Links to `server.url` and `server.allowed_hosts` stay in the app; other hosts open in the browser, and only `http`, `https`, `mailto`, and `tel` links leave the app. Use ordinary `<Link>`s: Inertia visits keep the native header and tabs in step.
- **Traps in a WebView.** Keep Log out reachable from a page a tab opens, since the sidebar that held it is hidden. An email verification link opens in the phone's browser unless `deep_links.hosts` lists the server's host, so the verify-email page needs a button that reloads it to see the change. When the app returns from the background, reload stale data with `document.addEventListener('visibilitychange', ...)` and `router.reload({ only: [...] })`, since the page was never closed. `window.open` and `target="_blank"` open the browser.
- **Visits nobody tapped.** Android and iOS skip a history entry the page added without a tap, so Back can jump past several pages at once. Redirect from the server, never with `router.visit()` in a mount effect or a timer. A visit the user didn't start by tapping the page, such as in `native.push.onTap` or `native.deepLink.onOpen`, uses `router.visit(url, { replace: true })`.

## Checking your work

Check every change in the app itself before you call it done:

```sh
lairport config check --json      # lairport.toml is valid
lairport sync --check             # generated files are up to date
lairport verify                   # open the app and check its pages
```

`lairport verify` (Alpha) builds the assets, starts the server, opens the app on the running simulator, emulator, or phone, and visits `server.start_path` and every tab and menu page, or the pages you pass with `--path /receipts --path /receipts/new`. A page fails when the server answers with a 5xx or a 404, it throws a JavaScript error, the server panics, or a dialog, drawer, or menu runs off the screen; it warns when a page redirects, scrolls sideways, lacks the `native` prop, is served by a service worker, draws its own header, bottom bar, or Back under the native ones, or a dialog cuts off its buttons, and when every page has the same title; with `--dark`, it warns when a page stays light under the dark header and tab bar. Verify opens each dialog, drawer, and menu a page's `aria-haspopup`, `popovertarget`, or `commandfor` buttons and `<details>` menus open, up to eight a page, and screenshots it. A tab path with a route parameter, such as `/{household}/lists`, takes its value from a page visited before it, so pass such a page first with `--path`. `--login <email> --password <password>` (or `LAIRPORT_VERIFY_PASSWORD`) logs in on `/login` first (`--login-path /auth/sign-in` for another page), and `--dark` checks every page in dark mode too, on a phone or in Chrome; the desktop app follows the system's appearance. Screenshots, the server log, the device log, and `results.json` go to `target/lairport/verify/<target>`; read the screenshots to see the page as the user would. With `--json`, the pages and their problems come back on stdout. `verify desktop` screenshots the app's window alone. On Linux it brings that window to the front for each screenshot and takes none when it can't confirm the window is in front, then gives focus back to the window the user had, so tell the user it will take focus while it runs, and that a notification shown at that moment can appear in a screenshot.

With no simulator, emulator, or phone, which is common in CI and containers, `lairport verify browser` checks the same pages in Chrome at a phone's size, with touch and the app's user agent, so the server renders the app's version of each page. Each page gets the height the Android header and tab bar leave it, following `[header]`, `[[tabs]]`, and `[[rules]]`, and its screenshot shows a stand-in for both around it; `--bare` screenshots the page alone. It can't call plugins; for those, ask the user to run `lairport verify` with a device, or use `lairport screenshot` while `lairport dev android` runs. Server code is checked as usual with `cargo test`; send `User-Agent: Lairport/1.0.0 (android; header; tabs)` in a feature test to get the app's version of a page. `cargo check --manifest-path apps/native/Cargo.toml` checks the app's own Rust without a phone toolchain.

## Device APIs

Every API is on `native` from `@lairport/core`. In a browser each uses the matching web API or does nothing, and during server-side rendering it does nothing. Enable the plugin in brackets first, with `lairport install`.

| API | What it does | Plugin |
| --- | --- | --- |
| `native.isNative()`, `platform()`, `isDesktop()` | Where the page runs: `'ios'`, `'android'`, `'macos'`, `'windows'`, `'linux'`, or `'web'` | none |
| `native.share({ title, text, url })` | The system share sheet; `false` when there is none | none |
| `native.invoke(command, args)` | Your own commands in `apps/native/src/lib.rs` | none |
| `native.haptics.impact(style)`, `success()`, `warning()`, `error()`, `selection()`, `vibrate(ms)` | Haptic feedback | `haptics` |
| `native.biometrics.available()`, `method()`, `authenticate(reason)` | Face ID, Touch ID, or a fingerprint | `biometric` |
| `native.storage.get(key)`, `put()`, `has()`, `forget()` | A key-value store on the device | `store` |
| `native.clipboard.copy(text)`, `read()` | The clipboard | `clipboard-manager` |
| `native.location.current()`, `watch(callback)` | Where the device is, now or each time it moves | `geolocation` |
| `native.scanner.scan()`, `cancel()` | Barcodes and QR codes | `barcode-scanner` |
| `native.network.online()`, `onChange(callback)` | Whether the device is online | none |
| `native.dialog.alert(message)`, `confirm(message, { okLabel, cancelLabel })` | The system's alert and confirm dialogs | `dialog` |
| `native.dialog.actionSheet({ title, message, actions })` | A list of actions from the bottom of the screen; resolves the chosen label, or `null` | none (Alpha) |
| `native.toast(message, { duration })` | A short message that goes by itself: a Snackbar on Android, a banner on iOS | none (Alpha) |
| `native.app.onPause(callback)`, `onResume(callback)` | The app leaving the screen and coming back | none (Alpha) |
| `native.app.onBack(handler)` | Back pressed, on Android or the header's Back; return `true` to keep the page, such as to close its own menu | none (Alpha) |
| `native.screen.lock('portrait' \| 'landscape')`, `unlock()` | Lock the way the screen turns, within `app.orientation` | none (Alpha) |
| `native.opener.open(url)` | Opens a web page, `mailto:`, or `tel:` link outside the app | none |
| `native.os.version()`, `arch()`, `locale()` | The operating system's version, processor, and language | `os` |
| `native.deepLink.onOpen(callback)` | Each link that opens the app, before the app opens its page | `[deep_links]` (Alpha) |
| `native.camera.takePhoto()`, `recordVideo()`, `native.gallery.pickOne()`, `pick()` | A `File` from the camera or photo library, to upload with an Inertia form | `camera` (Alpha) |
| `native.gallery.save(file)` | Saves a photo or video (`File`, `Blob`, or a downloaded `path`) to the phone's photo library; `null` when refused, a download in a browser | `camera` (Alpha) and `[permissions] save_photos` |
| `native.browser.open(url)` | A web page over the app, in a Custom Tab or Safari view | `browser` (Alpha) |
| `native.keyboard.onChange(callback)`, `hide()`, `accessoryBar(visible)` | The on-screen keyboard | `keyboard` (Alpha) |
| `native.device.installId()`, `model()`, `battery()`, `flashlight(on)`, `openSettings()` | An ID for this install, the model, the battery, the flashlight, and the app's page in Settings | `device` (Alpha) |
| `native.microphone.start()`, `pause()`, `resume()`, `stop()`, `onLevel(callback)`, `onInterrupt(callback)` | Microphone recording as `.m4a`, with a level meter; a phone call pauses it. `stop()` resolves `{ path, name, type, duration, size, file() }`. Refusals throw `MicrophoneError` with a `code` such as `permissionDenied` | `microphone` (Alpha) |
| `native.media.play({ url, title, artist?, album?, artwork? })`, `pause()`, `resume()`, `stop()`, `seek(seconds)`, `state()`, `onChange(callback)` | Audio that keeps playing in the background, with lock-screen and notification controls. `state()` resolves `{ playing, position, duration, url }`; `onChange` hears `playing`, `paused`, `ended`, `position` about once a second, `interrupted`, `stopped`, and `error`. Plays https://, and files the app saved. Refusals throw `MediaError` with a `code` such as `notAllowed`. In a browser, an `<audio>` element with the Media Session API | `media` (Alpha) |
| `native.review.request()` | The store's review prompt, Google Play's or StoreKit's. Resolves once asked; the stores limit how often it shows and never say whether it did | `review` (Alpha) |
| `native.files.download(url, { name, onProgress })`, `upload(url, file, { field, data, method, onProgress })` | Downloads into the app's folder and uploads with progress. A `File` posts as a form with the session; a downloaded `path` is sent as the body, for `storage::temporary_upload_url`. Errors throw `TransferError` with `status` and `body` | `transfer` (Alpha) |
| `native.files.move(from, to, { overwrite })`, `copy(from, to, { overwrite })`, `list(folder?)` | Moves, copies, and lists the app's own files: documents (where `download` saves), data, cache, and Downloads on the desktop. A bare name is in documents; other paths are refused. Refuses to replace a file unless `overwrite` | none (Alpha) |
| `native.notifications.granted()`, `requestPermission()`, `send(title, options)` | Local notifications | `notification` |
| `native.push.register()`, `unregister()`, `onTap(callback)`, `onReceive(callback)` | Push notifications | `push-notifications` |
| `native.secureStorage.get()`, `put()`, `has()`, `forget()` | The Keychain and Android Keystore | `secure-storage` (paid) |
| `native.biometricLogin.available()`, `enabled()`, `enable(reason)`, `login(reason)`, `disable()` | Sign back in with Face ID or a fingerprint | `biometric-login` (paid) |
| `native.privacyScreen.enable()`, `disable()`, `lockAfter(seconds)`, `lockAfterIdle(seconds)`, `status()`, `unlock()`, `onLock()`, `onUnlock()` | Hide the app in the switcher, and lock it after time away or idle | `privacy-screen` (paid, Alpha) |
| `native.oauth.signIn(provider)`, `refresh()`, `redirectUri()` | OAuth sign-in in the system's sheet | `oauth` (paid, Alpha) |
| `native.db.select()`, `selectOne()`, `insert()`, `update()`, `delete()`, `statement()`, `transaction()`, `migrate()` | A SQLite database on the phone | `sqlite` (paid) |
| `native.offline.post()`, `put()`, `patch()`, `delete()`, `queued()`, `sync()`, `onSync()`, `forget()` | Requests that wait for a connection | `offline` (paid) |

Every `on...` function, and `location.watch`, returns a function that stops listening. `lairport docs js-adapter` has every option and return value.

## Calling the device from a page

Import `native` from `@lairport/core` in any page. In the app it reaches the device; in a browser each call uses the web's own version, such as the file chooser for `native.gallery.pickOne()`, or does nothing, and during server-side rendering it does nothing. A call like this one needs no branch:

```tsx
import { native } from '@lairport/core';

function remove(log: SymptomLog) {
    if (confirm('Remove this symptom log?')) {
        void native.haptics.impact('light');
        router.delete(`/symptoms/${log.id}`);
    }
}
```

Enable the plugin first (`haptics = true` under `[plugins]` in `lairport.toml`).

Features that exist only in the app resolve `null` or `false` in a browser, never throw: `native.oauth.signIn()`, `native.scanner.scan()`, `native.push.register()`, `native.biometrics.available()`, `native.biometricLogin.login()`, `native.device.model()`, and `native.secureStorage.put()`. Write the web version as that result's branch, so one page serves both, and never leave it as a dead end. The same `null` covers a user who cancels in the app:

```tsx
const tokens = await native.oauth.signIn(provider);

if (!tokens) {
    return router.visit('/login');
}
```

`native.db` is the one exception: it throws in a browser, so call it only when `native.isNative()` is `true`.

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
