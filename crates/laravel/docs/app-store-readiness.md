# App Store Readiness

## Introduction

Apple and Google review your app before anyone can download it. This guide lists what they ask for, what Lairport already does about it, and what is left for you. The decision is always theirs, so nothing here promises an approval.

The rule that matters most to an app built from web pages is Apple's guideline 4.2. It says your app should include "features, content, and UI that elevate it beyond a [repackaged website](https://developer.apple.com/app-store/review/guidelines/#minimum-functionality)". Native touches help, but Apple also looks at whether your app is useful, and only your app's own features can answer that.

The store rules on this page were read on December 24, 2026. They change often, so follow the links before you submit.

## Native Touches

Each of these makes your app feel at home on the phone. Most need only a line in `lairport.toml`:

| Feature | How to enable it | Stage |
| --- | --- | --- |
| A native splash screen | The `[splash]` section of `lairport.toml`. | Available |
| Haptics on key actions | `haptics = true` under `[plugins]`. | Available |
| A native tab bar | `[[tabs]]`. See [Navigation](/navigation/#adding-a-native-tab-bar). | Stable on Android, beta on iOS |
| A native header | `[header]`. See [Navigation](/navigation/#adding-a-native-header). | Stable on Android, beta on iOS |
| Pages that open in a sheet | `presentation = "modal"` in a `[[rules]]` entry. See [Navigation](/navigation/#setting-rules-for-pages). | Alpha |
| Native screens in SwiftUI and Compose | `lairport install native-screens`. See [Native Screens](/native-screens/). | Alpha, and not checked on a physical iPhone |
| The native share sheet | `native.share()` in the [JavaScript adapter](/js-adapter/). | Available on iOS and Android |
| A bundled offline page | Built in. Replace it with your own `resources/native/offline.html`. | Beta |

Beyond these, you should enable the device features your app genuinely uses, such as notifications, biometrics, or the camera. Then turn on airplane mode and open your app, as a reviewer may, to see what it shows without a connection.

## Before You Submit

Start with the `doctor` command. With the `--release` option, it checks what it can and prints a fix or a next step for the rest:

```sh
lairport doctor --release
```

For Apple, its `Privacy manifest`, `Export compliance`, `App ID capabilities`, `Sign in options`, and `Account deletion` checks cover part of the list below. A passing check doesn't mean that Apple agrees.

### The App Store

These are the rules that apps built with Lairport are most likely to meet:

| Rule | What Lairport does | What you do |
| --- | --- | --- |
| [2.1](https://developer.apple.com/app-store/review/guidelines/#app-completeness): the app is complete, and reviewers can sign in | `doctor` checks that `server.url` is a production URL. | Give App Review a [demo account that works](https://developer.apple.com/help/app-review/before-submitting-for-review/complete-review), and keep your server up during the review. |
| [2.5.2](https://developer.apple.com/app-store/review/guidelines/#software-requirements): no downloaded code that adds or changes features | Your native code ships inside the app. Your pages come from your server, as in any web app. | Keep the app's purpose the same between reviews. Send a new version to review when you add a major feature. |
| [3.1.1](https://developer.apple.com/app-store/review/guidelines/#in-app-purchase): digital goods use in-app purchase | Nothing. The [Purchases](/purchases/) recipe adds in-app purchase. | See [Selling in Your App](#selling-in-your-app). |
| [4.2](https://developer.apple.com/app-store/review/guidelines/#minimum-functionality): more than a repackaged website | The [native touches](#native-touches) above. | Offer something worth opening the app for, and use the phone's features where they help. |
| [4.8](https://developer.apple.com/app-store/review/guidelines/#login-services): a private way to sign in beside social login | `doctor` warns when the `oauth` plugin is on. | See [Offering a Private Way to Sign In](#offering-a-private-way-to-sign-in). |
| [5.1.1(v)](https://developer.apple.com/help/app-review/guideline-reference/5-1-1-account-deletion): people can delete their account in the app | The starter kits have it. `doctor` looks for a route that deletes the user. | See [Deleting Accounts](#deleting-accounts). |
| [5.1.1(ii)](https://developer.apple.com/help/app-review/guideline-reference/5-1-1-purpose-strings): permission texts say what the data is for | `sync` writes your `[permissions]` texts into the app, and `lairport config check` names a missing one. | Name the feature and give an example, such as "Scan receipts to attach them to expenses." |
| [Privacy manifest](https://developer.apple.com/documentation/bundleresources/privacy-manifest-files) | `sync` writes it, with the reasons for the APIs that Lairport and its plugins use. | See [The Privacy Manifest](#the-privacy-manifest). |
| [App Privacy answers](https://developer.apple.com/app-store/app-privacy-details/) and a [privacy policy](https://developer.apple.com/app-store/review/guidelines/#data-collection-and-storage) | Nothing. Only you know what your server keeps. | Answer the questions in App Store Connect. Link your privacy policy there and inside the app. |
| [Export compliance](https://developer.apple.com/documentation/security/complying-with-encryption-export-regulations) | `doctor` warns when the answer is missing. | See [Export Compliance](#export-compliance). |

App Store Connect also asks for screenshots, a support URL, and an [age rating](https://developer.apple.com/help/app-store-connect/manage-app-information/set-an-app-age-rating).

### Google Play

Google Play asks most of its questions on the [App content](https://support.google.com/googleplay/android-developer/answer/9859455) page of the Play Console, under Monitor and improve, then Policy and programs:

| Requirement | What Lairport does | What you do |
| --- | --- | --- |
| [Sign-in details](https://support.google.com/googleplay/android-developer/answer/9859455) | `doctor` checks that `server.url` is a production URL. | Give reviewers an account that works, and keep your server up. |
| [Data safety](https://support.google.com/googleplay/android-developer/answer/10787469) and a privacy policy | Nothing. Only you know what your server keeps. | Declare what your app collects. Data that your own pages send from the WebView counts too. |
| [Account deletion](https://support.google.com/googleplay/android-developer/answer/13327111) | The starter kits delete accounts in the app. | Add a public web link as well. See [Deleting Accounts](#deleting-accounts). |
| [Advertising ID](https://support.google.com/googleplay/android-developer/answer/6048248) | No Lairport plugin shows ads or asks for the ID. | Answer No, unless code you added uses it. |
| [Target audience](https://support.google.com/googleplay/android-developer/answer/9867159) | Nothing. | Choose your age groups. An app for children must also follow the Families policy. |
| [Content rating](https://support.google.com/googleplay/android-developer/answer/9898843) | Nothing. | Fill in the questionnaire. Google Play removes apps without a rating. |
| [Target API level](https://support.google.com/googleplay/android-developer/answer/11926878) 36 or higher | `doctor` checks it. | Set `target_sdk = 36` under `[android]` if the check fails. |
| [Foreground service](https://support.google.com/googleplay/android-developer/answer/13392821), with the `media` plugin | `doctor` and `submit android` remind you. | Declare media playback, with a link to a video that shows it. See [Releasing to Google Play](/media/#releasing-to-google-play) for sample answers. |
| [Payments](https://support.google.com/googleplay/android-developer/answer/9858738) | Nothing. | See [Selling in Your App](#selling-in-your-app). |

If you have a personal developer account created after November 13, 2023, you must also run a [closed test](https://support.google.com/googleplay/android-developer/answer/14151465) before your first production release. At least 12 testers must stay opted in for 14 days in a row. Then apply for production access on the Play Console's Dashboard.

## Offering a Private Way to Sign In

If people sign in to your app with Google, Facebook, or another social login, guideline 4.8 asks you to offer an equal option that respects their privacy. That option collects only a name and an email address, lets people keep their email address private, and doesn't collect what they do in your app for advertising unless they agree. Sign in with Apple is the usual choice, and [Social Sign-In](/social-sign-in/#sign-in-with-apple) shows how to add it.

You don't need one when your app uses only your own accounts, or when it's a business or education app where people sign in with an account they already have at work or school. The guideline lists the other exceptions.

## Deleting Accounts

If people can create an account in your app, both stores ask that they can delete it there too. Turning the account off isn't enough for Apple.

Thankfully, both the hybrid and native starter kits come with this. The Profile page in Settings has a Delete account button that asks for the password first. The deletion is a route in `src/routes/web.rs`:

```rust
route.delete("/settings/profile", profile::destroy);
```

The route deletes the user. If your app keeps more about a person, such as their uploaded files, delete that in the same handler. In an app without a starter kit, add a page and a route like this one.

Google Play also wants a web link where people can ask for deletion without the app, since they may have removed it. The page must name your app and make the way to delete an account easy to find. The kits' Profile page needs a login, so link to a public page that explains the steps and leads there. Enter the link in the Data safety form.

## Selling in Your App

Guideline 3.1.1 asks you to use Apple's in-app purchase for anything digital that people unlock in the app, such as a subscription or a premium feature. Physical goods, and services used outside the app, are the opposite: they [must use another way to pay](https://developer.apple.com/app-store/review/guidelines/#goods-and-services-outside-of-the-app), such as Apple Pay or a card. [Purchases](/purchases/) shows how to sell through both stores.

In the United States, your app may also show buttons and links to other ways to pay. Elsewhere it may not, unless Apple grants you an entitlement for that region. Your web app's pricing page may break this rule inside the app, so check the pages your app can reach.

Google Play has a similar [payments policy](https://support.google.com/googleplay/android-developer/answer/9858738), with its own [rules for the United States](https://support.google.com/googleplay/android-developer/answer/15582165).

## The Privacy Manifest

Apple asks each app to give a reason for using certain system APIs. The reasons go in a file named `PrivacyInfo.xcprivacy`, and App Store Connect refuses an app that leaves one out. The `sync` command writes the file to `apps/native/PrivacyInfo.xcprivacy`, so commit it with your app. Every app declares these reasons:

| API | Reason | Why |
| --- | --- | --- |
| `FileTimestamp` | `C617.1` | The app reads the dates and sizes of its own files. |
| `FileTimestamp` | `3B52.1` | The file picker reads those of a file the user chose. |
| `SystemBootTime` | `35F9.1` | The app measures how much time has passed. |
| `UserDefaults` | `CA92.1` | The app keeps its own settings, such as the theme. |

The `sqlite`, `offline`, and `sql` plugins add `DiskSpace` with the reason `E174.1`, because SQLite asks the phone what kind of file system it writes to. It is the closest reason Apple offers, not an exact match. No upload to App Store Connect has confirmed these reasons yet.

If your own Swift code, or a library you added, uses one of these APIs, add its [reason](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api) under `[ios.privacy.accessed_apis]`. The file also lists the data your app collects. Lairport leaves that list empty, because it can't know what your server keeps. Add one entry for each type, and give the same answers under App Privacy in App Store Connect:

```toml title="lairport.toml"
[ios.privacy.accessed_apis]
DiskSpace = ["E174.1"]

[[ios.privacy.collected_data]]
type = "EmailAddress"
linked = true
purposes = ["AppFunctionality"]
```

Then run `lairport sync`. The [configuration](/configuration/) reference describes each key.

## What Each Plugin Handles

Both stores ask what data your app collects. To them, collecting means sending data off the phone, so what stays on the phone doesn't count. Lairport's plugins send nothing to Lairport. What they give your pages counts once your pages send it to your server:

| Plugin | The data it handles |
| --- | --- |
| `biometric-login` | Your app's remember cookie, locked on the phone. The phone checks the face or fingerprint, and your app never sees it. |
| `browser` | Nothing itself. The site it opens may collect data of its own. |
| `camera` | The photos and videos people take or choose. Their location is removed unless you pass `keepLocation`. |
| `device` | A random ID for the install, the phone's model, and the battery. |
| `keyboard` | Whether the keyboard is open, and its height. Never what people type. |
| `media` | The address and title of what plays. The server that holds the audio sees each request. |
| `microphone` | Recordings, kept on the phone until your page uploads them. |
| `oauth` | The tokens from your sign-in provider, which go to your page. They can hold a name and an email address. |
| `offline` | The requests that wait on the phone, with everything in their forms. |
| `privacy-screen` | Its own lock settings, on the phone. |
| `review` | Nothing. The store shows the prompt, and never tells your app what people answered. |
| `secure-storage` | The secrets your pages store, in the Keychain or encrypted with the Android Keystore. |
| `share` | The text, links, and files people share, which go to the app they choose. |
| `sqlite` | The rows your pages save, on the phone and in its backups. |
| `transfer` | The files people upload and download. |

Some plugins that Lairport doesn't make bring a Google library to Android, and the library sends data of its own. With `push-notifications`, Firebase collects an ID for the install and the app's version, as [Firebase's page](https://firebase.google.com/docs/android/play-data-disclosure) lists. Your server also stores each phone's push token. With `barcode-scanner`, ML Kit collects device details, identifiers, and usage data, as [ML Kit's page](https://developers.google.com/ml-kit/android-data-disclosure) lists. The `geolocation` plugin gives your pages the phone's location, which counts once they send it.

## Export Compliance

Apple asks about encryption for every build, and TestFlight holds the build until you answer. Lairport doesn't answer for you, because this is a legal question about your app. If your app uses no encryption, or only encryption that is exempt, you may answer once in `lairport.toml`:

```toml title="lairport.toml"
[ios.info_plist]
ITSAppUsesNonExemptEncryption = false
```

Apple says that encryption built into iOS, such as an HTTPS connection, is typically exempt. The `http`, `websocket`, `transfer`, and `stronghold` plugins bring their own encryption code instead, and so may a library you add. If your app has one of those, read [Apple's overview](https://developer.apple.com/help/app-store-connect/manage-app-information/overview-of-export-compliance) before you answer.

## Next Steps

Once your list is done, [Releasing to the Stores](/releasing-to-the-stores/) shows you how to build, check, and upload your app. To add more native touches, read [Navigation and Native Chrome](/navigation/) and [Native Plugins](/native-plugins/).
