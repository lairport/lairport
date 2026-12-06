# Lairport CLI

[![Listed on Artisan Crates](https://artisancrates.dev/badges/lairport-cli.svg)](https://artisancrates.dev/crates/lairport-cli)

Ship your Laravel Rust + Inertia app to Android from one Cargo workspace, with iOS and desktop in alpha. The app is a Tauri v2 shell that loads your Inertia pages, so you keep your frontend and need no separate mobile API.

```shell
cargo install lairport-cli
cd my-app            # an app from `laravel new my-app --rust`
lairport init        # writes mobile.toml and apps/mobile
lairport doctor      # checks your toolchain
lairport dev         # serves the app on your network and prints a QR code
lairport build android
```

Read the [documentation](https://docs.lairport.app) or visit [lairport.app](https://lairport.app).
