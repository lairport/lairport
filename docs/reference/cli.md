# Command-Line Help for `lairport`

This document contains the help content for the `lairport` command-line program.

**Command Overview:**

* [`lairport`↴](#lairport)
* [`lairport init`↴](#lairport-init)
* [`lairport install`↴](#lairport-install)
* [`lairport doctor`↴](#lairport-doctor)
* [`lairport dev`↴](#lairport-dev)
* [`lairport build`↴](#lairport-build)
* [`lairport submit`↴](#lairport-submit)
* [`lairport sync`↴](#lairport-sync)
* [`lairport upgrade`↴](#lairport-upgrade)
* [`lairport diff`↴](#lairport-diff)
* [`lairport config`↴](#lairport-config)
* [`lairport config check`↴](#lairport-config-check)
* [`lairport config schema`↴](#lairport-config-schema)
* [`lairport config path-config`↴](#lairport-config-path-config)
* [`lairport config set`↴](#lairport-config-set)
* [`lairport devices`↴](#lairport-devices)
* [`lairport emulator`↴](#lairport-emulator)
* [`lairport emulator create`↴](#lairport-emulator-create)
* [`lairport completions`↴](#lairport-completions)
* [`lairport screenshot`↴](#lairport-screenshot)
* [`lairport verify`↴](#lairport-verify)
* [`lairport docs`↴](#lairport-docs)
* [`lairport auth`↴](#lairport-auth)
* [`lairport auth status`↴](#lairport-auth-status)
* [`lairport credentials`↴](#lairport-credentials)
* [`lairport credentials android`↴](#lairport-credentials-android)
* [`lairport credentials android create`↴](#lairport-credentials-android-create)
* [`lairport credentials android push`↴](#lairport-credentials-android-push)
* [`lairport credentials android setup`↴](#lairport-credentials-android-setup)
* [`lairport credentials ios`↴](#lairport-credentials-ios)
* [`lairport credentials ios check`↴](#lairport-credentials-ios-check)
* [`lairport builds`↴](#lairport-builds)
* [`lairport builds follow`↴](#lairport-builds-follow)
* [`lairport builds download`↴](#lairport-builds-download)
* [`lairport profiles`↴](#lairport-profiles)
* [`lairport profiles set`↴](#lairport-profiles-set)
* [`lairport profiles unset`↴](#lairport-profiles-unset)
* [`lairport profiles delete`↴](#lairport-profiles-delete)
* [`lairport environments`↴](#lairport-environments)
* [`lairport environments set`↴](#lairport-environments-set)
* [`lairport environments unset`↴](#lairport-environments-unset)
* [`lairport environments delete`↴](#lairport-environments-delete)
* [`lairport destinations`↴](#lairport-destinations)
* [`lairport destinations create`↴](#lairport-destinations-create)
* [`lairport destinations delete`↴](#lairport-destinations-delete)
* [`lairport promote`↴](#lairport-promote)
* [`lairport rollout`↴](#lairport-rollout)
* [`lairport link`↴](#lairport-link)
* [`lairport unlink`↴](#lairport-unlink)
* [`lairport agent`↴](#lairport-agent)
* [`lairport agent pull`↴](#lairport-agent-pull)
* [`lairport login`↴](#lairport-login)
* [`lairport logout`↴](#lairport-logout)

## `lairport`

Build native iOS, Android, and desktop apps from your Laravel Rust + Inertia app

**Usage:** `lairport [OPTIONS] <COMMAND>`

Examples:
  lairport init              Add iOS, Android, and desktop apps to this project
  lairport install tabs      Add a native tab bar
  lairport doctor            Check the iOS, Android, and desktop toolchains
  lairport dev               Serve the app to phones on your network
  lairport dev ios           Run the app in the iOS simulator
  lairport dev desktop       Run the desktop app on this computer
  lairport dev ios android   Run the app on both, with one server
  lairport build ios --simulator   Build the app for the iOS simulator
  lairport build android     Build a release APK and AAB
  lairport build desktop     Build this computer's desktop installers
  lairport credentials android create   Create the key Google Play builds are signed with
  lairport credentials ios check   Check the App Store Connect key and app record
  lairport submit android    Upload the latest release build to Google Play
  lairport sync              Regenerate native files after editing lairport.toml
  lairport diff              Say whether your changes need a store release
  lairport verify            Open the app, visit its pages, and screenshot each one
  lairport docs tabs         Read the docs for this app's version of Lairport

Documentation: https://docs.lairport.app

###### **Subcommands:**

* `init` — Add iOS, Android, and desktop apps to a Laravel Rust project
* `install` — Add optional features to the app
* `doctor` — Check that this machine can build and run the app
* `dev` — Run the app on a phone, simulator, or emulator with live reload
* `build` — Build the app on this machine
* `submit` — Upload the latest release build to TestFlight or Google Play
* `sync` — Regenerate the native files in apps/native from lairport.toml
* `upgrade` — Move an app from an earlier release to this version of Lairport
* `diff` — Say whether your changes need a store release
* `config` — Validate lairport.toml and print its schema or generated config
* `devices` — List the simulators, emulators, and phones the app can run on (alpha)
* `emulator` — Create an Android emulator to run the app on
* `completions` — Print the script that completes lairport's commands, options, and device names in your shell
* `screenshot` — Save a screenshot of the simulator, emulator, or phone the app is running on (alpha)
* `verify` — Open the app, visit its pages, and check and screenshot each one (alpha)
* `docs` — Read the docs for this app's version of Lairport
* `auth` — Check your Lairport account on this machine
* `credentials` — Create and check the keys the app stores need, on this machine
* `builds` — List your app's cloud builds, follow one, or download it again
* `profiles` — List and change your app's build profiles in Lairport Cloud
* `environments` — List and change your app's environments in Lairport Cloud
* `destinations` — List and change your app's destinations in Lairport Cloud
* `promote` — Release a version code already on Google Play to another destination, such as production
* `rollout` — Widen, halt, resume, or complete a staged rollout on Google Play
* `link` — Link your app to the GitHub repo Lairport Cloud builds it from
* `unlink` — Unlink your app's GitHub repo from Lairport Cloud
* `agent` — Work with the Lairport Cloud agent's runs for your app
* `login` — Sign in to your Lairport account on this machine
* `logout` — Sign out of your Lairport account on this machine

###### **Options:**

* `--working-dir <DIR>` — Run as if started in this directory, like Composer's `--working-dir`
* `--json` — Print the result as one JSON document on stdout, for scripts and coding agents. Messages still go to stderr, and nothing prompts



## `lairport init`

Add iOS, Android, and desktop apps to a Laravel Rust project.

Writes lairport.toml, the Tauri v2 shell in apps/native, and the crates/shared crate, and adds both crates to the Cargo workspace. Prompts for the app's name, ID, and URL in a terminal; pass --yes to accept the defaults. Keeps a crates/shared you already have. When a run stops halfway, run it again to add what is missing.

**Usage:** `lairport init [OPTIONS]`

###### **Options:**

* `--name <NAME>` — The app's name, shown under its icon
* `--id <ID>` — The bundle ID and Android application ID, such as com.acme.receipts
* `--url <URL>` — The production URL the app loads, such as https://acme.com
* `-y`, `--yes` — Accept the defaults instead of prompting
* `--force` — Replace lairport.toml and the starter files in apps/native if they exist.

   Keeps the app's name, ID, and URL, and never writes in a crates/shared you have. In a terminal, init lists the files and asks first, unless you pass --yes. It stops when one of them has changes you haven't committed to Git. With --starter-kit, the kit also goes on an app that isn't new, and replaces the files they share.
* `--no-install` — Add the Tauri CLI to package.json without running `npm install`
* `--dry-run` — Show the changes without writing anything
* `--with <FEATURES>` — Also add these features, as `lairport install` does. In a terminal, init asks

  Possible values:
  - `tabs`:
    A native tab bar with Home and Settings tabs
  - `header`:
    A native header with each page's title and a back button
  - `offline-page`:
    Your own copy of the offline page, at resources/native/offline.html, to edit
  - `native-screens`:
    SwiftUI and Compose screens for the pages you choose, drawn from the same props
  - `push-notifications`:
    Push notifications through Firebase and APNs, with `native.push`
  - `notification`:
    Local notifications your page shows at once, with `native.notifications`
  - `camera`:
    Photos, videos, and the photo library, with `native.camera` and `native.gallery`
  - `barcode-scanner`:
    QR and barcode scanning with the camera, with `native.scanner`
  - `microphone`:
    Recording from the microphone, with pause, resume, and a level meter, with `native.microphone`
  - `biometric`:
    Face ID, Touch ID, and fingerprint prompts, with `native.biometrics`
  - `share`:
    The system share sheet for text, links, and files, with `native.share`
  - `browser`:
    Web pages in an in-app browser over the app, with `native.browser`
  - `clipboard-manager`:
    Read and write the clipboard, with `native.clipboard`
  - `transfer`:
    Downloads and uploads with progress, with `native.files`
  - `review`:
    The store's review prompt, with `native.review`
  - `haptics`:
    Vibration and haptic feedback, with `native.haptics`
  - `geolocation`:
    The device's location, with `native.location`
  - `keyboard`:
    Keyboard events and the iOS accessory bar, with `native.keyboard`
  - `device`:
    An install ID, the model, the battery, the flashlight, and the app's settings, with `native.device`
  - `store`:
    A key-value store on the device, with `native.storage`
  - `media`:
    Audio that keeps playing in the background and on the lock screen, with `native.media`
  - `log`:
    A log file on the device for what your pages and the app report, with `native.log`
  - `fs`:
    Files in the app's own folder, and on the desktop those the user picks, with `native.files`
  - `sql`:
    Local SQLite databases, with `native.sql`
  - `stronghold`:
    Encrypted files of small values, opened with a password, with `native.vault`
  - `nfc`:
    Reading and writing NFC tags on phones, with `native.nfc`
  - `http`:
    Requests the app sends itself, past the browser's cross-origin rules, with `native.http`
  - `websocket`:
    WebSocket connections the app opens itself, with `native.websocket`
  - `autostart`:
    Opening the app when the user signs in to their computer, with `native.autostart`
  - `cli`:
    Command line options you name under [[cli.args]], with `native.cli`
  - `global-shortcut`:
    Keyboard shortcuts that work while another app is in front, with `native.shortcuts`
  - `persisted-scope`:
    Files the user picked stay open to `fs` after the app restarts
  - `positioner`:
    Moving the window to a corner, an edge, or the center, with `native.window`
  - `process`:
    Quitting and restarting the app, with `native.process`
  - `shell`:
    Programs you name under [shell.commands], with `native.shell`
  - `updater`:
    Updates from your own server, signed with a key this makes, with `native.updates`
  - `biometric-login`:
    Paid: sign people back in with Face ID or a fingerprint
  - `privacy-screen`:
    Paid: hide the app in the app switcher, and lock it after time away
  - `oauth`:
    Paid: sign in with Auth0, Cognito, Entra ID, or another OAuth provider in the system browser
  - `secure-storage`:
    Paid: keep tokens in the iOS Keychain and Android Keystore
  - `sqlite`:
    Paid: a SQLite database on the phone
  - `offline`:
    Paid: forms that wait for a connection and send once the phone is back online

* `--starter-kit <KIT>` — Add a starter kit to a new `laravel new --rust` app: login, registration, settings, and a layout for the web and the app. In a terminal on a new app, init asks

  Possible values:
  - `hybrid`:
    shadcn's interface in a WebView, with the native tab bar in place of its sidebar
  - `native`:
    The hybrid kit, with its pages drawn as SwiftUI and Compose screens, and an example resource (alpha)




## `lairport install`

Add optional features to the app.

Updates lairport.toml, adds each feature's files without replacing any you have, and regenerates the native files. Plugins are named after their [plugins] key, such as `lairport install haptics barcode-scanner`. Run `lairport install` alone to see every feature, grouped.

**Usage:** `lairport install [OPTIONS] [FEATURES]...`

###### **Arguments:**

* `<FEATURES>` — The features to add. Without any, lists them all

  Possible values:
  - `tabs`:
    A native tab bar with Home and Settings tabs
  - `header`:
    A native header with each page's title and a back button
  - `offline-page`:
    Your own copy of the offline page, at resources/native/offline.html, to edit
  - `native-screens`:
    SwiftUI and Compose screens for the pages you choose, drawn from the same props
  - `push-notifications`:
    Push notifications through Firebase and APNs, with `native.push`
  - `notification`:
    Local notifications your page shows at once, with `native.notifications`
  - `camera`:
    Photos, videos, and the photo library, with `native.camera` and `native.gallery`
  - `barcode-scanner`:
    QR and barcode scanning with the camera, with `native.scanner`
  - `microphone`:
    Recording from the microphone, with pause, resume, and a level meter, with `native.microphone`
  - `biometric`:
    Face ID, Touch ID, and fingerprint prompts, with `native.biometrics`
  - `share`:
    The system share sheet for text, links, and files, with `native.share`
  - `browser`:
    Web pages in an in-app browser over the app, with `native.browser`
  - `clipboard-manager`:
    Read and write the clipboard, with `native.clipboard`
  - `transfer`:
    Downloads and uploads with progress, with `native.files`
  - `review`:
    The store's review prompt, with `native.review`
  - `haptics`:
    Vibration and haptic feedback, with `native.haptics`
  - `geolocation`:
    The device's location, with `native.location`
  - `keyboard`:
    Keyboard events and the iOS accessory bar, with `native.keyboard`
  - `device`:
    An install ID, the model, the battery, the flashlight, and the app's settings, with `native.device`
  - `store`:
    A key-value store on the device, with `native.storage`
  - `media`:
    Audio that keeps playing in the background and on the lock screen, with `native.media`
  - `log`:
    A log file on the device for what your pages and the app report, with `native.log`
  - `fs`:
    Files in the app's own folder, and on the desktop those the user picks, with `native.files`
  - `sql`:
    Local SQLite databases, with `native.sql`
  - `stronghold`:
    Encrypted files of small values, opened with a password, with `native.vault`
  - `nfc`:
    Reading and writing NFC tags on phones, with `native.nfc`
  - `http`:
    Requests the app sends itself, past the browser's cross-origin rules, with `native.http`
  - `websocket`:
    WebSocket connections the app opens itself, with `native.websocket`
  - `autostart`:
    Opening the app when the user signs in to their computer, with `native.autostart`
  - `cli`:
    Command line options you name under [[cli.args]], with `native.cli`
  - `global-shortcut`:
    Keyboard shortcuts that work while another app is in front, with `native.shortcuts`
  - `persisted-scope`:
    Files the user picked stay open to `fs` after the app restarts
  - `positioner`:
    Moving the window to a corner, an edge, or the center, with `native.window`
  - `process`:
    Quitting and restarting the app, with `native.process`
  - `shell`:
    Programs you name under [shell.commands], with `native.shell`
  - `updater`:
    Updates from your own server, signed with a key this makes, with `native.updates`
  - `biometric-login`:
    Paid: sign people back in with Face ID or a fingerprint
  - `privacy-screen`:
    Paid: hide the app in the app switcher, and lock it after time away
  - `oauth`:
    Paid: sign in with Auth0, Cognito, Entra ID, or another OAuth provider in the system browser
  - `secure-storage`:
    Paid: keep tokens in the iOS Keychain and Android Keystore
  - `sqlite`:
    Paid: a SQLite database on the phone
  - `offline`:
    Paid: forms that wait for a connection and send once the phone is back online


###### **Options:**

* `--dry-run` — Show the changes without writing anything



## `lairport doctor`

Check that this machine can build and run the app.

Checks lairport.toml, the workspace, Rust, the Tauri CLI, Node, and the iOS, Android, and desktop toolchains. A failed check prints the command that fixes it, or what to do. --fix runs those commands, except the ones that are yours to run: it never runs `lairport init`, accepts the Android SDK licenses, or creates keys and accounts.

**Usage:** `lairport doctor [OPTIONS] [PLATFORM]`

###### **Arguments:**

* `<PLATFORM>` — Check only this platform's toolchain

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux


###### **Options:**

* `--release` — Also check what a store release needs: a production server.url, signing keys, and the store credentials `submit` uses. It asks your live server for a page and its link files, and builds your server to list its routes, so a first run can take minutes. `doctor desktop --release` on a Mac also checks your Developer ID and the notarization key
* `--profile <NAME>` — With --release, check the app this build profile makes, such as staging. Default: production
* `--fix` — Run the fix of each failure and warning that has one, asking before each, then check again. Without a terminal to ask in, it needs --yes. It lists the fixes you run yourself
* `-y`, `--yes` — With --fix, run the fixes without asking. The ones you run yourself still don't run



## `lairport dev`

Run the app on a phone, simulator, or emulator with live reload.

Starts the Laravel Rust server, queue worker, and Vite on your LAN address so phones can reach them. With no platform, prints a URL and QR code to open on any phone on the same network. With ios or android, also builds and launches the native app, pointed at this machine. With desktop, serves on 127.0.0.1 and opens the desktop app on this computer. With several, such as `lairport dev ios android`, the apps share one server and one Vite. Other dev:* scripts that `npm run dev` starts, such as a scheduler, run too. When .env sets BROADCAST_CONNECTION=reverb with a local REVERB_HOST, also starts Reverb and points Echo at the same address.

**Usage:** `lairport dev [OPTIONS] [PLATFORM]...`

###### **Arguments:**

* `<PLATFORM>` — Also build and launch the native app on these platforms, up to three

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux


###### **Options:**

* `--device <DEVICE>` — The simulator, emulator, or device to launch: its name or part of it, such as "iPhone 17 Pro" or moto, or an adb serial from `adb devices`. `emulator` (or `simulator`) uses a running one, or starts one: `[dev] emulator`, or your only one. A stopped emulator's name starts it too, and dev stops what it started when it ends. With both ios and android, pass it once for each; `simulator` is then for iOS and `emulator` for Android
* `--host <HOST>` — The address phones use to reach this machine. Overrides dev.host. A connected Android phone or emulator is otherwise reached over USB
* `--port <PORT>` — The Laravel Rust server's port. Overrides dev.port and SERVER_PORT
* `--no-server` — Use a server that is already running instead of starting one
* `--tunnel <PROVIDER>` — Reach the app at a public HTTPS address, for a phone that isn't on this network. Uses cloudflared or Expose, whichever is installed; name one to choose it

  Possible values:
  - `cloudflared`:
    Quick tunnels from `cloudflared`, which need no account
  - `expose`:
    Expose, the tunnel behind Herd's and Valet's `share`: `expose`

* `--url <URL>` — Reach the app at your own tunnel's lasting HTTPS address, such as https://dev.acme.com, which forwards to the server's port. Starts no tunnel. Overrides dev.url. Alpha
* `--dry-run` — Print the commands dev would run, then exit
* `--verbose` — Show all of Gradle's output and the device's whole log, not only the app's own logs and every warning and error



## `lairport build`

Build the app on this machine.

Creates the Xcode or Gradle project in apps/native/gen if it is missing, generates every icon size from icon.source, applies lairport.toml, then runs `tauri <platform> build` with the project's @tauri-apps/cli. Release builds load server.url, so it must be your production URL. `build desktop` writes this computer's installers: .dmg and .app on macOS, .msi and -setup.exe on Windows, and .deb, .rpm, .AppImage, and a PKGBUILD for Arch's `makepkg -si` on Linux. A copy of each phone build stays in target/lairport/builds, where `lairport submit` finds it.

**Usage:** `lairport build [OPTIONS] <PLATFORM> [-- <TAURI_ARGS>...]`

###### **Arguments:**

* `<PLATFORM>` — The platform to build for

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux

* `<TAURI_ARGS>` — Extra arguments passed to `tauri <platform> build`, after `--`

###### **Options:**

* `--debug` — Build with debug symbols and the web inspector, allowing a local server.url
* `--simulator` — iOS only: build an .app for the simulator, which needs no signing
* `--apk` — Android only: build an APK
* `--aab` — Android only: build an AAB for Google Play
* `--release` — Build for the stores: an .ipa for App Store Connect, or an AAB with the architectures in release.android_targets. On a Mac, `build desktop --release` stops unless the app will be signed with your Developer ID and notarized, so that every Mac opens it
* `--build-number <NUMBER>` — Use this build number instead of app.build. Stores reject a number they have already seen. `auto` is one above the highest number in Google Play or App Store Connect, or app.build if that is higher. It reads the store with the key that `submit` uses. With --cloud, Lairport Cloud reads Google Play, for a bundle and with the service account you sent it; without them, it uses the number of the cloud build
* `--cloud` — Build on Lairport Cloud instead of this machine, then download the build to target/mobile-cloud: Android's APK, or its AAB with --aab or --release, or the desktop's Linux and Windows installers (alpha), signed with the keys on the app's Signing page in the dashboard. An APK ends with a QR code that installs it on a phone. Asks first when the app has no upload key in the cloud. Needs `lairport login`
* `--target <SYSTEM>` — Desktop with --cloud: build installers only for this system, linux or windows. Repeat it for both, the default. macOS cloud builds are coming soon

  Possible values:
  - `linux`:
    The .AppImage, .deb, and .rpm
  - `windows`:
    The -setup.exe
  - `macos`:
    The .dmg, which needs a Mac builder (coming soon)

* `--profile <NAME>` — Build with a profile, such as staging: its keys, such as server.url, app.id, and app.name, replace lairport.toml's own. `development` builds pick their server on the phone, offering LAIRPORT_DEV_URL and [dev] url first. Profiles are `[profiles.<name>]` in lairport.toml, or, with --cloud, also in your dashboard. A cloud build uses the dashboard environment of the same name, when there is one, unless --environment names another
* `--environment <NAME>` — With --cloud: build with this environment's variables from the dashboard, such as staging
* `--no-wait` — With --cloud: start the build and return, instead of following its log and downloading it
* `--submit <DESTINATION>` — Android with --cloud: build an AAB and send it to Google Play once it's signed, to this destination, such as --submit="QA testers", or a track, or release.play_track (internal by default). Needs the app's upload key and a Play service account in Lairport Cloud; `lairport credentials android setup` or `push` sends them
* `--allow-dirty` — With --cloud: build files with uncommitted changes as they are. Without it, --submit asks first, or stops where nobody can answer, such as in CI
* `--allow-unsigned` — Android with --cloud: build even when the app has no upload key in the cloud. Google Play won't take the unsigned AAB. Without it, an AAB build asks first, or stops where nobody can answer, such as in CI
* `--force` — With --submit: release to production without asking. Without it, a release to the production track asks first, or stops where nobody can answer, such as in CI
* `--rollout <PERCENT>` — Release to this percent of users first, such as --rollout=10%, as a staged rollout. Widen it later with `lairport rollout`. Everyone gets it without this
* `--notes <TEXT>` — What's new in this release, shown in Google Play in your store listing's language
* `--notes-file <FILE>` — Read the release notes from this file, such as --notes-file=CHANGELOG-latest.md
* `--dry-run` — Print the commands build would run, then exit. With --cloud, print each file it would upload and the size of the upload instead, and send nothing



## `lairport submit`

Upload the latest release build to TestFlight or Google Play.

Uploads the newest store build of the profile, production by default, from target/lairport/builds, where `build <platform> --release` keeps it with a record of its app ID, server, version, and commit. It shows that record first. iOS uses Xcode's altool with an App Store Connect API key (APPLE_API_KEY and APPLE_API_ISSUER). Android uses the Google Play Developer API with a service account key in ~/.lairport/google-play.json or GOOGLE_APPLICATION_CREDENTIALS, and releases to release.play_track.

**Usage:** `lairport submit [OPTIONS] <PLATFORM>`

###### **Arguments:**

* `<PLATFORM>` — The store to upload to: ios for App Store Connect, android for Google Play

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux


###### **Options:**

* `--profile <NAME>` — The build profile to send, such as staging. Default: production. With --build, it confirms the profile that build was made with, which a release to production needs for any but production
* `--path <FILE>` — The .ipa or .aab to upload, instead of the profile's newest store build
* `--track <TRACK>` — Android only: the Google Play track, instead of release.play_track

  Possible values: `internal`, `alpha`, `beta`, `production`

* `--build <NUMBER>` — Android only: have Lairport Cloud send this cloud build, by its number, without downloading it. Needs `lairport login`
* `--to <DESTINATION>` — With --build: the destination to send it to, such as "QA testers", or a track
* `--rollout <PERCENT>` — Release to this percent of users first, such as --rollout=10%, as a staged rollout. Widen it later with `lairport rollout`. Everyone gets it without this
* `--notes <TEXT>` — What's new in this release, shown in Google Play in your store listing's language
* `--notes-file <FILE>` — Read the release notes from this file, such as --notes-file=CHANGELOG-latest.md
* `--force` — Android only: release to production without asking. Without it, a release to the production track asks first, or stops where nobody can answer, such as in CI
* `--no-wait` — iOS only: finish after the upload, and leave the build out of release.testflight_groups. Without it, submit waits up to an hour for Apple to process the build, then adds it
* `--tag` — After the upload, tag the commit the build is from in Git, such as app-v1.2.0+42, for `lairport diff` to compare with. It stops before the upload when it can't
* `--dry-run` — Print what would be uploaded, then exit



## `lairport sync`

Regenerate the native files in apps/native from lairport.toml.

Writes tauri.conf.json, capabilities/mobile.json and desktop.json, Info.ios.plist, PrivacyInfo.xcprivacy, path-configuration.json, and src/plugins.rs, and the plugin crates in apps/native/Cargo.toml. It also lets your server's pages call the commands you register with `tauri::generate_handler!`. Run it after editing lairport.toml or adding a command; dev runs it for you.

When Cargo.lock has two versions of laravel-rust, which your server can't compile with, it also runs `cargo update -p lairport-laravel` to go back to one.

**Usage:** `lairport sync [OPTIONS]`

###### **Options:**

* `--check` — Fail if a generated file is out of date, a profile has a problem, or part of the app is from another minor version of Lairport, without writing. For CI
* `--fresh` — Remove the Xcode and Gradle projects in apps/native/gen, so the next dev or build makes them again, such as after an Xcode or Android SDK update. The Xcode project is kept in target/lairport/replaced



## `lairport upgrade`

Move an app from an earlier release to this version of Lairport.

Raises lairport-laravel in Cargo.toml and @lairport/core in package.json, regenerates the native files as sync does, then runs `cargo update` and your package manager's install. An exact version you set for either, and path or git dependencies, stay as they are.

Workflows that install Lairport from crates.io install the version your app uses from then on.

An app from before Lairport 0.5 also gets today's names: mobile.toml moves to lairport.toml, apps/mobile to apps/native, and resources/mobile to resources/native. It lists the old names in your own code by file and line, and exits with 1 until you rename them.

**Usage:** `lairport upgrade [OPTIONS]`

###### **Options:**

* `--no-install` — Update package.json without running `npm install`
* `--dry-run` — Show the changes and the commands to run without doing any of them



## `lairport diff`

Say whether your changes need a store release.

Compares your app as it is now, uncommitted changes included, with a release: the newest app-v* tag, or the commit or tag you name, such as `lairport diff origin/main`. Pages, your server, and [[rules]] reach installed apps when you deploy. The native app's own code, packages, and files, and the rest of lairport.toml, reach them only in a new build. It lists each change that needs one, and exits with 0 either way.

**Usage:** `lairport diff [COMMIT]`

###### **Arguments:**

* `<COMMIT>` — The commit, branch, or tag to compare with, such as app-v1.2.0+42



## `lairport config`

Validate lairport.toml and print its schema or generated config

**Usage:** `lairport config <COMMAND>`

###### **Subcommands:**

* `check` — Check lairport.toml and report every problem
* `schema` — Print the JSON Schema of lairport.toml, for editor completion
* `path-config` — Print the path-configuration.json generated from lairport.toml
* `set` — Set one key in lairport.toml, keeping its comments and layout



## `lairport config check`

Check lairport.toml and report every problem

**Usage:** `lairport config check`



## `lairport config schema`

Print the JSON Schema of lairport.toml, for editor completion

**Usage:** `lairport config schema`



## `lairport config path-config`

Print the path-configuration.json generated from lairport.toml

**Usage:** `lairport config path-config`



## `lairport config set`

Set one key in lairport.toml, keeping its comments and layout.

Name the key as the file does, dotted, such as `server.url` or `profiles.staging.app.name`. The value is text, a number, or true or false, whichever the key takes; write a list as TOML, such as `'["SENTRY_DSN"]'`. The file is checked afterwards, and left as it was if the value doesn't fit.

**Usage:** `lairport config set <KEY> <VALUE>`

###### **Arguments:**

* `<KEY>` — The key, such as server.url
* `<VALUE>` — Its new value



## `lairport devices`

List the simulators, emulators, and phones the app can run on (alpha).

Shows booted and available iOS simulators on a Mac, connected Android phones and emulators, Android emulators you can start, and this computer for the desktop app.

**Usage:** `lairport devices`



## `lairport emulator`

Create an Android emulator to run the app on

**Usage:** `lairport emulator <COMMAND>`

###### **Subcommands:**

* `create` — Create an Android emulator: a Pixel 9 with the SDK's newest Google APIs system image



## `lairport emulator create`

Create an Android emulator: a Pixel 9 with the SDK's newest Google APIs system image.

Uses avdmanager from the Android SDK, with 4 GB of memory, in the folder `lairport doctor` and `dev` look in. Then `lairport dev android --device emulator` starts it and opens the app on it. Without a Google APIs image it uses a default one, which can't receive push notifications. When the SDK has neither, prints the sdkmanager command that adds one.

**Usage:** `lairport emulator create [NAME]`

###### **Arguments:**

* `<NAME>` — The emulator's name

  Default value: `lairport_pixel`



## `lairport completions`

Print the script that completes lairport's commands, options, and device names in your shell.

Add it to your shell once: `echo 'source <(lairport completions bash)' >> ~/.bashrc`, or for zsh, `echo 'source <(lairport completions zsh)' >> ~/.zshrc`, or for fish, `lairport completions fish > ~/.config/fish/completions/lairport.fish`.

**Usage:** `lairport completions <SHELL>`

###### **Arguments:**

* `<SHELL>` — The shell to complete in

  Possible values: `bash`, `zsh`, `fish`




## `lairport screenshot`

Save a screenshot of the simulator, emulator, or phone the app is running on (alpha).

Captures the screen as it is now, such as while `lairport dev android` runs, and prints the file's path.

**Usage:** `lairport screenshot [OPTIONS] [PLATFORM]`

###### **Arguments:**

* `<PLATFORM>` — The platform whose screen to capture. Defaults to the only one running

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux


###### **Options:**

* `--device <DEVICE>` — The simulator, emulator, or phone: its name or ID from `lairport devices`
* `--output <FILE>` — Where to save the PNG. Defaults to a new file in target/lairport/screenshots



## `lairport verify`

Open the app, visit its pages, and check and screenshot each one (alpha).

Starts the Laravel Rust server, opens the app with `lairport dev`, and visits server.start_path and every tab's page, or the pages you pass with --path. Each page fails when it doesn't load, the server answers with an error, or it throws a JavaScript error. It warns when a page draws its own header, bottom bar, or Back under the app's, or a service worker serves it. The screenshots, server log, and results.json go to target/lairport/verify. With no simulator, emulator, or phone, `verify browser` opens the pages in Chrome as a phone instead.

**Usage:** `lairport verify [OPTIONS] [TARGET]`

###### **Arguments:**

* `<TARGET>` — Where to open the app. Defaults to a booted simulator or connected emulator or phone, and to the browser when there is none

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app on this computer
  - `browser`:
    Chrome at a phone's size, with touch and the app's user agent, for machines without a simulator or emulator. Pages get the room the Android header and tab bar leave them, and screenshots show a stand-in for both. Native plugins aren't there


###### **Options:**

* `--path <PATH>` — A page to visit, such as /dashboard. Repeat it for more pages. Defaults to server.start_path and every tab's path
* `--device <DEVICE>` — The simulator, emulator, or phone: its name or ID from `lairport devices`
* `--dark` — Also screenshot every page in dark mode, on a phone or in Chrome
* `--bare` — In Chrome, screenshot each page alone, without the stand-in header and tab bar around it
* `--login <EMAIL>` — Log in first with this email, on the login page's form
* `--login-path <PATH>` — The path of the login page for --login

  Default value: `/login`
* `--password <PASSWORD>` — The password for --login. Set LAIRPORT_VERIFY_PASSWORD instead to keep it out of the process list and your shell history
* `--port <PORT>` — The port the app loads pages from. The Laravel Rust server runs on the next one

  Default value: `8400`
* `--output <DIR>` — Where to write the screenshots and results.json, in a folder named after the target. Replaces the last run

  Default value: `target/lairport/verify`



## `lairport docs`

Read the docs for this app's version of Lairport.

With no topic, lists the topics. With a topic, such as `lairport docs tabs`, prints that page as Markdown. The docs come with the lairport-laravel crate in Cargo.lock, so they match it.

**Usage:** `lairport docs [OPTIONS] [TOPIC]`

###### **Arguments:**

* `<TOPIC>` — The page to print, such as `tabs`, `push-notifications`, or `configuration`

###### **Options:**

* `--path` — Print the folder the docs are in, for tools that read them as files



## `lairport auth`

Check your Lairport account on this machine

**Usage:** `lairport auth <COMMAND>`

###### **Subcommands:**

* `status` — Show who is signed in, their plan, the credits left this month, and the paid plugins it includes



## `lairport auth status`

Show who is signed in, their plan, the credits left this month, and the paid plugins it includes.

Reads LAIRPORT_CLOUD_TOKEN, or the token `lairport login` saved. Never prompts or opens a browser.

**Usage:** `lairport auth status`



## `lairport credentials`

Create and check the keys the app stores need, on this machine

**Usage:** `lairport credentials <COMMAND>`

###### **Subcommands:**

* `android` — Android upload keys
* `ios` — App Store Connect keys



## `lairport credentials android`

Android upload keys

**Usage:** `lairport credentials android <COMMAND>`

###### **Subcommands:**

* `create` — Create the upload key that signs release builds for Google Play
* `push` — Send this machine's upload key and Google Play service account to Lairport Cloud, so cloud builds are signed with the key and `build --cloud --submit` can upload to Google Play
* `setup` — Set up the Google Play service account that `submit android` and `build --cloud --submit` upload with



## `lairport credentials android create`

Create the upload key that signs release builds for Google Play.

Writes a keystore and its password to ~/.lairport/keystores/<app.id>, outside the project, where `build android --release` finds them. Back both files up: Google Play needs the same key for every update.

**Usage:** `lairport credentials android create [OPTIONS]`

###### **Options:**

* `--profile <NAME>` — Create the key for the app this build profile makes, such as staging. Default: production
* `--dry-run` — Print what would be created, then exit
* `--cloud` — Create the key in Lairport Cloud instead, where it never leaves the cloud and signs cloud builds. For an app Google Play has never seen. Needs `lairport login`



## `lairport credentials android push`

Send this machine's upload key and Google Play service account to Lairport Cloud, so cloud builds are signed with the key and `build --cloud --submit` can upload to Google Play.

Reads the key `create` wrote to ~/.lairport/keystores/<app.id>, and the service account's JSON key from ~/.lairport/google-play.json or GOOGLE_APPLICATION_CREDENTIALS, the same one `submit android` uses. Sends whichever this machine has. Needs `lairport login`.

**Usage:** `lairport credentials android push [OPTIONS]`

###### **Options:**

* `--profile <NAME>` — Send the keys of the app this build profile makes, such as staging. Default: production



## `lairport credentials android setup`

Set up the Google Play service account that `submit android` and `build --cloud --submit` upload with.

Uses the gcloud CLI, signed in with `gcloud auth login`, to create a Google Cloud project, enable the Google Play Android Developer API, and create a service account whose JSON key it saves to ~/.lairport/google-play.json. Google lets only you invite the account in Play Console, so it then waits for that, checks the account can reach app.id, and sends the key to Lairport Cloud when you're signed in. Skips the steps already done.

**Usage:** `lairport credentials android setup [OPTIONS]`

###### **Options:**

* `--profile <NAME>` — Set up the app this build profile makes, such as staging. Default: production
* `--project <ID>` — Use this Google Cloud project instead of creating one
* `--separate` — Keep this app's key in ~/.lairport/google-play/<app.id>.json instead of the key every app on this machine shares, for an app on another Play developer account
* `--dry-run` — Print the gcloud commands it would run, then exit



## `lairport credentials ios`

App Store Connect keys

**Usage:** `lairport credentials ios <COMMAND>`

###### **Subcommands:**

* `check` — Check that the App Store Connect key works and the app is set up for TestFlight



## `lairport credentials ios check`

Check that the App Store Connect key works and the app is set up for TestFlight.

Signs in with APPLE_API_KEY, APPLE_API_ISSUER, and the key's .p8 file, then checks that app.id is registered to ios.team_id and has an app record in App Store Connect. Runs on any machine; nothing is changed.

**Usage:** `lairport credentials ios check [OPTIONS]`

###### **Options:**

* `--profile <NAME>` — Check the app this build profile makes, such as staging. Default: production



## `lairport builds`

List your app's cloud builds, follow one, or download it again.

With no subcommand, lists the latest 50 with their number, platform, state, commit, and age. `follow` and `download` take that number. Downloads go to target/mobile-cloud. Needs `lairport login`.

**Usage:** `lairport builds [OPTIONS] [COMMAND]`

###### **Subcommands:**

* `follow` — Show a build's log until it finishes, then download what it made
* `download` — Download a finished build again

###### **Options:**

* `--platform <PLATFORM>` — Look only at this platform's builds

  Possible values:
  - `ios`
  - `android`
  - `desktop`:
    The desktop app for this computer: macOS, Windows, or Linux




## `lairport builds follow`

Show a build's log until it finishes, then download what it made.

When the build goes to Google Play, also waits for Google Play's answer, and exits with 3 when there is none after 20 minutes.

**Usage:** `lairport builds follow <NUMBER>`

###### **Arguments:**

* `<NUMBER>` — The build's number, such as 12



## `lairport builds download`

Download a finished build again

**Usage:** `lairport builds download <NUMBER>`

###### **Arguments:**

* `<NUMBER>` — The build's number, such as 12



## `lairport profiles`

List and change your app's build profiles in Lairport Cloud.

With no subcommand, lists production (lairport.toml itself), development (your tunnel), the dashboard's profiles, and those in lairport.toml, with the environment each pairs with. A profile changes keys of lairport.toml for the builds that name it, from `build --cloud --profile`, New build, or an automation, so it needs no commit. Needs `lairport login`, except `set production --url` and `set development --url`.

**Usage:** `lairport profiles [COMMAND]`

###### **Subcommands:**

* `set` — Set keys a profile changes, creating it, such as `set qa server.url=https://qa.acme.com`
* `unset` — Stop a profile changing these keys
* `delete` — Delete a profile from Lairport Cloud



## `lairport profiles set`

Set keys a profile changes, creating it, such as `set qa server.url=https://qa.acme.com`.

Keys are written as in lairport.toml, and checked against it before they are saved. true, false, and numbers are saved as such, except for app.id, app.name, app.version, and server.url, which are always text.

Three profiles are built in. `production` is lairport.toml itself: `set production --url` changes its server.url. `development` builds pick their server on the phone, so one build serves the whole team: `set development --url` saves the address they offer first as LAIRPORT_DEV_URL in .env, for you alone, and its other keys go to the dashboard. `staging` loads a server that deploys the `lairport/staging` branch: once `set staging --url` gives it one, each dashboard agent run pushes every step it applied to that branch and builds its APK with this profile, as `<app.id>.staging` and `<app.name> Staging` unless you set them. Its old name, `preview`, still works.

**Usage:** `lairport profiles set [OPTIONS] <NAME> [KEY=VALUE]...`

###### **Arguments:**

* `<NAME>` — The profile, such as staging
* `<KEY=VALUE>` — Each key and its value

###### **Options:**

* `--url <URL>` — The server the profile's builds load, the same as server.url=URL
* `--cloud` — With `set development --url`, also save the address as the app's dev URL in Lairport Cloud, so builds started from the dashboard offer it too



## `lairport profiles unset`

Stop a profile changing these keys

**Usage:** `lairport profiles unset <NAME> <KEY>...`

###### **Arguments:**

* `<NAME>` — The profile, such as staging
* `<KEY>` — The keys, such as app.name



## `lairport profiles delete`

Delete a profile from Lairport Cloud

**Usage:** `lairport profiles delete [OPTIONS] <NAME>`

###### **Arguments:**

* `<NAME>` — The profile, such as staging

###### **Options:**

* `--force` — Delete it without asking, as in CI



## `lairport environments`

List and change your app's environments in Lairport Cloud.

With no subcommand, lists them. An environment's variables and secrets reach the cloud build machine as environment variables, with `build --cloud --environment`, or the environment named like the build's profile. Needs `lairport login`.

**Usage:** `lairport environments [COMMAND]`

###### **Subcommands:**

* `set` — Set variables of an environment, creating it, such as `set staging API_URL=https://staging.acme.com`
* `unset` — Remove variables or secrets from an environment
* `delete` — Delete an environment and all its values from Lairport Cloud



## `lairport environments set`

Set variables of an environment, creating it, such as `set staging API_URL=https://staging.acme.com`.

With --secret, the values are sealed and never shown again. Give a secret's name alone, such as `SENTRY_AUTH_TOKEN`, to read its value from standard input, so it stays out of your shell history.

**Usage:** `lairport environments set [OPTIONS] <NAME> <NAME=VALUE>...`

###### **Arguments:**

* `<NAME>` — The environment, such as staging
* `<NAME=VALUE>` — Each variable and its value

###### **Options:**

* `--secret` — Save the values as secrets



## `lairport environments unset`

Remove variables or secrets from an environment

**Usage:** `lairport environments unset <NAME> <NAME>...`

###### **Arguments:**

* `<NAME>` — The environment, such as staging
* `<NAME>` — The variables, such as API_URL



## `lairport environments delete`

Delete an environment and all its values from Lairport Cloud

**Usage:** `lairport environments delete [OPTIONS] <NAME>`

###### **Arguments:**

* `<NAME>` — The environment, such as staging

###### **Options:**

* `--force` — Delete it without asking, as in CI



## `lairport destinations`

List and change your app's destinations in Lairport Cloud.

A destination is a saved store target, such as Google Play internal testing, that `build --cloud --submit <name>` and `submit android --build <number> --to <name>` send to. Every destination uses the app's Google Play service account, which `credentials android setup` or `credentials android push` sends. With no subcommand, lists them with what was last sent to each. Needs `lairport login`.

**Usage:** `lairport destinations [COMMAND]`

###### **Subcommands:**

* `create` — Save a destination, such as `create "QA testers" --track alpha`
* `delete` — Delete a destination. What was sent there stays in its history



## `lairport destinations create`

Save a destination, such as `create "QA testers" --track alpha`

**Usage:** `lairport destinations create [OPTIONS] [NAME]`

###### **Arguments:**

* `<NAME>` — What you'll call it, such as "QA testers". Defaults to the track's name, such as "Google Play internal testing"

###### **Options:**

* `--track <TRACK>` — The Google Play track it sends to

  Default value: `internal`

  Possible values: `internal`, `alpha`, `beta`, `production`




## `lairport destinations delete`

Delete a destination. What was sent there stays in its history

**Usage:** `lairport destinations delete [OPTIONS] <NAME>`

###### **Arguments:**

* `<NAME>` — The destination, such as "QA testers"

###### **Options:**

* `--force` — Delete it without asking, as in CI



## `lairport promote`

Release a version code already on Google Play to another destination, such as production.

Lairport Cloud moves the release without building or uploading again, so the version testers tried on internal testing is the one that ships: `promote 42 --to production`. The version code must be one Lairport Cloud sent. Needs `lairport login`.

**Usage:** `lairport promote [OPTIONS] --to <DESTINATION> <VERSION_CODE>`

###### **Arguments:**

* `<VERSION_CODE>` — The version code to release, such as 42. `lairport destinations` and the dashboard's Submissions page show each one sent

###### **Options:**

* `--to <DESTINATION>` — The destination to release it to, such as "Google Play production", or a track
* `--profile <NAME>` — The build profile it was built with, such as staging. A release to production needs it for any profile but production, and so does a version code sent for more than one app ID
* `--rollout <PERCENT>` — Release to this percent of users first, such as --rollout=10%, as a staged rollout. Widen it later with `lairport rollout`. Everyone gets it without this
* `--notes <TEXT>` — What's new in this release, shown in Google Play in your store listing's language
* `--notes-file <FILE>` — Read the release notes from this file, such as --notes-file=CHANGELOG-latest.md
* `--force` — Release to production without asking. Without it, a release to the production track asks first, or stops where nobody can answer, such as in CI
* `--dry-run` — Print what would change on Google Play, then exit



## `lairport rollout`

Widen, halt, resume, or complete a staged rollout on Google Play.

Start one with --rollout on `build --cloud --submit`, `submit`, or `promote`, then `rollout production 50%` widens it, --halt stops it for new users, --resume carries on, and --complete releases it to everyone. Needs `lairport login`.

**Usage:** `lairport rollout [OPTIONS] <PERCENT|--halt|--resume|--complete> <DESTINATION>`

###### **Arguments:**

* `<DESTINATION>` — The destination whose staged rollout changes, such as "Google Play production", or a track
* `<PERCENT>` — The percent of users it reaches now, such as 50%

###### **Options:**

* `--profile <NAME>` — The build profile of the release, such as staging, when the track has releases of more than one app ID
* `--halt` — Stop releasing it to more users. Those who have it keep it
* `--resume` — Carry on a halted rollout at its percent
* `--complete` — Release it to everyone
* `--force` — Release to production without asking. Without it, every change to the production track but --halt asks first, or stops where nobody can answer, such as in CI
* `--dry-run` — Print what would change on Google Play, then exit



## `lairport link`

Link your app to the GitHub repo Lairport Cloud builds it from.

Takes the repo as owner/name, else `repo` under [cloud] in lairport.toml, else the checkout's origin remote. The dashboard's New build and automations then build its default branch, or the one --branch names. Lairport's GitHub App must be installed on the repo, and its lairport.toml must have this app's id.

Without [cloud], link adds it, with the automations and environment names Lairport Cloud holds. With it, link creates the automations and environments it lists and asks for each missing value, hidden for secrets; it never removes what only Lairport Cloud has. A new automation starts with the paths your app is built from, so a push that only changes the website builds nothing. Link again to change the repo or branch. Needs `lairport login`.

**Usage:** `lairport link [OPTIONS] [REPO]`

###### **Arguments:**

* `<REPO>` — The repo, such as acme/notes

###### **Options:**

* `--branch <BRANCH>` — The branch to build, such as main



## `lairport unlink`

Unlink your app's GitHub repo from Lairport Cloud.

`build --cloud` keeps working, since it uploads this checkout. Refused while an automation builds from the repo. Needs `lairport login`.

**Usage:** `lairport unlink`



## `lairport agent`

Work with the Lairport Cloud agent's runs for your app

**Usage:** `lairport agent <COMMAND>`

###### **Subcommands:**

* `pull` — Write what an agent run applied into this checkout, as uncommitted changes



## `lairport agent pull`

Write what an agent run applied into this checkout, as uncommitted changes.

Takes the run's number from the dashboard, such as `pull 2` for Agent #2, or its ID. Adds and replaces the files the agent changed and deletes the ones it removed, relative to the app's directory. Merges them with the commits you made since the run started, and writes nothing when they conflict or when a file has uncommitted changes of yours, unless you pass --force. Review the result with `git diff`, then commit it. Needs `lairport login`.

**Usage:** `lairport agent pull [OPTIONS] <RUN>`

###### **Arguments:**

* `<RUN>` — The agent run, such as 2

###### **Options:**

* `--force` — Replace your files with the agent's, uncommitted changes and later commits included
* `--dry-run` — Show the changes without writing anything



## `lairport login`

Sign in to your Lairport account on this machine.

Prints a code to approve in your dashboard, then saves an API token in ~/.lairport/cloud.json. Cloud builds use it, and Cargo uses it to download paid plugins. In CI, set LAIRPORT_CLOUD_TOKEN to a token from the dashboard instead.

**Usage:** `lairport login`



## `lairport logout`

Sign out of your Lairport account on this machine.

Revokes the token that `login` saved, then deletes ~/.lairport/cloud.json.

**Usage:** `lairport logout`



<hr/>

<small><i>
    This document was generated automatically by
    <a href="https://crates.io/crates/clap-markdown"><code>clap-markdown</code></a>.
</i></small>
