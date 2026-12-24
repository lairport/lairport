# Quick Start

## Introduction

This guide takes your Laravel Rust and Inertia application from the command line to an installed Android app on your phone. You won't need the Android SDK, a Mac, or an emulator, because Lairport Cloud builds the app for you. You will need a Lairport account, which you create by signing in with GitHub in the dashboard.

The development build you make here has no address in it. It opens on a connect screen, where you scan the code that `lairport dev` prints, so your phone loads your app from your own computer. This guide uses a temporary public address for that, which works while `lairport dev --tunnel` runs. When you are ready to keep the app running without your computer, deploy your server, then build with its address as described in [Building](/building/).

> **Caution**
>
> Android cloud builds are stable, and the tunnel that `dev --tunnel` opens is alpha. The [status](/status/) page lists the stage of each feature.

## Installing the CLI

Install the `lairport` CLI from crates.io with Cargo:

```sh
cargo install lairport --locked
```

## Adding Lairport to Your Application

From the root of your application, run `init` and accept its defaults:

```sh
cd my-app
lairport init --yes
```

The `init` command creates `lairport.toml`, the native shell in `apps/native`, and the `crates/shared` crate, as [Installation](/installation/) describes.

## Preparing the Database

An application from `laravel new --rust` uses PostgreSQL, and its pages return an error until it can reach a database. Create a database and a user that can sign in to it, then point `DATABASE_URL` at them in your `.env` file:

```text
DATABASE_URL=postgres://my_app:secret@127.0.0.1:5432/my_app
```

Then create the tables by running the migrations:

```sh
laravel migrate
```

## Signing In

Cloud builds use your Lairport account, so sign in once on this computer:

```sh
lairport login
```

The command prints a code to approve in your dashboard, then saves an API token in `~/.lairport/cloud.json`, which only you can read.

## Starting a Public Address

Start your app with a quick tunnel:

```sh
lairport dev --tunnel
```

The output includes an `App` address that starts with `https://`, and one QR code for it. You scan that code from your app in a later step. The link below the code is for invited testers of Lairport Preview, so you may ignore it. Keep this command running. Quick tunnel addresses stop working when `dev` stops, and the next run gets a new one.

Forms and logins work through the tunnel because `lairport init` made your app trust the proxies on this machine while it runs locally. If you set up your app with an older Lairport, add these lines to the `with_middleware` call in your `src/app.rs` file:

```rust title="src/app.rs"
.with_middleware(|middleware, config| {
    if config.app.env.is_local() {
        middleware.trust_proxies(["127.0.0.1", "::1"]);
    }
    // ...
})
```

The `--tunnel` option needs `cloudflared` or Expose installed. Without either one, `dev` stops and names the program to install.

## Building and Installing the App

Build the development profile on Lairport Cloud:

```sh
lairport build android --cloud --profile development
```

The command uploads your project, builds it on our servers, and downloads the APK to `target/mobile-cloud`. If the app has no upload key in the cloud yet, the command asks before it creates one. When the APK is ready, this command prints a QR code of its own. Scan it with your Android phone's camera to install the app. The link works without signing in for 24 hours.

Android may ask you to allow installs from the app that opened the link. Allow it, then open the app from your home screen. Its name comes from `app.name` in `lairport.toml`, such as My App. The app shows a connect screen. Scan the QR code that `lairport dev --tunnel` prints, and your app opens.

## Using the App on Your Phone

Keep `lairport dev --tunnel` running while you test. Your phone loads its pages from your computer, so the app shows an error once `dev` stops. To see a change you saved, pull down to refresh the page on your phone.

The app keeps no address. When `dev` starts with a new address, scan its new QR code on the connect screen. You don't need to build again.

## Next Steps

Once the app is on your phone, you may want to read these guides:

- [Running Your App](/running/), to test on a phone over your network without a tunnel.
- [Building](/building/), to make release builds for the stores.
- [Lairport Cloud](/cloud-services/), for plans, signing, and deployments.

If you have a question along the way, ask it in [GitHub Discussions](https://github.com/lairport/lairport/discussions).
