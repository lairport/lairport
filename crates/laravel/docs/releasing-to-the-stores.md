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

The command signs in with a Google Play service account. Its key is read from the file named by `GOOGLE_APPLICATION_CREDENTIALS`. When that isn't set, it's read from the app's own key at `~/.lairport/google-play/<app.id>.json`, if there is one, and otherwise from `~/.lairport/google-play.json`, which every app on your machine shares.

Thankfully, you don't need to click through the Google Cloud Console to make one. With the [gcloud CLI](https://cloud.google.com/sdk/docs/install) installed and signed in, the `credentials android setup` command creates a Google Cloud project, enables the Google Play Android Developer API, and creates a service account whose key it saves there:

```sh
lairport credentials android setup
```

Google lets only you invite the service account into your Play Console, so the command then shows you how: under Users and permissions, invite its email address and give it Release to testing tracks for your app. It waits while you do, checks that the account can reach your app, and sends the key to Lairport Cloud when you're signed in with `lairport login`. If you would like to use a Google Cloud project you already have, you may provide the `--project` option. Another app on the same Play account can use the same service account: invite it for that app too. For an app on a different Play developer account, the `--separate` option keeps that app's key in its own file, so the two keys never replace each other. The `--dry-run` option prints the `gcloud` commands without running them.

Create your app in the Play Console with `app.id` as its package name before the first upload; after that, its first bundle can go up from `submit android` or `build android --cloud --submit`, with no upload by hand. Some apps created before Play asked for the package name keep their releases as drafts until you roll one out in the Play Console; later uploads go out on their own. If Google Play doesn't send a change for review on its own, the command tells you to send it from the Play Console, under Publishing overview.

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

Android cloud builds are Stable. Add `--release` to a cloud build to produce an AAB for Google Play:

```sh
lairport build android --cloud --release
```

The command downloads the AAB to `target/mobile-cloud` and prints the `lairport submit android --path` line to run next. A cloud build is signed only when Lairport Cloud holds an upload key for your app. Without one, the command asks before it builds. If you build anyway, the file is named with `-unsigned`, and Google Play won't accept it. Create the key in the cloud, or send yours with `lairport credentials android push`, as [Creating Your Upload Key](#keeping-your-key-in-lairport-cloud) describes. The [Building on Lairport Cloud](/building/#building-on-lairport-cloud) guide lists the other options.

### Sending Builds to Google Play

Sending builds to Google Play from Lairport Cloud is Alpha. Builds go to a destination: a saved store target, such as Google Play internal testing, that keeps a history of every build sent there. Every destination of your app uses its one Google Play service account, so run `lairport credentials android setup` once first. That command also saves your app's first destination, Google Play internal testing.

The `--submit` option builds an AAB and sends it once it's signed, without downloading it. On its own, it sends to the track in `release.play_track`, which is `internal` by default:

```sh
lairport build android --cloud --submit
```

If you would like to send to another destination, name it, or name a track:

```sh
lairport build android --cloud --submit="QA testers"
```

To send a cloud build you already made, pass its number with the `--build` option of `submit android`, and the destination with `--to`:

```sh
lairport submit android --build 9 --to "QA testers"
```

The `destinations` command lists your app's destinations with what was last sent to each. Its `create` subcommand saves another, and `delete` removes one while keeping its history:

```sh
lairport destinations create "QA testers" --track alpha
```

The dashboard's Destinations page does the same, its Submissions page lists every build sent and what Google Play said, and each signed bundle's build page has a Send to Google Play button.

Lairport Cloud numbers each bundle above the highest version code Google Play already has for your app, including bundles you uploaded by hand, so Google Play never refuses one as used. If you pass `--build-number` with a number Google Play already has, the build stops before it uploads or charges anything, and names the next free number.

### Release Notes and Staged Rollouts

If you would like to say what's new, you may provide the `--notes` option, or `--notes-file` to read the notes from a file. Google Play shows them in your store listing's default language, and takes up to 500 characters:

```sh
lairport build android --cloud --submit=production --notes "Faster sync and a new chart."
```

To release to some of your users first, pass `--rollout` with a percent. Both options work the same with `submit android`, from your machine or with `--build`:

```sh
lairport build android --cloud --submit=production --rollout 10%
```

The `rollout` command then widens the rollout, halts it for new users, resumes it, or releases it to everyone:

```sh
lairport rollout production 50%
lairport rollout production --halt
lairport rollout production --resume
lairport rollout production --complete
```

### Promoting a Release

Once your testers are happy with a build on internal testing, the `promote` command releases that same version code to another destination, without building or uploading again. It takes `--rollout` and `--notes` too:

```sh
lairport promote 42 --to production --rollout 10%
```

The dashboard's Submissions page has a Promote button on every sent version code, and shows where each release stands in Google Play's review: in review, approved, rejected, or live. The Destinations page shows what's live on each track, with buttons to widen, halt, or complete a staged rollout.

### Linking to Your App

Google Play signs your app with its own key before phones install it, so Android checks that key, not your upload key, before `[deep_links] hosts` links open the app. After the first send, Lairport Cloud reads that key from Google Play and shows it on the Signing page. Add it to `android_fingerprints` under `[deep_links]`, and `lairport-laravel` serves it in `/.well-known/assetlinks.json`:

```toml title="lairport.toml"
[deep_links]
hosts = ["acme.com"]
android_fingerprints = ["63:FA:16:..."]
```

Google Play may later rotate your app to a newer key on its own, and phones then report the newer key as the signer. Your links keep working with the original key, which the Signing page shows, because Android accepts it through the key's rotation history; you may list the newer key from Play Console's App signing page too. `lairport doctor --release` checks each host's live `assetlinks.json` for these keys, whoever serves it, and prints the JSON to serve when one is missing, and each send to Google Play warns about the same. Leave Change key and Request upload key reset alone on Play Console's App signing page unless you mean to: a new app signing key breaks every link file and every update over installed copies.

### iOS Builds and Submission

Cloud builds for iOS and TestFlight from Lairport Cloud are coming soon. When they open, they'll be alpha. The CLI can't build iOS in the cloud yet: `lairport build ios --cloud` stops and says that cloud builds are for Android only for now. Until they arrive, build on a Mac with `lairport build ios --release`, and upload with `lairport submit ios`. The [Lairport Cloud](/cloud-services/) page describes what is available today.

## Next Steps

Once your build is on a store, read [Desktop Apps](/desktop-apps/) to ship the desktop installers, and [Upgrading Lairport](/upgrading/) to keep the CLI and your app current. The [status](/status/) page lists the stage of each part of the release.
