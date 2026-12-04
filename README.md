# laravel-rust-mobile

Ship native iOS, Android, and desktop apps from your Laravel Rust + Inertia app: one Cargo workspace, one `mobile.toml`, one CLI. The app is a Tauri v2 shell that loads your Inertia pages, so you keep your frontend and need no separate mobile API.

> Status: v0.1 in progress. `init`, `doctor`, `dev`, `build`, `sync`, and `config` work today.

## Quick start

```shell
cargo install laravel-mobile-cli     # installs `laravel-mobile`
cd my-laravel-rust-app               # an app from `laravel new my-app --rust`
laravel-mobile init                  # writes mobile.toml, apps/mobile, crates/shared; installs the npm packages
laravel-mobile doctor                # checks Rust targets, Tauri CLI, Xcode, Android SDK
laravel-mobile dev                   # serves the app on your LAN and prints a QR code
laravel-mobile dev ios               # or runs it in the iOS simulator
laravel-mobile dev desktop           # or opens the desktop app on this computer
```

## Commands

| Command | Does |
| --- | --- |
| `laravel-mobile init` | Adds `mobile.toml`, the Tauri shell in `apps/mobile`, and `crates/shared`, joins them to the Cargo workspace, and adds `@laravel-rust-mobile/core` (device APIs for your pages) and the Tauri CLI (`@tauri-apps/cli`) to `package.json` and installs them, so there is no `cargo install tauri-cli` step. `--yes`, `--name`, `--id`, `--url`, `--no-install`, `--dry-run`, `--force`. |
| `laravel-mobile doctor` | Checks the project and the iOS, Android, and desktop toolchains. Each failure prints its fix; `--fix` runs them, `--json` prints results. `--release` also checks what a store release needs: a production `server.url`, the upload key, `targetSdk` 36, the Apple team, and the store credentials `submit` uses. |
| `laravel-mobile dev [ios\|android\|desktop]` | Runs the server, queue worker, Vite, and a local Reverb on your LAN address, then the Tauri dev loop or a QR code. `dev desktop` serves on 127.0.0.1 and opens the desktop app on this computer. `--host`, `--port`, `--device`, `--no-server`, `--dry-run`. |
| `laravel-mobile build ios\|android\|desktop` | Creates the Xcode or Gradle project if missing, generates every icon size, applies `mobile.toml`, and runs `tauri <platform> build` with the project's `@tauri-apps/cli`. `build desktop` writes this computer's installers: `.dmg` and `.app` on macOS, `.msi` and `-setup.exe` on Windows, `.deb`, `.rpm`, `.AppImage`, and an Arch `PKGBUILD` on Linux. `--simulator`, `--debug`, `--apk`, `--aab`, `--release`, `--build-number`, `--dry-run`. |
| `laravel-mobile submit ios\|android` | Uploads the newest release build from this machine: the `.ipa` to App Store Connect with `xcrun altool` and an App Store Connect API key (`APPLE_API_KEY`, `APPLE_API_ISSUER`), or the `.aab` to a Google Play track through the Play Developer API with a service account key in `~/.laravel-mobile/google-play.json` (or `GOOGLE_APPLICATION_CREDENTIALS`). `--path`, `--track`, `--dry-run`. |
| `laravel-mobile sync` | Regenerates `apps/mobile` native files from `mobile.toml`. `--check` fails when they are stale, for CI. |
| `laravel-mobile credentials android create` | Creates the Android upload key in `~/.laravel-mobile/keystores`, outside the project, with a random password readable only by you. `build android --release` signs with it. `--dry-run`. |
| `laravel-mobile credentials ios check` | Signs in to App Store Connect with your API key (`APPLE_API_KEY`, `APPLE_API_ISSUER`, and the `.p8`) and checks that `app.id` is registered to `ios.team_id` and has an app record for TestFlight. Runs on any machine and changes nothing. |
| `laravel-mobile config check\|schema\|path-config` | Validates `mobile.toml`, prints its JSON Schema, or prints `path-configuration.json`. |

The full reference is generated into [`docs/reference/cli.md`](docs/reference/cli.md), and the `mobile.toml` JSON Schema into [`docs/reference/mobile.schema.json`](docs/reference/mobile.schema.json). Both are checked by the test suite; regenerate them with:

```shell
UPDATE_DOCS=1 cargo test -p laravel-mobile-cli
```

## The Laravel way

Every command, config key, message, and template here should feel like it shipped with Laravel. The standard is the [`writing-the-laravel-way`](.agents/skills/writing-the-laravel-way/SKILL.md) skill, which coding agents load before changing the CLI. `laravel-mobile init` also installs a `building-mobile-apps` skill into each app, so agents working on an app follow the same conventions.

## Repository layout

| Path | Crate | Purpose |
| --- | --- | --- |
| `crates/config` | `laravel-mobile-config` | `mobile.toml` types, validation with line-accurate errors, JSON Schema, and native file generators. |
| `crates/cli` | `laravel-mobile-cli` (binary `laravel-mobile`) | The CLI and the `apps/mobile` and `crates/shared` starter templates. |
| `packages/mobile` | `@laravel-rust-mobile/core` (npm) | Device APIs for Inertia pages: haptics, biometrics, share, notifications, and your own commands. No-ops in a browser. |
| `docs/reference` | | Generated CLI reference and schema for the docs site. |

## License

The framework, the CLI, and the JavaScript adapter in `packages/mobile` are source-available under the Lairport Source License, see [LICENSE](LICENSE). Each release becomes MIT two years after it is published. Paid plugins and the cloud service are offered under their own terms.

Lairport is not affiliated with, endorsed by, or sponsored by Laravel.
