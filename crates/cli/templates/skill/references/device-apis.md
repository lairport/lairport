# Device APIs

Every API is on `native` from `@lairport/core`. In React or Vue, `useNative()` returns it too. Enable the plugin in the last column first, with `lairport install`.

| API | What it does | Plugin |
| --- | --- | --- |
| `native.isNative()`, `platform()`, `isDesktop()` | Where the page runs: `'ios'`, `'android'`, `'macos'`, `'windows'`, `'linux'`, or `'web'` | none |
| `native.share({ title, text, url })` | The system share sheet; `false` when there is none | none |
| `native.invoke(command, args)` | Your own commands in `apps/native/src/lib.rs` | none |
| `native.haptics.impact(style)`, `success()`, `warning()`, `error()`, `selection()`, `vibrate(ms)` | Haptic feedback | `haptics` |
| `native.biometrics.available()`, `method()`, `authenticate(reason)` | Face ID, Touch ID, or a fingerprint | `biometric` |
| `native.storage.get(key)`, `put()`, `has()`, `forget()` | A key-value store on the device | `store` |
| `native.clipboard.copy(text)`, `read()` | The clipboard | `clipboard-manager` |
| `native.location.current()`, `watch(callback)` | Where the device is, now or each time it moves | `geolocation` |
| `native.scanner.scan()`, `cancel()` | Barcodes and QR codes | `barcode-scanner` |
| `native.network.online()`, `onChange(callback)` | Whether the device is online | none |
| `native.dialog.alert(message)`, `confirm(message, { okLabel, cancelLabel })` | The system's alert and confirm dialogs | `dialog` |
| `native.dialog.actionSheet({ title, message, actions })` | A list of actions from the bottom of the screen; resolves the chosen label, or `null` | none (Alpha) |
| `native.toast(message, { duration })` | A short message that goes by itself: a Snackbar on Android, a banner on iOS | none (Alpha) |
| `native.app.onPause(callback)`, `onResume(callback)` | The app leaving the screen and coming back | none (Alpha) |
| `native.app.onBack(handler)` | Back pressed, on Android or the header's Back; return `true` to keep the page, such as to close its own menu | none (Alpha) |
| `native.screen.lock('portrait' \| 'landscape')`, `unlock()` | Lock the way the screen turns, within `app.orientation` | none (Alpha) |
| `native.opener.open(url)` | Opens a web page, `mailto:`, or `tel:` link outside the app | none |
| `native.os.version()`, `arch()`, `locale()` | The operating system's version, processor, and language | `os` |
| `native.deepLink.onOpen(callback)` | Each link that opens the app, before the app opens its page | `[deep_links]` (Alpha) |
| `native.camera.takePhoto()`, `recordVideo()`, `native.gallery.pickOne()`, `pick()` | A `File` from the camera or photo library, to upload with an Inertia form | `camera` (Alpha) |
| `native.gallery.save(file)` | Saves a photo or video (`File`, `Blob`, or a downloaded `path`) to the phone's photo library; `null` when refused, a download in a browser | `camera` (Alpha) and `[permissions] save_photos` |
| `native.browser.open(url)` | A web page over the app, in a Custom Tab or Safari view | `browser` (Alpha) |
| `native.keyboard.onChange(callback)`, `hide()`, `accessoryBar(visible)` | The on-screen keyboard | `keyboard` (Alpha) |
| `native.device.installId()`, `model()`, `battery()`, `flashlight(on)`, `openSettings()` | An ID for this install, the model, the battery, the flashlight, and the app's page in Settings | `device` (Alpha) |
| `native.microphone.start()`, `pause()`, `resume()`, `stop()`, `onLevel(callback)`, `onInterrupt(callback)` | Microphone recording as `.m4a`, with a level meter; a phone call pauses it. `stop()` resolves `{ path, name, type, duration, size, file() }`. Refusals throw `MicrophoneError` with a `code` such as `permissionDenied` | `microphone` (Alpha) |
| `native.media.play({ url, title, artist?, album?, artwork? })`, `pause()`, `resume()`, `stop()`, `seek(seconds)`, `state()`, `onChange(callback)` | Audio that keeps playing in the background, with lock-screen and notification controls. `state()` resolves `{ playing, position, duration, url }`; `onChange` hears `playing`, `paused`, `ended`, `position` about once a second, `interrupted`, `stopped`, and `error`. Plays https://, and files the app saved. Refusals throw `MediaError` with a `code` such as `notAllowed`. In a browser, an `<audio>` element with the Media Session API | `media` (Alpha) |
| `native.review.request()` | The store's review prompt, Google Play's or StoreKit's. Resolves once asked; the stores limit how often it shows and never say whether it did | `review` (Alpha) |
| `native.files.download(url, { name, onProgress })`, `upload(url, file, { field, data, method, onProgress })` | Downloads into the app's folder and uploads with progress. A `File` posts as a form with the session; a downloaded `path` is sent as the body, for `storage::temporary_upload_url`. Errors throw `TransferError` with `status` and `body` | `transfer` (Alpha) |
| `native.files.move(from, to, { overwrite })`, `copy(from, to, { overwrite })`, `list(folder?)` | Moves, copies, and lists the app's own files: documents (where `download` saves), data, cache, and Downloads on the desktop. A bare name is in documents; other paths are refused. Refuses to replace a file unless `overwrite` | none (Alpha) |
| `native.notifications.granted()`, `requestPermission()`, `send(title, options)` | Local notifications | `notification` |
| `native.push.register()`, `unregister()`, `onTap(callback)`, `onReceive(callback)` | Push notifications | `push-notifications` |
| `native.secureStorage.get()`, `put()`, `has()`, `forget()` | The Keychain and Android Keystore | `secure-storage` (paid) |
| `native.biometricLogin.available()`, `enabled()`, `enable(reason)`, `login(reason)`, `disable()` | Sign back in with Face ID or a fingerprint | `biometric-login` (paid) |
| `native.privacyScreen.enable()`, `disable()`, `lockAfter(seconds)`, `lockAfterIdle(seconds)`, `status()`, `unlock()`, `onLock()`, `onUnlock()` | Hide the app in the switcher, and lock it after time away or idle | `privacy-screen` (paid, Alpha) |
| `native.oauth.signIn(provider)`, `refresh()`, `redirectUri()` | OAuth sign-in in the system's sheet | `oauth` (paid, Alpha) |
| `native.db.select()`, `selectOne()`, `insert()`, `update()`, `delete()`, `statement()`, `transaction()`, `migrate()` | A SQLite database on the phone | `sqlite` (paid) |
| `native.offline.post()`, `put()`, `patch()`, `delete()`, `queued()`, `sync()`, `onSync()`, `forget()` | Requests that wait for a connection | `offline` (paid) |

Every `on...` function, and `location.watch`, returns a function that stops listening. `lairport docs js-adapter` has every option and return value.

## Calling the device from a page

Import `native` from `@lairport/core` in any page. In a browser each call uses the web's own version, such as the file chooser for `native.gallery.pickOne()`, or does nothing. During server-side rendering it does nothing. A call like this one needs no branch:

```tsx
import { native } from '@lairport/core';

function remove(log: SymptomLog) {
    if (confirm('Remove this symptom log?')) {
        void native.haptics.impact('light');
        router.delete(`/symptoms/${log.id}`);
    }
}
```

Enable the plugin first (`haptics = true` under `[plugins]` in `lairport.toml`).

Features that exist only in the app resolve `null` or `false` in a browser, never throw: `native.oauth.signIn()`, `native.scanner.scan()`, `native.push.register()`, `native.biometrics.available()`, `native.biometricLogin.login()`, `native.device.model()`, and `native.secureStorage.put()`. Write the web version as that result's branch, so one page serves both, and never leave it as a dead end. The same `null` covers a user who cancels in the app:

```tsx
const tokens = await native.oauth.signIn(provider);

if (!tokens) {
    return router.visit('/login');
}
```

`native.db` is the one exception: it throws in a browser, so call it only when `native.isNative()` is `true`.

## Photos

To take a photo, a plain file input opens the camera on both phones. It needs no plugin, only `[permissions] camera`. Submit it with an ordinary Inertia form:

```html
<input type="file" accept="image/*" capture="environment">
```

## Barcodes

Scan barcodes with `native.scanner.scan()`, on a page with a transparent background and a Cancel button that calls `native.scanner.cancel()`. It scans behind the page, because the full-screen scanner covers it and the Back button does not close it, so a scan that finds no code would trap the user.

## Push notifications

`lairport docs push-notifications` has the Firebase and APNs setup, the `.env` keys, and the notification icon.

- Run `lairport install push-notifications`. After login, call `native.push.register()` on the phone and send its token to your server.
- On the server, send with the `lairport::push::Push` notification channel (`#[via(Push)]`). Its `PushMessage` can set `.url(...)` and `.badge(n)`.
- `native.push.onTap(callback)` runs when the user taps a notification, and `onReceive(callback)` when one arrives while the app is open. Both return a function that stops listening.
- Add a `#[listener]` for `lairport::push::DeviceGone` that deletes the device.
- On logout, call `native.push.unregister()` and delete the phone's device.

## Downloads and uploads (Alpha)

Downloads carry no session cookie, so the page downloads its own routes through a `url::temporary_signed_route` URL behind `ValidateSignature`. Show an `onProgress` bar for `native.files.download()` and `upload()`.

## Microphone (Alpha)

- Use `onLevel(callback)` for a meter, and `onInterrupt(callback)` to offer resuming after a phone call.
- Post `await recording.file()` with Inertia, or send `path` with `native.files.upload`.
- Pages that record with `getUserMedia` themselves still work in release builds, but not during `lairport dev` on an iPhone.

## Background audio (Alpha)

`native.media.play()` keeps playing with the screen off and pauses for phone calls. Use `onChange(callback)` for a progress bar. Video needs no plugin: a `<video>` element plays full screen.

## Store reviews (Alpha)

Call `native.review.request()` after a moment people are glad of, never from a button. Apple and Google limit how often the prompt shows and never say whether it did.
