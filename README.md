# Lairport

[![Listed on Artisan Crates](https://artisancrates.dev/badges/lairport-cli.svg)](https://artisancrates.dev/crates/lairport-cli)
[![Tests](https://github.com/lairport/lairport/actions/workflows/ci.yml/badge.svg)](https://github.com/lairport/lairport/actions/workflows/ci.yml)
[![Starter kits](https://github.com/lairport/lairport/actions/workflows/starter-kits.yml/badge.svg)](https://github.com/lairport/lairport/actions/workflows/starter-kits.yml)
[![Screenshots](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flairport%2Flairport%2Fvisual-checks%2Fbadge.json)](https://github.com/lairport/lairport/actions/workflows/starter-kits.yml)

Ship native apps from your Laravel Rust + Inertia app: one Cargo workspace, one `lairport.toml`, one CLI. The app is a Tauri v2 shell that loads your Inertia pages, so you keep your frontend and need no separate mobile API.

> Native apps for Android, iOS and desktop, from the code you already have. The [status page](https://docs.lairport.app/status/) lists the stage of each feature, and the [documentation](https://docs.lairport.app) covers the rest.

## Quick start

```shell
cargo install lairport --locked
cd my-laravel-rust-app   # an app from `laravel new my-app --rust`
lairport init            # writes lairport.toml, apps/native, crates/shared; installs the npm packages
lairport doctor          # checks Rust targets, Tauri CLI, Xcode, Android SDK
lairport doctor android  # or checks only what Android needs
lairport dev             # serves the app on your LAN and prints a QR code
lairport dev ios         # or runs it in the iOS simulator
lairport dev desktop     # or opens the desktop app on this computer
```

## Commands

| Command | Does |
| --- | --- |
| `lairport init` | Adds `lairport.toml`, the Tauri shell in `apps/native`, and `crates/shared`, joins them to the Cargo workspace, and adds `@lairport/core` (device APIs for your pages) and the Tauri CLI (`@tauri-apps/cli`) to `package.json` and installs them, so there is no `cargo install tauri-cli` step. `--yes`, `--name`, `--id`, `--url`, `--no-install`, `--dry-run`, `--force`. |
| `lairport doctor [ios\|android\|desktop]` | Checks the project and the iOS, Android, and desktop toolchains. `doctor android`, `doctor ios`, or `doctor desktop` checks one of them. A failed check prints its fix. `--fix` asks before it runs each one, and needs `--yes` where there is no terminal to ask in. `--json` prints the results. `--release` also checks what a store release needs: a production `server.url`, the signing keys, and the store credentials `submit` uses. `--profile` checks the app another build profile makes. |
| `lairport dev [ios\|android\|desktop]` | Runs the server, queue worker, Vite, and a local Reverb on your LAN address, then the Tauri dev loop or a QR code. `dev desktop` serves on 127.0.0.1 and opens the desktop app on this computer. `--host`, `--port`, `--device`, `--no-server`, `--dry-run`. |
| `lairport build ios\|android\|desktop` | Creates the Xcode or Gradle project if missing, generates every icon size, applies `lairport.toml`, and runs `tauri <platform> build` with the project's `@tauri-apps/cli`. `build desktop` writes this computer's installers: `.dmg` and `.app` on macOS, `.msi` and `-setup.exe` on Windows, `.deb`, `.rpm`, `.AppImage`, and an Arch `PKGBUILD` on Linux. `--cloud` builds Android, Linux, and Windows apps on Lairport Cloud instead. `--profile`, `--simulator`, `--debug`, `--apk`, `--aab`, `--release`, `--build-number`, `--dry-run`. |
| `lairport submit ios\|android` | Uploads the newest store build of a profile, `production` unless you pass `--profile`. `build --release` keeps each store build in `target/lairport/builds` with a record of its app ID, server, version, and commit, and `submit` shows that record first. It sends the `.ipa` to App Store Connect with `xcrun altool` and an App Store Connect API key (`APPLE_API_KEY`, `APPLE_API_ISSUER`), or the `.aab` to a Google Play track through the Play Developer API with a service account key in `~/.lairport/google-play.json` (or `GOOGLE_APPLICATION_CREDENTIALS`). A release to the production track asks first, or needs `--force`. `--path`, `--track`, `--rollout`, `--notes`, `--tag`, `--dry-run`. |
| `lairport sync` | Regenerates `apps/native` native files from `lairport.toml`. `--check` fails when they are stale, for CI. |
| `lairport upgrade` | Moves an app from an earlier release to this version: raises `lairport-laravel` and `@lairport/core`, regenerates the native files, and updates the packages. `--no-install`, `--dry-run`. |
| `lairport diff [commit]` | Says whether your changes need a store release, or reach installed apps when you deploy. Compares with the newest `app-v*` tag, or the commit you name. |
| `lairport builds` | Lists your app's cloud builds. `builds follow <number>` shows a build's log until it finishes, and `builds download <number>` downloads it again. Needs `lairport login`. |
| `lairport credentials android create` | Creates the Android upload key in `~/.lairport/keystores`, outside the project, with a random password readable only by you. `build android --release` signs with it. `--profile`, `--dry-run`. |
| `lairport credentials ios check` | Signs in to App Store Connect with your API key (`APPLE_API_KEY`, `APPLE_API_ISSUER`, and the `.p8`) and checks that `app.id` is registered to `ios.team_id` and has an app record for TestFlight. Runs on any machine and changes nothing. `--profile`. |
| `lairport config check\|schema\|path-config\|set` | Validates `lairport.toml`, prints its JSON Schema, prints `path-configuration.json`, or sets one key. |

The full reference is generated into [`docs/reference/cli.md`](docs/reference/cli.md), and the `lairport.toml` JSON Schema into [`docs/reference/lairport.schema.json`](docs/reference/lairport.schema.json). Both are checked by the test suite; regenerate them with:

```shell
UPDATE_DOCS=1 cargo test -p lairport
```

## Free plugins

These plugins live in [`plugins/`](plugins). Add one with `lairport install <key>`, or set its key to `true` under `[plugins]` in `lairport.toml`:

| Key | Adds |
| --- | --- |
| `browser` | Web pages in an in-app browser over the app, with `native.browser`. |
| `camera` | Photos, videos, and the photo library, with `native.camera` and `native.gallery`. |
| `device` | An install ID, the model, the battery, the flashlight, and the app's settings, with `native.device`. |
| `keyboard` | Keyboard events and the iOS accessory bar, with `native.keyboard`. |
| `media` | Audio that keeps playing in the background and on the lock screen, with `native.media`. |
| `microphone` | Recording with pause, resume, and a level meter, with `native.microphone`. |
| `review` | The store's review prompt, with `native.review`. |
| `share` | The system share sheet for text, links, and files, with `native.share`. |
| `transfer` | Downloads and uploads with progress, with `native.files`. |

The [plugin reference](docs/reference/plugins.md) lists these with the Tauri, community, and paid plugins, and gives each one's maintainer, stage, license, and platforms.

## The Laravel way

Every command, config key, message, and template here should feel like it shipped with Laravel. To add Lairport to an app through your coding agent, give it the [`adding-mobile-apps`](skills/adding-mobile-apps/SKILL.md) skill. `lairport init` then installs a `building-native-apps` skill into the app, so agents working on it follow the same conventions.

## Repository layout

| Path | Crate | Purpose |
| --- | --- | --- |
| `crates/config` | `lairport-config` | `lairport.toml` types, validation with line-accurate errors, JSON Schema, and native file generators. |
| `crates/cli` | `lairport` (the CLI) | The CLI and the `apps/native` and `crates/shared` starter templates. |
| `crates/cli-compat` | `lairport-cli` | A wrapper that installs the same `lairport` command. |
| `crates/laravel` | `lairport-laravel` | The Laravel Rust package your server uses: the `lairport:` commands, push notifications, and link files. |
| `packages/mobile` | `@lairport/core` (npm) | Device APIs for Inertia pages: haptics, biometrics, share, notifications, and your own commands. No-ops in a browser. |
| `plugins` | `lairport-<name>` | The free plugins. |
| `docs/reference` | | Generated CLI, plugin, and schema reference for the docs site. |

## License

The framework (`crates/laravel`), `crates/config`, the JavaScript adapter in `packages/mobile`, the skills in `skills/`, and the reference in `docs/reference/` are open source under the MIT license, see [LICENSE](LICENSE). The CLI (`crates/cli` and `crates/cli-compat`) is under the [Functional Source License, Version 1.1, MIT Future License](crates/cli/LICENSE) (FSL-1.1-MIT): you may use it and change it for any purpose except offering a competing product or service, and each release becomes MIT two years after it is published. Everything the CLI copies into your app, under `crates/cli/templates` (the starter kits, the `lairport.toml` stub, the agent skills, the workflow, and the native and shared stubs), is MIT, see [its LICENSE](crates/cli/templates/LICENSE). The free plugins in `plugins/` (browser, camera, device, keyboard, media, microphone, review, share, and transfer) are licensed under MIT or Apache-2.0, at your option, like Tauri's own plugins. Paid plugins and the cloud service are offered under their own terms. Releases before 0.9 remain under the Lairport Source License they were published with.

The MIT license covers the code, not the Lairport name or logo, which are not licensed for use by others.

Lairport is not affiliated with, endorsed by, or sponsored by Laravel.
