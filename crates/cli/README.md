# Lairport CLI

[![Listed on Artisan Crates](https://artisancrates.dev/badges/lairport.svg)](https://artisancrates.dev/crates/lairport)

Ship your Laravel Rust + Inertia app to Android from one Cargo workspace, with iOS and desktop in alpha. The app is a Tauri v2 shell that loads your Inertia pages, so you keep your frontend and need no separate mobile API.

```shell
cargo install lairport
cd my-app            # an app from `laravel new my-app --rust`
lairport init        # writes lairport.toml and apps/native
lairport doctor      # checks your toolchain
lairport dev         # serves the app on your network and prints a QR code
lairport build android
```

Before 0.6, this CLI was the `lairport-cli` crate, and `lairport` was the library your app depends on. That library is now [`lairport-laravel`](https://crates.io/crates/lairport-laravel); run `lairport upgrade` in your app to switch to it.

Read the [documentation](https://docs.lairport.app) or visit [lairport.app](https://lairport.app).
