# Building Your App

## Introduction

When you're ready to install your app on a device or send it to the stores, you may build it using the `build` command. Builds run on your own machine with Xcode or the Android SDK, so they're free and require no account with us:

```sh
lairport build ios --simulator

lairport build android
```

The first time you build for a platform, the `build` command creates the Xcode or Gradle project in `apps/native/gen`, generates every icon size from `resources/native/icon.png`, and applies your `lairport.toml`. Then it runs `tauri ios build` or `tauri android build` for you, using the Tauri CLI in your project's `node_modules`. You never need to open Xcode or Android Studio to get there.

## Building for iOS

Native iOS builds require a Mac with Xcode. If you're on another machine, you can still preview your app on an iPhone using `lairport dev`.

> **Caution**
>
> Building for iOS is beta. Building on your own Mac is at your own risk. Cloud builds for iOS, which run without a Mac, are coming soon.

### Building for the Simulator

Simulator builds don't need to be signed, which makes them the quickest way to try a release build. To build for the simulator, provide the `--simulator` option:

```sh
lairport build ios --simulator
```

Once the build finishes, the command tells you where to find your app:

```text
◆ Built Acme 1.0.0 (build 1) for iOS.
  apps/native/gen/apple/build/…/Acme.app
  Drag the .app onto a running simulator, or run `lairport dev ios` for live reload.
```

### Building for Devices and the App Store

To build for a physical device or for the App Store, your app needs to be signed with your Apple Developer team. First, add your team ID to the `ios` section of your `lairport.toml` file:

```toml title="lairport.toml"
[ios]
team_id = "ABCDE12345"
```

Then, build your app:

```sh
lairport build ios
```

When you're ready to upload to App Store Connect and TestFlight, add the `--release` option. This exports an `.ipa` signed for App Store distribution:

```sh
lairport build ios --release
```

## Building for Android

To build your Android app, pass `android` to the `build` command:

```sh
lairport build android
```

By default, you'll receive both an APK, which you may install directly on a device, and an AAB, which Google Play requires. If you only need one of them, you may provide the `--apk` or `--aab` option:

```sh
lairport build android --aab
```

To ship files in the Android app's `assets` folder, such as fonts or the `adi-registration.properties` file Google Play asks for when you register your package name, put them in `resources/native/android/assets`. The `sync` command copies them into the Android project, which every APK and AAB packs, and removes a copy once you delete its file. Lairport Cloud builds pick the folder up once they run Lairport 0.9.

### Building on Lairport Cloud

> **Note**
>
> Building on Lairport Cloud is stable for Android. Cloud builds for iOS are coming soon, so build iOS on a Mac for now.

If you don't have the Android SDK, or you would rather not build on your own machine, you may build on Lairport Cloud by providing the `--cloud` option:

```sh
lairport build android --cloud
```

The command packs your app, uploads it, builds it on our servers, streams the build log, and downloads the APK to `target/mobile-cloud`. When the APK is ready, the command prints a QR code: scan it with your Android phone's camera to install the app, as from the build's page in your dashboard. The link works without signing in for 24 hours. Packing leaves out `target`, `node_modules`, `apps/native/gen`, and `.git`, along with your `.env` files, except `.env.example`, and any key file, such as a `.jks`, `.keystore`, `.p12`, `.p8`, or `.pem` file. Sign in first with `lairport login`, because the build uses your Lairport account. In CI, you may set `LAIRPORT_CLOUD_TOKEN` to an API token from your dashboard instead. Each build uses one of your plan's bonus Android builds, or a credit once those run out. A build that fails in your app's own code gets its credits back up to 10 times a day and within a daily total of build minutes, and a failure on Lairport's side always does. [Refunds](/cloud-services/#refunds) has the minutes of each plan.

If you would like an AAB for Google Play, you may provide the `--aab` option. The `--release` option also produces an AAB, for the stores:

```sh
lairport build android --cloud --aab
```

Three more options adjust the build. The `--build-number` option sets the build number instead of `app.build`, and the stores reject a number they have already seen. Without it, a cloud build uses its build number in the dashboard (#4, #5, and so on), or `app.build` when that is higher, so each upload gets a new number. The `--environment` option builds with the variables of one of your dashboard's environments, such as `staging`, and the `--profile` option builds a variant of your app, as [Build Profiles](#build-profiles) describes. The `--no-wait` option starts the build and returns at once, so you can follow it in the dashboard.

Cloud builds are signed with your upload key. You may keep that key in Lairport Cloud, where it never leaves the cloud, by creating it there:

```sh
lairport credentials android create --cloud
```

Or you may send the key you already made on this machine, as [Creating Your Upload Key](/releasing-to-the-stores/#creating-your-upload-key) describes:

```sh
lairport credentials android push
```

Before a build of an app without a key in the cloud, the command says so and offers to create or send one. Without a key, a test key that Lairport Cloud keeps for your app signs the APK, so it installs on phones, but Google Play won't take it. An AAB comes back unsigned, with `-unsigned` in its file name. Once the app has an upload key, uninstall test builds from your phones before you install the next one. If the app already has a key in the cloud, both commands refuse, and you replace the key on the Signing page of your dashboard. Back up a cloud key from that page too.

If an upload is interrupted, run the same command again. It resumes where it stopped, as long as your app packs to the same bytes.

The command names the fix for each problem it finds. These are the ones you are most likely to meet:

| Message | What to do |
| --- | --- |
| Not signed in | Run `lairport login`, or set `LAIRPORT_CLOUD_TOKEN` in CI. |
| No credits left | Buy a credit pack, or upgrade your plan. |
| Too large for your plan | Remove what the build doesn't need. The free plan uploads up to 500 MB. |
| The app uses laravel-rust 0.1 | Upgrade to `laravel-rust` 0.5 first, as [Upgrading](/upgrading/) explains. |
| Cloud builds are for Android only for now | Build iOS on a Mac for now. |
| `server.url` is `localhost` | Set `server.url` in `lairport.toml` to your production URL. |
| The app already has a key in the cloud | Replace it on the Signing page of your dashboard. |

#### Pulling the Agent's Changes

The Agent page of your dashboard reviews your app and applies the native features you pick, such as an offline page or a tab bar. Each run that applies them builds an APK to try, which Builds lists as Agent #2, #3, and so on. For an app linked to a GitHub repository, Save to repo opens a pull request with the changes. For an app you build from the CLI, you may pull them into your checkout instead:

```sh
lairport agent pull 2
```

The command writes the files the agent added or changed and deletes the ones it removed, as uncommitted changes, so you can review them with `git diff` and then commit them. It won't replace a file that has uncommitted changes of yours unless you provide the `--force` option, and the `--dry-run` option lists the changes without writing anything. If your checkout has moved on since the commit the run started from, the command warns you, because the agent's files replace yours.

## Building for Desktop

To package the app as an installer for this computer, provide the `desktop` platform to the `build` command:

```sh
lairport build desktop
```

The command writes the installers for the system you run it on, as [Desktop Apps](/desktop-apps/) describes. If you would like the Linux and Windows installers without their build tools, you may build them on Lairport Cloud by providing the `--cloud` option. That is alpha, and [Building the Installers on Lairport Cloud](/desktop-apps/#building-the-installers-on-lairport-cloud) explains it.

## Build Profiles

A profile builds a variant of your app from the same code, such as a staging app that loads your staging server and installs beside the production app. You define one in `lairport.toml` with the keys it changes, written as they are in the rest of the file:

```toml
[profiles.staging]
app.id = "com.acme.app.staging"
app.name = "Acme Staging"
server.url = "https://staging.acme.com"
```

Then build with it by providing the `--profile` option:

```sh
lairport build android --profile staging
```

The profile's keys replace the file's own for that build, and every other key stays as it is. A profile is checked like the rest of `lairport.toml`, so a misspelled key or a bad value is reported at the profile's line. A different `app.id` gives the variant its own place on the phone; on iOS, it needs its own provisioning profile too.

You may also keep profiles in your Lairport Cloud dashboard, under Build profiles, so changing a staging URL needs no commit. A cloud build names one the same way, with `lairport build android --cloud --profile staging`, or from New build and automations. A cloud build with a profile also uses the dashboard environment of the same name, when there is one, unless `--environment` names another. A profile may live in `lairport.toml` or in the dashboard, not both.

Three profiles are built in: `production`, `development`, and `staging`. The `production` profile is your `lairport.toml` file as it is, so release and store builds load its `server.url`. A build with the `development` profile loads no server of its own. It opens on a connect screen, where you scan the QR code `lairport dev` prints, type an address, or pick a server you opened before:

```sh
lairport build android --cloud --profile development
```

Since nobody's address is built in, one development build serves your whole team: each person installs the same APK and scans their own `lairport dev`. It's still your app, with its own ID, its Rust commands, and its plugins. Because it can open any server, a development build never goes to a store, so `--release` and `--aab` refuse it with the error code `build::development_for_stores`. When you give the `development` profile its own `server.url`, in `[profiles.development]` or the dashboard, its builds load that server instead, like any other profile.

The connect screen offers your own address first. You may set it, and production's address, from the CLI without signing in:

```sh
lairport profiles set production --url https://acme.com
lairport profiles set development --url https://dev.acme.com
```

The first command rewrites `server.url` in your `lairport.toml` file. The second saves the address as `LAIRPORT_DEV_URL` in your `.env` file, so it's yours alone, such as your own tunnel's from [Using Your Own Tunnel](/running/#using-your-own-tunnel). The connect screen offers it first, then the team's shared address, `url` under `[dev]`.

If you would also like development builds started from the dashboard to offer your address, you may provide the `--cloud` option, which saves it as the app's dev URL in Lairport Cloud as well:

```sh
lairport profiles set development --url https://dev.acme.com --cloud
```

The `staging` profile loads a server for changes you haven't merged yet. Point a staging server, such as a Laravel Cloud environment, at the `lairport/staging` branch of your repository, then give the profile its address:

```sh
lairport profiles set staging --url https://staging.acme.com
```

From then on, each dashboard agent run pushes every suggestion it applied to `lairport/staging`, replacing the last run's, and builds its APK with the `staging` profile. Once your server deploys the branch, the APK has the run's pages and server code as well as its native changes, so you can try everything on a phone before you merge a single pull request. The staging app is `<app.id>.staging`, named `<app.name> Staging`, so it installs beside your production app; set `app.id` or `app.name` in the profile to change them. Without a staging server, the run's APK loads production, which has none of the unmerged page or server changes.

Through Lairport 0.10, this profile was called `preview`, and its branch `lairport/preview`. The old name still works everywhere, and means `staging`. Point your staging server at `lairport/staging`, which agent runs push to from now on.

If `server.url` is still `localhost` when you build an APK on Lairport Cloud, the command makes a development build and says so, whether or not you're at a terminal. A store build needs your production server, so in a terminal the command asks for its address and saves it as `server.url`, and without one it stops with `build::local_server_url`. The address you enter must be your server's public address.

Everything the dashboard does with profiles and environments, the CLI does too, so a script or a coding agent needs no browser. The `profiles set` command creates a profile or changes its keys, and checks them against `lairport.toml` before it saves them:

```sh
lairport profiles set staging --url https://staging.acme.com app.id=com.acme.app.staging
```

The `environments set` command creates an environment or sets its variables. With the `--secret` option, a name given without a value reads its value from standard input, so the secret stays out of your shell history:

```sh
lairport environments set staging API_URL=https://staging.acme.com
echo "$SENTRY_AUTH_TOKEN" | lairport environments set staging SENTRY_AUTH_TOKEN --secret
```

Run `lairport profiles` or `lairport environments` to list them, with the environment each profile pairs with, `unset` to remove keys, and `delete` to delete one. Without a terminal, `delete` needs the `--force` option.

A build may load a quick tunnel's address from `lairport dev --tunnel`, such as a `*.trycloudflare.com` or `*.sharedwithexpose.com` address, which is handy for trying a build on a phone for a few hours. Those addresses stop working when `dev` stops, and the next run gets a new one, so `build` warns you. For builds you share, point a profile at a server that stays up instead, such as a Laravel Cloud preview environment, or your own tunnel's lasting address from [Using Your Own Tunnel](/running/#using-your-own-tunnel), which builds may load without a warning. A store build, with `--release` or `--aab`, would break for everyone who installs it, so `build` refuses a quick tunnel there.

## Build Numbers

The App Store and Google Play reject a build number they have already seen, so every upload needs a new one. Usually, you raise `app.build` in your `lairport.toml` file before each upload:

```toml title="lairport.toml"
[app]
version = "1.2.0"
build = 8
```

In CI, it's often easier to derive the number from your pipeline. The `--build-number` option overrides `app.build` for a single build, without changing your `lairport.toml` file:

```sh
lairport build android --release --build-number 42
```

## Debug Builds

Release builds, and every build without `--debug`, always load your `server.url`, so that value should be your production URL. If you would like to test a build against your local server, or inspect it with the web inspector, you may build with the `--debug` option:

```sh
lairport build ios --simulator --debug
```

Since a release build is meant for the stores, the `--release` option can't be combined with `--debug`, `--simulator`, or `--apk`.

## Inspecting the Build

If you're curious what the `build` command is about to do, the `--dry-run` option prints each command it would run, then exits:

```sh
lairport build android --dry-run
```

Occasionally, you may need to pass an option straight to Tauri. Anything you place after `--` is passed to `tauri <platform> build` untouched:

```sh
lairport build android -- --target aarch64
```

Finally, `build ios` and `build android` won't start while `dev` is running the app on that platform, because Tauri holds the build until `dev` stops. Stop `dev` with Ctrl+C, then build again.

## Next Steps

When your app builds, [Releasing to the Stores](/releasing-to-the-stores/) covers the upload key, release builds, and uploads to Google Play and TestFlight. [Desktop Apps](/desktop-apps/) covers the installers for macOS, Windows, and Linux. [Running Your App](/running/) explains how to test each build on a device.
