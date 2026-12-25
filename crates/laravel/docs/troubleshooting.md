# Troubleshooting

## Introduction

Mobile toolchains have a lot of moving parts, so things occasionally go wrong. Before anything else, run `doctor`, which checks your project and toolchains and prints the fix for each problem it finds:

```sh
lairport doctor
```

Every error `lairport` prints also includes a code, such as `tauri::not_installed`, and a suggested fix. This page covers the problems `doctor` can't see for you.

If you would like `doctor` to run the fixes it can, add the `--fix` option. It asks before each one:

```sh
lairport doctor --fix
```

Without a terminal to ask in, such as in CI, `--fix` runs nothing and stops with `doctor::needs_yes`, unless you add `--yes`. Even with `--yes`, it never accepts licenses, creates keys or accounts, or deletes anything. `doctor` shows you what to do for those instead.

## Your Phone Can't Reach the Dev Server

The `dev` command serves your app on your computer's network address, so a phone that isn't connected by cable must be on the same network. If the QR code opens a page that never loads, check the following:

- Your phone and computer are on the same Wi-Fi network, not a guest network.
- The network doesn't use client isolation, which stops devices on the same Wi-Fi from talking to each other. Many office, hotel, and guest networks enable it. A phone hotspot, or a home network, usually works.
- Your computer's firewall allows incoming connections on your server's port (8000 by default), Vite's port (5173 by default), and, when `dev` runs Reverb, the Reverb server's port. The `dev` banner lists the ports in use, and when pages time out on a phone, it names the ones to allow.

If `dev` picked the wrong network address, such as a VPN's, you may provide the address your phone should use:

```sh
lairport dev --host 192.168.1.20
```

If your Wi-Fi uses client isolation, which is common on ISP routers, connect your Android phone with a USB cable instead. `dev android` forwards the ports over USB with `adb reverse`, so the phone doesn't need the network at all.

For an iPhone, or an Android phone you can't connect by cable, turn on USB tethering on your phone, find the address your computer received on the tethered connection, and pass it to `dev`:

```sh
lairport dev --host 192.168.229.170
```

You'll still need to allow the ports that the `dev` banner lists through your firewall.

## An iPhone Can't Load Your App From Your Computer

The first time an app loads your pages from your computer, iOS asks whether it may find devices on your local network. If you refused, the app can't reach your computer. With `lairport dev ios`, it shows a white page or its offline page. A development build stays on its connect screen when you open your computer's address.

To allow it, open **Settings** on the iPhone, then **Privacy & Security**, then **Local Network**, and turn your app on. Then close the app and open it again.

If the page still doesn't load, go through the checks in [Your Phone Can't Reach the Dev Server](#your-phone-cant-reach-the-dev-server), or use a tunnel, which doesn't need the permission:

```sh
lairport dev ios --tunnel
```

Running on a connected iPhone is alpha. [Running on a Device](/running/#iphones) explains how to prepare the phone.

## Forms Fail Through a Tunnel

If pages load through `lairport dev --tunnel` but submitting a form or signing in fails, your server is redirecting to `http://` instead of `https://`. The tunnel sends the request from this machine with an `X-Forwarded-Proto: https` header, and Laravel Rust ignores that header from proxies your app doesn't trust. The app and browsers then block the `http://` redirect. When this happens, `dev` warns that your app trusts no proxies.

To fix it, trust proxies on this machine while your app runs locally, in the `with_middleware` call in your `src/app.rs` file:

```rust title="src/app.rs"
.with_middleware(|middleware, config| {
    if config.app.env.is_local() {
        middleware.trust_proxies(["127.0.0.1", "::1"]);
    }
    // ...
})
```

The check on `is_local()` matters: on Laravel Cloud, an app that sets no proxies trusts Laravel Cloud's load balancers, and setting them everywhere would replace that. `lairport init` adds these lines to a new app.

## Server Changes Don't Appear

When you change your Laravel Rust server's code, `dev` restarts the server, and the page open on your phone reloads by itself a few seconds later. If it still shows old content, pull down to refresh, or relaunch the app. Changes to your Inertia pages update through Vite, so they don't need this. A change to `lairport.toml` needs `dev` started again.

## A Port Is Already in Use

If `dev` reports that port 8000 is already in use, another server is probably running, such as `laravel dev`. Stop it, or choose another port:

```sh
lairport dev --port 8080
```

## Every Page Returns a 500 Error

If your `.env` file's `APP_KEY` is empty, every page fails. The `dev` command warns you about this when it starts. Generate a key from your project's root:

```sh
cargo run -- key:generate
```

## Your Server Builds Two Copies of `laravel-rust`

If your server stops compiling with errors such as "the trait bound is not satisfied" or "there are multiple different versions of crate `laravel`", Cargo is building two versions of `laravel-rust`: your app's own, and a newer one for `lairport-laravel`. This usually happens when you run `cargo update` after Laravel Rust has released a new minor version. The `doctor` command lists both under `laravel-rust`.

Go back to one copy, your app's own:

```sh
cargo update -p lairport-laravel
```

The `lairport sync` command does the same when it finds two versions.

If two versions stay, your `lairport-laravel` may be too old for your app's `laravel-rust`. Lairport 0.13.1 and older accept only the versions that were out when they were released. Install the newest CLI and run `lairport upgrade`, as [Upgrading Your App](/upgrading/#upgrading-your-app) shows.

If your app still depends on `laravel-rust` 0.1, Lairport needs 0.2 or later. Change the `laravel-rust` line in your `Cargo.toml` file to `0.5`, then update the lock file:

```sh
cargo update -p laravel-rust
```

## Init Warns About a Newer Laravel Rust

If `init` says that this Lairport hasn't been tested with your app's `laravel-rust`, Laravel Rust has released a version that is newer than your Lairport. The command goes on and sets up your app. The `doctor` command shows a warning too, until you install a Lairport that was tested with that version:

```sh
cargo install lairport --locked --force
```

If your server doesn't compile and there is no newer Lairport yet, set the `laravel-rust` line in your `Cargo.toml` file to the version the warning names, such as `0.5`, and run `cargo update -p laravel-rust`. [Laravel Rust Versions](/upgrading/#laravel-rust-versions) explains how Lairport follows new versions.

## The App Shows the Web Header and Navigation

If a page in the app shows your web header or bottom navigation under the native header and tab bar, first make sure your layout hides them when `native.chrome.header` and `native.chrome.tabs` are `true`. The `lairport verify` command warns about each page that still draws its own header, bottom bar, or Back link.

If only some pages show the web version, and `verify` says a service worker served them, your app registers a service worker, as a progressive web app does. A service worker answers requests itself, so the server never sees the app's user agent and sends the page it would send a browser. Register the service worker only outside the app, using the `native` prop that `HandleInertiaRequests` shares:

```tsx
const { native } = usePage().props;

if ('serviceWorker' in navigator) {
    if (!native?.is_app) {
        navigator.serviceWorker.register('/sw.js');
    } else {
        // A build that registered one before keeps it until the app removes it.
        navigator.serviceWorker.getRegistrations().then((all) => all.forEach((worker) => worker.unregister()));
    }
}
```

## A Page Turns Blank After an Error

If a page turns white, or its content disappears, a component probably threw an error while it rendered. React then removes the whole app, and Vue leaves the component empty. A browser has a reload button, but an app doesn't, so give your users a way out. The starter kits already do, in `resources/js/components/error-boundary.tsx`.

In React, put an error boundary around Inertia's app:

```tsx title="resources/js/components/error-boundary.tsx"
import { router } from '@inertiajs/react';
import { Component, type ReactNode } from 'react';

export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
    state = { failed: false };

    private failedUrl = '';
    private stopListening = () => {};

    static getDerivedStateFromError() {
        return { failed: true };
    }

    componentDidMount() {
        // React would start Inertia again at the first page it showed, so load the next page in full.
        this.stopListening = router.on('navigate', () => {
            if (this.state.failed && location.href !== this.failedUrl) {
                location.reload();
            }
        });
    }

    componentDidCatch(error: Error) {
        this.failedUrl = location.href;
        // Report the error to your error tracker here.
        console.error(error);
    }

    componentWillUnmount() {
        this.stopListening();
    }

    render() {
        if (!this.state.failed) {
            return this.props.children;
        }

        return (
            <main role="alert">
                <h1>Something went wrong</h1>
                <button onClick={() => location.reload()}>Try again</button>
                <a href="/">Home</a>
            </main>
        );
    }
}
```

The `navigate` listener matters: without it, a tap on another tab would leave the error on the screen. Then wrap the app in `withApp`:

```tsx title="resources/js/app.tsx"
import { createInertiaApp } from '@inertiajs/react';
import { ErrorBoundary } from '@/components/error-boundary';

createInertiaApp({
    withApp(app) {
        return <ErrorBoundary>{app}</ErrorBoundary>;
    },
    // ...
});
```

If your `app.tsx` has a `setup` function instead, as with Inertia 2, wrap the `<App {...props} />` that it renders.

In Vue, the rest of the app keeps running after an error, so a screen over the page is enough. Add one that goes away when another page opens:

```ts title="resources/js/error-screen.ts"
import { router } from '@inertiajs/vue3';

export function showErrorScreen() {
    const failedUrl = location.href;
    const screen = document.createElement('div');
    screen.setAttribute('role', 'alert');
    screen.style.cssText = 'position: fixed; inset: 0; z-index: 50; background: Canvas; color: CanvasText';
    screen.innerHTML = `
        <h1>Something went wrong</h1>
        <button onclick="location.reload()">Try again</button>
        <a href="/">Home</a>
    `;
    document.body.append(screen);

    const stopListening = router.on('navigate', () => {
        if (location.href !== failedUrl) {
            stopListening();
            screen.remove();
        }
    });
}
```

If your Content Security Policy forbids inline scripts, add the button's listener with `addEventListener` instead of `onclick`.

Show it from `app.config.errorHandler`. Vue calls this handler for every error, also one in a click handler that leaves the page intact, so check where the error came from:

```ts title="resources/js/app.ts"
import { createInertiaApp } from '@inertiajs/vue3';
import { showErrorScreen } from '@/error-screen';

createInertiaApp({
    withApp(app) {
        app.config.errorHandler = (error, component, source) => {
            // Report the error to your error tracker here.
            console.error(error);

            // Vue names the source in development. In a build it gives a link that ends in a number.
            if (/^(setup|render) function$|#runtime-[01]$/.test(source)) {
                showErrorScreen();
            }
        };
    },
    // ...
});
```

To hear about these errors from your users, set up [Crash Reporting](/crash-reporting/).

This covers errors in your page's own code. For an error on your server, see [Showing an Error Page](/laravel-server/#showing-an-error-page).

## The Tauri CLI Isn't Installed

The `tauri::not_installed` error means the Tauri CLI that `init` added to your `package.json` file hasn't been installed yet, which usually happens on a fresh clone. Install your project's dependencies:

```sh
npm install
```

If your project doesn't list `@tauri-apps/cli` at all, add it yourself:

```sh
npm install --save-dev @tauri-apps/cli@^2
```

## A Build or a Dev Process Fails

When a build fails, `lairport` shows the last errors in the output and names the file with all of it. The logs are in `target/lairport/logs`, such as `build-android.log`. The `dev` command keeps one for each process it runs, such as `dev-server.log`, `dev-vite.log` and `dev-android.log`. The five newest logs of each name stay, so the one before `build-android.log` is `build-android.1.log`. Lairport puts `***` in place of the passwords and tokens it knows from your environment and your `.env` file, but read a log before you share it.

When Lairport recognizes the cause of a failed build, the error has a code of its own, listed below. Any other failure is `process::failed`, and the reason is in the log.

If a process that `dev` runs stops with an error, `dev` stops the others and ends with `dev::process_failed`. The message names the process, such as `server`, and the cause if it's one of those below. Fix the error in that process's log, then start `dev` again.

### The Android SDK Licenses Aren't Accepted

The `build::licenses_not_accepted` error means Gradle can't install the SDK packages your app needs until you accept their licenses. Read and accept them with the SDK's own tool, or in Android Studio's SDK Manager:

```sh
sdkmanager --licenses
```

If your shell doesn't find `sdkmanager`, `lairport doctor android` shows the command with its full path.

### The Disk Is Full

The `build::disk_full` error means there's no space left on the disk. Free some space, then build again. The largest folder is often `target/mobile-build`, which you may [delete](#the-mobile-build-folder-is-too-large).

### The Android NDK Isn't Found

The `build::no_ndk` error means the Android NDK isn't installed, or `NDK_HOME` points to a folder without one. If you set `NDK_HOME`, point it at an NDK you have, or unset it to use the newest one in your SDK. If there's none in your SDK, this command shows how to install it:

```sh
lairport doctor android
```

### The Upload Key's Password Is Wrong

The `build::wrong_keystore_password` error means the password doesn't open your Android upload key. Correct `storePassword` and `keyPassword` in `~/.lairport/keystores/<app.id>.properties`. If `ANDROID_KEYSTORE_PASSWORD` or `ANDROID_KEY_PASSWORD` is set, such as in CI, it replaces the one in the file, so correct or unset the variable.

### Gradle Finds No JDK

The `build::no_jdk` error means there's no JDK for Gradle to run with, or `JAVA_HOME` points to a folder without one. Install JDK 17 or newer, or set `JAVA_HOME` to the JDK that comes with Android Studio. `lairport doctor android` checks the one it finds.

### Xcode Has No Team or Provisioning Profile

The `build::no_signing_profile` error means Xcode can't sign your app. Set your Apple team ID in `lairport.toml`:

```toml title="lairport.toml"
[ios]
team_id = "ABCDE12345"
```

Then add that team's Apple account in Xcode's settings, under **Accounts**, and build again.

### A Download Fails

The `build::download_failed` error means Gradle or Cargo can't reach the server it downloads packages from. Check your internet connection, your VPN and your proxy, then build again.

## Android Builds Fail With "Unresolved Reference 'TauriActivity'"

The Laravel Rust skeleton can share one Cargo build directory between every app on your machine. When two apps share it, Cargo may skip a step Tauri relies on, and the second app's Android build fails with `Unresolved reference 'TauriActivity'`.

`lairport` avoids this by giving each app its own build directory, `target/mobile-build`, whenever it runs Tauri. However, if you set `CARGO_BUILD_BUILD_DIR` yourself, your value wins. If you see this error, make sure the variable isn't set in your shell, or point it at a directory inside your project:

```sh
export CARGO_BUILD_BUILD_DIR="$PWD/target/mobile-build"
```

## Android Builds Fail With "Failed to Copy tauri-api"

Now and then, an Android build fails while a plugin's build script copies Tauri's Android library into the plugin's own folder. Cargo reports a panic in a plugin's `build.rs`, such as `tauri-plugin-haptics`, with `failed to copy tauri-api to the plugin project` and `No such file or directory`. When an app builds for several Android targets, those copies can run into each other and lose a file. Apps with many native plugins see it more often. Your code isn't at fault, and updating the plugin doesn't help.

The `build` command recognizes this error and runs the build once more, which passes. If the second run fails the same way, run the build again yourself. A cloud build that fails this way doesn't use a build credit, so you may simply start it again from your dashboard or with `lairport build android --cloud`.

## App Styles Appear a Moment Late With SSR

If your controls show their web sizes for a moment before the `app:` styles apply, such as `app:min-h-11` touch targets, your app sets `data-app` from JavaScript while Inertia's server-side rendering is on. With `INERTIA_SSR=true`, the server's HTML paints before `resources/js/app.tsx` runs, so the attribute arrives a moment after the page appears.

To fix it, let the root view set the attribute. Remove the `dataset.app` line from `resources/js/app.tsx`, then add `data-app` to the `<html>` tag in `resources/views/app.html` when the `native` prop says the page runs on a phone:

```html
<html{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %} lang="en">
```

The `native` prop comes from `HandleInertiaRequests`, which shares `native => lairport::Native::from(request)`. The hybrid starter kit's root view does this already.

## Live Camera Isn't Available in Dev

If `navigator.mediaDevices.getUserMedia` fails with a `NotAllowedError` or reports that it's undefined in `dev`, your page isn't running in a secure context. `dev` loads your pages over plain `http://` on your network address, which browsers don't treat as secure, so live camera and microphone streams are unavailable.

On an Android phone connected over USB, `dev android` loads the app from `127.0.0.1`, which is a secure context, so the stream works there. On an iPhone, build a release with `lairport build`, which loads your app from its `https://` server URL. A file input with `capture` works in `dev` too.

## The Camera Opens the Photo Picker

On Android 11 and later, a file input with `capture` opens the photo picker unless the app declares the camera intents. Make sure `lairport.toml` has a `camera` entry in its `permissions` section, then run `lairport sync`, which declares them, and build the app again.

## A Download Link Does Nothing on a Phone

A link to a file, such as an "Export CSV" button, saves the file in a browser, in the desktop app, and in an Android app built with Lairport 0.14 or later. Build an older Android app again with the newest version.

An iPhone doesn't save the file. Call `native.files.download` from the link there, as [Links to a File](/files/#links-to-a-file) shows.

If Android still saves nothing, look for the reason in the phone's log with `adb logcat -s Lairport`. A link to a `blob:` or `data:` address, which the page made itself, is one: write that file with [`native.files.write`](/files/#reading-and-writing-files).

## A PDF Stays Blank on Android

A browser shows a PDF in an `<iframe>`. Android's WebView can't, so the frame stays blank, and the phone saves the file to Downloads each time the page opens.

Draw the PDF in your page with a library such as [PDF.js](https://mozilla.github.io/pdf.js/), or give your user a [download link](/files/) instead of the frame.

## `window.print()` Does Nothing on Android

`window.print()` opens the print dialog in a browser. In an Android app it does nothing, because Android's WebView has no print dialog.

Make a PDF on your server instead, and pass it to [`native.share`](/sharing/). Your user can then send it to an app that prints.

## A Sign-In Popup Never Finishes

In the phone app, `window.open` and a link with `target="_blank"` open the page in the same view, and Back returns to yours. The new page has no `window.opener`, so a popup that answers your page with `postMessage` waits forever. Use a sign-in that redirects back to your site, as Socialite does, or the native sheets of [Social Sign-In](/social-sign-in/).

## Pages Can't Call Your Commands

If `native.invoke` fails because Tauri refuses the command, the command isn't in your app's permissions. Check that it's in a `tauri::generate_handler![...]` call under `apps/native/src`, then run `lairport sync`. The command then appears in `permissions/app-commands.toml`, and you can rebuild the app.

## Reverb Doesn't Start in Dev

When your `.env` file broadcasts through Reverb, `dev` starts a local Reverb server for you, but only under these conditions:

- `BROADCAST_CONNECTION` is exactly `reverb`.
- `REVERB_HOST` is unset, empty, `localhost`, `127.0.0.1`, or `0.0.0.0`. Any other host is treated as a remote server, such as Laravel Cloud's managed Reverb, and `dev` leaves Reverb alone.

`dev` reads each variable from your shell environment first, then from `.env`. Two ports are involved, and each defaults to 8080 when it's unset or empty:

- `REVERB_SERVER_PORT` is the port the Reverb server listens on. `dev` starts it with `reverb:start` on that port. If your `package.json` file has a `dev:reverb` script, `dev` runs that script instead, and the script decides the host and port.
- `REVERB_PORT` is the port your pages connect to through Echo. The banner shows it as `Reverb  ws://<host>:<REVERB_PORT>`. When you run `dev android` over USB, `dev` forwards this port to `REVERB_SERVER_PORT` on your phone, so the two may differ.

If a port isn't a number from 0 to 65535, `dev` stops with `dev::invalid_port`. When `dev` starts Reverb and `REVERB_SERVER_PORT` is already in use, it stops with `dev::port_in_use`, so change one of the ports in `.env`. For example, a `SERVER_PORT` of 8080 collides with Reverb's default.

If your `.env` file uses Reverb but your app's Cargo features don't include `reverb`, `dev` prints a warning that names the server port, and it neither starts nor forwards Reverb. Add `"reverb"` to the `laravel-rust` features in your `Cargo.toml` file to fix it. The warning also appears with `--dry-run`.

With `--no-server`, you run Reverb yourself, so `dev` doesn't start it. It still forwards `REVERB_PORT` over USB.

## A Build Fails Because `dev` Is Still Running

`build ios` and `build android` won't start while `dev` runs the app on that platform, since Tauri holds the build until `dev` stops. The error says `dev` is running, and the fix is to stop it with Ctrl+C in its terminal, then build again.

If you closed the terminal, or killed `dev` with `kill -9`, `dev` couldn't clean up its server, Vite and app processes. `build` then reports `build::dev_orphaned` and names the command that stops them, `kill -- <group>`. You may run that command, or run `lairport dev` for the same platform again. The new `dev` stops those leftover processes first, prints a line saying it did, then starts normally.

## The Mobile Build Folder Is Too Large

The `doctor` command warns when `target/mobile-build` is larger than 10 GB. Tauri builds each app in its own build folder, separate from the shared Cargo build folder that your Laravel Rust server uses, so mobile builds take up space of their own. `doctor --fix` never deletes anything, so empty the folder yourself:

```sh
rm -rf target/mobile-build
```

The next mobile build recompiles from scratch, which takes a few minutes.

## The Android Emulator Isn't Found

If you've set `XDG_CONFIG_HOME`, `avdmanager` creates your emulators under `$XDG_CONFIG_HOME/.android/avd`, but the emulator and Tauri look somewhere else. If `dev android` can't find an emulator you know exists, add the following line to your shell profile:

```sh
export ANDROID_AVD_HOME="$XDG_CONFIG_HOME/.android/avd"
```

The `doctor` command spots this for you:

```text
▲ Emulators  1 emulator in /home/taylor/.config/.android/avd, where the emulator does not look
    add `export ANDROID_AVD_HOME=/home/taylor/.config/.android/avd` to your shell profile; avdmanager put them there because XDG_CONFIG_HOME is set
```

## A Build Stops for a Missing Variable

If `sync`, `dev android`, or `build android` stops with `env::missing`, a value in `[android.meta_data]` uses a variable that isn't set. The error names the variable, such as `GOOGLE_MAPS_KEY`. Add it to your `.env` file, such as `GOOGLE_MAPS_KEY=`, or set it in the environment. A variable name with a space or another invalid character, such as `${GOOGLE MAPS}`, fails validation before anything is written.

## Xcode 27 Can't Link the Swift Plugins

If the iOS build fails with undefined symbols whose names start with `_init_plugin_`, your Rust toolchain is missing the `llvm-tools` component. Xcode 27 hides the entry points of your app's Swift plugins from Rust, and the build restores them with `llvm-objcopy` from `llvm-tools`. The `doctor` command reports this as a missing check, and you may add the component with this command:

```sh
rustup component add llvm-tools
```

## iOS Builds Fail on Linux or Windows

The `native::needs_macos` error means you tried to run or build the iOS app on a machine without macOS. Apple only ships Xcode for macOS, so native iOS work needs a Mac. You can still preview your pages on an iPhone's browser with `lairport dev`. The [running your app](/running/#developing-without-a-mac) documentation explains what works without a Mac.

## Server Builds Fail Running `lairport registry-token`

This error means your server's build reads the registry of the paid plugins, on a host that doesn't have `lairport`, such as Laravel Cloud. Cargo then fails with ``credential provider `cargo:token-from-stdout lairport registry-token` failed`` and `No such file or directory`.

Run `lairport sync` on your machine. It gives `apps/native` its own Cargo workspace, and puts the registry in `apps/native/.cargo/config.toml`, so your server's build never reads it. Commit the files it changes, including both `Cargo.lock` files, and deploy again.

If `sync` warns that `apps/native` stays in your server's workspace, add both of these variables to the server's build environment, with a "Paid plugins only" API token from your dashboard:

```sh
CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER=cargo:token
CARGO_REGISTRIES_LAIRPORT_TOKEN=lrm_...
```

The `Server build` check of `lairport doctor` tells you which of the two your app needs. [Keep the Server's Build Independent](/native-plugins/#keep-the-servers-build-independent) explains both, and how to build without a token.

## Cargo Gets No Token for the Paid Plugins

Cargo asks `lairport registry-token` for the token that downloads paid plugins. When that command stops, its error code says why.

The `paid::signed_out` error means this machine has no token. Run `lairport login`. In CI, set `LAIRPORT_CLOUD_TOKEN` to an API token with the "Paid plugins only" scope, as [Tokens for Servers and CI](/native-plugins/#tokens-for-servers-and-ci) explains. `lairport login` saves two tokens, one for cloud builds and one for Cargo, and `lairport logout` revokes both.

The `paid::unknown_index` error means your Cargo settings point the `lairport` registry at another address, and Lairport doesn't send your token there:

```text
ERROR paid::unknown_index

  × https://mirror.acme.com/index/ is not Lairport's plugin registry, so it gets no token
```

If you didn't mean to change it, remove `index` under `[registries.lairport]` in `apps/native/.cargo/config.toml`, or in the `.cargo/config.toml` at the root if your app has one workspace. Then run `lairport sync`. If the address is your own mirror of the registry, name it in the environment of each machine that builds the app:

```sh
LAIRPORT_REGISTRY_INDEX=https://mirror.acme.com/index/
```

## An APK Won't Install Over the App

If Android refuses an APK with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, the app on the phone was signed with a different key, such as a local build when you install one from Lairport Cloud. Uninstall it once, which also deletes its data on the phone, then install the new one:

```sh
adb uninstall com.acme.receipts
```

## Android Release Builds Need an Upload Key

The `build::no_upload_key` error means `build android --release` couldn't find your upload key. The [releasing to the stores](/releasing-to-the-stores/#creating-your-upload-key) documentation explains how to create one and where it goes.

## The Server Rejects the Header

If your server reports an error in `lairport.toml` for a `[header]` or `[[menu]]` table, the `lairport` crate in your application is older than the native header. The header needs `lairport` 0.2.1 or newer. Move your app to the current crate, `lairport-laravel`, then update the lock file:

```sh
lairport upgrade

cargo update -p lairport-laravel
```

Any other error from the server points at the line in `lairport.toml` to fix. Run `lairport config check` to see the same errors on your machine, with the fix for each.

## Next Steps

If your problem isn't on this page, ask in [GitHub Discussions](https://github.com/lairport/lairport/discussions), with the error's code and the last lines of its log. [Running Your App](/running/) and [Building Your App](/building/) explain the commands on this page in full.
