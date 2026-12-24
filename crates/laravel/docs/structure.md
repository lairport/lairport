# Directory Structure

## Introduction

The `lairport init` command never moves your Laravel Rust files. Instead, it adds your mobile app beside them, in the places a Laravel developer would expect to find it:

```text
my-app/
├── Cargo.toml          # your app, plus the [workspace] init adds
├── lairport.toml         # your mobile configuration
├── src/                # your Laravel Rust server
├── resources/js/       # your Inertia frontend, unchanged
├── vite.config.ts      # yours, with two small edits by sync
├── resources/native/icon.png
├── apps/native/        # the Tauri v2 shell
│   ├── Cargo.toml      # yours, with the plugin crates sync adds
│   ├── src/lib.rs      # yours: add your own Tauri commands here
│   ├── src/main.rs     # yours: starts the desktop app
│   ├── src/plugins.rs, build.rs                         # generated
│   ├── permissions/app-commands.toml                    # generated, lets your pages call your commands
│   ├── capabilities/   # generated: mobile.json and desktop.json
│   ├── tauri.conf.json, tauri.{ios,macos,windows,linux}.conf.json   # generated
│   ├── Info.ios.plist, Info.plist, Entitlements.plist   # generated
│   ├── PrivacyInfo.xcprivacy                            # generated, Apple's privacy manifest
│   ├── ios/LairportPlugin.swift, ios/LairportScreens.swift   # generated
│   ├── path-configuration.json, lairport.schema.json    # generated
│   ├── offline.html    # generated, or a copy of your own page
│   ├── icons/          # generated from resources/native/icon.png
│   ├── .lairport-version   # generated, the Lairport version that wrote these files
│   ├── .gitattributes  # generated, has GitHub collapse the generated files
│   ├── .gitignore
│   └── gen/            # Xcode and Gradle projects, generated and gitignored
├── crates/shared/      # Rust your server and app share
├── .github/workflows/lairport.yml           # checks the app on each pull request
├── .github/workflows/lairport-android.yml   # builds the Android app
├── .agents/skills/     # building-native-apps and releasing-to-the-stores
└── .claude/skills/     # the same two, for Claude Code
```

Commit all of it, except `gen` and the icon sizes, which `.gitignore` leaves out. Your app has more files here once you use the features that need them. [Native screens](/native-screens/) live in `apps/native/ios/Screens` and `apps/native/android/screens`, and a plugin for one desktop system adds a file such as `capabilities/macos.json`.

## Your Server

Your server stays at the root of your project, exactly where `laravel new` created it. The `init` command adds a `[workspace]` table to your `Cargo.toml` file with `apps/native` and `crates/shared` as members, and leaves `shared` undeclared until a crate uses it. It also makes three small edits in `src`: `src/app.rs` registers the service provider and trusts this computer's proxies while you develop, and `src/http/middleware/handle_inertia_requests.rs` shares the `native` prop. [Adding Lairport to an Existing App](/one-repository/#adding-lairport-to-an-existing-app) shows them. Your comments and formatting are preserved, and `cargo run` and `laravel dev` work just as they did before.

Your app talks to your server using ordinary Inertia requests, so there's no separate mobile API to write.

## The `apps/native` Directory

The `apps/native` directory contains the Tauri v2 shell. It loads your Inertia pages in the phone's own WebView and registers your native plugins.

Most of the files in this directory are generated from your `lairport.toml` file, so you should change `lairport.toml` rather than editing them. After you do, run the `sync` command to regenerate them:

```sh
lairport sync
```

`sync` also makes two edits to your app's Vite config, `vite.config.ts` or its `.mts`, `.js` or `.mjs` variant. First, it adds `'**/apps/native/**'` to the `server.watch.ignored` list, and to Vite+'s `fmt` and `lint` `ignorePatterns`. Vite then doesn't watch the files that Tauri and Gradle write there, and the formatter and linter leave the generated files alone. A list that your config doesn't have, or that already mentions `apps/native`, stays as it is.

Second, it adds a `server.fs.deny` list. While `lairport dev` runs, Vite serves your project's files to your network, and this list keeps your Rust code, `lairport.toml`, databases, logs, and signing keys out of it. `sync` adds the list only when `server` has no `fs` options. When you write a `deny` list of your own, it replaces Vite's defaults, so repeat Vite's entries in it, such as `.env`. The `doctor` command warns you under `Vite file access` when your list leaves out Rust files, and shows the whole list to copy.

`sync` also reads the commands in your app's `tauri::generate_handler![...]` calls and writes them to `permissions/app-commands.toml`, so your server's pages may call them. Run it after you add a command.

Of course, the `dev` and `build` commands sync for you, so you'll rarely need to run it yourself. In CI, use the `--check` option, which changes nothing:

```sh
lairport sync --check
```

It fails when a generated file is out of date or your Vite config lacks these edits, and when any profile in `lairport.toml` has a mistake. It also fails when `lairport-laravel`, `@lairport/core`, a plugin crate, or the CLI in a workflow is from another minor version than your CLI needs, and names the command that fixes it.

The `.lairport-version` file holds the version of the CLI that wrote these files, so an older CLI stops before it writes over them. [Keeping Your Team on One Version](/upgrading/#keeping-your-team-on-one-version) explains it, and [What Sync Rewrites](/upgrading/#what-sync-rewrites) says what to do when a merge leaves conflicts in the generated files.

The files that are yours to edit are `src/lib.rs`, `src/main.rs`, `.gitignore`, and `Cargo.toml`, where `sync` only adds, raises, and removes plugin crates. `sync` generates `build.rs`, so it overwrites any change you make to it. The Xcode and Gradle projects in `gen/` are regenerated whenever they're needed and aren't committed to source control. When you need custom Swift or Kotlin, put it in [a plugin of your own](/custom-plugins/), such as `plugins/hello` at the root of your project.

### With a Paid Plugin

When you turn on your first [paid plugin](/native-plugins/#premium-plugins), `sync` gives `apps/native` its own Cargo workspace, so your server builds without the registry that the plugin comes from. That adds two files for you to commit:

```text
apps/native/
├── Cargo.lock           # the native app's own lock file
└── .cargo/config.toml   # the lairport registry, and the target folder at the root
```

It also moves `apps/native` from `members` to `exclude` in your root `Cargo.toml` file. [Keep the Server's Build Independent](/native-plugins/#keep-the-servers-build-independent) explains the split, and lists the apps that stay in one workspace.

## The `crates/shared` Directory

The `crates/shared` directory holds Rust that both your server and your app compile, such as domain types, validation rules, and encryption helpers. Your server opts in with one line in its `Cargo.toml`, which the [shared Rust](/shared-rust/) documentation explains. If your project has a `crates/shared` crate before you run `init`, it stays as it is.

## The GitHub Workflows

An application from `laravel new --rust` has a `.github/workflows` folder. When your project has one, `init` adds two workflows to it. It never replaces a file with the same name, and without the folder it adds neither. Both are yours to change afterwards.

The first, `lairport.yml`, runs on every pull request and on each push to `main` or `master`. When a native file has changed, it checks three things:

- The generated files match your `lairport.toml` file, with `lairport sync --check`.
- The tests in `crates/shared` pass.
- The Rust in `apps/native` compiles for the desktop.

On a pull request, it also runs `lairport diff`, which warns you about a change that needs a store release. The warning never fails the check. This workflow needs no phone toolchain, so it doesn't compile Rust for phones, Kotlin, or Swift.

The second, `lairport-android.yml`, does compile the phone app. It builds a debug APK when a native file changes, and once a week, so you find out before a release when something no longer compiles. You may also start it from the Actions tab. Don't make it a required check, because a pull request that touches no native file never starts it. To build the iOS app for the simulator too, uncomment the four `iOS` lines in the file. That job runs on a Mac, and in a private repository a macOS minute costs about ten times a Linux minute.

Neither workflow opens your app or signs a store build, so try your main screens on a phone before each release.

Both give GitHub's own token read access to your code and nothing more. They install the CLI version from `apps/native/.lairport-version`, so CI and your team use the same one. An app with a paid plugin also needs the `LAIRPORT_CLOUD_TOKEN` secret, with a token that can only download paid plugins. Without it, such as on a pull request from a fork, the workflows skip the steps that need it and say so. [In CI](/native-plugins/#in-ci) shows how to make the token.

## The Agent Skills

The `init` command also adds two skills to `.agents/skills` and `.claude/skills`, `building-native-apps` and `releasing-to-the-stores`, and lists them in your `AGENTS.md` file. This way, coding agents working on your application follow the same conventions you'll find in this documentation.

When you run `init` in a terminal, it asks whether to have your coding agent review the app and suggest mobile features. If you say yes, it prints this prompt to paste into your agent: "Review this app for native features with the building-native-apps skill".

## Next Steps

To change what `sync` generates, read the [configuration reference](/configuration/). To see how a team works on the web and the app together, read [Working in One Repository](/one-repository/).
