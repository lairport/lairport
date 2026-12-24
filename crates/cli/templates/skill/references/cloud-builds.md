# Cloud and desktop builds, profiles, and store uploads

Lairport Cloud builds the app without an SDK on this machine and sends it to Google Play. It uses the account `lairport login` signed in to, and that account's build credits. Ask the user before you build, before anything that publishes to a store, and before you delete anything.

macOS and iOS cloud builds and TestFlight from the cloud are not available yet.

## Android builds

- `lairport build android --cloud` (stable) downloads the APK, or the AAB with `--aab` or `--release`, to `target/mobile-cloud`. It needs no Android SDK on this machine.
- An APK build ends with a QR code that installs it on a phone. With `--json`, its link is `install.url`.
- `lairport credentials android create --cloud` or `lairport credentials android push` stores the upload key that signs these builds. Without one, a test key signs an APK, so it installs on phones but can't go to Google Play.
- An AAB without an upload key stops with `cloud::no_upload_key` before the upload, where nobody can answer. `--allow-unsigned` builds it anyway, but Google Play won't take it, so set up the key instead.
- `lairport build android --cloud --dry-run` lists the files it would send and their size, and sends nothing. The build names each file it leaves out because it holds a secret.
- A build has your uncommitted changes, and warns about them. With `--submit` it stops where nobody can answer. Commit first, or pass `--allow-dirty` when the user wants them in the release.
- The cloud picks its version of Lairport by `apps/native/.lairport-version`, which `lairport sync` writes, so commit that file. A new Lairport release changes nothing until you run `lairport upgrade`. No key in `lairport.toml` sets it.

## Earlier builds

- `lairport builds` lists the app's latest cloud builds with their numbers. `--platform android` lists one platform.
- `lairport builds follow <number>` shows a build's log until it finishes, downloads it, and waits for Google Play's answer when it goes there. Use it after `--no-wait` or a lost connection, rather than building again.
- `lairport builds download <number>` downloads a finished build again.

## Desktop builds

- `lairport build desktop` builds this computer's installers: `.dmg` and `.app` on macOS, `.msi` and `-setup.exe` on Windows, and `.deb`, `.rpm`, `.AppImage`, and an Arch `PKGBUILD` on Linux. Linux menus show `app.description` and file the app under `app.category`; packages list `app.license`.
- `lairport build desktop --cloud` (alpha) builds the Linux (`.AppImage`, `.deb`, `.rpm`) and Windows (`-setup.exe`) installers and downloads them to `target/mobile-cloud/build-<number>/`. `--target linux` or `--target windows` builds one system only. An `.msi` needs `lairport build desktop` on Windows, and a macOS app needs a Mac.
- Cloud installers are signed with the keys on the app's Signing page in the dashboard: a Windows code signing certificate or Azure Trusted Signing, and a GPG key that signs inside the `.rpm` and writes a `.asc` beside each Linux package. A system without a key gets unsigned installers.

### macOS

- A plain build is a test build, signed ad-hoc: people allow it once in Privacy & Security. For a release, run `lairport doctor desktop --release`, then `lairport build desktop --release`. It stops with `build::ad_hoc_signature` or `build::not_notarized` when something is missing.
- `APPLE_SIGNING_IDENTITY` names the Developer ID Application certificate. In CI, `APPLE_CERTIFICATE` and `APPLE_CERTIFICATE_PASSWORD` hold the certificate itself.
- To notarize, set `APPLE_API_ISSUER`, `APPLE_API_KEY`, and `APPLE_API_KEY_PATH`, or `APPLE_ID`, `APPLE_PASSWORD`, and `APPLE_TEAM_ID`.
- A build runs on this Mac's kind of chip only. For both, run `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, then `lairport build desktop -- --target universal-apple-darwin`. For a release, `--release` goes before the `--`.

### Windows

Without a signature, SmartScreen warns people who open the installer. `[desktop.windows]` in `lairport.toml` signs builds made on Windows, with one of these:

- `certificate_thumbprint`, for a certificate in Windows' certificate store, and `timestamp_url`, its issuer's timestamp server.
- `sign_command`, a list with the program and its arguments, for a certificate in the cloud. `%1` stands for the file.

### Updates (Alpha)

- `lairport install updater` turns on updates for the desktop app, and makes the key that signs them in `~/.lairport/updater/<app.id>.key`. Ask the user before you run it. Tell them to back the key up and never commit it: installed apps take only updates signed with it.
- `lairport build desktop` then signs the update and lists the files to copy to `public/updates/`. In CI, set `TAURI_SIGNING_PRIVATE_KEY`. Without the key it stops with `build::no_updater_key`.
- Cloud builds make no update files, so build updates on a machine that has the key.
- In a page, `native.updates.check()` resolves the new version or `null`, and its `install()` installs it. Call it only when `native.supports('updater')` is `true`.

## Profiles

A profile builds a variant of the app, such as one for staging. Use one instead of editing `server.url`.

- `--profile <name>` builds from `[profiles.<name>]` in `lairport.toml` or, with `--cloud`, from a profile in the dashboard. Its keys, such as `server.url`, `app.id`, and `app.name`, replace the file's own.
- `lairport profiles set <name> key=value...` and `lairport environments set <name> NAME=value...` manage the dashboard's profiles and environments without a browser. `--secret` reads a value given by name alone from stdin. Both list with no subcommand and take `--json`.
- Ask the user before you `delete` one, which needs `--force` without a terminal.

Three profiles are built in. Setting `production` or `development` needs no sign-in.

- `production` is `lairport.toml` itself. `lairport profiles set production --url https://…` sets `server.url`.
- `development` loads no server of its own. It opens on a connect screen where each person scans their own `lairport dev` QR code, so one build serves the whole team.
  - It never goes to a store: `--release` and `--aab` stop with `build::development_for_stores`.
  - The screen offers `LAIRPORT_DEV_URL` first, then `[dev] url`. `lairport profiles set development --url https://…` saves `LAIRPORT_DEV_URL` in `.env`. Add `--cloud` to also set the dashboard's dev URL, which needs a sign-in.
  - A `server.url` in `[profiles.development]` makes its builds load that server instead.
- `staging` loads a staging server that deploys the `lairport/staging` branch.
  - `lairport profiles set staging --url https://…` gives it an address. After that, each dashboard agent run pushes every step it applied to that branch and builds its APK with this profile.
  - The app is `<app.id>.staging`, so it installs beside production.
  - Through 0.10 its name was `preview`, which still works and means `staging`. Don't confuse it with the Lairport Preview app.

## Which server a build loads

- When `server.url` is localhost, `lairport build android --cloud` makes a development build and says so. A store build stops with `build::local_server_url`. Ask the user for their production URL rather than guessing one.
- `build` warns when `server.url` is a quick tunnel from `lairport dev --tunnel` (`*.trycloudflare.com`, `*.sharedwithexpose.com`), because the build stops working when `dev` stops. Tell the user, and use a profile with a lasting server for builds they share. A store build (`--release`, `--aab`) refuses one.
- `[dev] url` (or `lairport dev --url`, alpha) is the lasting address of the user's own tunnel, such as a Cloudflare named tunnel. `dev` serves the app there without a quick tunnel, and a profile's `server.url` may use it.

## GitHub, automations, and agent runs

- `lairport link [owner/repo] [--branch <name>]` links the app to the GitHub repo that the dashboard's New build and automations build from. It reads the `origin` remote when no repo is given. `lairport unlink` removes the link. `build --cloud` works either way, so ask the user before linking when it suggests that.
- `link` also writes `[cloud]` to `lairport.toml`: the repo, `[[cloud.automations]]`, and `[cloud.environments.<name>]` with variable and secret names, never values. When `[cloud]` exists already, `link` creates what it lists.
- A push to the linked branch applies `[cloud]`, so change automations and environment names there rather than in the dashboard. `lairport config set <key> <value>` edits one key and keeps the file's comments.
- `paths` on an automation lists the files whose changes start a build, such as `["apps/native/**", "lairport.toml"]`, and `ignore_paths` those that never do. Without `paths`, every push builds and uses credits. `link` fills in `paths` for an automation the cloud doesn't have yet. A trigger URL builds whatever changed.
- `lairport agent pull <run>` writes what a dashboard agent run (Agent #2) applied into the checkout as uncommitted changes, for apps not linked to GitHub. It merges with commits made since the run. When a file conflicts or has uncommitted changes, it stops and writes nothing. `--force` replaces those files, so ask the user before you pass it. Review the result with `git diff`.

## Sending builds to Google Play

These commands are alpha, print no warning, and publish to the store, so ask the user before each one. A release to production also needs `--force` where nobody can answer: pass it only once the user has agreed to that release. The `releasing-to-the-stores` skill has the accounts and keys they need.

- `lairport build android --cloud --submit` builds an AAB and uploads it to a destination: a saved store target, such as Google Play internal testing. `--submit="QA testers"` names one, or a track (`internal`, `alpha`, `beta`, `production`). Plain `--submit` uses `release.play_track`.
- `lairport submit android --build 9 --to "QA testers"` sends a cloud build already made, without downloading it.
- `--rollout 10%` starts a staged rollout, and `--notes` or `--notes-file` adds release notes, on both commands.
- `lairport destinations` lists the destinations with what was last sent. `lairport destinations create "QA testers" --track alpha` and `lairport destinations delete <name>` change them. Ask before deleting, which needs `--force` without a terminal.
- Every destination uses the app's one Play service account and the upload key in Lairport Cloud. `lairport credentials android setup` makes the account's key with the gcloud CLI, waits for the user to invite it in Play Console, and sends it. `lairport credentials android push` sends keys this machine already has.
- Once the app exists in Play Console, its first bundle can go up this way too.
- `lairport promote 42 --to production` releases a version code the cloud sent on another destination, without building again.
- `lairport rollout production 50%` moves a staged rollout, as do `--halt`, `--resume`, and `--complete`.
