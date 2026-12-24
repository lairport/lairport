# Upgrading Lairport

## Introduction

Lairport has several parts that work together: the `lairport` CLI on your machine, the `lairport-laravel` crate in your server, which your code imports as `lairport`, the `@lairport/core` package in your pages, and the plugin crates in your native app. The `upgrade` command moves your app's parts to the version of your CLI, from any release since 0.5, so the steps are the same for every version.

A few releases also need a change that only you can make. [Changes You Make Yourself](#changes-you-make-yourself) lists them, and the [changelog](/changelog/) describes everything else that is new.

## Upgrading Your App

Commit your work first, so you can read what the upgrade changes. Then install the newest CLI:

```sh
cargo install lairport --locked --force
```

Next, use the `--dry-run` option to see each file the upgrade would change and each command it would run, without doing any of them:

```sh
lairport upgrade --dry-run
```

When you're happy with the plan, run the upgrade:

```sh
lairport upgrade
```

Read the changes before you commit them:

```sh
git diff
```

Finally, check your app and your toolchains, and build one platform to confirm that the new version compiles:

```sh
lairport doctor
lairport build android
```

Commit everything the upgrade changed, including `Cargo.lock` and your package manager's lock file. The new version reaches your server and your pages when you deploy, and the native app when you release a new build. [Updating Installed Apps](/updating-installed-apps/) explains what an app that people already have can use.

### What the Upgrade Changes

The `upgrade` command raises `lairport-laravel` in your `Cargo.toml` files and `@lairport/core` in `package.json`. It does the work of `lairport sync`, which writes the native files again and raises the plugin crates in `apps/native/Cargo.toml`. It then runs `cargo update` for each crate that `Cargo.lock` still holds at an older version, and your package manager's install.

It also changes the GitHub workflows that install Lairport from crates.io, so they install the version your app uses, as [In CI](#in-ci) describes.

If you would rather install the npm packages yourself, you may provide the `--no-install` option. The command still updates `package.json` and `Cargo.lock`:

```sh
lairport upgrade --no-install
```

When a command fails, such as without a network, fix the error it shows and run `lairport upgrade` again. It goes on with what is left. If your app is already up to date, it changes nothing and tells you so.

### Versions That Stay

The command never lowers a version, and it leaves the versions you chose on purpose:

- A `path`, `git` or `file:` dependency stays as it is.
- An exact older version of `lairport-laravel`, such as `=0.13.1`, or of `@lairport/core`, such as `0.13.1` without a `^`, stays too. The command names each one in a warning, with the version to write when you want to upgrade it.

An exact version doesn't hold back a plugin crate. The native files that `sync` writes need a certain version of each plugin, so `sync` raises an older one even when it has an `=`. To keep a plugin at a version of your own, point it at a `path` or `git` source.

### Apps With a Paid Plugin

When a [paid plugin](/native-plugins/#premium-plugins) is on, the upgrade to 0.14 also moves `apps/native` to its own Cargo workspace, so your server builds without the registry that the paid plugins come from. Commit `Cargo.toml`, both `Cargo.lock` files, and `apps/native/.cargo/config.toml` together.

Then remove `CARGO_REGISTRIES_LAIRPORT_TOKEN` and `CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER` from your server's build. Some apps stay in one workspace and still need both variables. `upgrade` tells you when yours does, and [Keep the Server's Build Independent](/native-plugins/#keep-the-servers-build-independent) lists the reasons.

### Upgrading by Hand

If you can't use `lairport upgrade`, you may change the versions yourself. Set the new version of `lairport-laravel` in your `Cargo.toml` first. In a virtual workspace, the line is in `[workspace.dependencies]`:

```toml title="Cargo.toml"
lairport = { package = "lairport-laravel", version = "0.14" }
```

Then update the lock file, the JavaScript package, and the native files:

```sh
cargo update -p lairport-laravel
npm install @lairport/core@^0.14.0
lairport sync
```

With pnpm, Yarn, or Bun, use `pnpm add`, `yarn add`, or `bun add` in place of `npm install`. If a GitHub workflow installs a set version of Lairport, change it there too.

Don't skip the edit in `Cargo.toml`. On its own, `cargo update` stays inside the minor version you ask for, so an app that asks for `0.13` never gets `0.14`.

## Changes You Make Yourself

This table lists what `lairport upgrade` leaves to you. Read each row after the version you come from:

| Release | What you do by hand |
| --- | --- |
| 0.14 | Run `rustup update`, because `lairport-laravel` needs Rust 1.99. Before your next native build, [move your own changes out of `apps/native/gen`](#the-xcode-and-gradle-projects). Ask everyone on your team to [install 0.14](#keeping-your-team-on-one-version). The [changelog](/changelog/) lists changes that depend on the features you use. |
| 0.13 | Nothing. |
| 0.12 | Nothing. |
| 0.11 | If your server sends push notifications and turns off the default features of `lairport-laravel`, add `features = ["push"]` to the dependency. The `preview` profile is now `staging`: point your staging server at the `lairport/staging` branch, and add the app ID `<app.id>.staging` wherever you registered the old one, such as in Firebase. |
| 0.10 | Nothing. |
| 0.9 | Rename the `mobile` names in your own code, which this release removed. [Renaming the Mobile Names](#renaming-the-mobile-names) lists them. |
| 0.8 | Nothing, unless your own Rust builds a `lairport_config::Config`. Add its new `cloud` field there. |
| 0.7 | Read your `[[rules]]`. A page now takes each key from the last matching rule that sets it, so a later rule no longer resets the keys it leaves out. Where you relied on that, set the key again, such as `header = true`. |
| 0.6 | Nothing. The library moved from the `lairport` crate to `lairport-laravel`, and `upgrade` changes the dependency. Your code still says `use lairport::…`. |
| 0.5 | Nothing more than the names in the row for 0.9. |

An app made with `laravel-mobile-cli` 0.1, from before Lairport had its name, can't be moved, and `upgrade` stops with `upgrade::too_old`. Run `lairport init` in a new branch and copy your settings.

## Renaming the Mobile Names

Lairport 0.5 renamed the parts of your app that said `mobile`, because the app covers phones and desktops alike, and Lairport 0.9 removed the old names. Until an app from before 0.5 uses the new ones, every command except `upgrade` stops, and the server refuses to boot with only a `mobile.toml` file.

The `upgrade` command moves `mobile.toml` to `lairport.toml`, `apps/mobile` to `apps/native`, and `resources/mobile` to `resources/native`. It updates the workspace members in `Cargo.toml`, the `MobileServiceProvider` in `src/app.rs`, your Vite config, and `.gitignore` to match.

It also deletes the generated projects in `apps/mobile/gen`, which the next `dev` or `build` makes again. If you committed files in that folder, it stops with `upgrade::tracked_gen` before it changes anything. Move your changes into a Tauri plugin, run `git rm -r --cached apps/mobile/gen`, and run the upgrade again.

The names in your own code are yours to change. `upgrade` lists each one it finds with its file, its line, and its new name, and exits with 1 until none is left:

- **The Inertia prop.** In `src/http/middleware/handle_inertia_requests.rs`, share `native => lairport::Native::from(request)` in place of `mobile => lairport::Mobile::from(request)`. Then read `props.native` in your pages instead of `props.mobile`.
- **The JavaScript.** Import `native` from `@lairport/core` and call `native.haptics`, `native.share`, and the other methods in place of `mobile`. Replace `useMobile()` with `useNative()`, and `MobileProp` with `NativeProp`.
- **The server helpers.** Replace `is_mobile_app()` with `is_native_app()`, `mobile_platform()` with `native_platform()`, and `mobile_app_version()` with `native_app_version()`. Replace `lairport::mobile` with `lairport::native` in your routes. Replace `Mobile` with `Native`, `MobileRequest` with `NativeRequest`, and `lairport_config::MobileConfig` with `lairport_config::Config`.
- **Your scripts.** Replace `mobile:dev`, `mobile:build`, and the other `mobile:*` commands with `lairport:dev`, `lairport:build`, and so on. `upgrade` doesn't look for these.

An app upgraded this way keeps its Tauri package name, `mobile`. Where these docs run `cargo check -p native`, run `cargo check -p mobile`.

The `native.isMobile()` method is not an old name. It returns `true` on an iPhone or Android device, and `false` in the desktop app and in a browser.

## Laravel Rust Versions

Lairport works with Laravel Rust 0.2, 0.3, 0.4 and 0.5, and new apps from `laravel new --rust` use 0.5. An app on 0.1 needs a newer one first, so `init` and `upgrade` stop there. Set `laravel-rust = "0.5"` in `Cargo.toml`, run `cargo update -p laravel-rust`, and follow [Laravel Rust's upgrade guide](https://docs.rs/crate/laravel-rust/latest/source/docs/upgrade.md) for its code changes.

When your app uses a Laravel Rust that is newer than the ones your Lairport was tested with, `init` and `doctor` warn you. That guide belongs to Laravel Rust. Lairport is not affiliated with, endorsed by, or sponsored by Laravel.

## Keeping Your Team on One Version

`sync` writes the version of the CLI that made your native files to `apps/native/.lairport-version`. The `dev` and `build` commands do too, because they run `sync`. Commit this file, so that everyone who works on the app uses the same version.

When an older CLI would write over the files of a newer one, it stops with `project::older_cli` before it changes anything, and names the version to install:

```text
■ project::older_cli

  × this app's native files come from Lairport 0.14.0, and this is 0.13.1
  help: run `cargo install lairport --version 0.14.0 --locked`
```

A newer CLI goes on, and reminds you to run `lairport upgrade` for the packages. Another patch release that would change none of the files leaves the record alone.

Lairport 0.13 and older don't read this file, so it protects your team only once everyone has 0.14.

### In CI

The workflow that `init` writes installs the version in the file, so your native files and your CI never disagree. `upgrade` gives the same line to other workflows that install Lairport:

```sh
cargo install lairport --version "$(cat apps/native/.lairport-version)" --locked
```

Where a workflow can't read the file, such as when your app is in a folder of a larger repository, `upgrade` writes the version number instead.

To check a project without changing it, run `sync` with the `--check` option:

```sh
lairport sync --check
```

It fails when a generated file is out of date, and when any profile in `lairport.toml` has a mistake. It also fails when `lairport-laravel`, `@lairport/core`, a plugin crate, or the CLI in a workflow is from another minor version than your CLI needs, and names the command that fixes it.

### On Your Server

Your server reads `lairport.toml` with the `lairport-laravel` crate, which may be older than the CLI that you wrote a new key for. The server ignores a key it doesn't know and logs a warning that names it, so a new key never stops your site. Version 0.13 and older refuse to boot instead, so deploy 0.14 before you use a key that is new in it. `lairport doctor` names the difference between the two versions under `Lairport versions`.

## What Sync Rewrites

`sync` rewrites the files it generates, so never edit them by hand. In `apps/native`, these are:

- `tauri.conf.json`, and `tauri.ios.conf.json`, `tauri.macos.conf.json`, `tauri.windows.conf.json`, and `tauri.linux.conf.json` beside it.
- `permissions/app-commands.toml`, and in `capabilities`, `mobile.json`, `desktop.json`, and any file for a single system, such as `macos.json`.
- `Info.ios.plist`, `Info.plist`, `Entitlements.plist`, and `PrivacyInfo.xcprivacy`.
- `build.rs`, `src/plugins.rs`, `ios/LairportPlugin.swift`, and `ios/LairportScreens.swift`.
- `path-configuration.json`, `lairport.schema.json`, `icons/icon.png`, and `offline.html`.
- `.lairport-version`, and `.gitattributes`, which has GitHub collapse the generated files in a pull request.

The `offline.html` file comes from your own page when you have one at `resources/native/offline.html`. A `.gitattributes` file that you wrote yourself stays as it is.

`sync` also rewrites the agent skills that Lairport installs in `.agents/skills` and `.claude/skills`: `building-native-apps` and `releasing-to-the-stores`. Put your team's own rules in a skill of its own, where they stay.

When a merge leaves conflicts in generated files, don't resolve them line by line. Resolve `lairport.toml` first, take either side of the generated files, run `lairport sync`, and commit the result.

### Plugin Crates

`sync` edits a few files that are yours, and keeps the rest of each one as it was. The main one is `apps/native/Cargo.toml`. There, `sync` adds the crate of a plugin you turn on, raises an older one to the version it needs, and removes the crate of a plugin you turn off. It prints each version it raises and each crate it removes.

A plugin crate that you added yourself stays. If your own Rust uses a crate that `sync` added, add the crate back after you turn its plugin off, and `sync` then treats it as yours.

`sync` also adds `apps/native` to the ignore lists of your Vite config, and a list of private files that Vite's development server must not serve.

### Files That Stay Yours

`sync` never overwrites your `lairport.toml`, the `src/lib.rs` and `src/main.rs` files in `apps/native`, your files in `resources/native`, `crates/shared`, your Laravel code, or your `.env` file.

## The Xcode and Gradle Projects

The projects in `apps/native/gen` are generated and not committed. `dev` and `build` make a project again when it no longer fits your app: after an upgrade of the Tauri CLI, a change of `app.id`, or, for Xcode, a change of `ios.minimum_version`. The first `dev` or `build` with Lairport 0.14 also makes both projects again, once.

Changes you made by hand in `gen/android` are lost then, so first move any file of your own out of that folder, such as an upload key. The old Xcode project isn't deleted. It moves to `target/lairport/replaced/apple`, where you can still look up what you changed.

Keep your own settings where they last instead. Entitlements go under `[ios.entitlements]` in `lairport.toml`, and `Info.plist` keys under `[ios.info_plist]`. Entries for the Android manifest and for Gradle go in `manifest.xml` and `build.gradle.kts` in `resources/native/android`.

To make both projects again yourself, stop `lairport dev`, then run `sync` with the `--fresh` option:

```sh
lairport sync --fresh
```

The next `dev` or `build` creates them.

### A New Xcode or Android SDK

Apple and Google each raise the SDK that they accept uploads from about once a year. Follow these steps before a release of your own needs them:

1. Install the new Xcode, or the new Android SDK platform from Android Studio's SDK Manager.
2. Run `rustup update`, and [upgrade Lairport](#upgrading-your-app).
3. For Android, set `target_sdk` under `[android]` to the API level that [Google Play asks for](/app-store-readiness/#google-play).
4. Run `lairport sync --fresh`.
5. Run `lairport doctor --release`, which checks what the stores ask for.
6. Build the app, and try it on a phone with the new system version before you release it.

## Next Steps

To review what your app's configuration controls, read the [configuration reference](/configuration/). To see how `sync` fits into daily work, read [Directory Structure](/structure/). The [status](/status/) page lists the latest release of each package, and the stage of each feature in it.
