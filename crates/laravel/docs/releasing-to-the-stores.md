# Releasing to the Stores

## Introduction

Releasing to a store takes four steps: create your signing key, build a release, check that the release is ready, and upload it. The free CLI runs every step on your own machine, so you need no Lairport account to release your app. Lairport Cloud can also build Android apps for you and hold your signing key, as [Releasing from Lairport Cloud](#releasing-from-lairport-cloud) describes.

> **Caution**
>
> Uploading with `submit ios` is alpha, so test an upload on an internal track before you release to production. Uploading with `submit android` is stable. Android release builds on Linux are stable.

## Configuring the Release Section

The `[release]` table in `lairport.toml` controls what `build --release` produces and where `submit` sends it:

```toml title="lairport.toml"
[release]
android_targets = ["aarch64", "armv7"]
play_track = "internal"
testflight_groups = []
```

The `android_targets` key lists the Android CPU architectures in a release bundle. It defaults to `aarch64` and `armv7`, which cover nearly every phone on Google Play. Fewer architectures build faster. If you need an emulator's architecture as well, add `x86_64`, or `i686` for older emulators. The list can't be empty, and it can't name an architecture twice.

The `play_track` key chooses the Google Play track that `submit android` uploads to. It defaults to `internal`, and the other tracks are `alpha`, `beta`, and `production`. The `--track` option overrides it for one upload.

The `testflight_groups` key names the TestFlight groups that should receive each iOS build. `lairport` checks that no name is empty, but `submit ios` does not send builds to groups yet, so the setting has no effect today. Assign your groups to a build in App Store Connect for now.

The `[release]` table holds no secrets. Your signing keys stay outside the repository, as the next section explains.

## Creating Your Upload Key

Google Play requires every update of your app to be signed with the same upload key. Create it with the `credentials` command:

```sh
lairport credentials android create
```

The command writes a keystore and a properties file to your home folder, outside the project, where `build android --release` finds them:

```text
~/.lairport/keystores/com.acme.app.jks
~/.lairport/keystores/com.acme.app.properties
```

The keystore gets a random password, and both files are readable only by you. The command refuses to replace an existing key, because Google Play pins the first key you upload. To see what it would create without creating anything, you may provide the `--dry-run` option.

Keep a backup of both files somewhere safe. If you lose your upload key, you'll need to ask Google Play support to reset it. The `sync` command writes the signing configuration into the generated Gradle file for you, so you never edit the Android project yourself.

### Keeping Your Key in Lairport Cloud

If you would rather not keep the key on this machine, you may create it in Lairport Cloud instead, where it never leaves the cloud:

```sh
lairport credentials android create --cloud
```

The command needs `lairport login`. Use it for an app Google Play has never seen. If you already made a key on this machine, `lairport credentials android push` sends it to Lairport Cloud, so cloud builds are signed with it. The [Building on Lairport Cloud](/building/#building-on-lairport-cloud) guide explains how cloud builds use the key.

### Signing in CI

In CI, you may provide the upload key with environment variables instead of the properties file. Each variable overrides the matching line of the properties file:

| Variable | Overrides |
| --- | --- |
| `ANDROID_KEYSTORE` | `storeFile` |
| `ANDROID_KEYSTORE_PASSWORD` | `storePassword` |
| `ANDROID_KEY_ALIAS` | `keyAlias` |
| `ANDROID_KEY_PASSWORD` | `keyPassword` |

## Building the Release

To build for the stores, add the `--release` option to the `build` command. For Android, it produces an AAB, which Google Play requires, signed with your upload key:

```sh
lairport build android --release
```

Before it starts compiling, the command checks that your upload key is in place, so a missing key fails in seconds rather than after a long build.

For iOS, `--release` exports an `.ipa` for App Store Connect. You need a Mac with Xcode, and your Apple team ID in `lairport.toml`, as [Building for Devices and the App Store](/building/#building-for-devices-and-the-app-store) explains:

```sh
lairport build ios --release
```

A release build loads `server.url`, so set it to your production URL before you build. Each upload also needs a new build number, which [Build Numbers](/building/#build-numbers) describes. The `--release` option can't be combined with `--debug`, `--simulator`, or `--apk`.

## Checking the Release

Before you upload, run `doctor` with the `--release` option. It checks what a store release needs, and it prints the fix for each check that fails. Add `--platform` to check one platform:

```sh
lairport doctor --release --platform android
```

For Android, the check confirms that `server.url` is a production URL, that your upload key is in place, that a Google Play service account is set up, and that the app targets API level 36 or higher. Google Play requires that level for new uploads. To target it, set `target_sdk` under `[android]` in `lairport.toml`, then run `lairport sync`:

```toml title="lairport.toml"
[android]
target_sdk = 36
```

For iOS, the check confirms that `ios.team_id` is set and that your App Store Connect key is in place. Create the key in App Store Connect under Users and Access, then Integrations, with the App Manager role. Then give the CLI its three values as environment variables. The values below are placeholders:

```sh
export APPLE_API_KEY=ABC123DEF4
export APPLE_API_ISSUER=01234567-89ab-cdef-0123-456789abcdef
export APPLE_API_KEY_PATH=~/.appstoreconnect/private_keys/AuthKey_ABC123DEF4.p8
```

Next, `credentials ios check` confirms that the key signs in, that your app's ID is registered to your team, and that App Store Connect has an app record for it. It runs on any machine and changes nothing:

```sh
lairport credentials ios check
```

App Store Connect's API can't create an app record, so create it once by hand at appstoreconnect.apple.com/apps with your bundle ID.

## Uploading to Google Play

The `submit android` command uploads the newest `.aab` that `build android --release` wrote, to the track in `release.play_track`:

```sh
lairport submit android
```

To upload a file you built yourself, pass its path with the `--path` option. To send this upload to a different track, pass `--track` with `internal`, `alpha`, `beta`, or `production`. The `--dry-run` option prints what would be uploaded, without uploading it:

```sh
lairport submit android --track alpha --dry-run
```

The command signs in with a Google Play service account. Its key is read from the file named by `GOOGLE_APPLICATION_CREDENTIALS`, or, when that isn't set, from `~/.lairport/google-play.json`. To make one, create a service account in the Google Cloud Console, download its JSON key, and invite its email address in the Play Console under Users and permissions, with Release access.

Google Play keeps the releases of an app that has never been released as drafts. The first upload stays a draft until you roll it out in the Play Console, and later uploads go out on their own. If Google Play doesn't send a change for review on its own, the command tells you to send it from the Play Console, under Publishing overview.

New personal Google Play accounts must also run a closed test with 12 testers for 14 days before their first production release.

## Uploading to TestFlight

The `submit ios` command uploads the newest `.ipa` to App Store Connect, from a Mac with Xcode:

```sh
lairport submit ios
```

The command uses Xcode's `altool` with your App Store Connect key, which the three `APPLE_API_*` variables from the previous section provide. `altool` can exit successfully even when Apple rejects an upload, so the CLI reads its output and stops with Apple's message when an upload fails. An accepted build reaches TestFlight once Apple finishes processing it, usually within 30 minutes. As with Google Play, `--path` uploads a file you built yourself, and `--dry-run` prints the upload without sending it.

## Releasing from Lairport Cloud

Lairport Cloud can build your Android app and sign it, so you don't need the Android SDK on your machine. Cloud builds are paid with credits, and a build that fails is refunded.

### Android Builds

Android cloud builds are Beta. Add `--release` to a cloud build to produce an AAB for Google Play:

```sh
lairport build android --cloud --release
```

The command downloads the AAB to `target/mobile-cloud` and prints the `lairport submit android --path` line to run next. A cloud build is signed only when Lairport Cloud holds an upload key for your app. Without one, the command asks before it builds. If you build anyway, the file is named with `-unsigned`, and Google Play won't accept it. Create the key in the cloud, or send yours with `lairport credentials android push`, as [Creating Your Upload Key](#keeping-your-key-in-lairport-cloud) describes. The [Building on Lairport Cloud](/building/#building-on-lairport-cloud) guide lists the other options.

### Sending Builds to Google Play

Sending builds to Google Play from Lairport Cloud is alpha. Add `--submit` to a cloud build, and Lairport Cloud uploads the signed AAB to Google Play once it's built, without downloading it first:

```shell
lairport build android --cloud --submit
```

The build goes to the track in `release.play_track`, which is `internal` by default. Name another with `--submit=alpha`, `--submit=beta`, or `--submit=production`. The command follows the build, then waits for Google Play's answer and prints the version code it took.

Lairport Cloud needs two keys for this: the app's upload key, and the Google Play service account that [Uploading to Google Play](#uploading-to-google-play) describes. `lairport credentials android push` sends both from this machine, and `--submit` offers to send the service account when the cloud has none. You may also add the service account's JSON key on the app's Submissions page in the dashboard, which lists every build sent to Google Play. A signed bundle's build page sends it to a track with a click.

Google Play's API only updates apps that already have a bundle, so upload your app's first bundle in Play Console by hand. Until an app is released, Google Play keeps its releases as drafts, and the command says to roll each one out in Play Console.

### iOS Builds and TestFlight

Cloud builds for iOS and sending them to TestFlight are coming soon. `lairport build ios --cloud` stops and says that cloud builds are for Android only for now. Until then, build on a Mac with `lairport build ios --release`, and upload with `lairport submit ios`. The [Lairport Cloud](/cloud-services/) page describes what is available today.

## Next Steps

Once your build is on a store, read [Desktop Apps](/desktop-apps/) to ship the desktop installers, and [Upgrading Lairport](/upgrading/) to keep the CLI and your app current. The [status](/status/) page lists the stage of each part of the release.
