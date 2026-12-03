# laravel-rust-mobile

Ship native iOS and Android apps from your Laravel Rust + Inertia app: one Cargo workspace, one `mobile.toml`, one CLI. The app is a Tauri v2 shell that loads your Inertia pages, so you keep your frontend and need no separate mobile API.

> Status: v0.1 in progress. `init`, `doctor`, `dev`, `sync`, and `config` work today; local `build` comes next.

## Quick start

```shell
cargo install --path crates/cli      # installs `laravel-mobile`
cd my-laravel-rust-app               # an app from `laravel new my-app --rust`
laravel-mobile init                  # writes mobile.toml, apps/mobile, crates/shared
laravel-mobile doctor                # checks Rust targets, Tauri CLI, Xcode, Android SDK
laravel-mobile dev                   # serves the app on your LAN and prints a QR code
laravel-mobile dev ios               # or runs it in the iOS simulator
```

## Commands

| Command | Does |
| --- | --- |
| `laravel-mobile init` | Adds `mobile.toml`, the Tauri shell in `apps/mobile`, and `crates/shared`, and joins them to the Cargo workspace. `--yes`, `--name`, `--id`, `--url`, `--dry-run`, `--force`. |
| `laravel-mobile doctor` | Checks the project and the iOS and Android toolchains. Each failure prints its fix; `--fix` runs them, `--json` prints results. |
| `laravel-mobile dev [ios\|android]` | Runs the server, queue worker, and Vite on your LAN address, then the Tauri dev loop or a QR code. `--host`, `--port`, `--device`, `--no-server`, `--dry-run`. |
| `laravel-mobile sync` | Regenerates `apps/mobile` native files from `mobile.toml`. `--check` fails when they are stale, for CI. |
| `laravel-mobile config check\|schema\|path-config` | Validates `mobile.toml`, prints its JSON Schema, or prints `path-configuration.json`. |

The full reference is generated into [`docs/reference/cli.md`](docs/reference/cli.md), and the `mobile.toml` JSON Schema into [`docs/reference/mobile.schema.json`](docs/reference/mobile.schema.json). Both are checked by the test suite; regenerate them with:

```shell
UPDATE_DOCS=1 cargo test -p laravel-mobile-cli
```

## Repository layout

| Path | Crate | Purpose |
| --- | --- | --- |
| `crates/config` | `laravel-mobile-config` | `mobile.toml` types, validation with line-accurate errors, JSON Schema, and native file generators. |
| `crates/cli` | `laravel-mobile-cli` (binary `laravel-mobile`) | The CLI and the `apps/mobile` and `crates/shared` starter templates. |
| `docs/reference` | | Generated CLI reference and schema for the docs site. |

## License

MIT
