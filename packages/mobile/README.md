# @laravel-rust-mobile/core

Native device APIs for Inertia pages in a laravel-rust-mobile app. In the app, they use the device; in a browser or during server-side rendering, they do nothing or use the matching web API. One frontend keeps working on the web, iOS, Android, and the desktop app on macOS, Windows, and Linux.

```shell
npm install @laravel-rust-mobile/core
```

```tsx
import { mobile } from '@laravel-rust-mobile/core';

await mobile.haptics.success();

if (await mobile.biometrics.authenticate('Unlock your wallet')) {
    router.visit('/wallet');
}
```

In React or Vue components, use `useMobile()` from `@laravel-rust-mobile/core/react` or `@laravel-rust-mobile/core/vue`.

## API

| Call | In the app | In a browser |
| --- | --- | --- |
| `mobile.isNative()` | `true` | `false` |
| `mobile.platform()` | `'ios'` or `'android'`, or `'macos'`, `'windows'`, or `'linux'` in the desktop app | `'web'` |
| `mobile.isDesktop()` | `true` in the desktop app | `false` |
| `mobile.haptics.impact(style?)`, `.success()`, `.warning()`, `.error()`, `.selection()`, `.vibrate(ms)` | Haptic feedback. Needs `haptics = true` in `[plugins]`. | Nothing. |
| `mobile.biometrics.method()` | How `authenticate` checks it's the user: `'face'`, `'fingerprint'`, or `'iris'`, `'passcode'` on a phone with only a passcode, PIN, or pattern, or `null` when it has none. | `null` |
| `mobile.biometrics.available()` | Whether `authenticate` can check it's the user, with biometrics or the passcode. | `false` |
| `mobile.biometrics.authenticate(reason, options?)` | `true` once the user confirms, `false` if they cancel. Falls back to the passcode unless you pass `allowDeviceCredential: false`. Needs `biometric = true` and `permissions.biometrics`. | `false` |
| `mobile.share({ title, text, url })` | The system share sheet. `true` once the user shares (on Android, once the sheet opens), `false` when they cancel. | The browser's share sheet, or `false` where there is none, so you can fall back to copying the link. |
| `mobile.notifications.requestPermission()`, `.granted()`, `.send(title, { body })` | Native notifications. Needs `notification = true` and `permissions.notifications`. | Web notifications. |
| `mobile.storage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Small JSON values kept on the device between launches, like Laravel's cache. Not for secrets. Needs `store = true`. | `localStorage`. |
| `mobile.clipboard.copy(text)`, `.read()` | The system clipboard. Needs `clipboard-manager = true`. | The browser's clipboard, or `false` and `null`. |
| `mobile.location.current()` | `{ latitude, longitude, accuracy }`, asking the user first; `null` if they say no. Needs `geolocation = true` and `permissions.location`. | The browser's location, or `null`. |
| `mobile.scanner.scan(options?)`, `.cancel()` | The first barcode or QR code the camera reads, or `null` when cancelled. Scans behind the page by default (`windowed: true`), so give the page a transparent background and a Cancel button that calls `cancel()`. Needs `barcode-scanner = true` and `permissions.camera`. | `null` |
| `mobile.network.online()`, `.onChange(callback)` | Whether the device is online, and a listener for changes that returns a function to stop it. | The same. |
| `mobile.invoke(command, args?)` | Calls your own Tauri command in `apps/mobile/src/lib.rs`. | Throws; check `mobile.isNative()` first. |

Calling a feature whose plugin is not enabled throws an error that names the `[plugins]` line to add to `mobile.toml`.

In the desktop app, the phone-only features act as they do in a browser: haptics do nothing, `biometrics.available()` is `false`, and `scanner.scan()` resolves `null`. Location uses the WebView's, and storage, clipboard, notifications, and your own commands work as on phones.

## License

This package is licensed under the Lairport Source License. You may use it and change it for your own apps, but you may not modify it to commercialize it or to avoid Lairport's paid offerings. Each version becomes MIT two years after it is published. See [LICENSE](./LICENSE). Lairport is not affiliated with, endorsed by, or sponsored by Laravel.
