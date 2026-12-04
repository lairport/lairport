# @laravel-rust-mobile/core

Native device APIs for Inertia pages in a laravel-rust-mobile app. In the app, they use the device; in a browser or during server-side rendering, they do nothing or use the matching web API. One frontend keeps working on the web, iOS, and Android.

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
| `mobile.platform()` | `'ios'` or `'android'` | `'web'` |
| `mobile.haptics.impact(style?)`, `.success()`, `.warning()`, `.error()`, `.selection()`, `.vibrate(ms)` | Haptic feedback. Needs `haptics = true` in `[plugins]`. | Nothing. |
| `mobile.biometrics.available()` | Whether Face ID, Touch ID, or fingerprint unlock is set up. | `false` |
| `mobile.biometrics.authenticate(reason, options?)` | `true` once the user confirms, `false` if they cancel. Needs `biometric = true` and `permissions.biometrics`. | `false` |
| `mobile.share({ title, text, url })` | The share sheet where the WebView supports it. `false` when cancelled or unsupported, so you can fall back to copying the link. | The browser's share sheet, or `false`. |
| `mobile.notifications.requestPermission()`, `.granted()`, `.send(title, { body })` | Native notifications. Needs `notification = true` and `permissions.notifications`. | Web notifications. |
| `mobile.invoke(command, args?)` | Calls your own Tauri command in `apps/mobile/src/lib.rs`. | Throws; check `mobile.isNative()` first. |

Android's WebView has no share sheet yet, so `share` resolves `false` there until the native navigation plugin adds one.
