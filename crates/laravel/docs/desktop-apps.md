# Desktop Apps

## Introduction

The desktop app runs the same Inertia pages as your phone app, in a resizable window on your computer. You can develop with it, package it as an installer for the computer you're on, and share that installer yourself. Desktop apps are Alpha on macOS, Windows, and Linux, so they work, but they may change, and you use them at your own risk.

> **Caution**
>
> The desktop app is alpha on all three systems. The [status](/status/) page lists the stage of each feature.

## Running the Desktop App

To run your app in a window on this computer, use the `dev` command with the `desktop` platform:

```sh
lairport dev desktop
```

The app opens in a window, and the window reloads when you change your pages. The server listens on `127.0.0.1`, so only this computer can reach it. The `dev` command refuses the `--device` option for desktop, because the app opens on this computer. [Running Your App](/running/#running-on-your-computer) describes the rest of `dev`.

## Building the Installers

To package the app as an installer for this computer, run the `build` command with the `desktop` platform:

```sh
lairport build desktop
```

When it finishes, the command lists the installers it wrote. Each system gets its own formats:

On macOS, the command writes a `.dmg` and an `.app`. On Windows, it writes a `.msi` and a `-setup.exe`. On Linux, it writes a `.deb`, an `.rpm`, and an `.AppImage`, along with a `PKGBUILD` that installs the app on Arch Linux when you run `makepkg -si` in its folder.

The command builds for the system you run it on, so build on each system you ship to. Desktop apps are not uploaded to a store. The `submit` command explains that and stops, so share the installers from your own website or from GitHub Releases.

## Building the Installers on Lairport Cloud

> **Caution**
>
> Building the Linux and Windows installers on Lairport Cloud is alpha. Cloud builds for macOS are coming soon, so build the `.dmg` on a Mac for now.

If you don't have the Linux or Windows build tools on your computer, you may build their installers on Lairport Cloud by providing the `--cloud` option:

```sh
lairport build desktop --cloud
```

The command packs your app, uploads it, builds the installers on our servers, streams the build log, and downloads each installer to `target/mobile-cloud/build-<number>`, where `<number>` is the build number. The Linux build makes an `.AppImage`, a `.deb`, and an `.rpm`, and the Windows build makes a `-setup.exe` and a `.msi`. Packing follows the same rules as [Building on Lairport Cloud](/building/#building-on-lairport-cloud), and you sign in with `lairport login` first. Like an Android build, it needs a `package-lock.json` that matches your `package.json`, so that `npm ci` can install from it.

If you would like one system only, you may provide the `--target` option with `linux` or `windows`:

```sh
lairport build desktop --cloud --target windows
```

Without `--target`, the command builds both systems. The `--environment`, `--build-number`, and `--no-wait` options work as they do for Android builds.

Each desktop cloud build costs 1 credit, whichever systems it makes. It comes from your plan credits and credit packs, not from your bonus Android builds, and a build that fails is refunded. [Build Credits](/cloud-services/#build-credits) explains how credits work.

The installers are unsigned, so the first time someone opens one, they see the prompts that [Opening Unsigned Installers](#opening-unsigned-installers) describes. The Linux installers need glibc 2.35 or later, which Ubuntu 22.04, Debian 12, and Fedora 36 include, so they run on those releases and every newer one. The `.msi` installs into Program Files for everyone on the computer, adds a Start menu shortcut, and upgrades the app in place when you install a newer one. The `-setup.exe` is Tauri's NSIS installer.

The dashboard's New build page offers the same systems, and each build's page lists its installers with a download link for each.

## Describing Your App

Linux menus and package managers show a one-line description under your app's name, file the app in a section such as Office or Finance, and list its license. macOS uses the category as the app's category. You set all three under `[app]` in `lairport.toml`:

```toml title="lairport.toml"
[app]
name = "Receipts"
description = "Keep every receipt with a photo, on the web and on your phone."
category = "finance"
license = "MIT"
```

The `description` key is one line, at most 80 characters. The `category` key defaults to `productivity`. The `license` key takes an SPDX expression, such as `MIT`, or `LicenseRef-Proprietary` for a closed-source app. Without it, package managers list the license as `unknown`.

## Opening Unsigned Installers

The installers aren't signed with a Developer ID or a Windows code signing certificate, so macOS and Windows ask once before they open a downloaded copy.

On macOS, `build desktop` signs the app ad-hoc, which is what lets macOS open it at all. The first time someone opens it, macOS says it couldn't verify the app. They choose **Done**, then click **Open Anyway** next to your app's name in **System Settings**, under **Privacy & Security**. macOS asks once more: they click **Open Anyway** again and enter an administrator's name and password. After that, the app opens like any other.

In both of those dialogs, **Move to Trash** is the highlighted default button, so pressing Return moves your app to the Trash. Tell people to click **Done** and **Open Anyway** instead.

On Windows, SmartScreen says "Windows protected your PC". They click **More info**, then **Run anyway**. Linux packages open without asking.

To sign the macOS app with your own Developer ID instead, set the `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, and `APPLE_SIGNING_IDENTITY` environment variables before you run `build desktop`. [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/) explains each one. With a Developer ID, the App Store Connect key that `submit ios` uses also notarizes the app, so Apple can verify it.

## What the Desktop App Can Use

The desktop app runs the plugins that work on a computer: the clipboard, dialog, deep link, notification, opener, OS, and store plugins. The phone-only plugins, such as haptics, biometrics, the barcode scanner, and geolocation, do nothing on the desktop, as they do in a browser. The paid plugins are phone-only too.

Check `native.isDesktop()` before you call a phone-only feature, or read `native.platform()` to tell `'macos'`, `'windows'`, and `'linux'` apart. The biometrics `available()` check returns `false` on the desktop, so fall back to a `confirm()` dialog there. The [JavaScript adapter](/js-adapter/) lists what each method does in a browser.

The desktop app sends no `Lairport` marker in its user agent, so your server treats it as a browser. Your pages get the sidebar a browser gets, and the native tab bar doesn't appear. Links to other hosts open in the browser, and `deep_links.schemes` open the app.

## Checking Your Computer

The desktop app needs a WebView on your computer, and each system's build tools. The `doctor` command checks them, and it prints the fix for each one it can't find:

```sh
lairport doctor --platform desktop
```

On Debian and Ubuntu, you may install the Linux packages with `apt`:

```sh
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

Those packages provide WebKitGTK 4.1, the tray indicator, and the icon renderer. On macOS, it needs the Xcode Command Line Tools. On Windows, it needs the Microsoft Edge WebView2 Runtime, which Windows 10 and 11 include.

## Next Steps

To run the app on a phone as well, read [Running Your App](/running/). To understand what the desktop app shares with your phone app, read [Building Your App](/building/). When you're ready to share the installers, the [status](/status/) page tells you how far to rely on each one.
