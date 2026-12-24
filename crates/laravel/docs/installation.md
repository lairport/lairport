# Installation

## Introduction

In this guide, you'll add a mobile app to an existing Laravel Rust and Inertia application and open it on your phone. Every step works with its defaults, so feel free to press Enter through the prompts. You can always change your answers later in `lairport.toml`.

If you would rather have your coding agent do the work, you may paste the [starter prompt](#setting-up-from-scratch) into it instead. The agent installs the CLI and adds mobile for you, asking before it changes anything.

## Installing the CLI

Before you begin, make sure your machine meets the [requirements](/requirements/). Then, install the `lairport` CLI from crates.io using Cargo:

```sh
cargo install lairport --locked
```

> **Caution**
>
> The CLI is beta on Linux, with the Android SDK installed. On macOS and Windows it is alpha, and iOS builds are beta on a Mac. The [status](/status/) page lists the stage of each feature.

Once it finishes, the `lairport` command is available everywhere on your machine. The `--locked` option builds it with the exact dependencies we tested. When a newer version comes out, [Upgrading Lairport](/upgrading/) moves the CLI and your app to it together.

## Adding Lairport to Your Application

Once the CLI is installed, run the `init` command from the root of your Laravel Rust application. If your app still uses Laravel Rust 0.1, [upgrade it](/upgrading/#laravel-rust-versions) first, because `init` stops there.

```sh
cd my-app
lairport init
```

The `init` command works out your app's name, its bundle ID, and the production URL it should load from your `.env` and `Cargo.toml` files, then shows all three together so you can accept them with a single <kbd>Enter</kbd> or change any of them. When your `APP_URL` is `localhost`, which phones can't reach, `init` first asks for the production URL the app should load. Of course, you may press <kbd>Enter</kbd> to keep the local address until your app is deployed. The bundle ID is your `APP_URL` domain reversed, plus your package name, so `https://acme.com` and a package called `my-app` suggest `com.acme.myapp`. When `APP_URL` is a local address, such as `localhost`, a `.test` domain, or an IP address, or a shared hosting address, such as a `laravel.cloud` subdomain, it suggests `com.example.myapp` instead. Each part keeps only letters and digits. It then creates `lairport.toml`, the Tauri shell in `apps/native`, and the `crates/shared` crate, and adds them to your Cargo workspace. In your server, it edits two files: `src/app.rs`, to register the service provider and trust this computer's proxies while you develop, and `src/http/middleware/handle_inertia_requests.rs`, to share the `native` prop with your pages. Finally, it adds the `@lairport/core` JavaScript adapter and the Tauri CLI to your `package.json` file and installs them, using npm, pnpm, Yarn, or Bun, whichever your lockfile shows you use:

```text
◆ Created lairport.toml, apps/native, and crates/shared.
◆ Added apps/native and crates/shared to the Cargo workspace, and lairport to its dependencies.
◆ Generated 24 native files from lairport.toml.
◆ Registered NativeServiceProvider in src/app.rs.
◆ Trusted this machine's proxies in src/app.rs, so forms work through `lairport dev --tunnel`.
◆ Shared the native prop from src/http/middleware/handle_inertia_requests.rs.
◇ Running npm install...
◆ Added @lairport/core and @tauri-apps/cli to package.json and installed them.

Next steps
  1. lairport doctor   check the iOS and Android toolchains
  2. lairport dev      open the app on a phone on your network
  3. lairport dev ios  or run it in the iOS simulator (dev android for Android)
```

You may also add features during setup with the `--with` option. For example, this adds a native tab bar and a SQLite database:

```sh
lairport init --with tabs,sqlite
```

In a terminal, `init` shows the same features as a checklist, so you may choose them there instead. The Next steps suggest `lairport install tabs` when you haven't chosen tabs. You can add a feature to an existing app at any time with `lairport install`:

```sh
lairport install tabs
```

A paid feature, such as `sqlite`, prints a notice that says where its plugin comes from when you add it.

If you would like to accept every default without being prompted, you may provide the `--yes` option:

```sh
lairport init --yes
```

Or, if you would like to see exactly what `init` will change before it writes anything, you may use the `--dry-run` option:

```sh
lairport init --dry-run
```

If your project already has a `crates/shared` crate, `init` keeps it and adds it to the workspace. It never writes in that crate.

### Running Init Again

If `init` stops halfway, such as when you press Ctrl+C, run it again. It keeps what is there and adds only what is missing. It does this only in an `apps/native` folder that `init` made. If you have a folder of your own there, `init` stops with `init::already_initialized`, so move yours first.

Once your app has a `lairport.toml` file, `init` stops with `init::already_initialized` too. To write the generated files again, run [`lairport sync`](/structure/#the-appsnative-directory). To start over with a new `lairport.toml`, you may provide the `--force` option:

```sh
lairport init --force
```

This replaces `lairport.toml` and the starter files in `apps/native`, which are `Cargo.toml`, `.gitignore`, `src/lib.rs`, and `src/main.rs`. Your app keeps its name, ID, and URL. Everything else you set in `lairport.toml`, such as plugins and tabs, is gone from the file, and so are your own commands in `src/lib.rs`.

In a terminal, `init` lists the files and asks before it replaces them. The `--yes` option skips that question. When one of the files has changes you haven't committed, `init` stops with `init::uncommitted_changes` and writes nothing, with `--yes` too. This check needs Git, so commit your work before you use `--force`.

## Starting from a Starter Kit

If you are starting a new application, you may add a starter kit by providing the `--starter-kit` option to `init`. Run it in an application that `laravel new --rust` has just created:

```sh
lairport init --starter-kit
```

There are two kits, and both are alpha, so expect rough edges. Without a name, the option adds the hybrid kit. It gives you login, registration, and settings pages, and a layout for the web and the app. Its interface is shadcn's, drawn in a WebView, with the native tab bar in place of its sidebar. It turns on the native header and hides it on guest pages, such as login and registration.

The native kit has the same web pages, and draws them with SwiftUI and Compose in the app. It also has notes, a small example of a feature with a list, a search, and a form. To use it, name it:

```sh
lairport init --starter-kit=native
```

Its screens are native, but they get their data from your handlers through the WebView, as the web pages do. Choose it when you know Swift and Kotlin, or want to learn them, because you write each new screen for both phones. For most apps, the hybrid kit is the better start. [Native Screens](/native-screens/#when-to-use-one) helps you decide.

In a terminal, `init` asks whether to add the hybrid kit on a new application, and the answer defaults to no.

A kit replaces files that a new application comes with, such as `src/routes/web.rs`, `resources/js/app.tsx`, and the `User` model. So `init` refuses to add one to an application that has pages, handlers, models, or routes of its own, and names the files it found:

```text
■ init::not_a_new_app

  × the hybrid starter kit only goes on a new app, and this one has code of its own in src/models/post.rs
  help: run `lairport init` without --starter-kit to add the app to this one, or start from `laravel new my-app --rust`
```

It also stops, with `init::uncommitted_changes`, when a file the kit replaces has changes you haven't committed. When your application has no commit yet, `init` lists the files and asks before it replaces them. With the `--yes` option it doesn't ask. It then stops with the same error if the kit would replace a file that a new application doesn't have. To see each file first, add the `--dry-run` option, which lists them as `replace` or `create`. The `--force` option adds a kit to an application that isn't new, and replaces your files that have the same names.

A new application from `laravel new --rust` uses PostgreSQL, so start PostgreSQL and make sure the user in your `DATABASE_URL` can sign in before you run `migrate`.

Both kits send emails with links, to verify an address and to reset a password. They open in the phone's browser until you list your server's host under `[deep_links]`. [Links in Emails](/auth-and-security/#links-in-emails) shows how to open them in your app.

## Adding Lairport with Your Coding Agent

Your coding agent can help at two points: setting Lairport up from scratch, and suggesting native features once it's in your app. Each has its own prompt.

### Setting Up from Scratch

If you would rather your coding agent do the whole setup, open it in the root of your application and paste this starter prompt. You don't need to install anything first; the prompt tells the agent what to download and walks it through every step, using the `adding-mobile-apps` skill from the latest release of the Lairport repository:

```text
Set up Lairport in this Laravel Rust app, so it gets
native iOS and Android apps.

1. Copy the skills/adding-mobile-apps folder from the latest
   release of https://github.com/lairport/lairport into this project's
   .agents/skills directory, then follow that skill.
2. Check this is a Laravel Rust app, review it, and tell me
   what a mobile app would add. Ask before you change anything.
3. If `lairport` isn't installed, run
   `cargo install lairport --locked`.
4. Work out the app's name, bundle ID, and production URL
   from .env and Cargo.toml. Show me all three together, so
   I can accept them or change any of them.
5. Run `lairport init` with my answers, then `lairport doctor`,
   and fix what it reports.
6. Finish by telling me how to open the app on my phone
   with `lairport dev`.
```

The skill supports Laravel Rust applications only, and it costs nothing to use.

### Adding Features Once Lairport Is Installed

Once `init` has run, your application has its own `building-native-apps` skill, which knows the commands and `lairport.toml`. When you run `init` yourself in a terminal, it asks whether to have your coding agent review the application and suggest mobile features. If you say yes, it prints this prompt to paste into your agent:

```text
Review this app for native features with the building-native-apps skill
```

The agent reads your routes, layouts, and pages, then suggests features as a short list, such as a native tab bar from your main navigation, an offline page in your app's style, or push notifications for the notifications your app sends. Paid features are marked as paid. The agent changes nothing until you agree to a suggestion, and each one is added with `lairport install`.

## Checking Your Machine

Mobile toolchains have a lot of moving parts. To make sure yours are ready, run the `doctor` command:

```sh
lairport doctor
```

The `doctor` command checks your project, the Tauri CLI, Rust, Node, and the iOS and Android toolchains. When a check fails, `doctor` shows you the exact command that fixes it. For example, on a fresh clone of your project where dependencies aren't installed yet:

```text
Project
■ Tauri CLI  @tauri-apps/cli is in package.json but not installed
    fix: npm install

■ 1 check failed, 0 warnings.
  Run lairport doctor --fix to run its fix, asking before each:
    npm install
```

Of course, you don't need to copy those commands yourself. The `--fix` option runs each fix for you from your project's root, asking before each one, then checks again:

```sh
lairport doctor --fix
```

Without a terminal to ask in, such as in a script, `--fix` runs nothing and stops with `doctor::needs_yes`. Add the `--yes` option to run the fixes without asking:

```sh
lairport doctor --fix --yes
```

A few fixes are always yours to run, because they decide something for you: `lairport init`, `lairport login`, accepting the Android SDK licenses, and creating your signing key and store accounts. `doctor` shows those after `run yourself:` and lists them again under "Next steps".

## Opening Your App on a Phone

Now you're ready to see your app on a phone. Start the development server using the `dev` command:

```sh
lairport dev
```

The `dev` command starts your Laravel Rust server, queue worker, and Vite on your network address, then prints a QR code. Scan it with your phone's camera to open your app in the phone's browser; your phone just needs to be on the same network:

```text
Acme is running on your network at 192.168.1.20 (en0). Pass --host if your phone cannot reach it.
  App     http://192.168.1.20:8000
  Vite    http://192.168.1.20:5173

  Scan with your phone's camera to open the app in its browser, or from a development build's connect screen:
```

The address line names the network interface that `dev` chose. If your phone can't reach that address, for example because a VPN or a container network is in the way, pass the address your phone should use with `--host`.

If you would like to run the native app in the iOS simulator or an Android emulator instead, you may pass the platform to the `dev` command:

```sh
lairport dev ios
```

The browser preview shows your pages but not your native plugins, while the simulator runs your real native app. The [running your app](/running/) documentation explains the difference, and how to run on a physical device.

## Running on Android

If you would rather try your app on Android without a phone, you may create an emulator with the `emulator create` command. It uses the Android SDK's own tools, and `doctor` tells you if the SDK is missing:

```sh
lairport emulator create
```

This command makes a Pixel 9 emulator named `lairport_pixel` from the newest system image your SDK has. If you would like another name, you may pass it after the command, such as `lairport emulator create my_pixel`. When the SDK has no system image, the command prints the `sdkmanager` line that adds one, so you may add it and run the command again.

Once you have an emulator, you may run the app in it by passing `emulator` to the `--device` option:

```sh
lairport dev android --device emulator
```

If an emulator is already running, `dev` uses it. Otherwise, `dev` starts one, waits for it to boot, builds the app, and opens it there. When `dev` starts the emulator itself, it shuts that emulator down when `dev` stops. If you have more than one emulator, `dev` uses the one that `[dev] emulator` names in `lairport.toml`, and in a terminal it asks you to choose.

To run on an Android phone instead, turn on USB debugging on the phone, plug it into your computer, and allow debugging when the phone asks. Then run `dev` without the emulator option:

```sh
lairport dev android
```

With one phone connected, `dev` opens the app on it and says that the app is running on that phone over USB. When two or more Android devices are connected, `dev` stops and lists them instead. Pass the one you want by its name or serial number, such as `lairport dev android --device ZY22J64W7V`.

The Android emulator is alpha. The [running your app](/running/) documentation explains what each kind of device can test.

## Setting Up Shell Completions

The `completions` command prints a script that completes `lairport`'s commands and options in your shell. It also completes the names of the devices that `--device` accepts, including the phones and emulators connected now. You need to add the script to your shell only once.

For Bash, add this line to your `~/.bashrc` file:

```sh
source <(lairport completions bash)
```

For Zsh, add this line to your `~/.zshrc` file:

```sh
source <(lairport completions zsh)
```

For Fish, write the script to a file that Fish loads:

```sh
lairport completions fish > ~/.config/fish/completions/lairport.fish
```

Open a new terminal. Pressing Tab after `lairport` or after `--device` then offers the names. The `doctor` command says whether completions are set up.

## Next Steps

Now that your app is running on a phone, you may be wondering what to learn next. We recommend the following documentation:

- [Running Your App](/running/), to test on simulators and devices.
- [Configuration](/configuration/), to change your app's name, icon, permissions, and tabs.
- [Native Plugins](/native-plugins/), to add haptics, Face ID, notifications, and more.
- [Building Your App](/building/), when you're ready to ship.
