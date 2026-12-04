# laravel-rust-mobile documentation

These guides match the version of `laravel-rust-mobile` this application depends on.

- [Installation](installation.md): Install the laravel-mobile CLI, add mobile to your Laravel Rust application, and open it on your phone.
- [Requirements](requirements.md): The toolchains your machine needs to run your app on iOS and Android, and how laravel-mobile doctor checks and fixes them.
- [Running Your App](running.md): Preview your app in a phone's browser, run it natively in the iOS simulator, an Android emulator, or on a device, and learn what each one can test.
- [Configuration](configuration.md): Every mobile.toml table and key, with types and defaults, generated from the CLI's JSON Schema.
- [Directory Structure](structure.md): Where laravel-mobile init places your mobile app, which files are yours to edit, and which are generated for you.
- [Native Plugins](native-plugins.md): Add native features such as haptics, Face ID, and notifications to your app from mobile.toml, without writing Swift or Kotlin.
- [Building Your App](building.md): Build your app on your own machine for the iOS simulator, a device, Google Play, or the App Store with the laravel-mobile build command.
- [Push Notifications](push-notifications.md): Send push notifications to your app's phones from Laravel, through Firebase Cloud Messaging on Android and the Apple Push Notification service on iOS.
- [Shared Rust](shared-rust.md): Write validation, domain types, and encryption once in crates/shared and compile them into both your server and your app.
- [JavaScript Adapter](js-adapter.md): @laravel-rust-mobile/core lets your Inertia pages call native features such as haptics, Face ID, sharing, and notifications, while the same pages keep working in a browser.
- [Authentication and Security](auth-and-security.md): How your app keeps Laravel sessions, CSRF protection, and native access safe on iOS and Android.
- [App Store Readiness](app-store-readiness.md): How your app avoids App Store guideline 4.2 rejections for apps that feel like a website in a wrapper.
- [Troubleshooting](troubleshooting.md): Fixes for the problems you're most likely to hit while running and building your app, from unreachable dev servers to failed Android builds.
- [CLI Reference](cli-reference.md): Every laravel-mobile command, argument and option, generated from the CLI's own help.
- [Example App](example-app.md): Read the Receipts reference app, a Laravel Rust app with sign-in, camera photos, shared validation, biometrics, and notifications, and run it on your own machine.
- [Licensing](licensing.md): Which license covers each part of Lairport, what you may do with its source code, and how Lairport relates to Laravel.
