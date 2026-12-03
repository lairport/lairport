# Command-Line Help for `laravel-mobile`

This document contains the help content for the `laravel-mobile` command-line program.

**Command Overview:**

* [`laravel-mobile`↴](#laravel-mobile)
* [`laravel-mobile init`↴](#laravel-mobile-init)
* [`laravel-mobile doctor`↴](#laravel-mobile-doctor)
* [`laravel-mobile dev`↴](#laravel-mobile-dev)
* [`laravel-mobile sync`↴](#laravel-mobile-sync)
* [`laravel-mobile config`↴](#laravel-mobile-config)
* [`laravel-mobile config check`↴](#laravel-mobile-config-check)
* [`laravel-mobile config schema`↴](#laravel-mobile-config-schema)
* [`laravel-mobile config path-config`↴](#laravel-mobile-config-path-config)

## `laravel-mobile`

Build native iOS and Android apps from your Laravel Rust + Inertia app

**Usage:** `laravel-mobile [OPTIONS] <COMMAND>`

Examples:
  laravel-mobile init              Add a mobile app to this Laravel Rust project
  laravel-mobile doctor            Check the iOS and Android toolchains
  laravel-mobile dev               Serve the app to phones on your network
  laravel-mobile dev ios           Run the app in the iOS simulator
  laravel-mobile sync              Regenerate native files after editing mobile.toml

Documentation: https://ampcode.com/@meir/laravel-rust-mobile

###### **Subcommands:**

* `init` — Add a mobile app to a Laravel Rust project
* `doctor` — Check that this machine can build and run the app
* `dev` — Run the app on a phone, simulator, or emulator with live reload
* `sync` — Regenerate the native files in apps/mobile from mobile.toml
* `config` — Validate mobile.toml and print its schema or generated config

###### **Options:**

* `--cwd <DIR>` — Run as if started in this directory



## `laravel-mobile init`

Add a mobile app to a Laravel Rust project.

Writes mobile.toml, the Tauri v2 shell in apps/mobile, and the crates/shared crate, and adds both crates to the Cargo workspace. Prompts for the app's name, ID, and URL in a terminal; pass --yes to accept the defaults.

**Usage:** `laravel-mobile init [OPTIONS]`

###### **Options:**

* `--name <NAME>` — The app's name, shown under its icon
* `--id <ID>` — The bundle ID and Android application ID, such as com.acme.app
* `--url <URL>` — The production URL the app loads, such as https://acme.com
* `-y`, `--yes` — Accept the defaults instead of prompting
* `--force` — Overwrite mobile.toml, apps/mobile, and crates/shared if they exist
* `--dry-run` — Show the changes without writing anything



## `laravel-mobile doctor`

Check that this machine can build and run the app.

Checks mobile.toml, the workspace, Rust, the Tauri CLI, Node, and the iOS and Android toolchains. Every failed check prints the command that fixes it; --fix runs those commands.

**Usage:** `laravel-mobile doctor [OPTIONS]`

###### **Options:**

* `--platform <PLATFORM>` — Check only this platform's toolchain

  Possible values: `ios`, `android`

* `--fix` — Run the fix for every failed check that has one, then check again
* `-y`, `--yes` — With --fix, run fixes without asking
* `--json` — Print the results as JSON



## `laravel-mobile dev`

Run the app on a phone, simulator, or emulator with live reload.

Starts the Laravel Rust server, queue worker, and Vite on your LAN address so phones can reach them. With no platform, prints a URL and QR code to open on any phone on the same network. With ios or android, also builds and launches the native app, pointed at this machine.

**Usage:** `laravel-mobile dev [OPTIONS] [PLATFORM]`

###### **Arguments:**

* `<PLATFORM>` — Also build and launch the native app on this platform

  Possible values: `ios`, `android`


###### **Options:**

* `--device <DEVICE>` — The simulator, emulator, or device to launch, as listed by Xcode or adb
* `--host <HOST>` — The address phones use to reach this machine. Overrides dev.host
* `--port <PORT>` — The Laravel Rust server's port. Overrides dev.port and SERVER_PORT
* `--no-server` — Use a server that is already running instead of starting one
* `--dry-run` — Print the commands dev would run, then exit



## `laravel-mobile sync`

Regenerate the native files in apps/mobile from mobile.toml.

Writes tauri.conf.json, capabilities/mobile.json, Info.ios.plist, path-configuration.json, and src/plugins.rs, and the plugin crates in apps/mobile/Cargo.toml. Run it after editing mobile.toml; dev runs it for you.

**Usage:** `laravel-mobile sync [OPTIONS]`

###### **Options:**

* `--check` — Fail if any generated file is out of date, without writing. For CI



## `laravel-mobile config`

Validate mobile.toml and print its schema or generated config

**Usage:** `laravel-mobile config <COMMAND>`

###### **Subcommands:**

* `check` — Check mobile.toml and report every problem
* `schema` — Print the JSON Schema of mobile.toml, for editor completion
* `path-config` — Print the path-configuration.json generated from mobile.toml



## `laravel-mobile config check`

Check mobile.toml and report every problem

**Usage:** `laravel-mobile config check`



## `laravel-mobile config schema`

Print the JSON Schema of mobile.toml, for editor completion

**Usage:** `laravel-mobile config schema`



## `laravel-mobile config path-config`

Print the path-configuration.json generated from mobile.toml

**Usage:** `laravel-mobile config path-config`



<hr/>

<small><i>
    This document was generated automatically by
    <a href="https://crates.io/crates/clap-markdown"><code>clap-markdown</code></a>.
</i></small>
