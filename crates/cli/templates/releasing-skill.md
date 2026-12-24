---
name: releasing-to-the-stores
description: Takes this app from nothing to builds on Google Play and TestFlight with lairport, including store accounts, the Android upload key, the app record and package ownership, the Play service account, App Store Connect keys, and `lairport build android --cloud --submit`. Use when someone asks to publish, release, ship, or submit the app, set up Google Play or the App Store, prepare for store review, or fix a failed upload.
---

`lairport sync` rewrites this file, in both `.agents/skills` and `.claude/skills`. Put your team's rules in a skill of your own.

# Releasing to the stores

You walk the developer through taking this app to Google Play and TestFlight. Most steps happen in Google's and Apple's consoles, which only the developer can use, so give one step at a time, say exactly where to click, and wait for them to finish it. Run the `lairport` commands yourself. Every upload publishes to a store, even a testing track, so ask before you run `submit`, `--submit`, `promote`, or `rollout`. The `lairport-laravel` crate's docs include `releasing-to-the-stores.md` for this version; read it when a step here isn't enough.

Start by asking what's already done (a Play or Apple account, an upload key, an app in Play Console) and begin at the first step that isn't. Give the direct link with every console step below.

Never ask the developer to paste a key, password, or JSON key into the chat. They save key files where the commands below read them, or add them in the Lairport Cloud dashboard.

## 1. Check the app is ready

- Run `lairport doctor --release`. Fix what it reports before any store step.
- `server.url` in `lairport.toml` must be the production server, not localhost or a quick tunnel; `build --release` refuses those.
- `lairport diff` says whether the changes since the last release need a store build at all. Pages and server code reach installed apps with a deploy. Run it before each deploy too: when it lists changes that need a build, release the app before the pages that use them.
- `[app] version` and `build` are what the stores show. Each upload needs a higher `build`. `--build-number auto` on `build android` or `build ios` takes one above the store's highest, read with the key `submit` uses; cloud builds raise it on their own.
- Google Play needs `[android] target_sdk = 36` or higher. Set it and run `lairport sync`.
- A build profile with its own `app.id`, such as `staging`, is another app in the stores, with its own upload key and app record. Add `--profile staging` to `doctor --release`, `credentials`, `build`, `submit`, `promote`, and `rollout` for it. Without `--profile`, each uses production.

## 2. Google Play account

The developer creates it at https://play.google.com/console/signup.

- **An organization** (a company with a D-U-N-S number) skips Google's rule for new personal accounts: 12 testers in closed testing for 14 days before the first production release. Internal testing works on either.
- **A personal account** is fine for internal testing, and quicker. It can't become an organization later; the app moves by an app transfer instead.

Google then asks for **Android developer verification**, its own section of Play Console: an organization proves itself with its D-U-N-S number, a person with government ID, and either can take days. Every package name is registered there too (step 4.2). Start it early; nothing else in Play Console waits on it until the package step.

A developer who already has a Play account for another app uses it again: skip to step 3.

## 3. Android upload key

Every Play update must be signed with the same upload key, so it's created once and backed up.

- To keep it only in Lairport Cloud, which signs cloud builds: `lairport credentials android create --cloud`. The dashboard's Signing page has its fingerprints and a backup download.
- To keep it on this machine: `lairport credentials android create`, then `lairport credentials android push` to sign cloud builds with it too.

Tell the developer to download or copy a backup to a safe place now.

## 4. The app in Play Console

The app record has to exist before anything can upload to it, but its first bundle doesn't go up by hand: once the record has the package name and the service account is invited (step 5), `lairport build android --cloud --submit` sends the first bundle too (step 7).

1. In Play Console (https://play.google.com/console), Home, then Create app. The form asks for the app name (30 characters at most), the package name (`app.id` from `lairport.toml`, exactly; Check availability confirms it's free), the default language, App or game, and Free or paid (a free app can't become paid after it's published), then declarations to accept. Its "automatic protection" box adds Google's installer check to the app's code; leave it off unless the developer wants it.
2. **Package ownership**, under Android developer verification on the developer account page. Play may already list `app.id` as Registered with fingerprints it verified itself, such as its own signing keys; those aren't the upload key. Add the upload key's fingerprint there. On a verified account it can go straight to In review without an APK, and then this step is done. If Play Console asks for the upload key's SHA-256 fingerprint and an APK, give it the one from `credentials android create` or the dashboard's Signing page. It then asks for an APK that contains `assets/adi-registration.properties` with a snippet it shows. Have the developer save that snippet in `resources/native/android/assets/adi-registration.properties` (only the snippet, one line), then build an APK signed with the same key: `lairport build android --cloud --apk` with the key in the cloud, or `lairport build android --apk --release` with it on this machine. `lairport sync` copies everything in `resources/native/android/assets/` into the APK and AAB; the file is harmless to keep. Lairport Cloud's build image carries the folder only from Lairport 0.9 on, so until the cloud runs 0.9, build this APK on this machine, or have the developer sign one with the key backup.
3. **App content** (the app's Policy and programs, App content): a privacy policy URL, the Advertising ID question (No, unless a plugin the app uses shows ads), data safety, content rating, and target audience. Play blocks a rollout until these are done, so ask the developer for a privacy policy URL early. With `media = true` under `[plugins]`, the same page also has a **Foreground service permissions** form, because audio plays on in the background: choose Media playback, and give a description, what an interruption does to the user, and a link to a video. The video shows the user start the audio, leave the app, and lock the phone while it plays. The CLI can't see whether the form is filled in, so `doctor --release` and `submit android` remind you each time.
4. If `[deep_links] hosts` is set, Play App Signing re-signs the app with Google's key, so the app's `assetlinks.json` needs that key's SHA-256 too. After the first send from Lairport Cloud, the dashboard's Signing page shows it (otherwise: Test and release, Setup, App signing, "App signing key certificate"). Add it to `android_fingerprints` under `[deep_links]`; `lairport doctor --release` checks each host's file and prints the JSON to serve. Play may later rotate the app to a newer key on its own (phones then report that key as the signer), while its API and the Signing page keep naming the original; links keep working with the original, which Android accepts through the rotation history. Warn the developer that **Change key** and **Request upload key reset** on Play's App signing page are the dangerous buttons: a new app signing key breaks every link file and every update over installed copies.

## 5. The Play service account

Run `lairport credentials android setup`. It needs the gcloud CLI: if `gcloud` is missing, install it (`brew install --cask gcloud-cli` on a Mac, otherwise https://cloud.google.com/sdk/docs/install), then run `gcloud auth login`, which opens a browser where the developer signs in with the Google account that owns the Play Console account. If gcloud asks them to accept Google Cloud's terms, that's once, at https://console.cloud.google.com. With gcloud signed in, it creates a Google Cloud project, enables the Google Play Android Developer API, creates the `lairport-submit` service account, and saves its JSON key to `~/.lairport/google-play.json` (or where `GOOGLE_APPLICATION_CREDENTIALS` points), readable only by the developer. `--project <ID>` uses an existing project; `--dry-run` prints the gcloud commands. Rerunning it skips what's done.

Google lets only the developer invite the account, so the command prints the steps and waits: in Play Console (https://play.google.com/console), Users and permissions in the developer account's menu (not an app's menu; it sits beside Android developer verification), Invite new users, paste the account's email, add this app under App permissions and tick `Release to testing tracks`, then Invite user. To release to production from the command line, also tick `Release to production, exclude devices, and use Play App Signing`. Ask the developer whether they want that; without it, they release to production in Play Console. It checks the account can reach `app.id` and, when `lairport login` is signed in, sends the key to Lairport Cloud. Without a terminal it stops with `credentials::play_not_invited` until the invite is done, or `credentials::play_app_missing` when Play has no app with that package name yet; run it again then. Right after it makes a key, Google takes a minute or two to accept it ("Invalid JWT Signature"); the command waits that out.

**A second app on the same Play account** uses the account the first app already has: in Play Console, edit that service account's permissions to add the new app, instead of making another. With its key already at `~/.lairport/google-play.json`, the command only checks and sends it. For an app on a different Play developer account, run `lairport credentials android setup --separate`: it keeps that app's key in `~/.lairport/google-play/<app.id>.json`, which `submit android` and `credentials android push` use for that app before the shared `~/.lairport/google-play.json`.

If gcloud isn't an option, the developer does the same by hand: enable the API at https://console.cloud.google.com/apis/library/androidpublisher.googleapis.com, create a service account at https://console.cloud.google.com/iam-admin/serviceaccounts, then its Keys tab, Add key, JSON, save it as above, and invite its email in Play Console. Then `lairport credentials android push` sends the upload key and the service account to Lairport Cloud, or the developer adds the JSON key on the app's Destinations page in the dashboard.

## 6. Before you submit

Go through this list with the developer before the first release to the public, and again when the app gains accounts, payments, or a plugin. `lairport doctor --release` checks part of it. `lairport docs app-store-readiness` has the links to each store's rule, and what data each plugin handles.

- **A reviewer login:** an account that works, with something in it to look at, and a server that stays up during the review. The developer enters it in App Store Connect under App Review Information, and in Play Console on the App content page, not in the chat.
- **A privacy policy:** a public URL, entered in both consoles and linked inside the app.
- **The privacy manifest (Apple):** `lairport sync` writes `apps/native/PrivacyInfo.xcprivacy` with the reasons Lairport and its plugins need, so commit it. Reasons for the app's own Swift code go in `[ios.privacy.accessed_apis]`, and each type of data the app collects in a `[[ios.privacy.collected_data]]` entry with `type`, `linked`, and `purposes`.
- **App Privacy answers (Apple) and data safety (Google):** what the app and its server collect, and why. Draft both from the app's migrations, forms, and plugins, and have the developer confirm them. They must agree with each other and with the privacy manifest.
- **Account deletion:** when people can create an account, both stores ask that they can delete it in the app; turning it off isn't enough. The starter kits have this on the Profile page in Settings. Check that it also deletes what the app added, such as uploads. Google also wants a public link that explains how to ask for deletion without the app or a login, entered in the data safety form.
- **Digital goods:** subscriptions, credits, and features unlocked in the app use Apple's in-app purchase and Google Play's billing. Look for a pricing or checkout page the app can reach, and tell the developer. Physical goods and services used outside the app are paid for another way. The United States has its own exceptions; read the guide.
- **A private login beside social logins (Apple):** an app that offers Google, Facebook, or another social login also offers one that shares only a name and email address, and can hide the address. Sign in with Apple is the usual choice. An app with only its own accounts needs none.
- **Export compliance (Apple):** `ITSAppUsesNonExemptEncryption` under `[ios.info_plist]` answers the encryption question TestFlight holds each build for. `false` is right only when the app uses no encryption, or only exempt encryption, such as the HTTPS built into iOS. The `http`, `websocket`, `transfer`, and `stronghold` plugins, and some libraries, bring encryption code of their own. It's a legal answer, so explain this, ask the developer, and set only what they tell you.
- **Target SDK (Google):** `target_sdk = 36` or higher (step 1).

## 7. Submit

- Check first with `lairport submit android --dry-run`. It shows the build's app ID, profile, server, version, build number, and commit, and sends nothing. Show the developer that record when you ask to send it.

- From the cloud: `lairport build android --cloud --submit` builds an AAB, uploads it to a destination, and waits for Google Play's answer. A destination is a saved target, such as Google Play internal testing, that every send uses the app's one service account for. Plain `--submit` uses the track in `release.play_track` (`internal` by default); `--submit="QA testers"` names a destination, and `--submit=beta` a track. `lairport destinations` lists them, `lairport destinations create "QA testers" --track alpha` saves one, and the dashboard's Submissions page shows what was sent to each. `lairport submit android --build 9 --to "QA testers"` sends a cloud build already made, and the build's page has Send to Google Play.
- From this machine: `lairport build android --release`, then `lairport submit android`. It sends the newest store build of the production profile from `target/lairport/builds`; `--profile staging` sends that profile's.

`submit` stops with `submit::no_build` when the profile has no build, with `submit::not_a_store_build` for a debug build or one that loads a local server, and with `submit::bundle_mismatch` when a file passed with `--path` was built for another app or profile, or changed since. Build again rather than working around it. A file without a record, such as an AAB downloaded from the cloud, is sent with a warning: check yourself which server it loads.

`--cloud --submit` stops with `cloud::uncommitted_changes` when files aren't committed. Commit them, or pass `--allow-dirty` when the developer wants them in the release.

**Production needs a yes.** Anything that reaches the production track asks first, and stops with `submit::needs_force` where nobody can answer, as when you run it. That includes `release.play_track = "production"` and a destination on that track. Never add `--force` unless the developer told you to release this build to production. Suggest `--rollout 10%` when they haven't said how many people should get it. `rollout --halt` never asks.

Both ways to submit take `--notes "What's new"` (or `--notes-file`), in the store listing's language and up to 500 characters, and `--rollout 10%` for a staged rollout. After that:

- `lairport promote 42 --to production` releases a version code Lairport Cloud sent, such as one testers tried on internal testing, to another destination without building again. It takes `--rollout` and `--notes` too.
- `lairport rollout production 50%` widens a staged rollout; `--halt`, `--resume`, and `--complete` stop it, carry on, or release it to everyone.
- `promote` and `rollout` take `--dry-run`, which prints what would change on Google Play and sends nothing.
- `--tag` on `lairport submit android` or `lairport submit ios` tags the build's commit, such as `app-v1.2.0+42`, for `lairport diff` to compare with. After a cloud send, make that tag by hand, and don't push it if a workflow builds the app from `app-v*` tags: it would build and upload again.
- The dashboard's Submissions page shows each release's review state (in review, approved, rejected, live) with a Promote button, and Destinations shows what's live per track with rollout controls.

Lairport Cloud numbers each bundle above the highest version code Play has, so cloud builds never hit "version code already used"; a `--build-number` Play already has is refused before the build is charged.

The first upload, from either, is the app's first bundle. Its version code must be higher than any build of the app on anyone's phone, test builds included, or those phones can't update to it; check `[app] build` in `lairport.toml`, or pass `--build-number` with a number. Then, in Play Console, the app's Test and release, Testing, Internal testing, Testers: make an email list with the developer's address. The Testers tab has the opt-in link to open on the phone.

To upload by hand instead, such as without a service account: Internal testing, Create new release, accept Play App Signing, upload the AAB, and roll it out. If it says the version code is already used, a failed earlier try kept the bundle: choose **Add from library**.

What Google Play answers:

- **A draft:** some apps created before Play asked for the package name on Create app keep releases as drafts until one is rolled out. The developer rolls it out in Play Console once; later uploads go out on their own. A new app's first upload goes out on its own.
- **Not sent for review:** managed publishing is on, or a review was rejected. Send it from Play Console's Publishing overview.
- **Android Developer API has not been used in project N:** the API is off in the service account's Cloud project. `gcloud services enable androidpublisher.googleapis.com --project N`, or open https://console.cloud.google.com/apis/library/androidpublisher.googleapis.com?project=N and Enable, then wait a few minutes.
- **403, or no permission:** the service account isn't invited, or lacks a permission for this app. Testing tracks need `Release to testing tracks`; production needs `Release to production, exclude devices, and use Play App Signing` (step 5).
- **404, package not found:** Play has no app with `app.id` as its package name (step 4.1), or `app.id` differs from it.
- **Invalid JWT Signature:** a new key Google hasn't accepted yet. Wait two minutes and try again.
- **"This App Bundle contains native code, and you've not uploaded debug symbols":** a warning, not a refusal; the release goes out. Bundles built with a Lairport release after 0.9.1 carry the symbol tables (`debugSymbolLevel = "SYMBOL_TABLE"` in the generated Gradle file), and the warning stops; until then, ignore it.
- **400 "Precondition check failed", with no other detail:** usually on the first release to production (`promote --to production` or `--submit=production`), when the developer account has no production access yet. New personal accounts need a closed test with 12 testers for 14 days, then Apply for production on Play Console's Dashboard; ask the developer to check there. Otherwise, Publishing overview and Policy status show what blocks releases.
- **Version code already used:** from this machine, build again with `--build-number auto`, or raise `[app] build`; cloud builds number above Play's highest on their own. For an upload by hand, use Add from library instead.

## 8. TestFlight (iOS)

iOS builds and uploads need a Mac with Xcode for now; cloud iOS builds are coming soon.

1. The developer enrolls in the Apple Developer Program (https://developer.apple.com/programs/enroll/), as an organization with a D-U-N-S number (look one up or request it free at https://developer.apple.com/enroll/duns-lookup/; it can take days) or as an individual.
2. Register `app.id` as an explicit App ID at https://developer.apple.com/account/resources/identifiers/list, and create the app at https://appstoreconnect.apple.com/apps (the + button, New App) with that bundle ID. Apple's API can't create apps.
3. At https://appstoreconnect.apple.com/access/integrations/api, create an API key with the App Manager role (Admin if Xcode should create certificates), and download the `.p8`. Set `APPLE_API_KEY` to its key ID and `APPLE_API_ISSUER` to the issuer ID, and save the `.p8` in `~/.appstoreconnect/private_keys/` or set `APPLE_API_KEY_PATH`.
4. Set `team_id` under `[ios]` in `lairport.toml`, then run `lairport credentials ios check`.
5. On the Mac: `lairport build ios --release`, then `lairport submit ios`. The build reaches TestFlight once Apple processes it, usually within 30 minutes.
6. When `release.testflight_groups` names groups, `submit ios` waits up to an hour for Apple, then adds the build to them. `--no-wait` finishes after the upload and leaves the build out of the groups; the developer adds it in App Store Connect under TestFlight.
7. For the App Store itself, the developer picks the build for a version in App Store Connect and sends it to review, once the list in "Before you submit" is done.

Before the upload, `submit ios` reads the `.ipa` and stops when Apple would refuse it. `lairport submit ios --dry-run` runs the same checks on any system:

- **`submit::bundle_mismatch`:** the `.ipa` is another app's or another profile's.
- **`submit::not_a_store_build`:** it isn't signed for the App Store. Build with `--release`.
- **`submit::old_sdk`:** it was built with an SDK older than iOS 26. Update Xcode and build again.
- **`submit::no_privacy_manifest`:** it was built before `sync` wrote the manifest. Run `lairport sync` and build again.
- **`submit::insecure_connections`:** it allows plain http to any server. Build with the production profile.

After the upload, these mean the build is already there, so don't upload it again:

- **`submit::missing_compliance`:** the build waits for the export compliance answer. The developer gives it in App Store Connect under TestFlight, and adds the build to its groups there ("Before you submit" has the key that answers it for later builds).
- **`submit::still_processing` or `submit::groups_failed`:** the build isn't in its groups yet. The developer adds it under TestFlight.

Uploading to Google Play with `submit android` is stable. Sending from the cloud (Destinations, `build android --cloud --submit`, `promote`, `rollout`), Play App Signing, and uploading to TestFlight with `submit ios` are alpha. Say so when you suggest them.
