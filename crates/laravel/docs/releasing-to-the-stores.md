# Releasing to the Stores

## Introduction

Releasing to a store takes four steps: create your signing key, build a release, check that the release is ready, and upload it. The free CLI runs every step on your own machine, so you need no Lairport account to release your app. Lairport Cloud can also build Android apps for you and hold your signing key, as [Releasing from Lairport Cloud](#releasing-from-lairport-cloud) describes.

> **Caution**
>
> Uploading with `submit ios` is alpha. Its checks and its TestFlight steps are tested against stand-ins, and no upload to Apple is recorded yet. Uploading with `submit android` is stable. Android release builds on Linux are stable.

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

The `testflight_groups` key names the TestFlight groups whose testers get each build that `submit ios` uploads. It's empty by default, so a build goes to no group. [Sending Builds to TestFlight Groups](#sending-builds-to-testflight-groups) explains the wait this adds.

The `[release]` table holds no secrets. Your signing keys stay outside the repository, as the next section explains.

## Creating Your Upload Key

Google Play requires every update of your app to be signed with the same upload key. Create it with the `credentials` command:

```sh
lairport credentials android create
```

The command writes a keystore and a properties file to your home folder, outside the project, where `build android --release` finds them:

```text
~/.lairport/keystores/com.acme.receipts.jks
~/.lairport/keystores/com.acme.receipts.properties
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

A release build loads `server.url`, so set it to your production URL before you build. The `--release` option can't be combined with `--debug`, `--simulator`, or `--apk`.

The command keeps a copy of each finished file in `target/lairport/builds/<profile>/<version>-<build>/`. A record beside it, `lairport-build.json`, names the build's app ID, profile, server, version, build number, and commit. The `submit` command picks your build by that record.

### Choosing a Build Number

Each upload needs a build number the store hasn't seen. You may raise `app.build` in `lairport.toml` yourself, or let the command pick the number with `--build-number auto`:

```sh
lairport build android --release --build-number auto
```

It takes one above the highest number in the store, or `app.build` when that is higher. To read the store, it needs the key that `submit` uses: the [service account](#setting-up-the-service-account) for Google Play, or your [App Store Connect key](#checking-the-release) for iOS. When it can't read the store, it stops before the build with `build::number_lookup_failed`. [Build Numbers](/building/#build-numbers) describes the other ways to set the number.

## Checking the Release

Before you upload, run `doctor` with the `--release` option. It checks what a store release needs, and it prints a fix or a next step for each problem. Name a platform to check only that one:

```sh
lairport doctor android --release
```

The option also builds your server to list its routes, so the first run can take minutes. These checks are the same for both stores:

| Check | What it looks at |
| --- | --- |
| `server.url` | It is a production URL. |
| `Live server` | The first page your app opens answers, from a host the app trusts. |
| `Content-Security-Policy` | That page limits which scripts may run. |
| `App paths` | Each tab, menu, and start path has a route. |
| `Released paths` | Each path that installed apps open still has a route that renders a page. |
| `Build number` | The store takes `app.build`. If it doesn't, the check names the next free number. It needs the store's key on this machine. |

For Android, `doctor` also checks these:

| Check | What it looks at |
| --- | --- |
| `Android upload key` | Your upload key is in place. |
| `Google Play service account` | The key that `submit android` signs in with is in place. |
| `Android targetSdk` | The app targets API level 36 or higher, which Google Play requires. |
| `<host> assetlinks.json` | Each `[deep_links]` host lists the keys your app is signed with. |
| `android.photo_library` | With that key on, it reminds you of Google Play's photo and video permissions form. |
| `Foreground service declaration` | With the `media` plugin, it reminds you of Google Play's foreground service form. |

If `Android targetSdk` fails, set `target_sdk` under `[android]` in `lairport.toml`, then run `lairport sync`:

```toml title="lairport.toml"
[android]
target_sdk = 36
```

For iOS, `doctor` also checks these:

| Check | What it looks at |
| --- | --- |
| `Apple team` | `ios.team_id` is set. |
| `App Store Connect key` | The key that `submit ios` signs in with is in place. |
| `<host> apple-app-site-association` | Each `[deep_links]` host lists your app, without a redirect. |
| `Privacy manifest` | `apps/native/PrivacyInfo.xcprivacy` exists. |
| `Export compliance` | You answered Apple's [encryption question](#answering-the-export-compliance-question). |
| `App ID capabilities` | It lists the capabilities to turn on for your app ID. |
| `Sign in options` | With the `oauth` plugin, it reminds you to offer a private way to sign in. |
| `Account deletion` | A route deletes the user. |

The last few cover rules that a person at Apple or Google decides on. [App Store Readiness](/app-store-readiness/) explains each one.

To create the App Store Connect key, open Users and Access in App Store Connect, then Integrations, and add a key with the App Manager role. Then give the CLI its three values as environment variables. The values below are placeholders:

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

The `submit android` command uploads your newest production store build to the track in `release.play_track`. To see which build that is, add the `--dry-run` option, which sends nothing:

```sh
lairport submit android --dry-run
```

The command shows the build's record, as it also does before each upload:

```text
lairport submit android would:
  upload target/lairport/builds/production/1.4.0-12/app-universal-release.aab to the internal track of com.acme.receipts on Google Play
  app ID com.acme.receipts
  profile production
  server https://acme.com
  version 1.4.0 (build 12)
  commit 91cfd93d091e734b5738238d69db64503cb6a58d
  signed in as lairport-submit@acme.iam.gserviceaccount.com from /home/you/.lairport/google-play.json
```

When it's the build you want, upload it:

```sh
lairport submit android
```

The command warns you when the build is from another commit than the one you have checked out, or when files have uncommitted changes. To send the upload to a different track, pass `--track` with `internal`, `alpha`, `beta`, or `production`.

### Fixing a Refused Build

The `submit` command stops before the upload when the build isn't one for the store:

| Code | What it means | What to do |
| --- | --- | --- |
| `submit::no_build` | The profile has no build in `target/lairport/builds`. | Build with `--release`, or pass the file with `--path`. |
| `submit::not_a_store_build` | It's a debug, development, or unsigned build, or it loads a local server or a quick tunnel. | Build with `--release`. |
| `submit::bundle_mismatch` | The file is another app's or another profile's, or it changed after it was built. | Pass the `--profile` it was built with, or build again. |

Files that Lairport 0.13 built have no record, so `submit` doesn't find them. Build again, or name the file with the `--path` option:

```sh
lairport submit android --path app-release.aab
```

A file without a record is sent with a warning, because Lairport can't tell which server it loads. If the file has a record beside it, its app ID, profile, and contents are still checked. A build that isn't for the stores is only a warning then, because you named it yourself.

### Releasing to Production

A release to the production track reaches the people who use your app, so the command asks first, and No is the default answer. It asks however production was chosen: with `--track`, in `release.play_track`, or through a [destination](#sending-builds-to-google-play) on Lairport Cloud. Consider starting with some of your users:

```sh
lairport submit android --track production --rollout 10%
```

Where nobody can answer, such as in CI, the command stops with `submit::needs_force`. Pass the `--force` option there to release without the question:

```sh
lairport submit android --track production --rollout 10% --force
```

The `build --cloud --submit`, `promote`, and `rollout` commands ask in the same way. Only `rollout --halt` never asks, so you can stop a bad release at once.

### Setting Up the Service Account

The command signs in with a Google Play service account. Its key is read from the file named by `GOOGLE_APPLICATION_CREDENTIALS`. When that isn't set, it's read from the app's own key at `~/.lairport/google-play/<app.id>.json`, if there is one, and otherwise from `~/.lairport/google-play.json`, which every app on your machine shares.

Thankfully, you don't need to click through the Google Cloud Console to make one. With the [gcloud CLI](https://cloud.google.com/sdk/docs/install) installed and signed in, the `credentials android setup` command creates a Google Cloud project, enables the Google Play Android Developer API, and creates a service account whose key it saves there:

```sh
lairport credentials android setup
```

Google lets only you invite the service account into your Play Console, so the command then shows you how: under Users and permissions, invite its email address, and tick `Release to testing tracks` for your app. To release to production with the CLI, also tick `Release to production, exclude devices, and use Play App Signing`. Without it, you can still release to production in the Play Console. The command waits while you do, checks that the account can reach your app, and sends the key to Lairport Cloud when you're signed in with `lairport login`. If you would like to use a Google Cloud project you already have, you may provide the `--project` option. Another app on the same Play account can use the same service account: invite it for that app too. For an app on a different Play developer account, the `--separate` option keeps that app's key in its own file, so the two keys never replace each other. The `--dry-run` option prints the `gcloud` commands without running them.

### Uploading for the First Time

Create your app in the Play Console with `app.id` as its package name before the first upload; after that, its first bundle can go up from `submit android` or `build android --cloud --submit`, with no upload by hand. Some apps created before Play asked for the package name keep their releases as drafts until you roll one out in the Play Console; later uploads go out on their own. If Google Play doesn't send a change for review on its own, the command tells you to send it from the Play Console, under Publishing overview.

New personal Google Play accounts must also run a closed test with 12 testers for 14 days before their first production release.

## Uploading to TestFlight

The `submit ios` command uploads your newest production store build to App Store Connect, from a Mac with Xcode:

```sh
lairport submit ios
```

The command uses Xcode's `altool` with your App Store Connect key, which the three `APPLE_API_*` variables from [Checking the Release](#checking-the-release) provide. `altool` can exit successfully even when Apple rejects an upload, so the CLI reads its output and stops with Apple's message when an upload fails. An accepted build reaches TestFlight once Apple finishes processing it, usually within 30 minutes.

As with Google Play, the command picks the build by its record, `--path` names a file yourself, and `--dry-run` prints the upload without sending it.

### Checking the Build

Before the upload, the command reads the `.ipa` itself, and stops when it isn't your app or Apple would refuse it. A dry run does the same checks on any system, so you may run it on Linux too. These are the codes:

| Code | What it means | What to do |
| --- | --- | --- |
| `submit::bundle_mismatch` | The `.ipa` is another app's or another profile's, or it changed after it was built. | Pass the `--profile` it was built with, or build again. |
| `submit::not_a_store_build` | It isn't signed for the App Store. | Build with `lairport build ios --release`. |
| `submit::old_sdk` | It was built with an SDK older than iOS 26. | Update Xcode, then build again. |
| `submit::no_privacy_manifest` | It has no privacy manifest. | Build again with this version of Lairport. |
| `submit::insecure_connections` | It allows plain http to any server, and your `lairport.toml` doesn't ask for that. | Build with your production profile. |
| `submit::unreadable_ipa` | Its ID, version, build number, SDK, or provisioning profile can't be read. | Build again. |

The command also shows the version and build number it read. It warns, and goes on, when your app uses push notifications but the build is signed without them, and when the export compliance answer is missing.

### Answering the Export Compliance Question

Apple asks about encryption for every build, and TestFlight holds the build until you answer. You may answer in App Store Connect each time, or once in `lairport.toml`:

```toml title="lairport.toml"
[ios.info_plist]
ITSAppUsesNonExemptEncryption = false
```

The value `false` is right only when your app uses no encryption, or only exempt encryption, such as the HTTPS built into iOS. Lairport never sets it for you, because it's a legal answer about your app. [Export Compliance](/app-store-readiness/#export-compliance) lists the plugins that bring encryption of their own. The answer is part of the app, so build again after you add it.

### Sending Builds to TestFlight Groups

If `release.testflight_groups` is empty, `submit ios` finishes right after the upload. When it names groups, their testers get the build too:

```toml title="lairport.toml"
[release]
testflight_groups = ["QA testers"]
```

After the upload, the command checks that each group exists, waits for Apple to process the build, and adds the build to each group. The wait usually takes 5 to 30 minutes, and one hour at most. If your CI limits how long a job may run, leave room for that hour, or skip the groups with the `--no-wait` option:

```sh
lairport submit ios --no-wait
```

You then add the build to its groups in App Store Connect, under TestFlight. If one of these errors stops the command, the build is already uploaded, so don't upload it again:

| Code | What to do |
| --- | --- |
| `submit::still_processing` | Apple needed more than an hour. Add the build to its groups in App Store Connect, under TestFlight, once it's ready. |
| `submit::missing_compliance` | Answer the export compliance question in App Store Connect, then add the build to its groups there. |
| `submit::groups_failed` | A group's name is wrong, or App Store Connect refused a request. The message says which. Add the build under TestFlight. |
| `submit::build_rejected` | Apple couldn't process the build. Apple's email says why. Fix that, then upload a new build. |

## Releasing Another Profile

A [build profile](/building/#build-profiles) with its own `app.id`, such as `staging`, is another app to the stores, with its own upload key and its own app record. Without a profile, each command on this page uses `production`. To release the staging app, add the `--profile` option to each of them:

```sh
lairport credentials android create --profile staging
lairport doctor android --release --profile staging
lairport build android --release --profile staging
lairport submit android --profile staging
```

The other `credentials` commands and `submit ios` take the option too. Before the upload, `submit` shows the app ID it sends to.

## Releasing from Lairport Cloud

Lairport Cloud can build your Android app and sign it, so you don't need the Android SDK on your machine. Cloud builds are paid with credits. A build that fails in your app's own code gets its credits back up to 10 times a day and within a daily total of build minutes, and a failure on Lairport's side always does. The command says how many credits you got back, and [Refunds](/cloud-services/#refunds) has the minutes of each plan.

### Android Builds

Android cloud builds are Stable. Add `--release` to a cloud build to produce an AAB for Google Play:

```sh
lairport build android --cloud --release
```

The command downloads the AAB to `target/mobile-cloud` and prints the `lairport submit android --path` line to run next. A cloud build is signed only when Lairport Cloud holds an upload key for your app. Without one, the command asks before it builds, and in CI it stops with `cloud::no_upload_key`. If you build anyway, the file is named with `-unsigned`, and Google Play won't accept it. Create the key in the cloud, or send yours with `lairport credentials android push`, as [Creating Your Upload Key](#keeping-your-key-in-lairport-cloud) describes. The [Building on Lairport Cloud](/building/#building-on-lairport-cloud) guide lists the other options.

If you lose the connection, or want a file again, you don't need another build. The `builds` command lists your cloud builds, `builds follow` shows one's log and waits for it, and `builds download` downloads a finished one:

```sh
lairport builds
lairport builds follow 12
lairport builds download 12
```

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

If that build was made with another profile than `production`, a release to the production track also needs its name, such as `--profile staging`. The same goes for `promote`.

The `destinations` command lists your app's destinations with what was last sent to each. Its `create` subcommand saves another, and `delete` removes one while keeping its history:

```sh
lairport destinations create "QA testers" --track alpha
```

The dashboard's Destinations page does the same, its Submissions page lists every build sent and what Google Play said, and each signed bundle's build page has a Send to Google Play button.

Lairport Cloud numbers each bundle above the highest version code Google Play already has for your app, including bundles you uploaded by hand, so Google Play never refuses one as used. If you pass `--build-number` with a number Google Play already has, the build stops before it uploads or charges anything, and names the next free number.

### Submitting from CI

In CI, set `LAIRPORT_CLOUD_TOKEN` to an API token from the [API tokens](/cloud-services/#api-tokens) page of your dashboard. A token with the Builds scope sends to internal testing only. To send to another track, promote a version, or change a rollout, the job needs a token with the Releases scope; without it, the command stops with `cloud::token_scope`. Tokens with the Builds scope from before Lairport 0.14 can still release to production. Your dashboard marks them as older tokens, so replace each one with a new token.

Nobody can answer a question in CI, so the command stops where it would ask you:

- When files have uncommitted changes, it stops with `cloud::uncommitted_changes`. If your job changes files before the build, commit them, or pass the `--allow-dirty` option.
- When Lairport Cloud has no upload key for your app, it stops with `cloud::no_upload_key`. If you want an unsigned AAB, pass the `--allow-unsigned` option. It can't be combined with `--submit`, because Google Play never takes one.
- When the build goes to the production track, it stops with `submit::needs_force`, as [Releasing to Production](#releasing-to-production) describes.

A job that builds and releases to a tenth of your users looks like this:

```sh
lairport build android --cloud --submit=production --rollout 10% --force --json
```

The exit code tells your job how it went:

| Exit code | Meaning |
| --- | --- |
| `0` | It worked. |
| `1` | It failed, or you answered No to its question. |
| `2` | The command has a wrong option or argument, so nothing ran. |
| `3` | Google Play hasn't answered after 20 minutes. The submission goes on without the job. |

After a `3`, run `lairport builds follow` with the build's number to wait for the answer again. Don't submit the build a second time.

With `--json`, `build.refunded` is the number of credits you got back, and `submission` is what Lairport Cloud knows about the upload. Its `state` is `succeeded` once Google Play has the build. With exit code `3`, it's still `queued` or `uploading`.

### Release Notes and Staged Rollouts

If you would like to say what's new, you may provide the `--notes` option, or `--notes-file` to read the notes from a file. Google Play shows them in your store listing's default language, and takes up to 500 characters:

```sh
lairport build android --cloud --submit=production --notes "Faster sync and a new chart."
```

To release to some of your users first, pass `--rollout` with a percent. Both options work the same with `submit android`, from your machine or with `--build`:

```sh
lairport build android --cloud --submit=production --rollout 10%
```

The `rollout` command then widens the rollout, halts it for new users, resumes it, or releases it to everyone. On the production track, each of these but `--halt` asks first:

```sh
lairport rollout production 50%
lairport rollout production --halt
lairport rollout production --resume
lairport rollout production --complete
```

### Promoting a Release

Once your testers are happy with a build on internal testing, the `promote` command releases that same version code to another destination, without building or uploading again. It takes `--rollout`, `--notes`, and `--dry-run` too:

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
