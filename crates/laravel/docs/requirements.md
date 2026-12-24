# Requirements

## Introduction

Lairport is built on Tauri v2, so your machine needs the same toolchains Tauri does. Thankfully, you don't need to check them by hand. The `doctor` command checks every one of them for you:

```sh
lairport doctor
```

When a check fails, `doctor` shows you the command that fixes it. The `--fix` option runs those commands for you, and asks before each one:

```sh
lairport doctor --fix
```

In a script or in CI, where there is no terminal to ask in, add the `--yes` option. Some fixes stay yours to run, with `--yes` too: `lairport init`, `lairport login`, accepting the Android SDK licenses, and creating your signing key and store accounts. `doctor` marks those with `run yourself:`.

If Rust is installed but `doctor` can't find it, the usual cause is that `~/.cargo/bin` isn't on your `PATH`. The fix is to load Rust's environment in your shell, which `doctor` shows as `. "$HOME/.cargo/env"`.

If you only care about one platform, you may name it after the command:

```sh
lairport doctor ios
```

If you would like to use the results in a script or in CI, the `--json` option prints them as JSON.

## Every Platform

No matter which platform you build for, you'll need:

- Rust 1.99 or newer with `cargo`, installed with [rustup](https://rustup.rs). If you have an older version, run `rustup update`.
- Node 22.18 or newer, for Vite.
- A Laravel Rust application using Inertia with React or Vue. Lairport is tested with `laravel-rust` 0.2, 0.3, 0.4 and 0.5, and [works with newer versions](/upgrading/#laravel-rust-versions) below 1.0 unless one changes something Lairport uses.

Your app needs Rust 1.99 because Laravel Rust does. The `lairport` CLI on its own compiles with Rust 1.88. If you use the `lairport-browser` or `lairport-camera` crate in a Tauri app without Lairport, Rust 1.92 is enough.

### The Tauri CLI

You don't need to install the Tauri CLI or the JavaScript adapter yourself. `lairport` compiles your app with Tauri, and the `init` command adds `@tauri-apps/cli` to your `package.json` file's dev dependencies and `@lairport/core` to its dependencies, then installs both with your project's package manager. It ships prebuilt binaries, so there's nothing to compile, and everyone on your team and in CI gets the same version from your lockfile.

If you'd rather install dependencies yourself, you may provide the `--no-install` option to `init`, then run your usual install command afterwards.

## iOS

> **Caution**
>
> iOS support is beta. Build and run it on your own Mac.

To build and run your iOS app, you'll need:

- A Mac with Xcode, the iOS simulator, and CocoaPods.
- The Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`.
- An Apple Developer team ID in `ios.team_id`, to run on a device or upload to the App Store.

A new app supports iOS 16.4 and newer, because `init` writes that version to your `lairport.toml` file:

```toml title="lairport.toml"
[ios]
minimum_version = "16.4"
```

Your pages run in the WebView that comes with iOS, and Tailwind CSS 4, which new Laravel Rust apps and the starter kits use, needs the one in iOS 16.4. If your app has CSS of its own that works in older versions, you may set `minimum_version` as low as `15.0`. That is also the default when the file doesn't have the key.

An app you set up earlier keeps the version in its file. When that is below 16.4 and your `package.json` file has Tailwind CSS 4, `doctor` warns you. If you raise it, people with an older iPhone keep the version of your app they have, and get no more updates.

Don't have a Mac? You can still preview your pages on an iPhone's browser using `lairport dev`, but running the native app and building it for the App Store need a Mac for now. The [running your app](/running/#developing-without-a-mac) documentation explains exactly what works without one.

## Android

To build and run your Android app, you'll need:

- The Android SDK with the NDK installed. `doctor` finds the SDK from `ANDROID_HOME`, or from Android Studio's default location.
- An emulator, created in Android Studio's Device Manager, or a phone with USB debugging on. `doctor` counts your emulators.
- JDK 17 or newer, such as the one that comes with Android Studio. `doctor` finds it from `JAVA_HOME`, or else from your `PATH`.
- The Rust target `aarch64-linux-android`, plus `armv7-linux-androideabi`, `i686-linux-android`, and `x86_64-linux-android` to cover every device and emulator.
- `adb` on your `PATH`, to launch your app on devices.

If you would rather not install Android Studio, such as on a server, you may install the SDK with Google's [command-line tools](https://developer.android.com/studio#command-line-tools-only). Unzip them into `cmdline-tools/latest` inside your SDK folder, set `ANDROID_HOME` to that folder, then read and accept the licenses, and install the packages a build needs:

```sh
sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;29.0.13846066"
```

The `doctor` command checks the licenses and packages too. The Android emulator needs hardware virtualization, which on Linux is KVM, so on a machine without it, such as a container or most cloud servers, connect a phone over USB or build with `lairport build android --cloud`.

By default, your app supports Android 7.0 (API level 24) and newer. You may raise this using the `android.min_sdk` option.

The Android version isn't all that counts. Your pages run in Android System WebView, or in Chrome on Android 7 to 9, and both get their updates from Google Play. On a phone with a very old one, your pages still open, but they can't use the device features, and the app asks the user to update it. Tailwind CSS 4 needs version 111 or newer to show your styles correctly.

## Desktop

To run your app in a window on your computer, you need a WebView and your system's build tools. [Checking Your Computer](/desktop-apps/#checking-your-computer) lists them for each system.

## Next Steps

Once `doctor` finds no problems, add Lairport to your app with the [Installation](/installation/) guide. If you would rather not install the Android SDK, the [Quick Start](/quick-start/) builds your app on Lairport Cloud instead.
