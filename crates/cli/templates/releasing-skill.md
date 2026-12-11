---
name: releasing-to-the-stores
description: Takes this app from nothing to builds on Google Play and TestFlight with lairport: store accounts, the Android upload key, the first upload Google requires by hand, package ownership, the Play service account, App Store Connect keys, and `lairport build android --cloud --submit`. Use when someone asks to publish, release, ship, or submit the app, set up Google Play or the App Store, or fix a failed upload.
---

# Releasing to the stores

You walk the developer through taking this app to Google Play and TestFlight. Most steps happen in Google's and Apple's consoles, which only the developer can use, so give one step at a time, say exactly where to click, and wait for them to finish it. Run the `lairport` commands yourself. Every upload publishes to a store, even a testing track, so ask before you run `submit` or `--submit`. The `lairport-laravel` crate's docs include `releasing-to-the-stores.md` for this version; read it when a step here isn't enough.

Start by asking what's already done (a Play or Apple account, an upload key, an app in Play Console) and begin at the first step that isn't. Give the direct link with every console step below.

Never ask the developer to paste a key, password, or JSON key into the chat. They save key files where the commands below read them, or add them in the Lairport Cloud dashboard.

## 1. Check the app is ready

- Run `lairport doctor --release`. Fix what it reports before any store step.
- `server.url` in `lairport.toml` must be the production server, not localhost or a quick tunnel; `build --release` refuses those.
- `[app] version` and `build` are what the stores show. Each upload needs a higher `build`; cloud builds raise it on their own.
- Google Play needs `[android] target_sdk = 36` or higher. Set it and run `lairport sync`.

## 2. Google Play account

The developer creates it at https://play.google.com/console/signup.

- **An organization** (a company with a D-U-N-S number) skips Google's rule for new personal accounts: 12 testers in closed testing for 14 days before the first production release. Internal testing works on either.
- **A personal account** is fine for internal testing, and quicker. It can't become an organization later; the app moves by an app transfer instead.

## 3. Android upload key

Every Play update must be signed with the same upload key, so it's created once and backed up.

- To keep it only in Lairport Cloud, which signs cloud builds: `lairport credentials android create --cloud`. The dashboard's Signing page has its fingerprints and a backup download.
- To keep it on this machine: `lairport credentials android create`, then `lairport credentials android push` to sign cloud builds with it too.

Tell the developer to download or copy a backup to a safe place now.

## 4. The app in Play Console, and its first bundle by hand

Google's API only updates apps that already have a bundle, so the first one goes up by hand.

1. In Play Console (https://play.google.com/console), Home, then Create app, with `app.id` from `lairport.toml` as the package name.
2. **Package ownership.** If Play Console asks for the upload key's SHA-256 fingerprint, give it the one from `credentials android create` or the dashboard's Signing page. It then asks for an APK that contains `assets/adi-registration.properties` with a snippet it shows. Have the developer save that snippet in `resources/native/android/assets/adi-registration.properties` (only the snippet, one line), then build an APK signed with the same key: `lairport build android --cloud --apk` with the key in the cloud, or `lairport build android --apk --release` with it on this machine. `lairport sync` copies everything in `resources/native/android/assets/` into the APK and AAB; the file is harmless to keep. Lairport Cloud's build image carries the folder only from Lairport 0.9 on, so until the cloud runs 0.9, build this APK on this machine, or have the developer sign one with the key backup.
3. Build the AAB: `lairport build android --cloud --release`, or `lairport build android --release` here.
4. In Play Console: the app, then Test and release, Testing, Internal testing, Create new release. Accept Play App Signing, upload the AAB, then under Testers make an email list with the developer's address, and roll it out. The Testers tab has the opt-in link to open on the phone.

## 5. The Play service account

Run `lairport credentials android setup`. It needs the gcloud CLI: if `gcloud` is missing, install it (`brew install --cask gcloud-cli` on a Mac, otherwise https://cloud.google.com/sdk/docs/install), then run `gcloud auth login`, which opens a browser where the developer signs in with the Google account that owns the Play Console account. If gcloud asks them to accept Google Cloud's terms, that's once, at https://console.cloud.google.com. With gcloud signed in, it creates a Google Cloud project, enables the Google Play Android Developer API, creates the `lairport-submit` service account, and saves its JSON key to `~/.lairport/google-play.json` (or where `GOOGLE_APPLICATION_CREDENTIALS` points), readable only by the developer. `--project <ID>` uses an existing project; `--dry-run` prints the gcloud commands. Rerunning it skips what's done.

Google lets only the developer invite the account, so the command prints the steps and waits: in Play Console (https://play.google.com/console), Users and permissions in the left menu, Invite new users, paste the account's email, add this app under App permissions with Release to testing tracks, then Invite user. It checks the account can reach `app.id` and, when `lairport login` is signed in, sends the key to Lairport Cloud. Without a terminal it stops with `credentials::play_not_invited` until the invite is done; run it again then.

If gcloud isn't an option, the developer does the same by hand: enable the API at https://console.cloud.google.com/apis/library/androidpublisher.googleapis.com, create a service account at https://console.cloud.google.com/iam-admin/serviceaccounts, then its Keys tab, Add key, JSON, save it as above, and invite its email in Play Console. Then `lairport credentials android push` sends the upload key and the service account to Lairport Cloud, or the developer adds the JSON key on the app's Destinations page in the dashboard.

## 6. Submit

- From the cloud: `lairport build android --cloud --submit` builds an AAB, uploads it to a destination, and waits for Google Play's answer. A destination is a saved target, such as Google Play internal testing, that every send uses the app's one service account for. Plain `--submit` uses the track in `release.play_track` (`internal` by default); `--submit="QA testers"` names a destination, and `--submit=beta` a track. `lairport destinations` lists them, `lairport destinations create "QA testers" --track alpha` saves one, and the dashboard's Submissions page shows what was sent to each. `lairport submit android --build 9 --to "QA testers"` sends a cloud build already made, and the build's page has Send to Google Play.
- From this machine: `lairport build android --release`, then `lairport submit android`.

What Google Play answers:

- **A draft:** the app has never been released, so Play keeps releases as drafts. The developer rolls it out in Play Console once; later uploads go out on their own.
- **Not sent for review:** managed publishing is on, or a review was rejected. Send it from Play Console's Publishing overview.
- **Android Developer API has not been used in project N:** the API is off in the service account's Cloud project. `gcloud services enable androidpublisher.googleapis.com --project N`, or open https://console.cloud.google.com/apis/library/androidpublisher.googleapis.com?project=N and Enable, then wait a few minutes.
- **403, or no permission:** the service account isn't invited, or lacks release permissions for this app.
- **404, package not found:** the app has no bundle yet (step 4), or `app.id` differs from Play Console's package name.
- **Version code already used:** build again; each upload needs a higher build number.

## 7. TestFlight (iOS)

iOS builds and uploads need a Mac with Xcode for now; cloud iOS builds are coming soon.

1. The developer enrolls in the Apple Developer Program (https://developer.apple.com/programs/enroll/), as an organization with a D-U-N-S number (look one up or request it free at https://developer.apple.com/enroll/duns-lookup/; it can take days) or as an individual.
2. Register `app.id` as an explicit App ID at https://developer.apple.com/account/resources/identifiers/list, and create the app at https://appstoreconnect.apple.com/apps (the + button, New App) with that bundle ID. Apple's API can't create apps.
3. At https://appstoreconnect.apple.com/access/integrations/api, create an API key with the App Manager role (Admin if Xcode should create certificates), and download the `.p8`. Set `APPLE_API_KEY` to its key ID and `APPLE_API_ISSUER` to the issuer ID, and save the `.p8` in `~/.appstoreconnect/private_keys/` or set `APPLE_API_KEY_PATH`.
4. Set `team_id` under `[ios]` in `lairport.toml`, then run `lairport credentials ios check`.
5. On the Mac: `lairport build ios --release`, then `lairport submit ios`. The build reaches TestFlight once Apple processes it, usually within 30 minutes. `release.testflight_groups` adds it to those groups.

Uploading to Google Play with `submit android` is stable. Sending from the cloud (Destinations, `build android --cloud --submit`), Play App Signing, and uploading to TestFlight with `submit ios` are alpha. Say so when you suggest them.
