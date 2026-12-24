# lairport documentation

These guides match the version of `lairport` this application depends on.

- [Updating Installed Apps](updating-installed-apps.md): Learn which changes reach the apps people already have, how to release a feature that needs a new build, and how to ask people to update.
- [Installation](installation.md): Install the lairport CLI, add mobile to your Laravel Rust application, and open it on your phone.
- [Requirements](requirements.md): The toolchains your machine needs to run your app on iOS and Android, and how lairport doctor checks and fixes them.
- [The App Lifecycle and Back](app-lifecycle.md): Hear when your app leaves the screen and comes back, and let a page handle Back itself, such as to close its own menu.
- [Camera and Photos](camera.md): Take photos and videos with the phone's camera, let your users pick them from their photo library, upload them with an Inertia form, and save photos and videos back to the library.
- [In-App Browser](in-app-browser.md): Open web pages, such as your terms or a help article, over your app in a Custom Tab on Android and a Safari view on iOS, so your users never leave it.
- [The Keyboard](keyboard.md): Hear when the on-screen keyboard opens and closes, read its height, hide it, and keep your pages clear of it on iOS.
- [Running Your App](running.md): Preview your app in a phone's browser, run it natively in the iOS simulator, an Android emulator, or on a device, and learn what each one can test.
- [Screen Orientation](screen-orientation.md): Choose which way your app turns on a phone, and lock it at runtime, such as for a video.
- [Sharing](sharing.md): Open the phone's share sheet from your Inertia pages to share text, links, and files such as a photo or a PDF with any other app.
- [Toasts and Action Sheets](toasts-and-action-sheets.md): Show a short message that goes by itself, and offer a list of actions from the bottom of the screen.
- [Configuration](configuration.md): Every lairport.toml table and key, with types and defaults, generated from the CLI's JSON Schema.
- [The Device](device.md): Read an ID for this install, the phone's model and battery, turn on the flashlight, and open your app's page in Settings.
- [Playing Media](media.md): Play podcasts, music, and audiobooks that keep playing in the background, with controls on the lock screen and in the notification.
- [The Microphone](microphone.md): Record from the phone's microphone with pause, resume, and a level meter, and upload the recording to your Laravel app.
- [Files](files.md): Download and upload files with a progress bar and a Cancel button, read and write your app's own files, and learn which folders your pages can reach.
- [Store Reviews](reviews.md): Ask for a rating with the store's own review prompt, Google Play's in-app review on Android and StoreKit's on iOS, without leaving your app.
- [Directory Structure](structure.md): Where lairport init places your mobile app, which files are yours to edit, and which are generated for you.
- [Native Plugins](native-plugins.md): Add native features such as haptics, Face ID, and notifications to your app from lairport.toml, without writing Swift or Kotlin.
- [Building Your App](building.md): Build your app on your own machine for the iOS simulator, a device, Google Play, or the App Store with the lairport build command.
- [Shared Rust](shared-rust.md): Write validation, domain types, and encryption once in crates/shared and compile them into both your server and your app.
- [JavaScript Adapter](js-adapter.md): @lairport/core lets your Inertia pages call native features such as haptics, Face ID, sharing, and notifications, while the same pages keep working in a browser.
- [Authentication and Security](auth-and-security.md): How your app keeps Laravel sessions, CSRF protection, and native access safe on iOS and Android.
- [App Store Readiness](app-store-readiness.md): What App Review and Google Play ask of your app before you submit it, what Lairport does for you, and what is left for you to do.
- [Troubleshooting](troubleshooting.md): Fixes for the problems you're most likely to hit while running and building your app, from unreachable dev servers to failed Android builds.
- [Push Notifications](push-notifications.md): Send push notifications to your app's phones from Laravel, through Firebase Cloud Messaging on Android and the Apple Push Notification service on iOS.
- [CLI Reference](cli-reference.md): Every lairport command, argument and option, generated from the CLI's own help.
- [Example App](example-app.md): Read the Receipts reference app, a Laravel Rust app with sign-in, camera photos, shared validation, biometrics, and notifications, and run it on your own machine.
- [Licensing](licensing.md): Which license covers each part of Lairport, what you may do with its source code, and how Lairport relates to Laravel.
- [Desktop Apps](desktop-apps.md): Run your app in a window on macOS, Windows, or Linux, and package it as a desktop installer with the lairport CLI.
- [Laravel Server Integration](laravel-server.md): Use the lairport crate in your Laravel Rust server to register the mobile commands, serve the app's files, tell the app from a browser, and run retried requests once.
- [Navigation and Native Chrome](navigation.md): Add a native tab bar, header, and menu to your app from lairport.toml, and let your layouts hide the navigation the app already draws.
- [Working in One Repository](one-repository.md): How one Laravel Rust repository serves the web, iOS, Android, and desktop, which files a team touches to add Lairport, and when to share a file or split it.
- [Quick Start](quick-start.md): Install the lairport CLI and open your Laravel Rust app as an installed Android app, from a QR code on your phone.
- [Releasing to the Stores](releasing-to-the-stores.md): Sign your Android app, build it for release, and upload it to Google Play and TestFlight from your own machine with the free lairport CLI.
- [Upgrading Lairport](upgrading.md): Upgrade the lairport CLI, the lairport-laravel crate and the @lairport/core package in your app, then regenerate your native files with lairport sync.
