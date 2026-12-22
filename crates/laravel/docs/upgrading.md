# Upgrading Lairport

## Introduction

Lairport has three parts that you upgrade together: the `lairport` CLI on your machine, the `lairport-laravel` crate in your app's `Cargo.toml`, which your code imports as `lairport`, and the `@lairport/core` package in your app's `package.json`. Keep them on matching releases, then run `lairport sync` to regenerate the native files for the new version.

Lairport has no migration command. Instead, the [changelog](/changelog/) lists what changed in each release, and this guide tells you which changes need action.

## Upgrading to Lairport 0.6

Lairport 0.6 changes which crates you install. The `lairport` crate is now the command-line tool, so `cargo install lairport` installs it, and `lairport-cli` still installs the same command. The library your app depends on moves to `lairport-laravel`. Your code still says `use lairport::…`, so only your `Cargo.toml` changes. The `mobile` names from 0.5 keep working, with a warning, until a later release removes them.

The `upgrade` command updates the dependency for you. Run it with the `--dry-run` option first, as in the section on 0.5 below:

```sh
lairport upgrade --dry-run
lairport upgrade
```

The command replaces an older `lairport` dependency, such as `lairport = "0.3"`, with one line that names the package it comes from. It makes that change in your root `Cargo.toml`, in `[workspace.dependencies]`, and in your server crate:

```toml title="Cargo.toml"
lairport = { package = "lairport-laravel", version = "0.6" }
```

It also moves `@lairport/core` in your `package.json` to `^0.6.0`. Then run `cargo update -p lairport-laravel`. Until you run `upgrade`, every command and `doctor` warn about the old dependency.

To make the change by hand, replace the `lairport` line with that line. In a virtual workspace, put the line in `[workspace.dependencies]`, and leave `lairport = { workspace = true }` in your server crate.

## Upgrading to Lairport 0.5

Lairport 0.5 renames the parts of your app that say `mobile`, because the app now covers phones and desktops alike. The new names are `lairport.toml`, `apps/native`, `resources/native`, `native` in your Inertia props and JavaScript, and `lairport:*` for the Artisan commands. Since Lairport 0.9, the old names no longer work: every command except `upgrade` stops until your app uses the new ones, and your server refuses to boot with only a `mobile.toml` file. The `upgrade` command below renames them for you.

The quickest path is the `upgrade` command. Run it with the `--dry-run` option first, which shows each change without making it:

```sh
lairport upgrade --dry-run
lairport upgrade
```

The command moves `mobile.toml` to `lairport.toml`, `apps/mobile` to `apps/native`, and `resources/mobile` to `resources/native`. It updates `[workspace] members` and the `lairport` dependency in `Cargo.toml`, as the 0.6 section describes, the `MobileServiceProvider` in `src/app.rs`, the `@lairport/core` version in `package.json`, and the Vite config and `.gitignore`. It also deletes `apps/native/gen`, which the next `dev` or `build` recreates. Then run `lairport sync` to regenerate the native files.

Some changes are yours to make, because they're in your own code. Rename these in your pages and server:

- The Inertia prop. In `src/http/middleware/handle_inertia_requests.rs`, share `native => lairport::Native::from(request)` in place of `mobile => lairport::Mobile::from(request)`. Then read `props.native` in your pages instead of `props.mobile`.
- The JavaScript. Import `native` from `@lairport/core` and call `native.haptics`, `native.share`, and the other methods in place of `mobile`. Replace `useMobile()` with `useNative()`, and `MobileProp` with `NativeProp`.
- The server helpers. Replace `is_mobile_app()` with `is_native_app()`, `lairport::mobile` with `lairport::native` in your routes, and `Mobile` with `Native` in your code.
- Your scripts. Replace `mobile:dev`, `mobile:build`, and the other `mobile:*` commands in your own scripts with `lairport:dev`, `lairport:build`, and so on.

An app upgraded this way keeps its Tauri package name, `mobile`, so `cargo check -p mobile` still works for it. New apps use `native`, so they run `cargo check -p native`.

The new `native.isMobile()` method returns `true` on an iPhone or Android device, and `false` on the desktop app and in a browser. Use it where a layout should differ between phones and desktops, and `native.isNative()` where it should differ between the app and a browser.

## Upgrading the CLI

To upgrade the `lairport` command, install the latest `lairport` crate again with `--force`, so Cargo replaces the copy it already has:

```sh
cargo install lairport --force
```

Check the version with the `--version` option:

```sh
lairport --version
```

## Upgrading the Crate in Your App

The `init` command added the `lairport-laravel` crate to your app's `Cargo.toml`, and your code imports it as `lairport`. It brings in the configuration code the server needs, so you don't add `lairport-config` yourself. To move to the newest release that matches your requirement, update the crate in your lockfile:

```sh
cargo update -p lairport-laravel
```

The crate works with Laravel Rust 0.2, 0.3, 0.4 and 0.5, and new apps from `laravel new --rust` use 0.5. If your app still uses 0.1, `init` and `doctor` tell you so. To upgrade, set `laravel-rust = "0.5"` in `Cargo.toml`, run `cargo update -p laravel-rust`, and follow [Laravel Rust's upgrade guide](https://docs.rs/crate/laravel-rust/latest/source/docs/upgrade.md) for its code changes.

When Laravel Rust releases a version newer than your Lairport knows, `init` stops and `doctor` warns you, rather than letting your server fail to compile. Update Lairport with `cargo install lairport` and `cargo update -p lairport-laravel` once a release supports it, or stay on the version you have until then. That guide belongs to Laravel Rust. Lairport is not affiliated with, endorsed by, or sponsored by Laravel.

## Upgrading the JavaScript Adapter

The `@lairport/core` package is the JavaScript adapter your pages import. Upgrade it with the package manager your project uses, such as npm:

```sh
npm install @lairport/core@latest
```

With pnpm, Yarn, or Bun, run `pnpm add @lairport/core@latest`, `yarn add @lairport/core@latest`, or `bun add @lairport/core@latest` instead.

## Regenerating the Native Files

After you upgrade the CLI, run `sync` to regenerate the native files in `apps/native` from your `lairport.toml`:

```sh
lairport sync
```

The `dev` and `build` commands run `sync` for you, but running it yourself shows which files changed, so you can review them before you commit.

`sync` rewrites the files it generates, which you should never edit by hand. These include `tauri.conf.json`, `capabilities/mobile.json`, `capabilities/desktop.json`, `Info.ios.plist`, `Info.plist`, `Entitlements.plist`, `path-configuration.json`, `lairport.schema.json`, `src/plugins.rs`, `permissions/app-commands.toml`, `build.rs`, `ios/LairportPlugin.swift`, `icons/icon.png`, and `offline.html`. The `build.rs` file is among them, so put your own Tauri setup in a plugin, not there.

The one exception is `offline.html`. If you have your own page at `resources/native/offline.html`, `sync` copies your page instead of generating one.

`sync` also edits some files it doesn't generate, and it keeps your changes to them. It adds the plugin crates to `apps/native/Cargo.toml`, and leaves the rest of the file as it was. It adds `apps/native` to your Vite config's ignore lists. When a paid plugin is enabled, it adds the Lairport registry to `.cargo/config.toml`. It patches the Android project under `apps/native/gen` too, although `dev` and `build` regenerate that project when it was made by a different Tauri CLI.

You own the rest. Your `lairport.toml`, the `src/lib.rs` and `src/main.rs` files in `apps/native`, your icon and other files in `resources/native`, `crates/shared`, your Laravel code, and your `.env` file are never overwritten by `sync`.

To check a project in CI without changing it, run `sync` with the `--check` option. It fails when a generated file is out of date:

```sh
lairport sync --check
```

## Checking the Upgrade

After you upgrade and sync, run `doctor` to check your toolchains, and `config check` to check `lairport.toml` against the new schema:

```sh
lairport doctor
lairport config check
```

Then build the app for one platform to confirm the new version compiles.

## Reading the Changelog

Some releases need more than an upgrade and a sync. Read the [changelog](/changelog/) entries after the version you had. Two recent changes need action, and one needs a note:

- Lairport works with Laravel Rust 0.2, 0.3, 0.4 and 0.5, as described above.
- An app that adds `[header]` or `[[menu]]` needs `lairport` 0.2.1 on the server. Version 0.2.0 rejects those tables.
- An app built before the native header reported its chrome has no `chrome` field on its `native` prop. `useNativeChrome()` treats such an app as having a tab bar and no native header.

The [status](/status/) page lists the latest release of each package, and the stage of each feature in it.

## Next Steps

To review what the app's configuration controls, read the [configuration reference](/configuration/). To see how `sync` fits into daily work, read [Directory Structure](/structure/).
