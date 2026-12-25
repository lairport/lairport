# Device APIs

Every API is on `native` from `@lairport/core`. In React or Vue, `useNative()` returns it too. Enable the plugin in the last column first, with `lairport install`. Ask the user before you turn on `shell`, `http`, or `fs`.

| API | What it does | Plugin |
| --- | --- | --- |
| `native.isNative()`, `platform()`, `isMobile()`, `isDesktop()` | Where the page runs: `'ios'`, `'android'`, `'macos'`, `'windows'`, `'linux'`, or `'web'` | none |
| `native.supports(feature)` | Whether the installed app has a plugin (`'camera'`), a method (`'gallery.save'`), or one of your own commands. `false` in a browser and in apps built before Lairport 0.14 | none |
| `native.app.atLeast(version)` | Whether the installed app is your `app.version` or newer, such as `'1.4.0'`. `false` in a browser | none |
| `native.share({ title, text, url, files })` | The system share sheet; `false` when there is none or the user cancels. A refusal throws `ShareError`. See [Sharing](#sharing) | none; `share` for files (Alpha) |
| `native.invoke(command, args)` | Your own commands in `apps/native/src/lib.rs` | none |
| `native.haptics.impact(style)`, `success()`, `warning()`, `error()`, `selection()`, `vibrate(ms)` | Haptic feedback | `haptics` |
| `native.biometrics.available()`, `method()`, `authenticate(reason)`, `verify(reason)` | Face ID, Touch ID, or a fingerprint, on phones and on macOS with Touch ID, not on Windows or Linux. `verify` resolves `{ verified, reason }`, with the reason `cancelled`, `lockout`, `unavailable`, or `failed`. The answer guards the screen: your server can't check it, so it is not access control | `biometric` |
| `native.storage.get(key)`, `put()`, `has()`, `forget()` | A key-value store on the device | `store` |
| `native.clipboard.copy(text)`, `read()` | The clipboard | `clipboard-manager` |
| `native.location.current()`, `watch(callback)` | Where the device is, now or each time it moves | `geolocation` |
| `native.scanner.scan({ timeout })`, `cancel()` | A barcode or QR code: full screen with the app's Cancel button on iOS, behind the page on Android | `barcode-scanner` |
| `native.network.online()`, `onChange(callback)` | Whether the device is online | none |
| `native.dialog.alert(message)`, `confirm(message, { okLabel, cancelLabel })` | The system's alert and confirm dialogs | `dialog` |
| `native.dialog.pickFile({ filters })`, `pickFiles({ filters })`, `saveFile({ name, filters })` | Desktop only: the path the user picks, or where to save. `null` means they cancelled, and `pickFiles()` then gives `[]`. On a phone, use [a file input](#files-alpha) | none; `fs` to read or write the file (Alpha) |
| `native.dialog.actionSheet({ title, message, actions })` | A list of actions from the bottom of the screen; resolves the chosen label, or `null` | none (Alpha) |
| `native.toast(message, { duration })` | A short message that goes by itself: a Snackbar on Android, a banner on iOS | none (Alpha) |
| `native.app.onPause(callback)`, `onResume(callback)` | The app leaving the screen and coming back | none (Alpha) |
| `native.app.onBack(handler)` | Back pressed, on Android or the header's Back; return `true` to keep the page, such as to close its own menu | none (Alpha) |
| `native.navigation.reset()`, `native.forgetPages()` | Forget where each tab was; delete the pages native screens keep for offline. An app that shares `auth.user` with its `id` needs neither. Otherwise call the first after a login or logout, and the second on logout | none |
| `native.navigation.refreshOnBack(false)`, `refreshOnBack((page) => page.component !== 'Notes/Index')` | Keep every page, or only a page with a long list, as the user left it on Back. Call it in `app.tsx` or `app.ts`. Without this call, Back in the app asks the server for a page again when a form was sent since it came, so don't write that yourself. A browser keeps Inertia's own Back | none |
| `native.screen.lock('portrait' \| 'landscape')`, `unlock()` | Lock the way the screen turns, within `app.orientation` | none (Alpha) |
| `native.screen.keepAwake()`, `allowSleep()` | Keep the screen on, such as while a ticket shows. Call the first when the page mounts and the second when it unmounts: an Inertia visit doesn't end it | none (Alpha) |
| `native.opener.open(url)` | Opens a web page, `mailto:`, or `tel:` link outside the app | none |
| `native.os.version()`, `arch()`, `locale()` | The operating system's version, processor, and language | `os` |
| `native.deepLink.onOpen(callback)` | Each link that opens the app, before the app opens its page | `[deep_links]` (Alpha) |
| `native.camera.takePhoto()`, `recordVideo()`, `restored()`, `native.gallery.pickOne()`, `pick()` | A `File` from the camera or photo library, to upload with an Inertia form, or its path with `as: 'path'`. `null` means the user cancelled, and `pick()` then gives `[]`. See [Photos and videos](#photos-and-videos) | `camera` (Alpha) |
| `native.gallery.save(file)` | Saves a photo or video (`File`, `Blob`, a `MediaFile` whole, or a downloaded `path`) to the phone's photo library; a download in a browser. A refusal throws `CameraError` | `camera` (Alpha) and `[permissions] save_photos` |
| `native.browser.open(url, { toolbarColor, colorScheme })`, `close()` | A web page over the app, in a Custom Tab or Safari view. `close()` closes it on iOS, such as after a payment, and is always `false` on Android, where only the user can. A refusal throws `BrowserError` | `browser` (Alpha) |
| `native.keyboard.onChange(callback)`, `hide()`, `accessoryBar(visible)` | The on-screen keyboard | `keyboard` (Alpha) |
| `native.device.installId()`, `model()`, `battery()`, `flashlight(on)`, `openSettings()` | An ID for this install, the model, the battery, the flashlight, and the app's page in Settings | `device` (Alpha) |
| `native.microphone.start()`, `pause()`, `resume()`, `stop()`, `recordings()`, `delete(path)`, `onLevel(callback)`, `onInterrupt(callback)` | Microphone recording as `.m4a`, with a level meter; a phone call pauses it. `stop()` resolves `{ path, name, type, duration, size, file() }`. Refusals throw `MicrophoneError` with a `code` such as `permissionDenied`. See [Microphone](#microphone-alpha) | `microphone` (Alpha) |
| `native.media.play({ url, title, artist?, album?, artwork? })`, `pause()`, `resume()`, `stop()`, `seek(seconds)`, `state()`, `onChange(callback)` | Audio that keeps playing in the background, with lock-screen and notification controls. `state()` resolves `{ playing, position, duration, url }`; `onChange` hears `playing`, `paused`, `ended`, `position` about once a second, `interrupted`, `stopped`, and `error`. Plays https:// addresses, paths on your server, and files the app saved, all without the session cookie. Refusals throw `MediaError` with a `code` such as `notAllowed`. In a browser, an `<audio>` element with the Media Session API | `media` (Alpha) |
| `native.review.request()` | The store's review prompt, Google Play's or StoreKit's. Resolves once asked; the stores limit how often it shows and never say whether it did | `review` (Alpha) |
| `native.files.download(url, { name, onProgress, signal, overwrite, resume })`, `upload(url, file, { field, data, method, onProgress, signal })` | Downloads into the app's folder and uploads, with progress. A refusal by the server throws `TransferError` with `status` and `body`. See [Files](#files-alpha) | `transfer` (Alpha) |
| `native.files.move(from, to, { overwrite })`, `copy(from, to, { overwrite })`, `list(folder?)`, `delete(path)` | Moves, copies, lists, and deletes [the app's own files](#files-alpha). Every other path is refused, and so is replacing a file without `overwrite` | none (Alpha) |
| `native.files.read(path)`, `readText(path)`, `write(path, bytes)`, `writeText(path, text)`, `exists(path)`, `makeFolder(path)` | Reads and writes [the app's own files](#files-alpha), and on the desktop those the user picked. `write` and `writeText` resolve the file's full path | `fs` (Alpha) |
| `native.notifications.granted()`, `requestPermission()`, `send(title, options)` | Local notifications | `notification` |
| `native.push.registerWith(url)`, `register()`, `unregister()`, `onTap(callback)`, `onReceive(callback)` | Push notifications. `registerWith` also posts the phone's token to your route. See [Push notifications](#push-notifications) | `push-notifications` |
| `native.http.fetch(url, init)` | `fetch` sent by the app, so CORS doesn't apply. See [Network requests](#network-requests-alpha) | `http` (Alpha) |
| `native.websocket.connect(url, { headers })` | A WebSocket opened by the app, so it can send headers. Resolves `{ send(), onMessage(), onClose(), close() }` | `websocket` (Alpha) |
| `native.sql.open(name)` | A SQLite database on phones and the desktop, without migrations or encryption. Resolves `{ select(sql, bindings), execute(sql, bindings), close() }` | `sql` (Alpha) |
| `native.vault.open(name, password)` | An encrypted file of JSON values. Resolves `{ get(key), put(key, value), forget(key), save() }`; nothing reaches the disk before `save()`. A wrong password rejects with the code `wrongPassword`. Ask the user for the password, and never write it in the page. It protects a lost disk, not against a script on your pages | `stronghold` (Alpha) |
| `native.log.info(message)`, `trace()`, `debug()`, `warn()`, `error()` | A log file on the device. Never throws, and writes to the console without the plugin | `log` (Alpha) |
| `native.nfc.available()`, `scan({ message })`, `write(records)` | NFC tags, on phones. See [NFC](#nfc-alpha) | `nfc` (Alpha) and `[permissions] nfc` |
| `native.updates.check()` | Desktop only: `{ version, notes, install(onProgress) }`, or `null` without a newer version | `updater` (Alpha) |
| `native.autostart.enable()`, `disable()`, `enabled()` | Desktop only: open the app when the user logs in to the computer. Ask them first | `autostart` (Alpha) |
| `native.process.exit()`, `restart()` | Desktop only: quit or restart the app | `process` (Alpha) |
| `native.window.moveTo(position)` | Desktop only: move the window, such as to `'top-right'` or `'center'` | `positioner` (Alpha) |
| `native.shortcuts.register(shortcut, callback)` | Desktop only: a shortcut such as `'CommandOrControl+Shift+K'`, also while another app is in front. Resolves a function that removes it | `global-shortcut` (Alpha) |
| `native.cli.matches()` | Desktop only: the options the app was opened with, by name. See [Desktop programs and options](#desktop-programs-and-options-alpha) | `cli` (Alpha) |
| `native.shell.run(name, args)` | Desktop only: runs a program you named. Resolves `{ code, stdout, stderr }`, also when it fails, so check `code` | `shell` (Alpha) |
| `native.secureStorage.get()`, `put()`, `has()`, `forget()` | The Keychain and Android Keystore | `secure-storage` (paid, Alpha) |
| `native.biometricLogin.available()`, `enabled()`, `account()`, `enable(reason, { account })`, `enableResult()`, `login(reason, { verify })`, `loginResult()`, `disable()` | Sign back in with Face ID or a fingerprint. The `Result` methods resolve `{ ok, reason, message }` | `biometric-login` (paid, Alpha) |
| `native.privacyScreen.enable()`, `disable()`, `lockAfter(seconds)`, `lockAfterIdle(seconds)`, `status()`, `unlock()`, `onLock()`, `onUnlock()` | Hide the app in the switcher, and lock it after time away or idle | `privacy-screen` (paid, Alpha) |
| `native.oauth.signIn(provider)`, `pendingResult()`, `refresh()`, `signOut()`, `redirectUri()` | OAuth sign-in in the system's sheet | `oauth` (paid, Alpha) |
| `native.db.select()`, `selectOne()`, `insert()`, `update()`, `delete()`, `statement()`, `transaction()`, `migrate(migrations, { newer })`, `use(name)`, `wipe()` | A SQLite database on the phone | `sqlite` (paid) |
| `native.offline.post()`, `put()`, `patch()`, `delete()`, `as(user)`, `queued()`, `retry(id)`, `forget(id)`, `clear()`, `sync()`, `onSync()` | Requests from an open page that wait for a connection | `offline` (paid) |

Every `on...` function, and `location.watch`, returns a function that stops listening. `lairport docs js-adapter` has every option and return value.

One plugin has no call: `persisted-scope` (Alpha) keeps the files the user picked open to `fs` after the desktop app restarts.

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

Some calls throw where they can't run, so check first:

- `native.db` throws in a browser and in the desktop app. Call it only when `native.isMobile()` is `true`.
- `native.sql`, `vault`, `websocket`, `nfc.scan()`, `nfc.write()`, the desktop calls, and the reading and writing methods of `native.files` throw an `UnsupportedError`. Check the plugin, such as `native.supports('sql')`.
- `native.files.move()`, `copy()`, and `delete()` throw in a browser, which keeps no files of the app's. Call them only when `native.isNative()` is `true`.
- Phones have the `dialog` plugin too, so check the method for a file picker: `native.supports('dialog.pickFile')`.

## Page security

A script on your page can do what the page can, in the app too.

- Every page on `server.url` can use every plugin you enable and every command you register, and so can a script someone injects. A path is not a boundary, so no rule or route limits native access to some pages.
- Serve what users upload, their HTML, and embeds from another host. Keep admin and marketing pages on a host of their own when the app holds secrets.
- Add `lairport::content_security_policy` to the `web` middleware, so a page refuses scripts without the request's nonce. Escape user content all the same.
- Check a command's arguments as you check a request's. List the commands that pages may not call in `lairport.toml`:

  ```toml
  [server]
  url = "https://acme.com"
  blocked_commands = ["reset_cache"]
  ```

- Every script can read `native.storage`, `native.secureStorage`, `native.db`, and the app's own files. Keep long-lived tokens on your server.

## Installed apps

People keep the version they installed, so your pages run in apps older than they are. `lairport docs updating-installed-apps` has the whole guide.

When a feature needs a page and a new build:

1. Release a build with the new plugin, command, or host.
2. Wait until every store offers it to everyone, staged rollouts included.
3. Deploy the page, with a check that gives older apps something else.
4. Remove the check once the older versions are gone.

```tsx
if (native.supports('camera')) {
    save(await native.camera.takePhoto());
} else {
    fileInput.current?.click();
}
```

- Apps built before 0.14 don't say what they have, so `supports` is `false` there even for a plugin they do have. Don't wrap a feature people already use. When such an app may have it, check your own version with `native.app.atLeast('1.4.0')`, or `request.native_app_at_least("1.4.0")` on the server.
- A call the app lacks throws an `UnsupportedError`, exported from `@lairport/core`, whose `feature` names what is missing. Catch it to ask the user to update, and rethrow other errors. Haptics, `native.setTheme`, and the screen lock do nothing instead, and `native.toast` and `native.dialog.actionSheet` show in the page.
- `[app] minimum_version` is the oldest version your server still serves, on routes with `.middleware(lairport::minimum_version)`. An older app gets a page that asks the user to update; browsers pass. It takes effect with a deploy. Raise it only when every store offers that version to everyone, and ask the user first.
- Keep routes that receive offline requests, and assets a route serves to the login page, outside that middleware.
- To suggest an update without turning anyone away, link to `/.well-known/lairport/update` with a plain `<a>`. The page links to Google Play, and to the App Store once `[ios] app_store_id` is set.
- To move a tab from `/receipts` to `/expenses`, change `[[tabs]]`, and keep a `/receipts` route that renders the page, with a handler of its own. A redirect isn't enough: an older app hides its tab bar on `/expenses`. Drop the route once `minimum_version` has retired those apps. `lairport diff` warns when such a path is gone.
- The app keeps the `crates/shared` it was built with, so the server must still check what an older copy accepted.

## The user agent

The phone app adds `Lairport/<app.version> (ios; header; tabs; actions; lairport/<version>)` to the user agent, or `android`. `header`, `tabs`, and `actions` (header buttons) are there when the app draws them, or else `none`, and `lairport/<version>` is the Lairport version that built the app. The desktop app sends `Lairport/<app.version> (macos; none; lairport/<version>)`, or `windows` or `linux`.

## Header buttons

`<NativeHeader>` from `@lairport/core/react` or `@lairport/core/vue` puts the page's buttons in the native header, or in the bar of a sheet. The app needs `[header]`. Its children show wherever the app doesn't draw them: in a browser, on the desktop, and in older apps.

```tsx
<NativeHeader
    actions={[{ label: 'Save', icon: 'check', onClick: save, disabled: processing }]}
    menu={[{ label: 'Delete', onClick: remove, destructive: true }]}
>
    <button onClick={save}>Save</button>
</NativeHeader>
```

Use one on a page. Two actions show as buttons, and the rest open from the menu, above the `[[menu]]` links. An item has an `href` or an `onClick`, and the same icons as `[[tabs]]`.

## Failed requests

- A page the user opens goes to the offline page when the server can't be reached, or when a proxy answers 502, 503, or 504. It returns by itself.
- A failed `router.reload()`, poll, or prefetch changes nothing on the page.
- A form that gets no connection or a 5xx stays, with what was typed, and the app says so. After 10 seconds it says once that it is still sending. It cancels nothing, since the server may have run the form, so protect a form that must not run twice with `lairport::idempotent`.
- To show your own message, cancel the event. `status` is `0` without a connection:

```ts
window.addEventListener('lairport:form-failed', (event) => {
    const { url, method, status } = (event as CustomEvent).detail;

    event.preventDefault();
});
```

Inertia's own `onNetworkError` and `onHttpException` run first, and returning `false` from one also stops the app's message. These rules are part of the app, so they need a build from 0.14 or newer.

## Translations

The app shows its own texts, and the titles of `[[tabs]]` and `[[menu]]`, in the phone's language. Add them to the server's `lang/<locale>.json`, such as `lang/es.json`, with the English text as the key and `:app` for the app's name. Then run `lairport sync` and make a new build:

```json
{
    "Receipts": "Recibos",
    "Back": "Atrás",
    "You're offline": "Sin conexión",
    ":app will continue when you're connected again.": ":app continuará cuando vuelvas a tener conexión."
}
```

A text without a translation stays English. Permission prompts are not translated. The other texts are:

- `Close`
- `Cancel`
- `OK`
- `Menu`
- `Try again`
- `Change server`
- `Update`
- `Not now`
- `Continue on the web page`
- `:app is not answering`
- `It may be updating. This page will continue by itself.`
- `No secure connection`
- `Check the date and time on this device, and the network you're on.`
- `This page can't open`
- `Something is wrong on the server. Try again, or come back later.`
- `Couldn't reach the server. Your changes are still here, so try again.`
- `Something went wrong on the server. Your changes are still here, so try again.`
- `Something went wrong on the server. Try again.`
- `Still sending. Keep this page open.`
- `This is still being sent. Wait a moment.`
- `That file is too large to send.`
- `This page had expired. Try again.`
- `Too many attempts. Wait a moment, then try again.`
- `You're offline. Connect to the internet, then try again.`
- `Saved. It will send when you're back online.`
- `Offline. This is the page as you last saw it.`
- `That page stopped working, so the app opened its first page.`
- `Update Android System WebView to use this app's features.`
- `Update Chrome to use this app's features.`
- `Allow Nearby devices for this app in Settings to reach your computer.`

## Native screens

Native screens are Alpha. `lairport install native-screens` adds the files. Then, for each screen:

1. Register it under the component name the handler renders, in `apps/native/ios/Screens/Screens.swift` and `apps/native/android/screens/Screens.kt`, with a type for the props it reads:

   ```swift
   "Receipts/Show": screen(ReceiptProps.self) { props, navigator in ReceiptScreen(props: props, navigator: navigator) },
   ```

   ```kotlin
   "Receipts/Show" to screen<ReceiptProps> { props, navigator -> ReceiptScreen(props, navigator) },
   ```

2. Add a rule for its path, with the first `app.version` that has the screen as `minimum_version`:

   ```toml
   [[rules]]
   patterns = ["^/receipts/[^/]+$"]
   presentation = "native"
   minimum_version = "1.4.0"
   ```

3. Run `lairport doctor`, which warns when a rule, a screen on either phone, and a web page don't match.

- Don't write an API for it. The props type is `Decodable` in Swift and `@Serializable` in Kotlin, and its properties have the props' own names, such as `email_verified_at`. Give a prop that can be missing an optional type. When the props don't fit the type, the web page opens and the app's log names the prop.
- `navigator` visits, posts forms, and goes back through the WebView, so sessions, redirects, and Back need nothing extra. In Swift, declare it as `@ObservedObject var navigator: NativeNavigator`.
- Read validation errors from the navigator, not the props: `navigator.error("email")` is the error of one field.
- End each form with `FormErrors`, naming the fields the screen draws: `FormErrors(navigator, shown: ["email"])` in Swift, `FormErrors(navigator, shown = listOf("email"))` in Kotlin. It shows the errors of other fields, with a button that opens the web page.
- A failed form shows its message over the page, where a dialog or sheet covers it. In a dialog with a form, show `navigator.failure` too, and call `navigator.clearErrors()` as you open it, so an earlier form's errors are gone.
- When Back must not return to a form, such as after a new record is saved, pass `replace` to `post`: `replace: true` in Swift, `replace = true` in Kotlin.
- Keep the web page, and change it with the screen. Browsers, older apps, and props that don't fit all use it.
- The server leaves a rule with `minimum_version` out for older apps, which then open the web page. The key works on every rule. Deploy `lairport-laravel` 0.14 before you add it, because older servers refuse the file.
- To add a required field to a form with a native screen, first make it optional on the server and add it to the web page and both screens. Release the app and raise the rule's `minimum_version` to that version. Require the field once every store offers it.
- `save_offline = true` in the rule keeps the page's props on the phone for 7 days, so the screen opens without a connection. Props can hold private data, so set it only where the page needs it.

## Native settings

What `lairport.toml` has no key for. Never edit `apps/native/gen`: the next `sync` or a new project loses the change. Each needs `lairport sync` and a new build.

- `[ios.info_plist]` takes any TOML value, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]`. A key that `lairport.toml` already sets, such as `CFBundleVersion`, is refused with the key to use instead.
- `[ios.entitlements]` takes any TOML value too. Push notifications, NFC, and `deep_links.hosts` set their own. The user must turn on the matching capability for the App ID at developer.apple.com, or the build can't be signed:

  ```toml
  [ios.entitlements]
  "com.apple.security.application-groups" = ["group.com.acme.receipts"]
  ```

- `[ios.privacy]` adds to the privacy manifest that `sync` writes. Lairport already declares the APIs that it and its plugins use, so add only the reasons for your own Swift code, and the data the app or its server collects:

  ```toml
  [ios.privacy.accessed_apis]
  DiskSpace = ["E174.1"]

  [[ios.privacy.collected_data]]
  type = "EmailAddress"
  linked = true
  purposes = ["AppFunctionality"]
  ```

- `[android.meta_data]` values may read `${NAME}` from the environment or `.env`, so an API key stays out of `lairport.toml`. Android builds stop when the variable is not set.
- `[android] target_sdk` and `compile_sdk` override Tauri's SDK levels. Google Play needs `target_sdk` 36 or higher for a new upload.
- `resources/native/android/manifest.xml` holds elements for the Android manifest, inside `<manifest>` or its `<application>`:

  ```xml
  <manifest xmlns:android="http://schemas.android.com/apk/res/android">
      <application>
          <service android:name="com.acme.sdk.SyncService" android:exported="false" />
      </application>
  </manifest>
  ```

  `sync` refuses an attribute on `<manifest>` or `<application>` themselves, because it can't add one.
- `resources/native/android/build.gradle.kts` holds Kotlin for the end of the app's own `build.gradle.kts`, such as a `dependencies` block. `sync` refuses `import` lines there: write the class's full name.
- `resources/native/android/assets/` holds files for the app's `assets` folder, such as Google Play's `adi-registration.properties`. Deleting one removes its copy.

## Custom plugins

`[plugins.custom.<name>]` adds a Tauri plugin that has no key under `[plugins]`. Look for a key first: `lairport install` lists them. Name the table after the plugin's own name, the `hello` in `plugin:hello|greet`. Read `lairport docs custom-plugins` before you write one.

```toml
# A community plugin. Pin it with `=`, so a build never gets a release you haven't tested.
[plugins.custom.siwa]
version = "=1.0.0"
permissions = ["siwa:default"]
platforms = ["ios"]

# A plugin you wrote, in a folder of this project.
[plugins.custom.hello]
path = "plugins/hello"
permissions = ["hello:default"]

# Only a permission: one of Tauri's own, or for a plugin you register in `src/lib.rs`.
[plugins.custom.window-title]
permissions = ["core:window:allow-set-title"]
platforms = ["macos", "windows", "linux"]
```

- `crate` defaults to `tauri-plugin-<name>`, and `init` to the crate's `init()`. The source is one of `version`, `path`, and `git`, which needs a `rev` or a `tag`. `features` and `config` go to the crate and to `tauri.conf.json`.
- `platforms` lists the systems the plugin runs on: `ios`, `android`, `macos`, `windows`, and `linux`. The default is both phones.
- `sync` writes the crate's line in `apps/native/Cargo.toml` from this table, registers the plugin, and grants the permissions. Change the table, not the line. A crate you add to `Cargo.toml` yourself stays as it is.
- Call it with `await native.invoke('plugin:hello|greet', { name })`, once `native.supports('hello')` is `true`.
- Every script on your pages gets each permission you list, and Lairport doesn't check what it sends. List only what the page needs. Tell the user which community crate you want to add, and who maintains it, before you add it.

Write a local plugin only for Swift or Kotlin code, such as a vendor's SDK. For Rust alone, a command in `apps/native/src/lib.rs` is enough, and to draw a page with SwiftUI and Compose, use a [native screen](#native-screens).

What your plugin needs from the native projects belongs in the plugin: its Android library's `AndroidManifest.xml`, which Gradle merges into the app, and its `build.rs`, which can call `tauri_plugin::mobile::update_android_manifest`, `update_info_plist`, and `update_entitlements`. `sync` keeps what those write.

## Purchases and social sign-in

These have no key in this version. Each has a recipe with a community crate, `[plugins.custom]`, and a check on your server. Lairport has not tested them on a store account, so tell the user before you start.

- In-app purchases: `lairport docs purchases`. Give the user what they paid for only after your server has checked the purchase.
- Sign in with Apple and Google sign-in: `lairport docs social-sign-in`. Your server must verify the ID token with `lairport::oauth::IdTokenVerifier`.
- The paid `oauth` plugin doesn't work with Google directly on Android, because Google refuses a custom scheme there. A broker such as Auth0, with Google as one of its logins, does.

## Photos and videos

To take a photo, a plain file input opens the camera on both phones. It needs no plugin, only `[permissions] camera`. Submit it with an ordinary Inertia form:

```html
<input type="file" accept="image/*" capture="environment">
```

With the `camera` plugin (Alpha):

- `null` means the user cancelled. A camera or photo library they don't allow throws a `CameraError` with the code `permissionDenied`: offer `native.device.openSettings()`, which needs the `device` plugin. Apps built before 0.14 give `null` for both.
- A `File` holds the whole photo or video in memory. Pass `as: 'path'` for a video or a full-size photo, which resolves a `MediaFile`, `{ path, name, type, size }`. Upload its `path` with `native.files.upload`, or pass it whole to `native.share` or `native.gallery.save`. It lasts until the app next starts.
- `as: 'path'` throws an `UnsupportedError` in a browser, in the desktop app, and in apps built before 0.14, so keep the `File` version for those.
- Android can close the app while the camera is open. Call `native.camera.restored()` when the page loads to get that photo or video.

## Sharing

`native.share({ files })` takes a `File`, a `MediaFile`, or a file on the phone by its path or bare name, such as `report.pdf` after a download. The page never reads a file on the phone, so its size doesn't matter; the `File`s of one call may hold 100 MB together. The `code` of a `ShareError` is `busy`, `closed`, `nothingToShare`, `notAllowed`, or `unavailable`.

## Barcodes

Scan barcodes with `native.scanner.scan()`. It resolves `null` when the user cancels.

- On iOS the camera is full screen, with the app's own Cancel button.
- On Android, and in iOS apps built before 0.14, the camera shows behind the page. Give the page a transparent background and a Cancel button that calls `native.scanner.cancel()`, or a scan that finds no code traps the user.
- Leave `windowed` out. `windowed: true` can hang the app on iOS once a code is read.
- `scan({ timeout: 10000 })` closes the camera after that many milliseconds without a code. The time starts once the user has allowed the camera.

## NFC (Alpha)

`lairport install nfc` adds the plugin and `[permissions] nfc`. On iOS the App ID also needs the NFC Tag Reading capability, which the user turns on.

- Show the feature only when `await native.nfc.available()` is `true`. It is `false` without NFC, while NFC is off, and outside the phone app.
- `scan({ message })` waits for a tag and resolves `{ id, kind, records }`, where a record has `text` or `url`, and its `bytes`. `write([{ url }])` replaces what a tag had.
- iOS shows its own sheet with `message`. Android shows nothing, so the page must ask for the tag.
- `scan` rejects when the user closes the sheet, and `write` when the tag is read-only or too small.

## Push notifications

`lairport docs push-notifications` has the Firebase and APNs setup, the `.env` keys, and the notification icon.

- `lairport install push-notifications` writes the server's migration, `Device` model, handler, and listener, where the app lacks them. It edits none of your files: it prints the lines for the module lists, the route, and the `User` model. Add those, then run `laravel migrate`.
- After login, and again on each launch because tokens change, call `native.push.registerWith('/devices')`. It asks for permission, then posts `{ token, platform }` with the user's session. It resolves `null` in a browser and when the user says no.
- The route must not answer with a redirect. The handler that `install` writes answers with `NoContent`.
- Catch what it throws and try again on the next page: a `PushError` with the code `timeout` when the push service gives no token within 15 seconds, or a `NativeError` with the code `refused` when your server doesn't take it.
- Use `native.push.register()` only to send the token yourself, such as with more fields.
- On the server, send with the `lairport::push::Push` notification channel (`#[via(Push)]`). Its `PushMessage` can set `.url(...)` and `.badge(n)`.
- `native.push.onTap(callback)` runs when the user taps a notification, and `onReceive(callback)` when one arrives while the app is open. Both return a function that stops listening.
- The listener deletes a phone when `lairport::push::DeviceGone` says it is gone.
- On logout, call `native.push.unregister()` and delete the phone's device.

## Files (Alpha)

A page reaches only the app's own files:

| Where | Folders |
| --- | --- |
| Phones | The app's documents folder, where downloads go, and the microphone's recordings |
| Desktop | The files this app saved in the user's Downloads, and no others there |
| Both | A `lairport-files` folder in the app's data, and one in its cache. The rest of the data and cache is out of reach |

- A bare name, such as `report.pdf`, is in the documents folder on a phone and in `lairport-files` on the desktop. `native.files.write` and `writeText`, which need the `fs` plugin, put a bare name in `lairport-files` everywhere, so pass the path they resolve to `upload`, `move`, `copy`, and `delete`.
- Store the `name` of a downloaded file, not its `path`: iOS can move the app's folder in an update. On the desktop a taken name becomes `report (1).pdf`, so use the `name` that `download` resolves.
- `download` replaces a file of the same name on a phone, and not on the desktop. Pass `overwrite` to choose. On the desktop it never replaces a file in Downloads that this app didn't save.
- `native.files.read`, `readText`, and `write` don't reach the desktop's Downloads. To read a download there, move it into the app's own folder first: `native.isDesktop() ? await native.files.move(path, name, { overwrite: true }) : path`.
- A plain `<a>` to a route that answers with a `Download` saves the file in Downloads on the desktop and on Android, with the session cookie, and sends the page the `lairport:download` event. An iPhone doesn't save it: call `native.files.download` there.
- `native.files.download` carries no session cookie, so the page downloads its own routes through a `url::temporary_signed_route` URL behind `ValidateSignature`.
- `upload` posts a `File` as a form with the session. It sends a file on the phone as the request's body, without the session, for `storage::temporary_upload_url`.
- To let the user pick a file on a phone or in a browser, use `<input type="file">` and submit it with an Inertia form. `native.dialog.pickFile()` throws there. On the desktop it resolves a path for `native.files.read`, and `saveFile()` a path for `write`.
- Every script on your pages can read and change what `fs` reaches. Ask the user before you turn it on.
- Show an `onProgress` bar, and a Cancel button with `signal`, which rejects with an `AbortError`. `resume: true` keeps what arrived when the connection is lost; the server must send an `ETag` and accept `Range` requests.

## Network requests (Alpha)

Use Inertia or `fetch` for your own server. `native.http` and `native.websocket` are for another server that sends no CORS headers, or needs headers a WebSocket in a browser can't send. Calling it from your Laravel server is safer: its API key then stays there. The app reaches your own server and the hosts you name, and no other:

```toml
[plugins]
http = true

[network]
hosts = ["api.acme.com", "*.acme.dev"]
```

- Every script on your pages can reach these hosts too. Ask the user before you turn `http` on.
- `native.http` has its own cookies, so your server doesn't see the user's session. In a browser it is `window.fetch`, where CORS applies.
- `native.websocket.connect` throws in a browser. Use `new WebSocket(url)` there, and `onClose(callback)` to connect again.

## Desktop programs and options (Alpha)

`native.shell` runs only the programs you name, and `native.cli` reads only the options you name:

```toml
[shell.commands.convert]
program = "ffmpeg"
args = ["-i", { pattern = "[a-z0-9-]+\\.mov" }]

[[cli.args]]
name = "open"
short = "o"
takes_value = true
description = "The page to open."
```

- `native.shell.run('convert', ['-i', 'holiday.mov'])` passes a value for each of `args`, in order, and rejects when one doesn't match. Every script on your pages can run it too, so ask the user before you turn `shell` on, and keep each pattern narrow.
- After `await update.install()`, Windows opens the new version itself. On macOS and Linux, call `native.process.restart()`. [Desktop builds](cloud-builds.md#desktop-builds) has the updater's key.

## Microphone (Alpha)

- Use `onLevel(callback)` for a meter, and `onInterrupt(callback)` to offer resuming after a phone call.
- Post `await recording.file()` with Inertia, or send `path` with `native.files.upload`.
- A recording stays on the phone until the app deletes it. Call `native.microphone.delete(recording.path)` once it is uploaded.
- A recording survives the app closing. Call `native.microphone.recordings()` when the app starts, and offer what it lists, newest first. Don't store a `path` between launches.
- Pages that record with `getUserMedia` themselves still work in release builds, but not during `lairport dev` on an iPhone.

## Background audio (Alpha)

`native.media.play()` keeps playing with the screen off and pauses for phone calls. Use `onChange(callback)` for a progress bar. Video needs no plugin: a `<video>` element plays full screen.

The phone's player sends no session cookie, so play private audio through a `url::temporary_signed_route` URL behind `ValidateSignature`, or `storage::temporary_url`. Make the URL last longer than the audio and its pauses, because the player asks for more parts as it plays.

## Store reviews (Alpha)

Call `native.review.request()` after a moment people are glad of, never from a button. Apple and Google limit how often the prompt shows and never say whether it did.
