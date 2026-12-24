# Requirements

## Introduction

Lairport is built on Tauri v2, so your machine needs the same toolchains Tauri does. Thankfully, you don't need to check them by hand. The `doctor` command checks every one of them for you:

```sh
lairport doctor
```

When a check fails, `doctor` shows you the command that fixes it, and the `--fix` option runs those commands for you. If Rust is installed but `doctor` can't find it, the usual cause is that `~/.cargo/bin` isn't on your `PATH`. The fix is to load Rust's environment in your shell, which `doctor` shows as `. "$HOME/.cargo/env"`.

If you only care about one platform, you may limit the checks using the `--platform` option:

```sh
lairport doctor --platform ios
```

If you would like to use the results in a script or in CI, the `--json` option prints them as JSON.


## Every Platform

No matter which platform you build for, you'll need:

- Rust (stable) with `cargo`.
- Node 22.18 or newer, for Vite.
- A Laravel Rust application using Inertia with React or Vue. Lairport is tested with `laravel-rust` 0.2, 0.3, 0.4 and 0.5, and [works with newer versions](/upgrading/#laravel-rust-versions) below 1.0 unless one changes something Lairport uses.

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

By default, your app supports iOS 15.0 and newer, which is the oldest version current Xcode builds for. You may raise this using the `ios.minimum_version` option.

Don't have a Mac? You can still preview your pages on an iPhone's browser using `lairport dev`, but running the native app and building it for the App Store need a Mac for now. The [running your app](/running/#developing-without-a-mac) documentation explains exactly what works without one.

## Android

To build and run your Android app, you'll need:

- The Android SDK with the NDK installed. `doctor` finds the SDK from `ANDROID_HOME`, or from Android Studio's default location.
- An emulator, created in Android Studio's Device Manager, or a phone with USB debugging on. `doctor` counts your emulators.
- A JDK.
- The Rust target `aarch64-linux-android`, plus `armv7-linux-androideabi`, `i686-linux-android`, and `x86_64-linux-android` to cover every device and emulator.
- `adb` on your `PATH`, to launch your app on devices.

If you would rather not install Android Studio, such as on a server, you may install the SDK with Google's [command-line tools](https://developer.android.com/studio#command-line-tools-only). Unzip them into `cmdline-tools/latest` inside your SDK folder, set `ANDROID_HOME` to that folder, then accept the licenses and install the packages a build needs:

```sh
yes | sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;29.0.13846066"
```

The `doctor` command checks the licenses and packages too. The Android emulator needs hardware virtualization, which on Linux is KVM, so on a machine without it, such as a container or most cloud servers, connect a phone over USB or build with `lairport build android --cloud`.

By default, your app supports Android 7.0 (API level 24) and newer. You may raise this using the `android.min_sdk` option.
