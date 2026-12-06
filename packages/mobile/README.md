# @lairport/core

Native device APIs for Inertia pages in a lairport app. In the app, they use the device; in a browser or during server-side rendering, they do nothing or use the matching web API. One frontend keeps working on the web, iOS, Android, and the desktop app on macOS, Windows, and Linux.

```shell
npm install @lairport/core
```

```tsx
import { mobile } from '@lairport/core';

await mobile.haptics.success();

if (await mobile.biometrics.authenticate('Unlock your wallet')) {
    router.visit('/wallet');
}
```

In React or Vue components, use `useMobile()` from `@lairport/core/react` or `@lairport/core/vue`.

## API

| Call | In the app | In a browser |
| --- | --- | --- |
| `mobile.isNative()` | `true` | `false` |
| `mobile.platform()` | `'ios'`, `'android'`, `'macos'`, `'windows'`, or `'linux'` | `'web'` |
| `mobile.isDesktop()` | `true` in the desktop app | `false` |
| `mobile.haptics.impact(style?)`, `.success()`, `.warning()`, `.error()`, `.selection()`, `.vibrate(ms)` | Haptic feedback. Needs `haptics = true`. | Nothing. |
| `mobile.biometrics.method()` | `'face'`, `'fingerprint'`, `'iris'`, or `'passcode'`, or `null` when there is none. Needs `biometric = true`. | `null` |
| `mobile.biometrics.available()` | Whether `authenticate` can check it's the user. Needs `biometric = true`. | `false` |
| `mobile.biometrics.authenticate(reason, options?)` | `true` once the user confirms, `false` if they cancel. Needs `biometric = true` and `permissions.biometrics`. | `false` |
| `mobile.notifications.requestPermission()`, `.granted()`, `.send(title, options?)` | Local notifications. Needs `permissions.notifications`, and `push-notifications = true` on phones. | Web notifications. |
| `mobile.push.register()`, `.unregister()`, `.onTap(callback)`, `.onReceive(callback)` | Push notifications. Needs `push-notifications = true` and `permissions.notifications`. | `null`, and nothing. |
| `mobile.storage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Small JSON values kept between launches. Needs `store = true`. | `localStorage`. |
| `mobile.clipboard.copy(text)`, `.read()` | The system clipboard. Needs `clipboard-manager = true`. | The browser's clipboard. |
| `mobile.location.current()` | `{ latitude, longitude, accuracy }`, or `null`. Needs `geolocation = true` and `permissions.location`. | The browser's location, or `null`. |
| `mobile.scanner.scan(options?)`, `.cancel()` | The first barcode or QR code read, or `null`. `options.camera` is `'back'` (default) or `'front'`. Needs `barcode-scanner = true` and `permissions.camera`. | `null` |
| `mobile.network.online()`, `.onChange(callback)` | Whether the device is online, and a listener for changes. | The same. |
| `mobile.share(data)` | The system share sheet. | The browser's share sheet, or `false`. |
| `mobile.invoke(command, args?)` | Calls your own Tauri command in `apps/mobile/src/lib.rs`. | Throws. |
| `mobile.secureStorage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Secrets in the Keychain or Keystore. Paid: needs `secure-storage = true`. | The fallback, and `put` stores nothing. |
| `mobile.biometricLogin.available()`, `.enabled()`, `.enable(reason)`, `.login(reason)`, `.disable()` | Log in behind biometrics. Paid: needs `biometric-login = true` and `permissions.biometrics`. | `false` |
| `mobile.privacyScreen.enable()`, `.disable()`, `.lockAfter(seconds)`, `.status()`, `.unlock(reason?)`, `.onLock(callback)`, `.onUnlock(callback)` | Hide and lock the app. Paid: needs `privacy-screen = true` and `permissions.biometrics`. | Does nothing. |
| `mobile.oauth.redirectUri()`, `.signIn(provider)`, `.refresh(provider, refreshToken)` | Sign in with an OAuth provider. Paid: needs `oauth = true` and `deep_links.schemes`. | `null` |
| `mobile.db.select()`, `.selectOne()`, `.insert()`, `.update()`, `.delete()`, `.statement()`, `.transaction()`, `.migrate()` | A SQLite database on the phone. Paid: needs `sqlite = true`. | Throws. |
| `mobile.offline.post()`, `.put()`, `.patch()`, `.delete()`, `.queued()`, `.sync()`, `.onSync(callback)`, `.forget(id)` | Requests that queue while offline and send once back online. Paid: needs `offline = true`. | Sent right away, never queued. |

The [JavaScript Adapter](https://docs.lairport.app/js-adapter/) guide gives each call's full signature, what it does in every place it runs, and the setting or paid plugin it needs.

## License

This package is licensed under the Lairport Source License. You may use it and change it for your own apps, but you may not modify it to commercialize it or to avoid Lairport's paid offerings. Each version becomes MIT two years after it is published. See [LICENSE](./LICENSE). Lairport is not affiliated with, endorsed by, or sponsored by Laravel.
