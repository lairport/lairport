# Release Notes

Every Lairport release ships the same version of `lairport` (the CLI), `lairport-laravel` (the library your app uses), `lairport-config`, and `@lairport/core` (the JavaScript package). Before 0.6.0 they had their own version numbers, which each section names.

New features are Alpha until the [status page](https://docs.lairport.app/status/) says otherwise.

## Unreleased

- Native screens: a `[[rules]]` entry with `presentation = "native"` shows your own SwiftUI or Compose screen for the page, drawn from the props its Inertia handler already sends. The app still makes each visit as an Inertia visit, so the session, redirects, validation errors, the header, the tabs, and Back need no API. A component with no screen opens as the web page. A native page the user opened before opens again while the server can't be reached; a form sent from it says the app is offline. Pull to refresh loads a screen's props again, and `navigator.theme()` and `setTheme` change the app's Appearance from a screen. `lairport install native-screens` adds the two screen registries, and `lairport init --starter-kit=native` no longer needs `LAIRPORT_PREVIEW_NATIVE_KIT` and draws login, register, the dashboard, and the profile, password, and appearance settings natively. `@lairport/core` hands the app each page object, and needs this release's app.
- `lairport init --starter-kit=hybrid` and `native` load the scaffold's web font without blocking the page, so on a slow or captive network the app shows its first page in a few seconds instead of after half a minute.

## [v0.13.1](https://github.com/lairport/lairport/compare/v0.13.0...v0.13.1) - 2026-12-22

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.13.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.13.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.5.0 came out on 22 December work with Lairport again. `lairport-laravel` accepts `laravel-rust` 0.2, 0.3, 0.4 and 0.5, and `lairport init` and `doctor` accept the same versions. Before, `init` stopped with "this app uses laravel-rust 0.5, which came out after this lairport". Apps on 0.2, 0.3 and 0.4 stay where they are.

## [v0.13.0](https://github.com/lairport/lairport/compare/v0.12.2...v0.13.0) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.13.0. New free plugin `lairport-media` 0.1.0-alpha.1, with its JavaScript package `@lairport/plugin-media`.

### Upgrading

- Install the new CLI with `cargo install lairport`. In your app, change the `lairport` dependency's version to `"0.13"` in `Cargo.toml`, run `cargo update -p lairport-laravel`, and install `@lairport/core@^0.13.0`. Run `lairport sync` before rebuilding to pick up the new file commands.

### Added

- `native.files.move(from, to)`, `copy(from, to)`, and `list(folder)` move, copy, and list the app's own files: documents (where `download` saves), app data, the cache, and Downloads on the desktop. A bare name means a file in documents, any other path is refused, and an existing file is replaced only with `{ overwrite: true }`. Run `lairport sync` to add it.
- `native.media` plays audio that keeps playing in the background, such as podcasts, music, and audiobooks, with play, pause, and seek on the lock screen and in the notification. `media = true` adds the new free plugin `lairport-media` (MIT or Apache-2.0), which plays through Media3 on Android and `AVPlayer` on iOS, pauses for phone calls and unplugged headphones, and adds the `audio` background mode to the iOS app. In a browser and the desktop app it plays through an `<audio>` element. Any Tauri 2 app may use it through `@lairport/plugin-media`. See [Playing Media](https://docs.lairport.app/media/).
- The agent's review in Lairport Cloud gives every page and form in `src/routes/` a verdict: open as a sheet, no header, pull to refresh or not, an offline form, SQLite, leave as is, or a native screen later. Pick rows in the review's Routes table and they apply as one page rules, `offline`, or `sqlite` suggestion. `mobile-suggestions.json` gains a `routes` list and stays version 1.

## [v0.12.2](https://github.com/lairport/lairport/compare/v0.12.1...v0.12.2) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.12.2` in your app.

### Fixed

- On Android, the bars behind the status bar and the navigation bar take the connect page's own color, so Lairport Preview's navy introduction no longer sits between two white bars. A server's pages get your app's colors back. Run `lairport sync` and rebuild a development build to pick it up.

## [v0.12.1](https://github.com/lairport/lairport/compare/v0.12.0...v0.12.1) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.1, with the new JavaScript packages `@lairport/plugin-microphone` and `@lairport/plugin-review` 0.1.0-alpha.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.12.1` in your app.

### Added

- `@lairport/plugin-microphone` and `@lairport/plugin-review` 0.1.0-alpha.1, the microphone and review plugins' own JavaScript packages, so any Tauri 2 app can use them without `@lairport/core`. Each crate's README shows how.

### Changed

- The connect page that Lairport Preview opens counts the live demo's 32 native features, with the microphone, the store review prompt, and saving photos.

## [v0.12.0](https://github.com/lairport/lairport/compare/v0.11.1...v0.12.0) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.0. New free plugins `lairport-microphone` and `lairport-review` 0.1.0-alpha.1, and `lairport-camera` 0.1.0-alpha.3.

### Upgrading

- Install the new CLI with `cargo install lairport`. In your app, change the `lairport` dependency's version to `"0.12"` in `Cargo.toml`, run `cargo update -p lairport-laravel`, and install `@lairport/core@^0.12.0`. Run `lairport sync` before rebuilding to include the new native plugins and photo-saving permission.

### Added

- `native.microphone`, with `microphone = true` under `[plugins]` or `lairport install microphone`, records from the microphone as AAC in an `.m4a` file: `start()`, `pause()`, `resume()`, and `stop()`, which resolves the recording's `path`, `name`, `type`, `duration`, and `size`, and a `file()` to post with Inertia. `onLevel(callback)` hears the level from `0` to `1` for a meter, and `onInterrupt(callback)` hears a phone call or another app pausing the recording, which `resume()` carries on. It needs `[permissions] microphone`, and refusals throw a `MicrophoneError` with a `code`, such as `permissionDenied`. In a browser and the desktop app it records with `getUserMedia` and `MediaRecorder`. It comes from the new free plugin `lairport-microphone` 0.1.0-alpha.1, licensed under MIT or Apache-2.0.
- `native.review.request()`, with `review = true` under `[plugins]` or `lairport install review`, asks the store for its own review prompt: Google Play's in-app review card on Android and StoreKit's rating prompt on iOS. Neither store says whether the prompt appeared, so the call resolves once the app has asked, and in a browser and the desktop app it resolves at once. Both stores limit how often the prompt shows, so ask after a good moment, such as a finished order, never from a button. It comes from the new free plugin `lairport-review` 0.1.0-alpha.1, licensed under MIT or Apache-2.0.
- `native.gallery.save(file)` saves a photo or video to the phone's photo library: a `File` or `Blob` from your page, or the `path` of a file `native.files.download` saved. It resolves where the file went, or `null` when your user doesn't allow it, and in a browser and the desktop app it downloads the file instead. It needs the new `[permissions] save_photos`, which `lairport install camera` now adds: iOS shows it when asking to add photos, never to read them, and Android 9 and earlier ask for storage. Android 10 and later ask for nothing. It comes from `lairport-camera` 0.1.0-alpha.3, which the next `lairport sync` uses.

### Fixed

- The `[deep_links]` check in `doctor --release` and after each send passes when every host's live `assetlinks.json` lists Google Play's keys, whoever serves it, instead of asking for them in `android_fingerprints`. Lairport Cloud keeps every app signing key Google Play reports, and never drops one it read before.

## [v0.11.1](https://github.com/lairport/lairport/compare/v0.11.0...v0.11.1) - 2026-12-16

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.11.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.11.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.4.0 came out on 16 December work with Lairport again. `lairport-laravel` accepts `laravel-rust` 0.2, 0.3 and 0.4, and `lairport init` and `doctor` accept the same versions. Before, `init` stopped with "this app uses laravel-rust 0.4, which came out after this lairport". Apps on 0.2 and 0.3 stay where they are.
- `lairport::idempotent` leaves Precognition checks alone. On `laravel-rust` 0.4, a route marked `precognitive()` runs its middleware for a live validation check, and a check that carried the same `Idempotency-Key` as the form's real submission was kept and replayed in its place, so the submission appeared to succeed without saving anything.

## [v0.11.0](https://github.com/lairport/lairport/compare/v0.10.0...v0.11.0) - 2026-12-14

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.11.0.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app, set the `lairport` dependency's `version` to `"0.11"` in `Cargo.toml`, or in `[workspace.dependencies]` for a virtual workspace, since `cargo update` stays on 0.10. Then run `npm install @lairport/core@^0.11.0` and `lairport sync`.
- Push notifications in `lairport-laravel` are now its default `push` feature. If your app turns off the crate's default features and sends push, add `features = ["push"]` to its `lairport` dependency.

### Added

- Passkeys work in the Android app: your pages can create and sign in with your site's passkeys, on phones whose WebView supports them. The `assetlinks.json` that `lairport-laravel` serves now lets the app use your site's passkeys and saved passwords, so serve it from your sign-in domain with `[deep_links]`.
- `lairport init` adds Lairport to an app that is a member of a larger Cargo workspace. It adds `lairport-laravel` to the app's own `Cargo.toml` and `apps/native` and `crates/shared` to the parent workspace's members, and `doctor` reads the parent workspace. An app without a `package.json` gets one with `@lairport/core` and the Tauri CLI.
- `lairport verify --login-path /auth/sign-in` logs in on a page other than `/login`. `verify` skips `npm run build` when your app has no `build` script, such as one whose pages come prebuilt in a crate.

### Changed

- The built-in `preview` profile is now `staging`, so it isn't confused with the Lairport Preview app. Agent runs push their steps to `lairport/staging` and build their APK as `<app.id>.staging`, named `<app.name> Staging`. `preview` still works as its old name in `lairport profiles`, `--profile`, `[profiles.preview]`, and the dashboard. Point your staging server at the `lairport/staging` branch.
- The `building-native-apps` skill shows how a page offers its web version of a feature that exists only in the app, since those calls resolve `null` or `false` in a browser. `lairport sync` updates it.
- `lairport docs` outside an app prints the address of the online docs instead of failing.

### Fixed

- On Android, swiping down a page's own sheet, such as a modal `<dialog>` or a popover from a package like Inertia Modal, no longer also pulls to refresh and reloads the page beneath. A page that opens in a native sheet shows its own title in the sheet's bar.
- On Android, Back closes the menus and sheets that packages such as Radix open as manual popovers, letting the package animate them closed, and pull to refresh leaves them alone. Toast stacks stay out of the way of both.
- `lairport dev --tunnel` shows its address only once cloudflared has connected, so the QR code no longer opens a tunnel that isn't ready, and it tries again over HTTP/2 when QUIC is blocked. With `--no-server`, it reminds you to restart your server with the tunnel's `APP_URL`.
- `lairport build android --apk` warns when the APK is unsigned, which Android won't install, and names the ways to sign it.

## [v0.10.0](https://github.com/lairport/lairport/compare/v0.9.1...v0.10.0) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.10.0, with the paid plugins `lairport-biometric-login`, `lairport-offline`, `lairport-privacy-screen`, `lairport-secure-storage`, and `lairport-sqlite` at 0.1.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.10.0` in your app. With paid plugins, also run `cargo update` for each one you use.

### Added

- `lairport dev` prints a second QR code, which opens the app in Lairport Preview, or offers to install Preview first.
- Releases on Google Play after the upload: `lairport promote 42 --to production` releases a version code Lairport Cloud sent on another track without building again, `--rollout 10%` on `build --cloud --submit`, `submit android`, and `promote` starts a staged rollout, and `lairport rollout production 50%` widens it, with `--halt`, `--resume`, and `--complete`. `--notes` and `--notes-file` add release notes in your store listing's language. The dashboard's Submissions page shows each release's review state and notes with a Promote button, and Destinations shows what's live on each track with rollout controls.
- Lairport Cloud reads Google Play's app signing key after the first send and shows it on the Signing page. `doctor --release` and each send check that every `[deep_links] hosts` link file lists it, and print the `assetlinks.json` to serve when it doesn't.
- Release bundles carry the native libraries' symbol tables, so Google Play no longer warns that the bundle has no debug symbols, and its crash reports name Rust functions. Run `lairport sync` before your next release build.
- Cloud bundles are numbered above the highest version code Google Play has for the app, and a `--build-number` Google Play already used is refused before the build is charged.

### Fixed

- `lairport build --cloud` stops before it uploads anything when a `path` dependency in one of the app's `Cargo.toml` files lies outside the app, which the cloud never receives, or when your plan doesn't include a paid plugin the app uses, so neither costs a credit.
- A new Google Play app's first bundle goes up from `build android --cloud --submit` like any other, with no hand upload in Play Console first.
- `doctor --release` fails only on what a release needs: the toolchain for building on this machine shows as warnings, it reads `target_sdk` from `lairport.toml` before the Android project is generated instead of skipping the check, and it lists the fixes `--fix` would run. `credentials android setup --separate` keeps the key of an app on another Play developer account in `~/.lairport/google-play/<app.id>.json`, which that app's uploads use first. A cloud command for an app Lairport Cloud doesn't have yet says which commands add it.
- `credentials android setup` waits while Google accepts a new key instead of asking you to invite the account again, says when Play has no app with your package name yet, and points to Users and permissions on the developer account page. The `releasing-to-the-stores` skill now covers Android developer verification, the whole Create app form, app content, the app signing key for deep links, version codes above earlier test builds, and reusing one service account for a second app.
- The paid plugins `lairport-privacy-screen` and `lairport-sqlite` 0.1.1 ship the code their docs describe. `lairport-biometric-login`, `lairport-secure-storage`, and `lairport-offline` also move to 0.1.1, with only their comments updated to the new names. privacy-screen 0.1.0 lacked the idle lock, so `native.privacyScreen.lockAfterIdle()` did nothing, and sqlite 0.1.0 still let page SQL `ATTACH` other files and change the schema. Run `cargo update -p lairport-privacy-screen -p lairport-sqlite` in your app.

## [v0.9.1](https://github.com/lairport/lairport/compare/v0.9.0...v0.9.1) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.9.1. The plugins keep their 0.9.0 versions.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.9.1` in your app.

### Fixed

- `lairport build --release` and `--aab`, locally and with `--cloud`, build an app with `[server] preview = true` for the stores again. 0.9.0 took it for a development build and stopped with `build::development_for_stores`. Only the `development` profile makes a development build, and a preview app gets the same production server checks as any store build.

## [v0.9.0](https://github.com/lairport/lairport/compare/v0.8.1...v0.9.0) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.9.0, with the new free plugin `lairport-device` 0.1.0-alpha.1 and `lairport-keyboard` 0.1.0-alpha.3. The free plugins `lairport-browser`, `lairport-camera`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.9.0` in your app.
- The names from before Lairport 0.5 are gone. An app with `mobile.toml`, `apps/mobile`, or `resources/mobile` stops at every command but `lairport upgrade`, which renames them, and its server refuses to boot with only `mobile.toml`. The `mobile:*` Artisan commands, `MobileServiceProvider`, `lairport::mobile`, `Mobile`, `MobileRequest`, `MobileConfig`, the `mobile` Inertia prop, and `mobile`, `useMobile()`, `Mobile`, and `MobileProp` in `@lairport/core` are removed; [Upgrading](https://docs.lairport.app/upgrading/) lists each new name.
- Run `lairport sync` and rebuild your app so it has the native side of `native.app`, `native.toast`, `native.dialog.actionSheet`, and `native.screen`. An app synced with an older CLI throws an error that says so.

### Added

Everything in this section is Alpha.

- Destinations on Lairport Cloud: saved store targets, such as Google Play internal testing, each with the builds sent there. `lairport build android --cloud --submit="QA testers"` sends to one by name (a track name still works), `lairport submit android --build 9 --to "QA testers"` sends a cloud build you already made without downloading it, and `lairport destinations` lists, creates, and deletes them. Every destination uses your app's one Google Play service account. In the dashboard, the Destinations page sets them up, with a small mark for each one's store, and the Submissions page lists every build sent, filtered by destination. Earlier submissions appear under a destination for their track.
- `lairport credentials android setup` makes the Google Play service account that `submit android` and `build android --cloud --submit` upload with. Using the gcloud CLI, it creates a Google Cloud project, enables the Play Developer API, creates the account, and saves its key to `~/.lairport/google-play.json`. It then shows how to invite the account in Play Console, which only you can do, waits until the account can reach your app, and sends the key to Lairport Cloud when you're signed in.
- `resources/native/android/assets/` for files in the Android app's `assets` folder, such as the `adi-registration.properties` Google Play asks for when you register your package name. `sync` copies them into the Android project, reports a stale copy with `--check`, and removes a copy once you delete its file.
- The `releasing-to-the-stores` agent skill, which `init` installs and `sync` keeps current beside `building-native-apps`. It walks your coding agent from no store accounts to `lairport build android --cloud --submit`: the Play account, upload key, first upload and package ownership, service account, and TestFlight from a Mac.
- `native.device`, with `device = true` under `[plugins]` or `lairport install device`: `installId()` resolves a random ID for this install of the app, which a reinstall or a backup restored onto a new phone replaces; `model()` resolves the maker, the model, and whether it's a simulator; `battery()` resolves the level from 0 to 1 and whether it's charging; `flashlight(on)` turns the flashlight on or off and resolves whether the phone has one; and `openSettings()` opens the app's own page in the phone's Settings, where people turn a refused permission back on. It comes from the new free plugin `lairport-device` 0.1.0-alpha.1, licensed under MIT or Apache-2.0. In a browser, the install ID lives in `localStorage`.
- `native.files.download()` and `native.files.upload()`, with `transfer = true` under `[plugins]` or `lairport install transfer`, on Tauri's official upload plugin. A download goes into the app's documents folder (Downloads in the desktop app) and resolves its `path`, `name`, and `size`. An upload posts a `File` as a form with your session and CSRF token, so a handler takes it as an `UploadedFile`, or sends a downloaded `path` as the request's body, for `storage::temporary_upload_url`. Both take an `onProgress` callback with `{ loaded, total }`, and throw a `TransferError` with the server's `status` and `body` when it refuses. Downloads carry no session cookie, so use a signed URL for your own routes.
- `@lairport/plugin-browser`, `@lairport/plugin-camera`, `@lairport/plugin-keyboard`, and `@lairport/plugin-share`, the free plugins' own JavaScript packages, so any Tauri 2 app can use the plugins without `@lairport/core`. Each crate's README shows how to add it. They keep their crates' versions: 0.1.0-alpha.3 for the keyboard and 0.1.0-alpha.2 for the others.
- `native.app.onPause()` and `onResume()` tell a page when the app leaves the screen and comes back. In a browser and the desktop app they follow the page's visibility. See [The App Lifecycle and Back](https://docs.lairport.app/app-lifecycle/).
- `native.app.onBack(handler)` lets a page take a Back press, such as to close its own menu: a handler that returns `true` keeps the page. It hears Android's Back button and predictive back gesture, and the header's Back on iOS. Back still closes an open `<dialog>` or popover first, and walks each tab's own history as before.
- `native.toast(message)` shows a Snackbar on Android and a banner on iOS, and `native.dialog.actionSheet({ title, actions })` a bottom sheet on Android and the system action sheet on iOS. The desktop app and a browser show both in the page. See [Toasts and Action Sheets](https://docs.lairport.app/toasts-and-action-sheets/).
- `orientation` under `[app]` in `lairport.toml` keeps the app `portrait` or `landscape` on phones, in the Android manifest and the iPhone's `Info.plist`; `any`, the default, turns with the phone. `native.screen.lock()` and `unlock()` lock it at runtime, within those ways. See [Screen Orientation](https://docs.lairport.app/screen-orientation/).
- The paid `privacy-screen` and `oauth` plugins are available, on the Starter and Pro plans, with `lairport install privacy-screen` and `lairport install oauth`.
- `native.privacyScreen.lockAfterIdle(seconds)` locks the app after that long without a touch or a keystroke while it stays open. `lockAfter(seconds)` still locks it when it comes back after that long away.
- The app fetches `/.well-known/lairport/path-configuration.json` from its server at launch and uses those `[[rules]]` instead of the ones built into it, so deploying a changed `lairport.toml` changes which pages get a header, pull to refresh, or a sheet, without a new build. The built-in rules stay when the server can't be reached or serves none.
- `[server] preview = true`, for Lairport Preview, lets any server the app opens call native code, keeps its pages in the app, and takes each server's own `[[rules]]`. The header menu gets Change server, and Back on a server's first page returns to the connect page, where Android's Back leaves the app. On iOS, Info.plist tells people why the app asks for the local network. The connect page shows no header or tab bar.
- An app with `[server] preview = true` opens a link from one of its `[deep_links]` that names a server, such as `https://preview.lairport.app/open?url=<server>`, on its connect page, which asks before loading that server.
- Android 17 blocks the local network, where `lairport dev` runs, until the user allows Nearby devices. `dev android`'s debug builds now declare that permission and ask for it at launch when the app's first page is on the Wi-Fi, then load it again. Apps with `[server] preview = true` and `development` builds ask before their connect page opens a server on the Wi-Fi. Release and store builds of other apps never ask.

### Changed

- Android builds, on Linux and on Lairport Cloud, are stable, so `lairport build android --cloud` no longer warns that cloud builds are in beta. Uploading to Google Play with `submit android` is stable too, so it and `doctor --platform android --release` no longer warn that they're in alpha. Uploading to TestFlight with `submit ios` and sending builds to Google Play from Lairport Cloud stay alpha. iOS moves to beta, so iOS commands no longer warn that it is in alpha, except for push notifications on iOS, which stay alpha. The CLI on Linux stays beta, and desktop stays alpha. See [Status](https://docs.lairport.app/status/).
- From this release on, the framework (`lairport-laravel`), `lairport-config`, and `@lairport/core` are MIT licensed. The CLI (`lairport` and `lairport-cli`) is under the Functional Source License with an MIT future (FSL-1.1-MIT), so each release becomes MIT two years after it is published, and the files it copies into your app, such as the starter kits and stubs, are MIT. Paid plugins and Lairport Cloud keep their own terms. Earlier releases keep the Lairport Source License.
- The app skill and the Back docs explain how visits nobody tapped make Back skip pages, and how to avoid them. See [Visiting Pages Without a Tap](https://docs.lairport.app/app-lifecycle/#visiting-pages-without-a-tap).
- Release builds on Android keep what the barcode scanner's ML Kit needs, so scanning no longer crashes on the first frame in a release or development build. `lairport sync` writes the rules to `proguard-lairport.pro` beside `build.gradle.kts`.
- On Android, the app no longer closes when Android stops its WebView's renderer, such as for memory while the app is in the background. It ends quietly, or starts again if it's on screen, and the next launch reopens the page you were on.
- `lairport dev` with a tunnel warns when your app trusts no proxies, because its redirects then go to `http://` and forms fail. The starter kit trusts this machine while it runs locally. See [Forms Fail Through a Tunnel](https://docs.lairport.app/troubleshooting/#forms-fail-through-a-tunnel).
- A build with the built-in `development` profile picks its server on the phone. It opens on a connect screen that offers `LAIRPORT_DEV_URL` and `[dev] url` first, so one development build serves a whole team, and `--release` and `--aab` refuse it with `build::development_for_stores`. `lairport build android --cloud` makes one when `server.url` is localhost, with or without a terminal. A `server.url` in `[profiles.development]` still bakes that server in. See [Build Profiles](https://docs.lairport.app/building/#build-profiles).
- When an Android check fails, `lairport doctor` says that `lairport build android --cloud` builds the APK on Lairport Cloud with no SDK, NDK, or JDK on your machine.
- When `APP_URL` is `localhost`, `lairport init` first asks for the production URL the app should load, and suggests the bundle ID from your answer. <kbd>Enter</kbd> keeps the local address.
- `lairport profiles set development --url <url> --cloud` also saves your tunnel as the app's dev URL in Lairport Cloud, so development builds started from the dashboard load it.

### Fixed

- `lairport-keyboard` 0.1.0-alpha.3 allows its `remove_listener` command, so a listener from `@lairport/plugin-keyboard` stops when you unregister it. Before, Tauri refused the call. `@lairport/core` never makes it, so Lairport apps weren't affected.

## [v0.8.1](https://github.com/lairport/lairport/compare/v0.8.0...v0.8.1) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.8.1. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.8.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.3.0 came out on 8 December compile again after `lairport init`. `lairport-laravel` accepts `laravel-rust` 0.2 and 0.3, so Cargo builds one copy of the framework, your app's own. Before, a new app built 0.2 for Lairport and 0.3 for itself, and failed with trait errors. Apps on 0.2 stay on 0.2. If yours hit this, see [Troubleshooting](https://docs.lairport.app/troubleshooting/#your-server-builds-two-copies-of-laravel-rust).
- `lairport doctor` fails the `laravel-rust` check when `Cargo.lock` holds two versions, and gives `cargo update -p lairport-laravel` as the fix.
- Offline requests that `native.offline.sync()` sends recover from an expired CSRF token on `laravel-rust` 0.3, which answers with `403` and an `X-CSRF-Error: token-mismatch` header instead of `419`. `@lairport/core` fetches a fresh token and sends the request once more, as it did for `419`. Before, the request was marked failed. A `403` without the header still fails, as an authorization denial should.

## [v0.8.0](https://github.com/lairport/lairport/compare/v0.7.0...v0.8.0) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.8.0. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app's `Cargo.toml`, set the `lairport` dependency's version to `"0.8"`, then run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.8.0`.
- Everyone who builds the app, and its CI, needs this CLI once `lairport.toml` has `[cloud]`: 0.7.0 rejects it as an unknown key. Lairport Cloud never adds `[cloud]` on its own; `lairport link` does.
- `lairport-config`'s `Config` has a new `cloud` field, so code that builds a `Config` by hand adds `cloud: None`.

### Added

Everything in this section is Alpha.

- Lairport Cloud's settings live in `lairport.toml` too, in both directions. `[cloud]` holds the linked repo and branch, `[[cloud.automations]]`, and `[cloud.environments.<name>]` with the names of each environment's variables and secrets, never their values. `lairport link` adds `[cloud]` to a file without one, and on a new account or machine creates the automations and environments it lists and asks for each missing value, hidden for secrets; it never removes what only Lairport Cloud has. A push to the linked branch applies additions and changes at once, and the dashboard asks before it removes what the file dropped. A change in the dashboard takes effect at once, shows "Not in lairport.toml yet", and comes back to the file in one pull request on `lairport/settings`; closing it without merging puts Lairport Cloud back to the file. When the two disagree, the file on the linked branch wins.
- `lairport config set <key> <value>` sets one key in `lairport.toml`, keeping its comments, and checks the file afterwards.
- `lairport doctor` lists where `lairport.toml` and Lairport Cloud differ, and warns when `[dev] url` is your own `LAIRPORT_DEV_URL`, which belongs in `.env`.
- Lairport Cloud posts each build from a linked GitHub repo as the "Lairport Cloud" check on its commit: queued, building, then passed, failed, or canceled, with a link to the build. When an APK builds, each open pull request on that commit gets one comment with a QR code that installs it on an Android phone, and later builds update the same comment. It needs the GitHub App's new Checks permission, which you accept on GitHub; until then, builds run as before.

### Changed

- A build profile in both `lairport.toml` and the dashboard no longer fails the cloud build: the dashboard's keys go over the file's until its settings pull request merges.

### Fixed

- On Android, `native.scanner.scan()` shows the camera instead of a black screen. The page now sits in a frame of its own inside pull to refresh, so the scanner's camera preview, which goes beside the page, gets laid out. Run `lairport sync` to pick it up.
- The hybrid starter kit sets `<html data-app>` in `resources/views/app.html` from the `native` prop, instead of in `app.tsx`, so with Inertia's SSR on, the app's `app:` styles, such as its larger touch targets, apply from the first paint. The one-repository guide shows the same, and [Troubleshooting](https://docs.lairport.app/troubleshooting/#app-styles-appear-a-moment-late-with-ssr) shows how to move an existing app to it.

## [v0.7.0](https://github.com/lairport/lairport/compare/v0.6.1...v0.7.0) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.7.0. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app's `Cargo.toml`, set the `lairport` dependency's version to `"0.7"`, then run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.7.0`.
- Run `lairport sync`, so path-configuration.json follows the new `[[rules]]` order below.
- Read the `[[rules]]` change below if a later rule in your `lairport.toml` relies on resetting a key an earlier rule set.
- The `mobile` names from before 0.5 still work, with a warning. A later release removes them, so run `lairport upgrade` if `doctor` still lists any.

### Added

Everything in this section is Alpha.

- `lairport install` warns that a premium plugin's registry is read by your server's build too, and names the two `CARGO_REGISTRIES_LAIRPORT_*` variables a host without `lairport`, such as Laravel Cloud, needs. [Troubleshooting](https://docs.lairport.app/troubleshooting/#server-builds-fail-running-lairport-registry-token) shows them.
- The built-in `preview` profile loads a server that deploys your repository's `lairport/preview` branch. Once `lairport profiles set preview --url` gives it an address, each Lairport Cloud agent run pushes every suggestion it applied to that branch and builds its APK with the profile, as `<app.id>.preview` beside your production app, so you can try pages and server code on a phone before you merge.
- Your own `resources/native/offline.html` gets the `[splash]` colors as CSS variables: `--lairport-background`, `--lairport-text`, `--lairport-dark-background`, and `--lairport-dark-text`, so the app sets its colors once in `lairport.toml`.
- `lairport verify` opens each dialog, drawer, and menu on a page, from its `aria-haspopup` buttons, and screenshots it. A page fails when one runs off the screen, and warns when one cuts off its buttons.
- `lairport verify browser` gives each page the height the Android header and tab bar leave it, following `[header]`, `[[tabs]]`, and `[[rules]]`, and draws a stand-in for both around its screenshot, so a page with its own header shows two. `--bare` screenshots the page alone.
- A `book` tab icon: SF Symbol `book` on iOS and Material `menu_book` on Android.
- The hybrid starter kit has `components/ui/drawer.tsx`, a bottom drawer that follows your finger on a phone.
- The building-native-apps skill's suggestions list the files each one changes, in `files`, so applying one starts there instead of searching the app again.
- `lairport link` links your app to the GitHub repo Lairport Cloud builds it from, so an app you built with `build --cloud` can also build from the dashboard and from automations. It reads the repo from your `origin` remote, or takes one such as `lairport link acme/notes --branch main`. `lairport unlink` removes the link, and `build --cloud` suggests `lairport link` when your checkout is on GitHub but the app isn't linked. The dashboard's new Integrations page does the same, and New app can add an app from a repo without building it.

### Changed

- `[[rules]]` cascade: a page takes each key from the last matching rule that sets it, and a key no rule sets keeps its default. Before, the last matching rule won outright, so a rule that only set `pull_to_refresh = false` turned an earlier rule's `header = false` back on. If a later rule relied on that reset, set `header = true` in it. The app's path-configuration.json, both native shells, and the server's `/.well-known/lairport/path-configuration.json` all follow the new order; a rule there lists only the keys it sets. In `lairport-config`, `Rule`'s `presentation`, `pull_to_refresh`, `header`, and `large_title` are now `Option`s.

### Fixed

- `lairport config check` warns when a tab's `material_icon` isn't one Lairport ships, and lists the ones it does. Before, the tab quietly showed its `icon`, and only `sync` said so.
- The hybrid starter kit's drawers and sheets keep their size on a phone when their content has `bottom-0`, and a closed sheet's backdrop no longer shows before its script runs. The drawer rules from `@ui-sdk/core` are now in `resources/css/app.css`.
- `lairport build android` runs the build once more when a plugin's build script fails with `failed to copy tauri-api to the plugin project`. That happens now and then when several Android targets build at once, and a second run passes. [Troubleshooting](https://docs.lairport.app/troubleshooting/#android-builds-fail-with-failed-to-copy-tauri-api) explains it.

## [v0.6.1](https://github.com/lairport/lairport/compare/v0.6.0...v0.6.1) - 2026-12-07

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.6.1, and the free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.6.1` in your app.
- Run `lairport sync`, so your app gets the `dialog` and `os` plugins every app now has, and the Gradle settings that quiet Android builds.

### Added

Everything in this section is Alpha.

- Build profiles: a `[profiles.<name>]` table in `lairport.toml` changes any of its keys, such as `server.url`, `app.id`, or `app.name`, for `lairport build --profile <name>`. A staging app can install beside the production one. A bad value in a profile is reported at the profile's line, and an unknown profile name suggests the closest one.
- `lairport profiles` and `lairport environments` list, set, unset, and delete the profiles and environments your Lairport Cloud dashboard keeps, so you don't need the browser. `profiles set` checks a profile against `lairport.toml` before it saves it, and `environments set --secret` reads the secret from standard input.
- `lairport agent pull <run>` writes what a Lairport Cloud agent run applied into your checkout, as uncommitted changes, so an app built from the CLI gets the agent's work without GitHub. It won't replace uncommitted work without `--force`, and `--dry-run` lists the changes first.
- When `lairport build android --cloud` finishes an APK, it prints the same install QR code as the build's page in the dashboard, so your phone's camera installs it. With `--json`, the link and its expiry are under `install`.
- Before a cloud build of an app with no upload key, `lairport build android --cloud` says so and offers to send this machine's key, create one in the cloud, or build anyway. Without an upload key, a test key signs the APK: it installs on phones but not on Google Play.
- `lairport install camera`, `share`, `browser`, and `keyboard`, and `init --with` the same. Before, these plugins were turned on only by editing `[plugins]`. `install camera` also adds the camera's `[permissions]` reason.
- The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` are licensed under MIT or Apache-2.0, at your option, from 0.1.0-alpha.2, so any Tauri app can use them.
- `lairport install` on its own lists every feature, grouped: navigation, notifications, camera, sign-in, sharing and links, device, and paid.
- `lairport dev android --device emulator` uses a running emulator, or starts one and waits for it to boot, then builds and opens the app on it, and stops it when `dev` ends. A stopped emulator's name starts it too, `[dev] emulator` in `lairport.toml` names the one to start, and `dev android` with nothing connected offers to start one. On iOS, `--device simulator` boots a simulator and opens Simulator.
- `lairport emulator create` makes a Pixel 9 emulator from the newest system image the SDK has, in the folder `doctor` and `dev` look in. `doctor` suggests it when there is no emulator, and prints the `sdkmanager` line when there is no image either.
- `lairport completions bash`, `zsh`, or `fish` completes commands and options, and `--device` with the connected devices, `emulator`, and your emulators. `doctor` says whether it's set up.
- `lairport auth status` shows the plan credits and bonus Android builds you have left this month, and any pack credits. `--json` adds them under `credits`.
- `[dev]` `url` in `lairport.toml`, or `lairport dev --url`, runs `dev` at your own tunnel's lasting address, such as a Cloudflare named tunnel, Tailscale Funnel, or an ngrok static domain, without starting a quick tunnel. Builds may load that address, and the dashboard's Build profiles page shows it and puts it in a profile.
- Build profiles have two built in: `production`, which is `lairport.toml` itself, and `development`, which loads your own tunnel. `lairport profiles set production --url` sets `server.url`, and `lairport profiles set development --url` saves your tunnel as `LAIRPORT_DEV_URL` in `.env`, for you alone; neither needs a sign-in, and `profiles set <name> --url` works for any profile. When `server.url` is `localhost`, `lairport build --cloud` asks what to load instead of stopping, or, without a terminal, loads the tunnel in your own `.env`, never a committed `dev.url`. `--host` serves `dev` on that address instead of your tunnel. The dashboard's Build profiles page shows both, each environment names the profile it pairs with, and New build offers `development`.

### Changed

- `lairport init` asks about six features most apps want: tabs, header, push notifications, camera, share, and biometrics. `--with` still takes any of them.
- Every app has the `dialog` and `os` plugins, as it already had `opener`, so `native.dialog` and `native.os` work without a `[plugins]` line. Run `lairport sync` after upgrading.
- `lairport build` warns when `server.url` is a quick tunnel's address (`*.trycloudflare.com` or `*.sharedwithexpose.com`), because that address stops working when `lairport dev` stops. A store build, with `--release` or `--aab`, refuses one with `build::tunnel_server_url`.

### Fixed

- `lairport dev android` opens the app on a phone whose Bluetooth name doesn't contain its model, such as a Nothing Phone. Before, Tauri didn't match the phone, then looked for an emulator and tried to open Android Studio. With one device connected, Tauri now gets no device name, and with several it gets the name Tauri itself gives the device.
- `lairport dev android` says the app is running once it opens on the device, not when the server starts.
- When Tauri finds no Android device, `lairport dev android` stops right away with an error that names the devices adb sees, instead of building the app and trying to open Android Studio.
- `lairport dev --android` and `lairport dev -- --android` say to run `lairport dev android`.
- `lairport devices` labels its columns in a terminal, so the ID to pass to `--device` is clear.
- `lairport dev android` says the app is running once the device has the new build installed and open, not after the Rust build.
- `--device` matches part of a name, ignoring case, such as `--device moto`, and lists the devices when several match. An unquoted name with spaces says to quote it.
- `lairport dev android` shows the app's own logs and the device's warnings and errors, without Gradle's warnings about Tauri's template or the graphics driver's, WebView's, and Android's routine messages. `--verbose` shows everything. `sync` writes Gradle settings that quiet those warnings in builds too.
- `lairport doctor` no longer says "No problems found" beside warnings; it says how many need a look.
- Android 13 and newer get the predictive back gesture: the manifest turns on `enableOnBackInvokedCallback`.
- `lairport dev` names the files it updates from `lairport.toml`.
- When another program also listens on Vite's port on an IPv6 address, which `localhost` may reach first, `dev` names it, its process ID, and its folder.
- `lairport --version` adds the commit it was built from, such as `0.6.1 (abc1234)`.
- The starter kit and the receipts example depend on `lairport-laravel` 0.6 and `@lairport/core` 0.6, and their CI installs the `lairport` crate.
- The installation guide covers the Linux desktop packages and PostgreSQL for a new app.
- The docs use the 0.6 crate names throughout: `cargo install lairport` for the CLI and `lairport-laravel` for your app.

## [v0.6.0](https://github.com/lairport/lairport/compare/v0.5.0...v0.6.0) - 2026-12-06

`lairport`, `lairport-laravel`, `lairport-config`, and `@lairport/core` 0.6.0. `lairport-cli` 0.6.0 installs the same command.

### Upgrading

- The CLI is now the `lairport` crate: `cargo install lairport`. `cargo install lairport-cli` still works and installs the same command.
- Your app's library is now `lairport-laravel`. Your code still imports it as `lairport`, so nothing in `src/` changes.
- Run `lairport upgrade`. It switches your `Cargo.toml` to `lairport-laravel` and moves `@lairport/core` to `^0.6.0`. Then run `lairport sync`, so the generated native files match.
- The `mobile` names from before 0.5 still work through 0.6 and stop working in 0.7. Every command warns while an app uses them, and `lairport upgrade` moves you off them.

### Added

Everything in this section is Alpha.

- Native navigation that keeps your Inertia app feeling like one app:
  - Tapping a tab is an Inertia visit, so your layout keeps its state. Your layout needs to import from `@lairport/core/react` or `@lairport/core/vue`; without that import, a tab tap loads the page in full.
  - Each tab keeps its own history. Switching back to a tab opens the page it last showed. Back walks down that tab's pages and never crosses into another tab. On Android, Back on another tab's own page goes to the first tab, and on the first tab's own page it leaves the app.
  - `presentation = "modal"` in a `[[rules]]` entry opens matching pages in a native sheet over the page before it, such as the form for a new record. Close, a swipe down on iOS, or Back on Android goes back to that page. When the sheet's form redirects to a page that isn't `modal`, the sheet closes and that page opens under it.
- `native.setTheme('light' | 'dark' | 'system')` makes the native header, tab bar, and status bar follow your app's own Appearance setting instead of the phone's. The app remembers it for the next launch. The hybrid starter kit calls it from its Appearance settings.
- `native.location.watch()` calls back each time the device moves, and `native.deepLink.onOpen()` tells the open page about each link that opens the app. Both return a function that stops listening.
- `native.dialog.alert()` and `.confirm()`, `native.opener.open()`, and `native.os.version()`, `.arch()`, and `.locale()`, for the `dialog`, `opener`, and `os` plugins.
- `@lairport/core/vue` has `useNativeChrome()`, `<AppOnly>`, and `<WebOnly>`, as React does. In Vue, `useNativeChrome()` returns a computed ref that follows the page.
- The desktop app names itself in its user agent, like the phone apps, so `request.is_native_app()` is true there too. `lairport::Platform` knows `Macos`, `Windows`, and `Linux`, and `is_desktop()` tells them from phones.

### Changed

- On iOS, the tab bar hides while the keyboard is open and takes the header's colors.
- Without `[splash] dark_background`, Android's header, tab bar, and system bars turn dark in dark mode, as iOS's already did.
- `lairport init` and `lairport upgrade` pin `lairport-laravel` and `@lairport/core` to the CLI's own version.
- While offline, the offline page asks your server for headers only.

### Fixed

- On iOS, a page that can't reach your server shows the offline page instead of a blank page.
- On Android, a page that ends on the WebView's "Web page not available" page shows the offline page instead.
- When the connection comes back, the offline page waits for your server to answer before it leaves, so a network with no data doesn't land on the system's error page.
- Behind a proxy that blocks the app's direct check, the offline page no longer loops.
- On iOS, pull to refresh works.
- `@lairport/core/react` and `@lairport/core/vue` load during server-side rendering.
- `lairport dev desktop` opens the start page from your machine's server.
- `lairport build desktop --no-sign` no longer prints the ad-hoc signing message.
- `lairport upgrade` shows its hint about the `mobile` prop only while your middleware still shares it.

## [v0.5.0](https://github.com/lairport/lairport/releases/tag/v0.5.0) - 2026-12-06

`lairport-cli` 0.5.0, `lairport-config` 0.4.0, `lairport` 0.3.0, and `@lairport/core` 0.3.0.

### Upgrading

- `mobile.toml` is now `lairport.toml`, `apps/mobile` is now `apps/native`, and `resources/mobile` is now `resources/native`. The Inertia prop and the JavaScript object are now `native`, and the Artisan commands are now `lairport:*`. In Rust, `MobileServiceProvider` is now `NativeServiceProvider`, and `is_mobile_app()` is now `is_native_app()`.
- Run `lairport upgrade --dry-run` to see the changes, then `lairport upgrade` to make them. It moves the files and updates `Cargo.toml`, `src/app.rs`, `package.json`, your Vite config, and `.gitignore`. The old names keep working, with a warning, until 0.7.

### Added

Everything in this section is Alpha.

- Four free plugins, each turned on under `[plugins]` in `lairport.toml`:
  - `browser = true` adds `native.browser.open`, which shows a web page over your app.
  - `camera = true` adds `native.camera.takePhoto()`, `native.camera.recordVideo()`, and `native.gallery.pick()`. Each resolves a `File` you may upload with an Inertia form.
  - `keyboard = true` adds `native.keyboard`, which hears the keyboard open and close and hides it.
  - `share = true` lets `native.share` share files, such as a photo or a PDF.
- `lairport build desktop --cloud` builds unsigned Linux and Windows installers on Lairport Cloud and downloads them to your machine.
- Artisan names for every everyday command: `lairport:install`, `lairport:config`, `lairport:credentials`, `lairport:upgrade`, `lairport:login`, and `lairport:logout`.
- `lairport init` adds a GitHub Actions workflow that checks your native files match `lairport.toml`, your `crates/shared` tests pass, and the native app compiles.

### Changed

- `--working-dir` replaces `--cwd`. `--cwd` still works.
- Every CLI error has a stable code, which `--json` reports.
- The generated `build.rs` and `plugins.rs` already pass `cargo fmt --check`, so you can run it beside `lairport sync --check`.
- `[[rules]]` refuses the `replace` and `external` presentations, which never worked.
- `lairport init --starter-kit` no longer asks you to point tabs the kit has already set.

### Fixed

- `lairport dev ios` and `lairport build ios` install rustup's `llvm-tools` on Xcode 27 when it's missing. Without it, apps with push notifications failed to link.
- `lairport build android --cloud` keeps following the build through brief network failures, resumes uploads with their settings, and shows upload progress.
- `lairport verify` takes real Android screenshots, and on the desktop it captures only the app's own window.
