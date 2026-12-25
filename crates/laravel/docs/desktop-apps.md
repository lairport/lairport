# Desktop Apps

## Introduction

The desktop app runs the same Inertia pages as your phone app, in a resizable window on your computer. You can develop with it, package it as an installer for the computer you're on, and share that installer yourself. Installed apps can then update themselves from your own server. Desktop apps are Alpha on macOS, Windows, and Linux, so they work, but they may change, and you use them at your own risk.

> **Caution**
>
> The desktop app is alpha on all three systems. The [status](/status/) page lists the stage of each feature.

## Running the Desktop App

To run your app in a window on this computer, use the `dev` command with the `desktop` platform:

```sh
lairport dev desktop
```

The app opens in a window, and the window reloads when you change your pages. The server listens on `127.0.0.1`, so only this computer can reach it. The `dev` command refuses the `--device` option for desktop, because the app opens on this computer. [Running Your App](/running/#running-on-your-computer) describes the rest of `dev`.

## The Window

The window opens at 1200 by 800 the first time. You may set another size in the `desktop` section of your `lairport.toml` file. The width is at least 360, and the height at least 480:

```toml title="lairport.toml"
[desktop]
width = 1000
height = 700
```

After that, the window opens where your user left it, with the same size and position, also when it was maximized or in full screen.

The window has no toolbar, so your users move around with your pages and these keys:

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Back | `Cmd+[` | `Alt+Left` |
| Forward | `Cmd+]` | `Alt+Right` |
| Reload | `Cmd+R` | `Ctrl+R` or `F5` |
| Zoom in, zoom out, and reset | `Cmd` with `+`, `-`, or `0` | `Ctrl` with `+`, `-`, or `0` |

On macOS, Back, Forward, and Reload are also in the Go menu. On Linux, a page that uses one of the first three itself keeps it: call `preventDefault()` in your `keydown` listener.

### Changing the Window From Rust

The window opens just after your app starts. In your own `setup` hook, and still in `RunEvent::Ready`, `get_webview_window("main")` returns `None`. To change the window as soon as it opens, add a small plugin with an `on_window_ready` hook to `apps/native/src/lib.rs`:

```rust title="apps/native/src/lib.rs"
pub fn run() {
    let builder = plugins::register(tauri::Builder::default());

    #[cfg(desktop)]
    let builder = builder.plugin(keep_on_top());

    builder
        .run(tauri::generate_context!())
        .expect("error while running the app");
}

#[cfg(desktop)]
fn keep_on_top() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("keep-on-top")
        .on_window_ready(|window| {
            let _ = window.set_always_on_top(true);
        })
        .build()
}
```

Give the plugin a name of its own. Tauri has plugins with short names such as `window` and `webview`, and they replace one of yours with the same name.

## Downloading Files

A link to a file downloads it, as in a browser, when your server answers with a `Content-Disposition: attachment` header. Use a plain `<a>`, not Inertia's `<Link>`. The file goes in your user's Downloads folder, and the page stays open. A download never replaces a file: a second `report.pdf` is saved as `report (1).pdf`.

When a download ends, your page receives the `lairport:download` window event. Its `detail` holds the `url`, the `path` of the file, and `success`. The `path` is `null` when the download failed:

```tsx title="resources/js/components/download-notice.tsx"
import { native, type DesktopDownload } from '@lairport/core';
import { useEffect } from 'react';

export default function DownloadNotice() {
    useEffect(() => {
        const show = ({ detail }: CustomEvent<DesktopDownload>) => {
            native.toast(detail.success ? 'Saved in Downloads.' : 'The download failed.');
        };

        window.addEventListener('lairport:download', show);

        return () => window.removeEventListener('lairport:download', show);
    }, []);

    return null;
}
```

An Android app sends this event too, as [Links to a File](/files/#links-to-a-file) describes, and an iPhone doesn't. For a progress bar, or a download that works in every app, use [`native.files.download`](/files/#downloading-files) instead.

## Building the Installers

To package the app as an installer for this computer, run the `build` command with the `desktop` platform:

```sh
lairport build desktop
```

When it finishes, the command lists the installers it wrote. Each system gets its own formats:

On macOS, the command writes a `.dmg` and an `.app`. On Windows, it writes a `.msi` and a `-setup.exe`. On Linux, it writes a `.deb`, an `.rpm`, and an `.AppImage`, along with a `PKGBUILD` that installs the app on Arch Linux when you run `makepkg -si` in its folder.

On Linux, keep spaces out of the path of an `.AppImage`. Outside GNOME and KDE, links can't open an app at a path with a space. An app with a space in its name gets such a file name, so rename the file before you share it.

The command builds for the system and the kind of processor you run it on, and its last lines name both, such as `macOS (Apple silicon)` or `Windows (x64)`. So build on each system you ship to. Desktop apps are not uploaded to a store. The `submit` command explains that and stops, so share the installers from your own website or from GitHub Releases.

### Building for Every Mac

A Mac build covers one kind of Mac: Apple silicon or Intel, whichever you build on. To make one app for both, add both Rust targets once, then build the universal app:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
lairport build desktop -- --target universal-apple-darwin
```

### Keeping Your Server's Binary

The desktop app and your server may share the name of their binary, such as `receipts`. The desktop build then replaces your server's binary in `target/release`, and the command warns you. Before you copy the server from there, build it again:

```sh
cargo build --release
```

## Building the Installers on Lairport Cloud

> **Caution**
>
> Building the Linux and Windows installers on Lairport Cloud is alpha. Cloud builds for macOS are coming soon, so build the `.dmg` on a Mac for now.

If you don't have the Linux or Windows build tools on your computer, you may build their installers on Lairport Cloud by providing the `--cloud` option:

```sh
lairport build desktop --cloud
```

The command packs your app, uploads it, builds the installers on our servers, streams the build log, and downloads each installer to `target/mobile-cloud/build-<number>`, where `<number>` is the build number. The Linux build makes an `.AppImage`, a `.deb`, and an `.rpm`, and the Windows build makes a `-setup.exe`. Packing follows the same rules as [Building on Lairport Cloud](/building/#building-on-lairport-cloud), and you sign in with `lairport login` first. Like an Android build, it needs a `package-lock.json` that matches your `package.json`, so that `npm ci` can install from it.

If you would like one system only, you may provide the `--target` option with `linux` or `windows`:

```sh
lairport build desktop --cloud --target windows
```

Without `--target`, the command builds both systems. The `--environment`, `--build-number`, and `--no-wait` options work as they do for Android builds.

With `--no-wait`, the command ends once the build has started. To list your builds, follow one, or download its installers again, use the `builds` command with the build's number:

```sh
lairport builds --platform desktop
lairport builds follow 12
lairport builds download 12
```

Each desktop cloud build costs 1 credit, whichever systems it makes. It comes from your plan credits and credit packs, not from your bonus Android builds. A build that fails in your app's own code gets its credits back up to 10 times a day and within a daily total of build minutes, and a failure on Lairport's side always does. [Build Credits](/cloud-services/#build-credits) explains how credits work.

The Linux installers need glibc 2.35 or later, which Ubuntu 22.04, Debian 12, and Fedora 36 include, so they run on those releases and every newer one. The `-setup.exe` registers your `deep_links.schemes`, and installs the WebView2 Runtime on a computer that has none.

The dashboard's New build page offers the same systems, and each build's page lists its installers with a download link for each.

### Signing on Lairport Cloud

Lairport Cloud signs the installers when your app has a key for that system on its Signing page in the dashboard. Without one, the installers are unsigned:

| Key | What it signs |
| --- | --- |
| Windows certificate, as a `.pfx` or `.p12` file or through Azure | The app, the `-setup.exe`, and the uninstaller. |
| Linux GPG key | The `.rpm`, inside the file. Each `.AppImage`, `.deb`, and `.rpm` also gets an `.asc` signature file beside it. |

Publish the public half of your GPG key, so people can check the packages. The [Lairport Cloud](/cloud-services/) page lists what else the service does.

A cloud build doesn't use the certificate or command in your `[desktop.windows]` section, because neither is on the build machine. It also makes no [update files](#updating-installed-apps), so build an update on a computer that has your update key.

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

## Signing the macOS App

A plain `lairport build desktop` on a Mac makes a test build. It opens on your own Mac, but other Macs refuse it until [someone allows it](#opening-unsigned-installers). To ship an app that every Mac opens, sign it with a Developer ID and have Apple notarize it:

1. Get a Developer ID. In your [Apple Developer account](https://developer.apple.com/account/resources/certificates), create a Developer ID Application certificate, which only the account holder can do. Open it on your Mac, then name it in your shell profile:

    ```sh
    export APPLE_SIGNING_IDENTITY="Developer ID Application: Acme (ABCDE12345)"
    ```

    Apple notarizes the app through your App Store Connect key, in the `APPLE_API_KEY`, `APPLE_API_ISSUER`, and `APPLE_API_KEY_PATH` variables. [Checking the Release](/releasing-to-the-stores/#checking-the-release) shows how to create the key and set them.

2. Check that nothing is missing. The command prints the fix for each problem it finds:

    ```sh
    lairport doctor desktop --release
    ```

3. Build with the `--release` option, which stops before the build when the app would not be signed and notarized:

    ```sh
    lairport build desktop --release
    ```

In CI, where the certificate isn't installed, set `APPLE_CERTIFICATE` to the certificate itself, as a `.p12` file in base64, and `APPLE_CERTIFICATE_PASSWORD` to its password. [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/) explains how to export it.

## Signing the Windows App

To sign the app and its installers when you build on Windows, tell Lairport how in the `desktop.windows` section of your `lairport.toml` file. There are two ways, and you may use only one of them.

If your certificate is in the Windows certificate store, give its thumbprint: the 40 digits in the certificate's details, without spaces. The `timestamp_url` key names your issuer's timestamp server, which keeps the signature valid after the certificate expires:

```toml title="lairport.toml"
[desktop.windows]
certificate_thumbprint = "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4E5F6A1B2"
timestamp_url = "http://timestamp.digicert.com"
```

Tauri signs with Microsoft's `signtool`, so the computer needs the Windows SDK.

If your certificate is in the cloud, give the command that signs one file: the program, then each argument. The build runs it for each file, with the file's path in place of `%1`. For example, Azure Artifact Signing, formerly Trusted Signing, has the community tool [`artifact-signing-cli`](https://crates.io/crates/artifact-signing-cli):

```toml title="lairport.toml"
[desktop.windows]
sign_command = ["artifact-signing-cli", "-e", "https://eus.codesigning.azure.net", "-a", "acme", "-c", "acme-apps", "%1"]
```

The `timestamp_url` key goes only with `certificate_thumbprint`. If your signing tool needs a timestamp server, name it in the command's arguments.

Keep passwords out of the command. This tool reads its credentials from the `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, and `AZURE_TENANT_ID` environment variables.

A signed app shows your name instead of "Unknown publisher". SmartScreen may still warn people until enough of them have installed apps signed with your certificate.

## Opening Unsigned Installers

An installer that you didn't sign with your own key still works, but macOS and Windows ask before they open a downloaded copy.

On macOS, `build desktop` signs a test build ad-hoc, which is what lets macOS open it at all. The first time someone opens it, macOS says it couldn't verify the app. They choose **Done**, then click **Open Anyway** next to your app's name in **System Settings**, under **Privacy & Security**. macOS asks once more: they click **Open Anyway** again and enter an administrator's name and password. After that, the app opens like any other.

In both of those dialogs, **Move to Trash** is the highlighted default button, so pressing Return moves your app to the Trash. Tell people to click **Done** and **Open Anyway** instead.

On Windows, SmartScreen says "Windows protected your PC". They click **More info**, then **Run anyway**. Windows 11 with Smart App Control turned on may block an unsigned app with no way to allow it. Linux packages open without asking.

## Updating Installed Apps

Desktop apps don't update through a store. With the `updater` plugin, your app asks your own server for a new version and installs it. To add it, run the `install` command, along with `process`, which restarts the app:

```sh
lairport install updater process
```

The command creates the key that signs your updates in `~/.lairport/updater`, in a file named after your `app.id`, and writes its public half to your `lairport.toml` file.

> **Caution**
>
> Installed apps take only updates signed with this key. If you lose it, they can't update again. Keep a copy of the `.key` file and the `.key.pub` file in your password manager, and never commit the `.key` file.

Then offer the update in your page. The `check` method resolves the new version, or `null` when the app has the newest one:

```tsx title="resources/js/components/update-button.tsx"
import { native, type AppUpdate } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function UpdateButton() {
    const [update, setUpdate] = useState<AppUpdate | null>(null);
    const [installing, setInstalling] = useState(false);

    useEffect(() => {
        if (native.supports('updater')) {
            native.updates.check().then(setUpdate).catch(console.error);
        }
    }, []);

    if (!update) {
        return null;
    }

    const install = async () => {
        setInstalling(true);

        try {
            await update.install();
            await native.process.restart();
        } catch (error) {
            console.error(error);
            setInstalling(false);
        }
    };

    return (
        <button disabled={installing} onClick={install}>
            Install version {update.version}
        </button>
    );
}
```

On Windows, the installer closes your app and opens the new one by itself. On macOS and Linux, the new version runs after the restart.

### Publishing an Update

Raise `app.version` in your `lairport.toml` file, then run `lairport build desktop` on each system you ship to. The command signs the update and ends with the files to publish. Copy them to `public/updates/` and deploy your server. Each system and kind of processor has its own `.json` file there, so one that you didn't build keeps its old version.

To build on another computer, copy the key file to the same folder there. In CI, set the `TAURI_SIGNING_PRIVATE_KEY` environment variable to the key instead.

### Retiring an Old Version

An app that you built without the `updater` plugin can't update itself, so its users have to download the new installer. When a page no longer works in an old version, send that version to your download page. [Updating Installed Apps](/updating-installed-apps/#desktop-apps) has a middleware that does this. It checks `request.native_platform()` and the app's version, and works for every desktop app built with Lairport 0.6 or later.

## What the Desktop App Can Use

The desktop app runs the plugins that work on a computer, such as the clipboard, dialog, deep link, notification, opener, OS, store, and transfer plugins. [Desktop Plugins](/desktop-plugins/) covers the ones that only a desktop app has. The phone-only plugins, such as haptics, the barcode scanner, and geolocation, act on the desktop as they do in a browser. The paid plugins are phone-only too.

Check `native.isDesktop()` before you call a phone-only feature, or read `native.platform()` to tell `'macos'`, `'windows'`, and `'linux'` apart.

On a Mac, `native.biometrics` asks for Touch ID, or for the Mac's password when Touch ID isn't set up. Add the `biometric` plugin and its permission text, as you would for a phone. Windows and Linux have no biometrics, so `native.biometrics.available()` resolves `false` there, and you may fall back to a `confirm()` dialog.

The [JavaScript adapter](/js-adapter/) lists what each method does in a browser.

The desktop app names itself in its user agent, such as `Lairport/1.2.0 (macos; none; lairport/0.14.0)`, or with `windows` or `linux`. So on your server `request.is_native_app()` returns `true`, `request.native_platform()` returns its system, and `request.is_phone_app()` returns `false`. The app draws no native header or tab bar, so `chrome.header` and `chrome.tabs` are `false`, and your pages get the sidebar a browser gets. [Telling the App from a Browser](/laravel-server/#telling-the-app-from-a-browser) lists every method. Links to other hosts open in the browser, and `deep_links.schemes` open the app.

## Checking Your Computer

The desktop app needs a WebView on your computer, and each system's build tools. The `doctor` command checks them, and it prints the fix for each one it can't find:

```sh
lairport doctor desktop
```

On Debian and Ubuntu, you may install the Linux packages with `apt`:

```sh
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

Those packages provide WebKitGTK 4.1, the tray indicator, and the icon renderer. On macOS, it needs the Xcode Command Line Tools. On Windows, it needs the Microsoft Edge WebView2 Runtime, which Windows 10 and 11 include.

## Next Steps

To run the app on a phone as well, read [Running Your App](/running/). To understand what the desktop app shares with your phone app, read [Building Your App](/building/). To see which changes reach installed apps without an update, read [Updating Installed Apps](/updating-installed-apps/). When you're ready to share the installers, the [status](/status/) page tells you how far to rely on each one.
