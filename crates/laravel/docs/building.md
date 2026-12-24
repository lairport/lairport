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

The command packs your app, uploads it, builds it on our servers, streams the build log, and downloads the APK to `target/mobile-cloud`. When the APK is ready, the command prints a QR code: scan it with your Android phone's camera to install the app, as from the build's page in your dashboard. The link works without signing in for 24 hours.

Sign in first with `lairport login`, because the build uses your Lairport account. In CI, you may set `LAIRPORT_CLOUD_TOKEN` to an API token from your dashboard instead. Each build uses one of your plan's bonus Android builds, or a credit once those run out. A build that fails in your app's own code gets its credits back up to 10 times a day and within a daily total of build minutes, and a failure on Lairport's side always does. [Refunds](/cloud-services/#refunds) has the minutes of each plan.

If you would like an AAB for Google Play, you may provide the `--aab` option. The `--release` option also produces an AAB, for the stores:

```sh
lairport build android --cloud --aab
```

Three more options adjust the build. The `--environment` option builds with the variables of one of your dashboard's environments, such as `staging`, and the `--profile` option builds a variant of your app, as [Build Profiles](#build-profiles) describes. The `--no-wait` option starts the build and returns at once, so you can [follow it later](#following-and-downloading-builds). You don't need to pick a build number, because [Lairport Cloud does](#build-numbers-on-lairport-cloud).

#### What Gets Uploaded

The upload has every file that Git tracks, even one that an ignore rule matches, and every new file that no ignore rule covers. If your app isn't in a Git checkout, its own `.gitignore` files decide.

These files are never uploaded:

| Files | Why |
| --- | --- |
| `node_modules` and `.git` in any folder, and `target`, `apps/native/target`, and `apps/native/gen` | The cloud makes its own. |
| Files and folders whose name starts with `.env`, except `.env.example` | They may hold secrets. |
| Files that end in `.jks`, `.keystore`, `.p12`, `.p8`, `.pem`, `.key`, `.pfx`, `.mobileprovision`, or `.ppk` | They look like signing files or private keys. |
| `.netrc`, `.pypirc`, `id_rsa`, `id_ed25519`, `.cargo/credentials`, and `.cargo/credentials.toml` | They look like logins or private keys. |
| An `.npmrc` or `.yarnrc.yml` that holds a token or password | It holds a login. |
| A `.json` file under 64 KB with a Google service account key | It is a private key. |
| A symbolic link that leads outside the app, or to a file that isn't uploaded | It would lead nowhere in the cloud. |

Other symbolic links are uploaded as links. The command names each secret file and link it leaves out and says why, unless an ignore rule already covers it. To see the whole list before you build, add the `--dry-run` option. It prints each file, the ones it leaves out, and the size of the upload, and sends nothing:

```sh
lairport build android --cloud --dry-run
```

If your app installs packages from a private npm registry, name a variable in `.npmrc` where the token would be. The file then holds no login, so it is uploaded:

```ini title=".npmrc"
//registry.npmjs.org/:_authToken=${NPM_TOKEN}
```

Then save the token as a secret in an environment, and build with that environment:

```sh
echo "$NPM_TOKEN" | lairport environments set staging NPM_TOKEN --secret

lairport build android --cloud --environment staging
```

#### Building With Uncommitted Changes

A cloud build uses your files as they are, so changes you haven't committed build too. The command warns you about them, and the dashboard shows the build's commit "with uncommitted changes", so nobody takes the build for a clean one.

When you add `--submit` to send the build to Google Play, the command also asks whether to send the changes as they are. Where nobody can answer, such as in CI, it stops with `cloud::uncommitted_changes` before it uploads anything. If your CI job changes files on purpose, provide the `--allow-dirty` option:

```sh
lairport build android --cloud --submit --allow-dirty
```

#### Signing Cloud Builds

Cloud builds are signed with your upload key. You may keep that key in Lairport Cloud, where it never leaves the cloud, by creating it there:

```sh
lairport credentials android create --cloud
```

Or you may send the key you already made on this machine, as [Creating Your Upload Key](/releasing-to-the-stores/#creating-your-upload-key) describes:

```sh
lairport credentials android push
```

If the app already has a key in the cloud, both commands refuse, and you replace the key on the Signing page of your dashboard. Back up a cloud key from that page too.

Before a build of an app without a key in the cloud, the command says so and offers to create or send one. What happens without a key depends on the file you build:

- **An APK** is signed with a test key that Lairport Cloud keeps for your app. It installs on phones, but Google Play won't take it. Once the app has an upload key, uninstall test builds from your phones before you install the next one.
- **An AAB** can't be used without a key. In CI, the command stops with `cloud::no_upload_key` before it uploads anything.

If you want an unsigned AAB anyway, such as to sign it yourself, provide the `--allow-unsigned` option. The file has `-unsigned` in its name:

```sh
lairport build android --cloud --aab --allow-unsigned
```

#### Following and Downloading Builds

You don't need to keep the terminal open, or build again to get a file back. The `lairport builds` command lists your app's latest cloud builds with their numbers:

```sh
lairport builds
```

To see a build's log until it finishes and then download what it made, pass its number to `follow`. To download a finished build again, use `download`:

```sh
lairport builds follow 12

lairport builds download 12
```

Both save to `target/mobile-cloud`. If the build goes to Google Play, `follow` also waits for Google Play's answer. The `--platform` option looks at one platform's builds only, such as `lairport builds --platform desktop`.

If an upload is interrupted, run the same `build` command again. It resumes where it stopped, as long as your app packs to the same bytes. If the build had already started, the command follows it instead of starting and charging a second one.

#### Building on Lairport Cloud in CI

In CI, the exit code is `0` when the build worked and `1` when it failed. With `--submit`, it can also be `3`: Google Play hasn't answered after 20 minutes, and the submission goes on without the job.

The `--json` option prints the result for your scripts. In it, `build.refunded` is the number of credits you got back, and `submission` is what Lairport Cloud knows about the upload to Google Play. [Submitting from CI](/releasing-to-the-stores/#submitting-from-ci) lists every exit code, and the token your job needs.

#### Fixing a Refused Build

The command names the fix for each problem it finds. These are the ones you are most likely to meet:

| Code | What it means | What to do |
| --- | --- | --- |
| `cloud::not_signed_in` | You're not signed in, or your sign-in ended. | Run `lairport login`, or set `LAIRPORT_CLOUD_TOKEN` in CI. |
| `cloud::no_credits` | You have no credits left. | Buy a credit pack, or upgrade your plan. |
| `cloud::too_large` | The upload is too large for your plan. | Remove what the build doesn't need. The free plan uploads up to 500 MB. |
| `cloud::uncommitted_changes` | A build with `--submit` has uncommitted changes, and nobody can answer. | Commit them, or pass `--allow-dirty`. |
| `cloud::no_upload_key` | The AAB would be unsigned, and nobody can answer. | Create or send your upload key, or pass `--allow-unsigned`. |
| `cloud::key_exists` | The app already has a key in the cloud. | Replace it on the Signing page of your dashboard. |
| `cloud::download_failed` | The build finished, but its file didn't arrive whole. | Run `lairport builds download` with the build's number. |
| `build::local_server_url` | A store build loads a [server that only your machine or network reaches](#building-with-a-local-server). | Set `server.url` in `lairport.toml` to your production URL. |
| `project::url_credentials` | The address in `--url` or `LAIRPORT_DEV_URL` has a user name or password in it. | Use the address without them, such as `https://dev.acme.com`, because it ships inside the app. |
| `build::laravel_rust_outdated` | The app uses `laravel-rust` 0.1. | Upgrade to `laravel-rust` 0.5 first, as [Upgrading](/upgrading/) explains. |
| `build::cloud_ios_soon` | iOS cloud builds are coming soon. | Build iOS on a Mac for now. |

#### Pulling the Agent's Changes

The Agent page of your dashboard reviews your app and applies the native features you pick, such as an offline page or a tab bar. Each run that applies them builds an APK to try, which Builds lists as Agent #2, #3, and so on. For an app linked to a GitHub repository, Save to repo opens a pull request with the changes. For an app you build from the CLI, you may pull them into your checkout instead:

```sh
lairport agent pull 2
```

The command writes the files the agent added or changed and deletes the ones it removed, as uncommitted changes, so you can review them with `git diff` and then commit them. The `--dry-run` option lists the changes without writing anything.

If you made commits since the run started, the command merges the agent's changes with yours. It writes nothing at all in these cases, and names the files:

- **A file conflicts**, because you and the agent changed the same part of it, or one of you deleted it. The command stops with `agent::changed_since`, and shows how to pull the changes on a branch of their own and merge it with Git.
- **A file has uncommitted changes of yours.** The command stops with `agent::uncommitted_changes`. Commit or stash them, then run it again.

If you would rather have the agent's version, provide the `--force` option. It replaces your files, and any uncommitted changes in them are lost.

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
app.id = "com.acme.receipts.staging"
app.name = "Acme Staging"
server.url = "https://staging.acme.com"
```

Then build with it by providing the `--profile` option:

```sh
lairport build android --profile staging
```

The profile's keys replace the file's own for that build, and every other key stays as it is. A profile is checked like the rest of `lairport.toml`, so a misspelled key or a bad value is reported at the profile's line. A different `app.id` gives the variant its own place on the phone; on iOS, it needs its own provisioning profile too.

While it runs, a build with a profile writes the profile's values to the files in `apps/native`. When it ends, it puts your files back, also when the build fails or you press Ctrl+C, so you never commit the staging app's ID by accident. Your own uncommitted edits stay.

Each finished APK, AAB, and `.ipa` is kept in `target/lairport/builds/<profile>/<version>-<build>/`, so a staging build never replaces your last release. The `lairport-build.json` file beside it names the build's app ID, server, version, build number, and commit, and says whether files had uncommitted changes.

You may also keep profiles in your Lairport Cloud dashboard, under Build profiles, so changing a staging URL needs no commit. A cloud build names one the same way, with `lairport build android --cloud --profile staging`, or from New build and automations. A cloud build with a profile also uses the dashboard environment of the same name, when there is one, unless `--environment` names another. Keep each profile in one of the two places: `lairport profiles set` refuses a name that `lairport.toml` already defines.

Three profiles are built in: `production`, `development`, and `staging`. The `production` profile is your `lairport.toml` file as it is, so release and store builds load its `server.url`. A build with the `development` profile loads no server of its own. It opens on a connect screen, where you scan the QR code `lairport dev` prints, type an address, or pick a server you opened before:

```sh
lairport build android --cloud --profile development
```

Since nobody's address is built in, one development build serves your whole team: each person installs the same APK and scans their own `lairport dev`. It's still your app, with its own ID, its Rust commands, and its plugins. The server you open on the connect screen gets [native access](/auth-and-security/#native-access-from-remote-pages), so never send such a build to your users. For Android, a development build makes an APK only. Because it can open any server, it never goes to a store, so `--release`, `--aab`, and `--submit` refuse it with the error code `build::development_for_stores`. When you give the `development` profile its own `server.url`, in `[profiles.development]` or the dashboard, its builds load that server instead, like any other profile.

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

### Setting Up the Staging Server

Your staging server reads `lairport.toml` too, and without a profile it answers for the production app. To make it answer for the staging app, set `LAIRPORT_PROFILE` in the staging server's `.env` file:

```ini title=".env"
LAIRPORT_PROFILE=staging
```

This matters most for links. Before a phone opens your links in an app, it asks the server which apps may open them, and the server answers with the profile's `app.id`. So give the profile its own `deep_links.hosts`. If another key signs the staging app, give it its own `android_fingerprints` as well:

```toml title="lairport.toml"
[profiles.staging]
app.id = "com.acme.receipts.staging"
app.name = "Acme Staging"
server.url = "https://staging.acme.com"
deep_links.hosts = ["staging.acme.com"]
deep_links.android_fingerprints = ["63:FA:16:..."]
```

The server can't read your dashboard, so add a profile that is kept only there to `lairport.toml`, and deploy the file with the server. For `staging` and `development`, the file's profile then replaces the dashboard's in every build. Leave the dashboard's `staging` profile in place if you use agent runs, because they push to `lairport/staging` only while it has a `server.url`.

### The Old Preview Name

Through Lairport 0.10, this profile was called `preview`, and its branch `lairport/preview`. The old name still works everywhere, and means `staging`. Point your staging server at `lairport/staging`, which agent runs push to from now on.

### Building With a Local Server

People who install your app can't reach a server on your machine or your own network. Lairport checks `server.url` before it builds, on your machine and on Lairport Cloud:

| Address | A store build | Any other build without `--debug` |
| --- | --- | --- |
| Your machine, such as `localhost` or `127.0.0.1` | Stops with `build::local_server_url`. | Stops too on your machine. On Lairport Cloud, it becomes a development build, and the command says so. |
| Your network: a private address such as `192.168.1.20`, or a name that ends in `.test`, `.internal`, or `.local` | Stops with `build::local_server_url`. | Builds, with a warning that only devices on that network can reach it. |

A store build is one with `--release`, `--aab`, or `--submit`. With `--cloud` in a terminal, the command asks for your production URL instead of stopping, and saves it as `server.url`. To try a local server on a phone, use `lairport dev` or a [debug build](#debug-builds).

### Managing Profiles From the CLI

Everything the dashboard does with profiles and environments, the CLI does too, so a script or a coding agent needs no browser. The `profiles set` command creates a profile or changes its keys, and checks them against `lairport.toml` before it saves them:

```sh
lairport profiles set staging --url https://staging.acme.com app.id=com.acme.receipts.staging
```

The `environments set` command creates an environment or sets its variables. With the `--secret` option, a name given without a value reads its value from standard input, so the secret stays out of your shell history:

```sh
lairport environments set staging API_URL=https://staging.acme.com
echo "$SENTRY_AUTH_TOKEN" | lairport environments set staging SENTRY_AUTH_TOKEN --secret
```

Run `lairport profiles` or `lairport environments` to list them, with the environment each profile pairs with, `unset` to remove keys, and `delete` to delete one. Without a terminal, `delete` needs the `--force` option.

### Building With a Quick Tunnel

A build may load a quick tunnel's address from `lairport dev --tunnel`, such as a `*.trycloudflare.com` or `*.sharedwithexpose.com` address, which is handy for trying a build on a phone for a few hours. Those addresses stop working when `dev` stops, and the next run gets a new one, so `build` warns you. For builds you share, point a profile at a server that stays up instead, such as a Laravel Cloud preview environment, or your own tunnel's lasting address from [Using Your Own Tunnel](/running/#using-your-own-tunnel), which builds may load without a warning. A store build, with `--release` or `--aab`, would break for everyone who installs it, so `build` refuses a quick tunnel there.

## Build Numbers

The App Store and Google Play reject a build number they have already seen, so every upload needs a new one. Usually, you raise `app.build` in your `lairport.toml` file before each upload:

```toml title="lairport.toml"
[app]
version = "1.2.0"
build = 8
```

If you would rather not keep count, let the command pick the number:

```sh
lairport build android --release --build-number auto
```

It reads the highest number in the store and uses one above it, or `app.build` when that is higher. Your `lairport.toml` file doesn't change. To read the store, it needs the key that `submit` uses: the [service account](/releasing-to-the-stores/#setting-up-the-service-account) for Google Play, or your [App Store Connect key](/releasing-to-the-stores/#checking-the-release) for iOS. When it can't read the store, it stops before the build with `build::number_lookup_failed`, because a guess could be refused after a long build. Desktop builds have no store to read, so they refuse `auto`.

In CI, you may also derive the number from your pipeline. A number in `--build-number` overrides `app.build` for a single build:

```sh
lairport build android --release --build-number 42
```

When the store's key is on this machine, a build with `--release` warns you before it compiles if the store already has its number. The `Build number` check of `lairport doctor --release` tells you the same about `app.build`, and names the next free number.

### Build Numbers on Lairport Cloud

Without `--build-number`, a cloud build uses its own number in the dashboard, such as 12 for #12, or `app.build` when that is higher. For an AAB, Lairport Cloud also reads Google Play, if you sent it your service account, and goes above the highest number there. So `auto` changes nothing on Lairport Cloud, and the command warns you when Google Play can't be read for that build.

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
