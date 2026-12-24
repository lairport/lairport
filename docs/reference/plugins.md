<!-- Generated from the plugin registry in crates/config/src/plugins.rs. Do not edit. -->

# Plugins

Set a plugin's key to `true` under `[plugins]` in `lairport.toml` to add it to your app.

| Key | Provides | Maintained by | Stage | License | Platforms |
| --- | --- | --- | --- | --- | --- |
| `autostart` | Opens the desktop app when the user signs in to their computer, for `native.autostart`. It stays off until your page turns it on, so ask the user first. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `barcode-scanner` | QR and barcode scanning. Needs `permissions.camera`. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android |
| `biometric` | Face ID, Touch ID, and fingerprint prompts. Needs `permissions.biometrics`. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS |
| `biometric-login` | Signs users back in with Face ID, Touch ID, or a fingerprint after their session ends, for `native.biometricLogin`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. | Lairport | Alpha | Proprietary | iOS, Android |
| `browser` | An in-app browser for `native.browser`: web pages such as your terms open over the app, in a Custom Tab on Android and a Safari view on iOS. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `camera` | Photos and videos from the camera and the photo library, for `native.camera` and `native.gallery`. The camera needs `permissions.camera`, and recording video on iOS also `permissions.microphone`. Picking from the photo library needs no permission, and saving to it needs `permissions.save_photos`. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `cli` | The options the desktop app was opened with, such as `--open /receipts`, for `native.cli`. Name them under `[[cli.args]]`. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `clipboard-manager` | Read and write the clipboard. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `deep-link` | Handle deep links. Installed automatically when `[deep_links]` is set. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `device` | The device for `native.device`: an ID for this install, the model, the battery's level and charging, the flashlight, and opening the app's page in Settings. Needs no permission. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `dialog` | The system's alert and confirm dialogs, for `native.dialog`. Every app has it, so you needn't set it. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `fs` | Reading and writing files in the app's own folder, for `native.files`, and on phones in its documents folder. On the desktop, also the files the user picks with `native.dialog`. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `geolocation` | The device's location. Needs `permissions.location`. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android |
| `global-shortcut` | Keyboard shortcuts that work while another app is in front, on the desktop, for `native.shortcuts`. Each needs Ctrl, Alt, Cmd, or Super, unless it is a function or media key. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `haptics` | Vibration and haptic feedback. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android |
| `http` | Requests that the app sends itself, so the browser's cross-origin rules don't apply, for `native.http`. Pages reach their own server and `network.hosts`. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `keyboard` | The on-screen keyboard for `native.keyboard`: when it opens and closes, its height, hiding it, and the bar above it on iOS. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `log` | A log file on the device for what your pages and the app report, for `native.log`. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `media` | Audio that keeps playing in the background, such as podcasts, music, and audiobooks, for `native.media`, with play, pause, and seek on the lock screen and in the notification. Adds the `audio` background mode to the iOS app. Needs no permission. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `microphone` | Microphone recording for `native.microphone`: start, pause, resume, and stop, with the sound's level for a meter, saved as AAC in an `.m4a` file. Needs `permissions.microphone`. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `nfc` | Reading and writing NFC tags on phones, for `native.nfc`. Needs `permissions.nfc`, and on iOS the NFC Tag Reading capability on your App ID. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `notification` | Local notifications your page shows at once, with `native.notifications`. Push (APNs and FCM) is not included. Needs `permissions.notifications`. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `push-notifications` | Push notifications through Firebase on Android and APNs on iOS, for `native.push`. Needs `permissions.notifications`, and on Android your Firebase project's `resources/native/google-services.json`. | Choochmeque (community) | Alpha | MIT | iOS, Android |
| `oauth` | Sign-in with an OAuth provider, such as Auth0, Cognito, or Entra ID, in the system's sign-in sheet, for `native.oauth`. The provider sends people back to `<scheme>://lairport/oauth`, so it needs `deep_links.schemes`. A paid plugin, from the `lairport` Cargo registry. | Lairport | Alpha | Proprietary | iOS, Android |
| `offline` | Requests made offline wait on the phone and are sent once it is back online, for `native.offline`. A paid plugin, from the `lairport` Cargo registry. | Lairport | Beta | Proprietary | iOS, Android |
| `opener` | Open links in other apps, for `native.opener`. Every app has it, so you needn't set it. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `os` | The operating system's version and architecture, and the user's locale, for `native.os`. Every app has it, so you needn't set it. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `persisted-scope` | Keeps the files the user picked open to `fs` after the desktop app restarts. Needs `fs`. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `positioner` | Moving the desktop app's window to a corner, an edge, or the center of the screen, for `native.window`. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `privacy-screen` | Hides the app in the app switcher, and on Android in screenshots, and locks it after time away until Face ID, a fingerprint, or the passcode unlocks it, for `native.privacyScreen`. Needs `permissions.biometrics`. A paid plugin, from the `lairport` Cargo registry. | Lairport | Alpha | Proprietary | iOS, Android |
| `process` | Quitting and restarting the desktop app, for `native.process`. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `review` | The store's own review prompt, for `native.review`: Google Play's in-app review on Android and StoreKit's on iOS. Needs no permission. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `secure-storage` | Secrets such as API tokens, kept in the iOS Keychain and the Android Keystore for `native.secureStorage`. Any script on your app's pages can read a plain secret, so keep long-lived tokens on your server where you can. A paid plugin, from the `lairport` Cargo registry. | Lairport | Alpha | Proprietary | iOS, Android |
| `share` | The system share sheet for text, links, and files, for `native.share`. Without it, `native.share` still shares text and links. | Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android |
| `shell` | Running the programs named under `[shell.commands]` on the user's computer, for `native.shell`. Every script on your pages can run them. Desktop only. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `sql` | Local SQLite databases that aren't encrypted, for `native.sql`. For migrations and transactions, see the paid `sqlite`. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `sqlite` | A local SQLite database with migrations, for `native.db`. It goes with the app's backups. A paid plugin, from the `lairport` Cargo registry. | Lairport | Beta | Proprietary | iOS, Android |
| `store` | A persistent key-value store. | Tauri | Stable | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `stronghold` | Encrypted files of small values, for `native.vault`. Your page supplies the password, so a vault protects a lost or copied disk, but not against a script on your pages. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `transfer` | Downloads to a file and uploads from one, with progress, cancel and resume, for `native.files`. | Tauri and Lairport | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
| `updater` | Updates the desktop app from your own server, for `native.updates`. Needs `updater.public_key`, which `lairport install updater` writes. Phones update through their stores. | Tauri | Alpha | MIT OR Apache-2.0 | macOS, Windows, Linux |
| `websocket` | WebSocket connections that the app opens itself, so a page can send headers, for `native.websocket`. Pages reach their own server and `network.hosts`. | Tauri | Alpha | MIT OR Apache-2.0 | iOS, Android, macOS, Windows, Linux |
