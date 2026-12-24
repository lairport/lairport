# Running Your App

## Introduction

While you build your app, there are three ways to see it on a phone. Each one trades setup for how much of the native app you can test, so it's worth knowing which to reach for:

| | Browser | Simulator | Device |
| --- | --- | --- | --- |
| Command | `dev` | `dev ios`, `dev android` | The same, with a phone connected |
| Needs Xcode or Android SDK | No | Yes | Yes |
| Without a Mac | iPhone and Android | Android only | Android only |
| Live reload of your pages | Yes | Yes | Yes |
| Server changes | Reload the page | Pull down or relaunch | Pull down or relaunch |
| Native plugins | No | Yes | Yes |
| Native splash and icon | No | Yes | Yes |

To run your app in a window on this computer instead, see [Running on Your Computer](#running-on-your-computer).

## Previewing in a Phone's Browser

The quickest way to see your app on a phone is the `dev` command with no platform:

```sh
lairport dev
```

The `dev` command starts your server, queue worker, and Vite on your network address, then prints a QR code. Scan it with your phone's camera, and your app opens in the phone's browser. Your phone must be on the same network as your computer; if the page doesn't load, see [troubleshooting](/troubleshooting/#your-phone-cant-reach-the-dev-server).

If your `.env` file broadcasts through a local Reverb server, `dev` starts that server too. See [troubleshooting](/troubleshooting/#reverb-doesnt-start-in-dev) for the conditions.

This preview needs nothing but a phone on the same network, so it's a great way to check layouts and flows on a real screen, even from Linux or Windows. However, it is a browser, not your native app. Native plugins aren't available, so `native.isNative()` returns `false` and each `@lairport/core` call uses its web fallback or does nothing.

> **Note**
>
> To try native features, run your app in a simulator, an emulator, or on a device with `lairport dev ios` or `lairport dev android`.

### The QR Code and the Preview Link

The QR code holds your app's address, and you may scan it in two ways:

- **With your phone's camera**, to open your app in the phone's browser.
- **From the connect screen of a development build**, to open it in your own native app. `lairport build --profile development` makes one, as [Build Profiles](/building/#build-profiles) describes. It has your own plugins and Rust commands.

Below the code, `dev` prints a link for invited testers of Lairport Preview. Lairport Preview is our own Android app, which opens the server you are developing, so you can try native features before you build an app. It is in a closed test on Google Play, so only testers we have invited can install it today, and it isn't available for iPhone yet. If you aren't a tester, you may ignore the link.

Lairport Preview comes with a fixed set of Lairport's plugins, paid ones included. It doesn't have your own Rust commands, your custom plugins, or your native screens, and it keeps its own tabs and header. When your app needs those, use a development build.

The `dev` command prints the code and the link only when you name no platform.

## Who Can Reach Your App

While `dev` runs, it opens your app to the network only when a phone needs that. In the other modes, your server, Vite, and Reverb listen on `127.0.0.1`, where only this computer reaches them:

| Command | Address the app loads | Who can reach the server and Reverb | Who can reach Vite |
| --- | --- | --- | --- |
| `dev` | Your network address | Anyone on your network | Anyone on your network |
| `dev android`, with an emulator or a phone over USB | `127.0.0.1` | This computer and that device | This computer and that device |
| `dev ios`, in a simulator | `127.0.0.1` | This computer | This computer |
| `dev ios`, on an iPhone | Your network address | Anyone on your network | Anyone on your network |
| `dev desktop` | `127.0.0.1` | This computer | This computer |
| Any of them with `--host <address>` | That address | Anyone on your network, unless the address is this computer's own, such as `127.0.0.1` | The same |
| Any of them with `--tunnel`, `--url`, or a saved tunnel address | The tunnel's address | Anyone with the address reaches the server. Reverb stays on this computer, and on an Android phone over USB | Vite's server doesn't run |

If you pass `--no-server`, you start the server yourself, so your own settings decide who can reach it. To see the address and the commands before anything starts, add the `--dry-run` option:

```sh
lairport dev --dry-run
```

On a network address, anyone on the network can open your app and its frontend files while `dev` runs. The `sync` command, which `dev` runs for you, adds a `server.fs.deny` list to your Vite config that keeps the rest of your project private. With it, Vite refuses to serve:

- `.env` files, certificates, and signing keys.
- Rust source, `Cargo.toml`, `Cargo.lock`, and `lairport.toml`.
- SQLite databases, and everything under `storage/app`, `storage/logs`, and `storage/framework`.
- Firebase's `google-services.json` and `GoogleService-Info.plist`, `.npmrc`, `.yarnrc.yml`, and the `.git` folder.

Vite still serves your project's other files, so keep secrets out of them. If your Vite config already has `server.fs` options, `sync` leaves them as they are, and `lairport doctor` tells you when Rust files aren't covered. On a network you don't trust, connect an Android phone over USB instead.

## Previewing from Another Network

The QR code works only when the phone is on the same network as your computer. If your phone is somewhere else, such as on mobile data, pass the `--tunnel` option to `dev`. It reaches your app at a public HTTPS address that works from anywhere:

```sh
lairport dev --tunnel
```

If you would like to choose the tunnel program yourself, name it after the option. You may use `cloudflared` for its quick tunnels, which need no account, or `expose` for Expose, the tunnel behind Herd's and Valet's `share`:

```sh
lairport dev --tunnel cloudflared
```

Install `cloudflared` or Expose first. Without either one, `dev` stops and names the program to install, with the error code `dev::tunnel_missing`. A tunnel can also fail to start, with `dev::tunnel_failed`, in which case the message says what to check.

When `dev` starts your server, it sets `APP_URL` to the tunnel's address, so redirects and links work through the tunnel. If you run with `--no-server` and start your own server, set `APP_URL` in `.env` to the address `dev` prints.

A tunnel reaches a single port, so `dev` builds your assets and rebuilds them when you save a file, instead of serving them through Vite's development server. To see a change on your phone, pull down to refresh the page. The `--tunnel` option conflicts with `--host`, because the tunnel replaces it.

Anyone with the tunnel's address can open your development server while the command runs, so stop `dev` when you have finished testing. For an address that stays the same, see [Using Your Own Tunnel](#using-your-own-tunnel).

## Using Your Own Tunnel

> **Caution**
>
> The `[dev]` `url` key and the `--url` option are alpha, so they may change before 1.0.

A quick tunnel from `--tunnel` gets a new address each time `dev` starts, and the address stops working when `dev` stops. If you would like an address that stays the same, such as `https://dev.acme.com`, you may bring your own tunnel and tell `dev` its address with the `url` key under `[dev]` in your `lairport.toml` file:

```toml title="lairport.toml"
[dev]
url = "https://dev.acme.com"
```

Then run `dev` as usual. It loads your app from that address and starts no tunnel, so keep your tunnel running beside it, forwarding to your server's port, which is 8000 unless `dev.port` or `SERVER_PORT` says otherwise. As with `--tunnel`, `dev` sets `APP_URL` to the address and rebuilds your assets when you save a file. Once your server is ready, `dev` requests the address and warns you if your app doesn't answer there. To use an address for a single run, you may provide the `--url` option instead:

```sh
lairport dev --url https://dev.acme.com
```

If each developer on your team runs their own tunnel, keep `dev.url` out of `lairport.toml` and set your address in `.env` instead, where it's yours alone. The `profiles` command writes it for you:

```sh
lairport profiles set development --url https://dev.acme.com
```

That saves `LAIRPORT_DEV_URL=https://dev.acme.com` in your `.env` file, which wins over `dev.url`. Passing `--tunnel` still opens a quick tunnel, even when one of them is set, and passing `--host` serves on that address instead, so a flag always wins for the run you pass it to. Because your address stays the same, development builds offer it first on their connect screen, and a profile's build may load it too, such as for a few days of testing with a staging profile, as [Build Profiles](/building/#build-profiles) describes. Your Lairport Cloud dashboard shows the address on its Build profiles page, where you may use it in a profile.

Any tunnel that gives this machine a lasting HTTPS address works. The sections below set up three common ones.

### Tunnels in a Container

With a tunnel, your server listens on `127.0.0.1`. Inside a container, that address is the container itself, so a tunnel program that runs there can't reach your server. On Linux, give the container your computer's network, such as with `docker run --network host`.

If you can't, run the server yourself on every network interface, then start `dev` with the `--no-server` option. Run each of these commands in a terminal of its own, with your tunnel's address as `APP_URL`:

```sh
SERVER_HOST=0.0.0.0 SERVER_IDLE_TIMEOUT=0 APP_URL=https://dev.acme.com npm run dev:server

npm run build -- --watch

lairport dev --no-server
```

The `SERVER_IDLE_TIMEOUT` variable keeps the server from closing connections that the tunnel still uses, as `dev` does for a server it starts.

This opens your server to your whole network as well. The tunnel's requests then come from the container's address, so [trust it as a proxy](/troubleshooting/#forms-fail-through-a-tunnel), or forms fail. The `--host` option doesn't help here: `dev` refuses it beside `--url`, and with a saved address it makes `dev` ignore your tunnel.

### Cloudflare Named Tunnels

A named tunnel serves a hostname on a domain you have on Cloudflare. Create it once with `cloudflared`, and point a hostname at it:

```sh
cloudflared tunnel login
cloudflared tunnel create acme-dev
cloudflared tunnel route dns acme-dev dev.acme.com
```

Then run the tunnel while you develop:

```sh
cloudflared tunnel run --url http://127.0.0.1:8000 acme-dev
```

### Tailscale Funnel

Tailscale Funnel serves your machine at its `ts.net` name, such as `https://laptop.tail1234.ts.net`, once Funnel is turned on for your tailnet. Start it with your server's port:

```sh
tailscale funnel --bg 8000
```

Then set `dev.url` to the address it prints.

### ngrok Static Domains

Every ngrok account includes one static domain, such as `acme-dev.ngrok-free.app`, which you find in the ngrok dashboard. Start ngrok with it and your server's port:

```sh
ngrok http --url=acme-dev.ngrok-free.app 8000
```

Then set `dev.url` to `https://acme-dev.ngrok-free.app`.

Anyone with your tunnel's address can open your development server while it runs, so stop the tunnel when you have finished testing, or protect it with your provider's access controls.

## Running in a Simulator or Emulator

> **Note**
>
> Running in the iOS simulator is beta. The Android emulator is alpha.

To run your real native app, pass the platform to the `dev` command:

```sh
lairport dev ios

lairport dev android
```

The first run creates the Xcode or Gradle project and compiles the app, which can take several minutes. After that, the app opens in the iOS simulator or Android emulator, pointed at the server on your machine.

With no `--device` option, `dev` uses the phone you have connected, as [Running on a Device](#running-on-a-device) describes. When there is no iPhone, `dev ios` uses the simulator that is already running, or starts one. In a terminal, it asks which one to start. When there is no Android device, `dev android` offers to start one of your emulators.

From then on, changes to your Inertia pages appear within a few seconds through Vite, just as they do in a browser. If you change Rust code in `apps/native`, Tauri rebuilds and relaunches the app for you.

Sessions, login, forms and file uploads all work in `dev` on a device, just as they do in a release build.

> **Caution**
>
> On an iPhone, `dev` loads your pages from your computer's network address over plain `http://`, which browsers don't treat as a secure context. So `getUserMedia`, which opens a live camera or microphone stream, is unavailable there. It works in release builds. An Android phone connected over USB doesn't have this limit, and a file input with `capture` works everywhere. To record audio during `dev` on an iPhone, use [`native.microphone`](/microphone/), which records in the app itself.

Changes to your Laravel Rust server work a little differently. When you edit a Rust file, `dev` restarts the server, and the open page reloads through Laravel Rust's own `/_laravel/reload` stream. On a phone over USB, an edited route appeared about five seconds after the restart, without a full reload or a relaunch. If you change `lairport.toml`, such as enabling a plugin or adding a permission, stop `dev` and start it again so the native project picks up the change.

The iOS simulator only runs on a Mac with Xcode. The Android emulator runs on macOS, Linux, and Windows, using the Android SDK's emulator.

If no emulator is running, pass `--device emulator`. The `dev` command starts one, waits for it to boot, opens your app in it, and stops it again when `dev` stops. You may also pass a stopped emulator's own name, such as `--device lairport_pixel`. When you have several emulators, set the one `dev` starts with the `emulator` key under `[dev]` in your `lairport.toml` file. On iOS, `--device simulator` uses a simulator even when an iPhone is connected:

```sh
lairport dev android --device emulator

lairport dev ios --device simulator
```

If you don't have an Android emulator yet, `lairport emulator create` makes one from the newest system image the Android SDK has. The `doctor` command suggests it when there is none.

The `dev` command shows your app's own logs and the device's warnings and errors. To see everything Gradle and the device print, pass the `--verbose` option.

## Running on a Device

To run on a phone, connect it to your computer and pass its platform to `dev`. If it's the only one connected, `dev` uses it. With several devices connected, `dev` stops and lists them, so provide the `--device` option with the one you want:

```sh
lairport dev android --device "Pixel 9"
```

The option takes a device's name, a part of its name, such as `--device pixel`, or its ID. Letter case in a name doesn't matter. The `lairport devices` command lists the names and IDs of your simulators, your emulators, and the iPhones, iPads, and Android phones that are connected:

```sh
lairport devices
```

### Android Phones

For Android, plug the phone in over USB and allow USB debugging when it asks.

If a release build of your app, or a build with a higher build number, is already installed on the phone, `dev android` stops before it builds. It prints the `adb uninstall` command to remove the installed app. Be aware that uninstalling also deletes the app's data on the device.

When a phone or emulator is connected this way, `dev` forwards the server and Vite ports with `adb reverse`, so the app loads from `127.0.0.1` and works even on Wi-Fi that isolates devices. If the cable comes loose, `dev` says that the phone disconnected, and forwards the ports again once you reconnect it. The forwards are removed when `dev` stops. To use the network instead, pass `--host` with this computer's address.

### iPhones

> **Caution**
>
> We have checked `dev ios` only in the simulator so far, not on a connected iPhone. If something doesn't work on yours, please tell us in [GitHub Discussions](https://github.com/lairport/lairport/discussions).

For an iPhone, you'll need a Mac and an Apple Developer team, since every app on an iPhone must be signed. Add your team ID to `lairport.toml`:

```toml title="lairport.toml"
[ios]
team_id = "ABCDE12345"
```

Then prepare the iPhone, once for each phone:

1. Connect the iPhone to your Mac with a cable, unlock it, and tap **Trust** when it asks. Until you do, `dev ios` doesn't choose it.
2. On the iPhone, turn on **Developer Mode** in **Settings**, under **Privacy & Security**, and restart the phone when it asks. If you don't see the setting, open Xcode while the iPhone is connected.
3. Connect the iPhone to the same network as your Mac. Even with a cable, the app loads your pages over the network.

Now run `dev ios`:

```sh
lairport dev ios
```

The first time the app opens, iOS asks whether it may find devices on your local network. Tap **Allow**, since the app can't load your pages without it. If you refused, turn your app on in **Settings**, under **Privacy & Security**, then **Local Network**, and open the app again.

If the page still doesn't load, use a tunnel, which needs neither the permission nor the same network:

```sh
lairport dev ios --tunnel
```

Without a tunnel, `dev ios` on an iPhone needs Tauri CLI 2.9 or later and `tauri-utils` 2.8 or later. With an older one, `dev` stops with `dev::old_tauri` and shows the command that updates it.

The `lairport screenshot` and `lairport verify` commands can't use an iPhone. On iOS, they need a simulator, which `lairport dev ios --device simulator` starts.

## Running on Several Platforms at Once

To see your app on more than one platform, name them all in one command. The apps share one server and one Vite, so a page you save changes in all of them:

```sh
lairport dev ios android
```

You may add `desktop` as well. To choose the devices, pass `--device` once for each phone platform. Here `simulator` is for iOS, and `emulator` for Android:

```sh
lairport dev ios android --device simulator --device emulator
```

All the apps load the same address. In simulators, in emulators, on Android phones over USB, and on the desktop, that is `127.0.0.1`. As soon as one of them is an iPhone, or you pass `--host`, every app loads your computer's network address, where live camera and microphone streams are off, on the Android phone too. Run `lairport dev android` alone to use them.

With several platforms, each app is built in its own folder under `target/mobile-build`. So the first such run builds every app again, which takes time and disk space. If you close the desktop window, `dev` stops for the phones too.

## Running on Your Computer

> **Caution**
>
> Running as a desktop app is alpha, at your own risk.

To run your app as a desktop app on macOS, Windows, or Linux, run `dev desktop`. It opens the app in a resizable window on this computer, and the window reloads when you change your pages:

```sh
lairport dev desktop
```

The app is served on `127.0.0.1`, so only this computer can reach it. The desktop uses the same `lairport.toml` and pages as your phone app. Plugins that also run on the desktop, such as the clipboard, dialog, and notification plugins, work as they do on a phone. Haptics and the scanner do nothing on the desktop, as in a browser, and biometrics work only with Touch ID on a Mac. Check `native.isDesktop()` before you call them, or read `native.platform()` to tell `'macos'`, `'windows'`, and `'linux'` apart.

## Developing Without a Mac

Apple only ships Xcode and the iOS simulator for macOS, so on Linux and Windows you have fewer options for iOS:

- **Android:** everything works, including the emulator, devices, and release builds.
- **iPhone:** you may preview your pages in the phone's browser with `lairport dev`, but you can't run the native app, test native plugins, or build for the App Store.

A planned feature closes this gap: [cloud builds](/cloud-services/) will compile and sign your iOS app without a Mac. Until then, iOS work needs a Mac, whether your own, a borrowed one, or a hosted Mac in CI.

## Next Steps

Once your app runs on a phone, you may want to read these guides:

- [Building](/building/), to make development and release builds.
- [Desktop Apps](/desktop-apps/), for the desktop window and its installers.
- [Troubleshooting](/troubleshooting/), when a page or a device doesn't respond.
