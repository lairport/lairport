# @lairport/core

Native device APIs for Inertia pages in a lairport app. In the app, they use the device; in a browser or during server-side rendering, they do nothing or use the matching web API. One frontend keeps working on the web, iOS, Android, and the desktop app on macOS, Windows, and Linux.

```shell
npm install @lairport/core
```

```tsx
import { native } from '@lairport/core';

await native.haptics.success();

if (await native.biometrics.authenticate('Unlock your wallet')) {
    router.visit('/wallet');
}
```

In React or Vue components, use `useNative()` from `@lairport/core/react` or `@lairport/core/vue`.

## Components

`@lairport/core/react` and `@lairport/core/vue` also export these. They read the `native` prop your server shares, so nothing flashes.

| Name | What it does |
| --- | --- |
| `<AppOnly>`, `<WebOnly>` | Show their children only in the app, or only in a browser. |
| `useNativeChrome()` | `{ header, tabs, actions }`: what the app draws natively on the current page, so your layout can hide its own. |
| `<NativeHeader actions={[...]} menu={[...]}>` | Puts the page's buttons in the app's native header. Its children show wherever the app doesn't draw them, such as in a browser. |

```tsx
import { NativeHeader } from '@lairport/core/react';

<NativeHeader
    actions={[{ label: 'Save', icon: 'check', onClick: save, disabled: processing }]}
    menu={[{ label: 'Edit', href: `/notes/${note.id}/edit` }, { label: 'Delete', destructive: true, onClick: remove }]}
>
    <button onClick={save}>Save</button>
</NativeHeader>
```

Give each item a `label`, and an `href` to visit or an `onClick` to run. `icon`, `disabled`, and `destructive` are optional. The header has room for two buttons, and the others go first in its menu. Use one `<NativeHeader>` on a page.

## API

| Call | In the app | In a browser |
| --- | --- | --- |
| `native.isNative()` | `true` | `false` |
| `native.platform()` | `'ios'`, `'android'`, `'macos'`, `'windows'`, or `'linux'` | `'web'` |
| `native.isDesktop()` | `true` in the desktop app | `false` |
| `native.isMobile()` | `true` in the app on iOS and Android | `false` |
| `native.supports(feature)` | Whether the installed app has a plugin such as `'camera'`, a method such as `'gallery.save'`, or one of your own commands. `false` in an app built before Lairport 0.14. | `false` |
| `native.app.info()` | `{ platform, version, lairport, plugins }`. What an older app doesn't say is `null`. | `null` |
| `native.app.atLeast(version)` | Whether the installed app is this version or newer, such as `'1.4.0'`. | `false` |
| `native.app.onPause(callback)`, `.onResume(callback)` | Calls `callback` each time the app leaves the screen or comes back to it. Each returns a function that stops it. | Follows whether the page is visible, as in the desktop app. |
| `native.app.onBack(handler)` | Calls `handler` when the user presses Back, on Android or in the header. Return `true` to stay on the page, such as to close a menu. Returns a function that removes it, for when the page leaves. | Never calls back. |
| `native.setTheme(theme)` | Makes the header, tab bar, and status bar follow your app's own setting: `'light'`, `'dark'`, or `'system'`. Call it when the setting changes, and as each page loads. Nothing in the desktop app. | Nothing. |
| `native.screen.lock(orientation)`, `.unlock()` | Keeps the app `'portrait'` or `'landscape'`, within `orientation` under `[app]`, until `unlock` or a restart. Nothing in the desktop app. | Nothing. |
| `native.screen.keepAwake()`, `.allowSleep()` | Keeps the screen on, such as while a ticket shows, and lets it sleep again. Call `keepAwake` when the page mounts, as a full page load ends it. | The same, where the browser can. |
| `native.toast(message, options?)` | Shows a short message: a Snackbar on Android, and a banner at the top on iOS. `options.duration` is `'short'` (default) or `'long'`. | Shows it at the bottom of the page, as in the desktop app. |
| `native.dialog.alert(message, options?)`, `.confirm(message, options?)` | The system's own dialogs. `confirm` answers `true` when the user presses OK. `options` takes `title`, and `kind` for the icon on desktops, and for `confirm` also `okLabel` and `cancelLabel`. | `window.alert` and `window.confirm`. |
| `native.dialog.actionSheet(options)` | Offers `options.actions`, each a label or `{ label, destructive }`, and answers the chosen label, or `null` when the user cancels. `title`, `message`, and `cancelLabel` are optional. | A dialog in the page, as in the desktop app. |
| `native.opener.open(url)` | Opens an `http`, `https`, `mailto:`, or `tel:` link in the browser, mail, or phone app, outside your app. | Opens web pages in a new tab, and the others in their app. |
| `native.os.version()`, `.arch()` | The system's version, such as `'18.2.0'`, and the processor, such as `'aarch64'`. | `null` |
| `native.os.locale()` | The user's language and region, such as `'en-US'`, or `null`. | The browser's language. |
| `native.device.installId()` | A random ID for this install of the app, the same on every launch. A reinstall gets a new one. Needs `device = true`. Alpha. | An ID kept in `localStorage`. |
| `native.device.model()` | `{ manufacturer, model, simulator }`, such as `'Google'` and `'Pixel 8'`. `null` in the desktop app. Needs `device = true`. Alpha. | `null` |
| `native.device.battery()` | `{ level, charging }`, with a `level` from 0 to 1, or `null` when the device can't say. Needs `device = true`. Alpha. | The browser's battery, or `null`. |
| `native.device.flashlight(on)`, `.openSettings()` | Turns the flashlight on or off, and answers whether the phone has one. Opens the app's page in the phone's Settings, where the user can allow what they refused. Needs `device = true`. Alpha. | `false`, and nothing. |
| `native.keyboard.hide()`, `.onChange(callback)`, `.accessoryBar(visible)` | Closes the keyboard, calls `callback` with `{ open, height }` as it opens, closes, or changes height, and shows or hides the bar above it on iOS. `onChange` returns a function that stops it. Needs `keyboard = true`. Alpha. | `hide` takes the focus off the field, and the others do nothing. |
| `native.review.request()` | Asks the App Store or Google Play for its review prompt. The store decides whether it shows, and doesn't say. Call it after a good moment, not from a button. Needs `review = true`. Alpha. | Nothing. |
| `native.haptics.impact(style?)`, `.success()`, `.warning()`, `.error()`, `.selection()`, `.vibrate(ms)` | Haptic feedback. Needs `haptics = true`. | Nothing. |
| `native.biometrics.method()` | `'face'`, `'fingerprint'`, `'iris'`, or `'passcode'`, or `null` when there is none. On phones and macOS, where it is Touch ID. Windows and Linux apps answer as a browser does. Needs `biometric = true`. | `null` |
| `native.biometrics.available()` | Whether `authenticate` can check it's the user. Needs `biometric = true`. | `false` |
| `native.biometrics.authenticate(reason, options?)` | `true` once the user confirms, `false` if they cancel. Your server can't check the answer. Needs `biometric = true` and `permissions.biometrics`. | `false` |
| `native.biometrics.verify(reason, options?)` | Asks the same, and answers `{ verified: true }`, or `{ verified: false, reason }` with `'cancelled'`, `'lockout'`, `'unavailable'`, or `'failed'`. Needs `biometric = true` and `permissions.biometrics`. | The reason `'unavailable'`. |
| `native.notifications.requestPermission()`, `.granted()`, `.send(title, options?)` | Local notifications. Needs `permissions.notifications`, and `push-notifications = true` on phones. | Web notifications. |
| `native.push.register()`, `.unregister()`, `.onTap(callback)`, `.onReceive(callback)` | Push notifications. `register` throws a `PushError` with the code `'timeout'` when the push service doesn't answer within 15 seconds. Needs `push-notifications = true` and `permissions.notifications`. | `null`, and nothing. |
| `native.push.registerWith(url)` | Registers as `register` does, and posts `{ token, platform }` to a route of your app with the user's session. Rejects when your server refuses it. Needs `push-notifications = true` and `permissions.notifications`. | `null`, and sends nothing. |
| `native.storage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Small JSON values kept between launches. Needs `store = true`. | `localStorage`. |
| `native.clipboard.copy(text)`, `.read()` | The system clipboard. Needs `clipboard-manager = true`. | The browser's clipboard. |
| `native.location.current()` | `{ latitude, longitude, accuracy }`, or `null`. Needs `geolocation = true` and `permissions.location`. | The browser's location, or `null`. |
| `native.location.watch(callback)` | Calls `callback` with `{ latitude, longitude, accuracy }` each time the device moves, and returns a function that stops watching. Needs `geolocation = true` and `permissions.location`. | The browser's location, the same way. |
| `native.deepLink.onOpen(callback)` | Calls `callback` with each link that opens the app while the page is open, and returns a function that stops listening. Needs `[deep_links]`. Alpha. | Never calls back. |
| `native.scanner.scan(options?)`, `.cancel()` | The first barcode or QR code read, or `null`. On iOS the camera covers the page, with a Cancel button. On Android it shows behind the page, which needs a transparent background and its own Cancel button. `options.windowed` changes that, but `true` can hang on iOS. `options.camera` is `'back'` (default) or `'front'`. `options.timeout` closes the camera after that many milliseconds. Needs `barcode-scanner = true` and `permissions.camera`. | `null` |
| `native.camera.takePhoto(options?)`, `.recordVideo(options?)` | A `File` from the camera, or `null` when the user cancels. `{ as: 'path' }` gives `{ path, name, type, size }` and leaves the file on the phone, for a long video. Photos lose their location unless you pass `keepLocation: true`. A refusal throws a `CameraError`, whose `code` is `'permissionDenied'` when the user doesn't allow the camera. Needs `camera = true` and `permissions.camera`, and `permissions.microphone` for video on iOS. | The file chooser. Throws with `as: 'path'`. |
| `native.camera.checkPermissions()`, `.requestPermissions()` | `{ camera }`, which is `'granted'`, `'denied'`, or `'prompt'`, without opening the camera. Needs `camera = true` and `permissions.camera`. | `'prompt'` |
| `native.camera.restored(options?)` | The photo or video the user took when Android closed the app behind the camera, once, or `null`. Call it when your page loads. Needs `camera = true`. | `null` |
| `native.gallery.pickOne(options?)`, `.pick(options?)` | A `File` from the photo library or `null`, and a list of them or `[]`. Takes `as` and `keepLocation` too. `options.onFailed` gets the `{ name, message }` of each file `pick` could not save. Needs `camera = true`. | The file chooser. Throws with `as: 'path'`. |
| `native.gallery.save(file)` | Saves a photo or video, a `File`, a `Blob`, what `{ as: 'path' }` gave, under its `name`, or the path of one of the app's files, and answers `{ id, name }`. Needs `camera = true` and `permissions.save_photos`. | Downloads the file. |
| `native.network.online()`, `.onChange(callback)` | Whether the device is online, and a listener for changes. | The same. |
| `native.navigation.reset()` | Forgets where each tab was, for pages that don't share `auth.user`. | Nothing. |
| `native.navigation.refreshOnBack(refresh)` | Whether Back in the app, also on the desktop, asks your server for a page again when a form was sent since that page came. It does unless you pass `false`, or a function that returns `false` for that page, such as `(page) => page.component !== 'Notes/Index'`. | Nothing. Back stays as Inertia has it. |
| `native.forgetPages()` | Deletes the pages kept on the phone by `save_offline = true` under `[[rules]]`, for pages that don't share `auth.user`. | Nothing. |
| `native.share(data)` | The system share sheet. `files` takes a `File`, up to 100 MB together, or a file on the phone, of any size: what `{ as: 'path' }` gave, under its `name`, or the path or name of one of the app's files. Throws a `ShareError` with a `code`, such as `'nothingToShare'` without text, a `url`, or files. Files need `share = true`. | The browser's share sheet, or `false`. Throws with a file on the phone. |
| `native.browser.open(url, options?)` | Opens a web page over the app, and resolves once it closes. `options` takes `toolbarColor`, such as `'#0f172a'`, and `colorScheme`. A refusal throws a `BrowserError`. Needs `browser = true`. Alpha. | Opens a new tab. |
| `native.browser.close()` | Closes that page on iOS, and answers whether it did. Always `false` on Android, where only the user can close it. | `false` |
| `native.microphone.start()`, `.pause()`, `.resume()`, `.stop()` | Records sound. `stop` answers `{ path, name, type, duration, size, file() }`. A refusal throws a `MicrophoneError`. Needs `microphone = true` and `permissions.microphone`. Alpha. | Records in the browser, with `path` as `null`. |
| `native.microphone.recordings()`, `.delete(path)` | The recordings the phone still has, newest first, with one that was running when the app closed. Delete each one once it is uploaded, as the phone doesn't clear them. | `[]`, and nothing. |
| `native.microphone.onLevel(callback)`, `.onInterrupt(callback)` | Calls `callback` with the sound's level from 0 to 1, or when a phone call or another app pauses the recording. Each returns a function that stops it. | The same. |
| `native.media.play(item)`, `.pause()`, `.resume()`, `.seek(seconds)`, `.stop()` | Plays audio that goes on in the background, with controls on the lock screen. `item` is `{ url, title, artist, album, artwork }`, of which `url` and `title` are required. The phone sends no session cookie, so use a signed URL for private audio. A refusal throws a `MediaError`. Needs `media = true`. Alpha. | Plays in the page, once the user has tapped it. |
| `native.media.state()`, `.onChange(callback)` | `{ playing, position, duration, url }`, and a listener that also gets the `event`, such as `'paused'`, `'ended'`, or `'position'` about once a second. `onChange` returns a function that stops it. Needs `media = true`. Alpha. | The same. |
| `native.invoke(command, args?)` | Calls your own Tauri command in `apps/native/src/lib.rs`. | Throws. |
| `native.secureStorage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Secrets in the Keychain or Keystore. Every script on your pages can read them. On Android, `get` and `put` can reject with the code `keystore_unavailable`; the secret is kept, so try again. Paid: needs `secure-storage = true`. | The fallback, and `put` stores nothing. |
| `native.biometricLogin.available()`, `.enabled()`, `.enable(reason, options?)`, `.login(reason, options?)`, `.disable()` | Log in behind biometrics. `login` with `{ verify: '/dashboard' }` checks the login with your server, and forgets it on a `401`. Paid: needs `biometric-login = true` and `permissions.biometrics`. | `false` |
| `native.biometricLogin.enableResult(reason, options?)`, `.loginResult(reason, options?)` | The same as `enable` and `login`, answering `{ ok, reason, message }`. The reason is `'cancelled'`, `'notEnabled'`, `'notAvailable'`, `'lockedOut'`, `'rejected'`, or `'failed'`. | The reason `'notAvailable'`. |
| `native.biometricLogin.account()` | The `account` you gave `enable`, such as an email address, to show whose login it is. | `null` |
| `native.privacyScreen.enable()`, `.disable()`, `.lockAfter(seconds)`, `.lockAfterIdle(seconds)`, `.status()`, `.unlock(reason?)`, `.onLock(callback)`, `.onUnlock(callback)` | Hide and lock the app. `lockAfter` counts the time away from the app, and `lockAfterIdle` the time without a touch or a keystroke. `null` turns either off. A lock also hides it in the app switcher, and needs a PIN or passcode on the phone. Paid: needs `privacy-screen = true` and `permissions.biometrics`. | Does nothing. |
| `native.oauth.redirectUri(options?)`, `.signIn(provider)`, `.refresh(provider, refreshToken)` | Sign in with an OAuth provider. Your server must verify the ID token. `{ https: true }` gives an https address to come back to, and needs a host without a wildcard in `deep_links.hosts`. Paid: needs `oauth = true` and `deep_links.schemes`. | `null` |
| `native.oauth.pendingResult()` | The tokens of a sign-in that finished after Android restarted the app, once, or `null`. Call it when your login page mounts. Paid: needs `oauth = true`. | `null` |
| `native.oauth.signOut(options)` | Revokes the refresh token, opens the provider's logout page, or both. `false` when the user closes the sheet. Paid: needs `oauth = true` and `deep_links.schemes`. | `false` |
| `native.db.select()`, `.selectOne()`, `.insert()`, `.update()`, `.delete()`, `.statement()`, `.transaction()`, `.migrate(migrations, options?)` | A SQLite database on the phone, not encrypted. `migrate` with `{ newer: 'throw' }` rejects with a `NewerSchemaError` when a newer release has migrated the database. Paid: needs `sqlite = true`. | Throws. |
| `native.db.use(name)` | Changes to a database of its own for each person who shares the phone, until the app closes. `null` is the default one. Call it on each page load, before any query. Paid: needs `sqlite = true`. | Throws. |
| `native.db.wipe()` | Deletes the current database, such as at logout. Paid: needs `sqlite = true`. | Throws. |
| `native.sql.open(name)` | A SQLite database on phones and the desktop, not encrypted, with `.select(sql, bindings?)`, `.execute(sql, bindings?)`, and `.close()`. `execute` answers `{ rowsAffected, lastInsertId }`. Needs `sql = true`. | Throws. |
| `native.vault.open(name, password)` | An encrypted file of JSON values, with `.get(key)`, `.put(key, value)`, `.forget(key)`, and `.save()`, which writes it to the disk. Rejects with the `code` `'wrongPassword'` when the password is wrong. Your page supplies the password, so it protects a lost disk, not against a script on your pages. Needs `stronghold = true`. | Throws. |
| `native.updates.check()` | `{ version, notes, install(onProgress?) }` when there is a newer version of the desktop app, or `null`. Throws on phones, which update through the stores. Needs `updater = true`. | Throws. |
| `native.files.download(url, options?)` | Saves a file in the app's documents folder, or in Downloads on the desktop, and answers `{ path, name, size }`. Store the `name`, as the `path` is good for this launch only. It sends no session cookie, so use a signed URL. `options` takes `name`, `headers`, `onProgress`, `overwrite`, `resume`, and a `signal` that cancels it. Needs `transfer = true`. | Fetches with the session, and saves to the browser's downloads, with a `path` of `null`. |
| `native.files.upload(url, file, options?)` | Posts a `File` as a form with the session, or sends one of the app's files, by its path or a bare name, as the body. Answers the server's text, and throws a `TransferError` with its `status` and `body` when it refuses. `options` takes `method`, `headers`, `onProgress`, and `signal`, and `field` and `data` for a `File`. Needs `transfer = true` for a path. | Posts a `File`. Throws for a path. |
| `native.files.move(from, to, options?)`, `.copy(from, to, options?)`, `.delete(path)`, `.list(folder?)` | Works on the app's own files. On a phone, a bare name such as `'report.pdf'` is in the documents folder. | Throws, and `list` is `[]`. |
| `native.files.read(path)`, `.readText(path)`, `.write(path, bytes)`, `.writeText(path, text)`, `.exists(path)`, `.makeFolder(path)` | Reads and writes the app's own files. A bare name such as `'notes.txt'` is in the app's own `lairport-files` folder. `write` and `writeText` answer the file's full path, which `upload`, `move`, `copy`, and `delete` take. Every script on your pages can read them. Needs `fs = true`. | Throws. |
| `native.dialog.pickFile(options?)`, `.pickFiles(options?)` | The path of the file the user picks on the desktop, or `null`, and a list of paths, or `[]`. `options.filters` limits the choice, as in `[{ name: 'Images', extensions: ['png', 'jpg'] }]`. Throws on phones, where you use `<input type="file">`. Needs `fs = true` to read the file. | Throws. |
| `native.dialog.saveFile(options?)` | The path where the user wants to save a file on the desktop, or `null`. `options.name` suggests a name. Write the file with `native.files.write`. Throws on phones. Needs `fs = true` to write the file. | Throws. |
| `native.log.info(message)`, `.trace()`, `.debug()`, `.warn()`, `.error()` | Writes to the app's log on the device. Never rejects. Needs `log = true`, and writes to the console without it. | The console. |
| `native.nfc.available()` | Whether this phone can read NFC tags now. Needs `nfc = true` and `permissions.nfc`. | `false` |
| `native.nfc.scan(options?)` | Waits for a tag, and answers `{ id, kind, records }`. Each record has `text` or `url`, and its `bytes`. `options.message` is what the sheet on iOS says. Android shows nothing, so your page has to ask for the tag. Throws on the desktop. Needs `nfc = true` and `permissions.nfc`. | Throws. |
| `native.nfc.write(records)` | Waits for a tag, and writes records such as `{ text: 'Pump 7' }` and `{ url: 'https://acme.com/pumps/7' }` in place of what it had. Throws on the desktop. Needs `nfc = true` and `permissions.nfc`. | Throws. |
| `native.http.fetch(url, init?)` | `fetch` through the app, without CORS, to your own server and the `hosts` under `[network]`. It takes what `window.fetch` takes, and streams the answer. It has its own cookies, so it isn't signed in as the page is. Every script on your pages can use it. Needs `http = true`. | `window.fetch`, with CORS. |
| `native.websocket.connect(url, options?)` | A WebSocket through the app, to your own server and the `hosts` under `[network]`, with `.send(message)`, `.onMessage(callback)`, `.onClose(callback)`, and `.close()`. Messages are text or a `Uint8Array`. `options.headers` are sent as it connects. Needs `websocket = true`. | Throws. Use `WebSocket`. |
| `native.autostart.enable()`, `.disable()`, `.enabled()` | Opens the desktop app when the user logs in to the computer. Throws on phones. Needs `autostart = true`. | Throws. |
| `native.process.exit()`, `.restart()` | Quits or restarts the desktop app. Throws on phones. Needs `process = true`. | Throws. |
| `native.window.moveTo(position)` | Moves the desktop app's window to `'top-left'`, `'top-center'`, `'top-right'`, `'left-center'`, `'center'`, `'right-center'`, `'bottom-left'`, `'bottom-center'`, or `'bottom-right'`. Throws on phones. Needs `positioner = true`. | Throws. |
| `native.cli.matches()` | The arguments the desktop app was opened with, by name, from `[[cli.args]]`. Throws on phones. Needs `cli = true`. | Throws. |
| `native.shell.run(name, args?)` | Runs a program that `[shell.commands]` names, and answers `{ code, stdout, stderr }` when it ends. Every script on your pages can run it too. Throws on phones. Needs `shell = true`. | Throws. |
| `native.shortcuts.register(shortcut, callback)` | Calls `callback` when the user presses a shortcut such as `'CommandOrControl+Shift+K'`, also while another app is in front. Resolves a function that removes it. Throws on phones. Needs `global-shortcut = true`. | Throws. |
| `native.offline.post()`, `.put()`, `.patch()`, `.delete()`, `.queued()`, `.sync()`, `.onSync(callback)`, `.retry(id)`, `.forget(id)`, `.clear()` | JSON requests that wait on the phone when they can't be sent, and go out by themselves later, as the user who made them. Paid: needs `offline = true`. | Sent right away, never queued. |
| `native.offline.as(user)` | Sets whose requests are queued and sent, for pages that don't share `auth.user`: the user's ID, or `null` for nobody. | Nothing. |

### Errors

A native call that fails rejects with a `NativeError`. Its `code` is the plugin's own, such as `'busy'`, or `'denied'` when the app doesn't answer pages at this address, or `'failed'`. `plugin` is the plugin's key, and `cause` is what the app answered. `ShareError`, `CameraError`, `TransferError`, and the others in the table are `NativeError`s too.

Your pages change with each deploy, but an installed app keeps the plugins it was built with. A call that the app lacks rejects with an `UnsupportedError`, whose `code` is `'unsupported'` and whose `feature` names what is missing:

```ts
import { native, UnsupportedError } from '@lairport/core';

try {
    await native.gallery.save(photo);
} catch (error) {
    if (!(error instanceof UnsupportedError)) {
        throw error;
    }

    await native.toast('Update the app to save photos.');
}
```

Some calls don't throw in an app without them:

- `native.haptics`, `native.screen`, `native.setTheme()`, `native.navigation.reset()`, `native.forgetPages()`, and `native.microphone.delete()` do nothing.
- `native.toast()` and `native.dialog.actionSheet()` show in the page.
- `native.log` writes to the console.
- `native.browser.close()`, `native.camera.restored()`, `native.microphone.recordings()`, `native.nfc.available()`, and `native.oauth.pendingResult()` answer as in a browser.
- `native.share()` still shares text and links. It throws only for files.
- `native.offline.post()`, `.put()`, `.patch()`, and `.delete()` send the request right away.
- Listeners, such as `native.keyboard.onChange()`, never call back, and warn in the console.

### Downloads in the desktop app

The desktop and Android apps also send the window event `lairport:download` when a download of the page ends, such as a link to a file. `path` is `null` when it failed:

```ts
window.addEventListener('lairport:download', (event) => {
    const { url, path, success } = event.detail;
});
```

The [JavaScript Adapter](https://docs.lairport.app/js-adapter/) guide gives each call's full signature, what it does in every place it runs, and the setting or paid plugin it needs.

## Inertia versions

The package works with Inertia 2 and 3, and its tests run on 2.3 and 3. In Inertia 2:

- When a form or reload of a native screen fails and your server answers with your app's own Inertia error page, that page opens in place of the screen. Inertia 3 keeps the screen.
- Before 2.2, when a form comes back with errors and another user is signed in, the app sees the new user on the next page.

## License

This package is open source under the MIT license. See [LICENSE](./LICENSE). `native.http.fetch` has code from Tauri's HTTP plugin, copyright 2019-2023 Tauri Programme within The Commons Conservancy, under the same license. Lairport is not affiliated with, endorsed by, or sponsored by Laravel.
