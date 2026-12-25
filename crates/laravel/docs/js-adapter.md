# JavaScript Adapter

## Introduction

The `@lairport/core` package lets your Inertia pages call native features, such as haptics or Face ID. Inside your iOS or Android app, each call uses the device. In a browser, or during server-side rendering, it does nothing or uses the matching web API, so the very same page works everywhere:

```ts
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

await native.haptics.success();

if (await native.biometrics.authenticate('Unlock your wallet')) {
    router.visit('/wallet');
}
```

## Installation

If you created your mobile app with `lairport init`, the package is already in your `package.json` file and installed. Otherwise, install it with npm:

```sh
npm install @lairport/core
```

The package has no dependencies of its own. React and Vue are optional peer dependencies, so you only need the framework your app already uses.

Each feature also needs its plugin enabled in `lairport.toml`. For example, to use haptics and Face ID:

```toml title="lairport.toml"
[plugins]
haptics = true
biometric = true

[permissions]
biometrics = "Unlock your wallet with Face ID."
```

## Using It in Components

In React components, you may use the `useNative` hook from `@lairport/core/react`:

```tsx
import { useNative } from '@lairport/core/react';

export default function SaveButton() {
    const native = useNative();

    return <button onClick={() => native.haptics.success()}>Save</button>;
}
```

In Vue components, import `useNative` from `@lairport/core/vue` instead, and call it in `<script setup>`:

```vue
<script setup lang="ts">
import { useNative } from '@lairport/core/vue';

const native = useNative();
</script>

<template>
    <button @click="native.haptics.success()">Save</button>
</template>
```

Both hooks return the same `native` object, so every method in the reference below works in either framework. Both helpers also provide `useNativeChrome()`, `<AppOnly>`, `<WebOnly>`, and `<NativeHeader>`, which the next section describes.

## Using the Native Chrome

When the app draws its own header, a layout shouldn't draw a second one. The `useNativeChrome()` hook tells you which parts the app draws on the current page:

```tsx
import { usePage } from '@inertiajs/react';
import { useNativeChrome, type NativeProp } from '@lairport/core/react';

export default function Layout({ children }: { children: React.ReactNode }) {
    const platform = usePage<{ native?: NativeProp }>().props.native?.platform;
    const chrome = useNativeChrome();

    if (platform === 'ios' || platform === 'android') {
        return (
            <>
                {!chrome.header && <MobileHeader />}
                <main>{children}</main>
            </>
        );
    }

    return <SidebarLayout>{children}</SidebarLayout>;
}
```

It returns `header`, `tabs`, and `actions`, and all three are `false` in a browser and in the desktop app:

- `header` is `true` when the app draws its native header on this page.
- `tabs` is `true` when the app draws its tab bar on this page. It is `false` on a page under no tab, so choose the sidebar by the platform, as above, and not by `tabs`. In an app built before apps reported their chrome, it is always `true`.
- `actions` is `true` when the native header shows the buttons of `<NativeHeader>`.

[Reading the Chrome in Your Pages](/navigation/#reading-the-chrome-in-your-pages) says where these values come from, and when an older app can differ from them.

The `<AppOnly>` and `<WebOnly>` components show their children only in the app, or only in a browser. Like the hook, they read the `native` prop, so the wrong content never flashes first:

```tsx
import { AppOnly, WebOnly } from '@lairport/core/react';

export default function ReceiptActions() {
    return (
        <>
            <AppOnly>
                <ShareButton />
            </AppOnly>

            <WebOnly>
                <InstallBanner />
            </WebOnly>
        </>
    );
}
```

In Vue, import the same three from `@lairport/core/vue`. There, `useNativeChrome()` returns a computed ref, so it follows the page as Inertia visits, and the template reads it without `.value`:

```vue title="resources/js/layouts/AppLayout.vue"
<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { AppOnly, useNativeChrome, type NativeProp } from '@lairport/core/vue';
import { computed } from 'vue';

const page = usePage<{ native?: NativeProp }>();
const chrome = useNativeChrome();
const phone = computed(() => ['ios', 'android'].includes(page.props.native?.platform ?? ''));
</script>

<template>
    <template v-if="phone">
        <MobileHeader v-if="!chrome.header" />
        <main>
            <slot />
            <AppOnly><LogOutButton /></AppOnly>
        </main>
    </template>
    <SidebarLayout v-else><slot /></SidebarLayout>
</template>
```

The `<NativeHeader>` component puts a page's own buttons in the native header, and shows its children where the app doesn't draw them. [Adding a Page's Own Buttons](/navigation/#adding-a-pages-own-buttons) has an example for React and Vue.

## Checking the Platform

The `Platform` type names every platform a page can run on:

```ts
type Platform = 'ios' | 'android' | 'macos' | 'windows' | 'linux' | 'web';
```

A phone reports `'ios'` or `'android'`, the desktop app reports the operating system it runs on, and a browser or server-side rendering reports `'web'`. The desktop app names its platform itself. Apps synced before it did have the platform read from the WebView's user agent instead.

`native.isDesktop()` returns `true` only in the desktop app, which means `'macos'`, `'windows'`, or `'linux'`. On a phone, in a browser, and during server-side rendering, it returns `false`.

Most of the time, you can call the methods below without checking where your page is running. When the experience genuinely needs to differ, you may branch on `native.isNative()`, which is `true` in the phone and desktop apps:

```ts
if (native.isNative()) {
    await native.invoke('export_to_files', { id: report.id });
} else {
    window.location.href = `/reports/${report.id}/download`;
}
```

### Falling Back on the Web

Most methods need no fallback at all, because the browser has its own version: `native.gallery.pickOne()` opens the file chooser, `native.share()` uses the browser's share sheet, and `native.storage` uses `localStorage`. A few features exist only in the app, such as Face ID, the barcode scanner, push notifications, and OAuth sign-in. Rather than fail, these resolve `null` or `false` in a browser, which tells your page to offer its web version instead:

```ts
const tokens = await native.oauth.signIn(provider);

if (!tokens) {
    return router.visit('/login');
}
```

The page doesn't ask where it's running. The same `null` also covers a user who closes the sign-in sheet in the app, so one check handles both. In the same way, `native.biometrics.available()` resolving `false` means the page asks with `confirm()` instead, and `native.scanner.scan()` resolving `null` means it shows a text field for the code. The "In a browser" column below lists what each method resolves.

Some methods have nothing to fall back on, so they throw in a browser: those of `native.db`, `native.sql`, and `native.vault`, most of `native.files`, `native.nfc.scan` and `.write`, `native.websocket.connect`, and the [desktop APIs](#desktop-apis). Before you call one, check for it with `native.supports('sql')`. For a feature that your app had before Lairport 0.14, such as `native.db`, check `native.isMobile()` instead, because older apps don't say what they have.

### Checking What the App Has

Your pages change with each deploy, but an installed app keeps the plugins it was built with. `native.supports` tells you whether the app has a plugin, a method, or one of your own commands:

```ts
native.supports('camera');
native.supports('gallery.save');
native.supports('check_amount');
```

It returns `false` in a browser, and in every app built before Lairport 0.14, which doesn't say what it has. To check for a version of your app instead, call `native.app.atLeast('1.4.0')`, which works in those apps too. [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) shows when to use each one.

`native.app.info()` describes the installed app as an `AppInfo` object, such as for a support form:

```ts
const app = native.app.info();

if (app) {
    form.setData('app', `${app.platform} ${app.version}, Lairport ${app.lairport ?? 'before 0.14'}`);
}
```

It returns `platform`, `version`, `lairport`, the version the app was built with, and `plugins`, a list of its keys under `[plugins]`. In an app built before 0.14, `lairport` and `plugins` are `null`. In a browser, the whole answer is `null`.

## Listening for Changes

A few methods call you back as things change, such as `native.location.watch`, which calls back each time the device moves. Each one returns a function that stops listening, so it fits neatly into a React effect. Here, a delivery page keeps the driver's position up to date while it's open:

```tsx title="resources/js/pages/Deliveries/Show.tsx"
import { native, type Coordinates } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function Show({ delivery }: { delivery: { address: string } }) {
    const [here, setHere] = useState<Coordinates | null>(null);

    useEffect(() => native.location.watch(setHere), []);

    return <DeliveryMap destination={delivery.address} driver={here} />;
}
```

The first call asks the user for their location. If they say no, the callback never runs, and the page works as it would without it.

Links that open your app work the same way. The app already opens each link's page for you, so `native.deepLink.onOpen` is for the page that's open when a link arrives, such as closing a sheet before the new page loads:

```tsx
useEffect(() => native.deepLink.onOpen(() => setSheetOpen(false)), []);
```

The callback receives the link, such as `'acme://receipts/42'`. Links to `acme://lairport/`, which the app's own plugins use for things like OAuth sign-in, never reach it. To set up the links themselves, read [OAuth and Deep Links](/auth-and-security/#oauth-and-deep-links).

## Available Methods

Each method below takes the same arguments wherever your page runs. The tables show what the call does in your app, what it does in a browser, and the `[plugins]` key, the `[permissions]` entry, or the paid plugin it needs.

### Device APIs

| Call | In your app | In a browser | Needs |
| --- | --- | --- | --- |
| `native.isNative()` | `true` in the phone and desktop apps. | `false` | Nothing. |
| `native.isMobile()` | `true` on an iPhone or Android device. | `false` on the desktop app and in a browser. | Nothing. |
| `native.platform()` | `'ios'`, `'android'`, `'macos'`, `'windows'`, or `'linux'`. | `'web'` | Nothing. |
| `native.isDesktop()` | `true` in the desktop app. | `false` | Nothing. |
| `native.supports(feature)` | Whether the installed app has `feature`: a key under `[plugins]`, a method such as `'gallery.save'`, or one of your own commands. `false` in an app built before Lairport 0.14. See [Checking What the App Has](#checking-what-the-app-has). | `false` | Nothing. |
| `native.app.info()` | `{ platform, version, lairport, plugins }`. What an app built before Lairport 0.14 doesn't say is `null`. | `null` | Nothing. |
| `native.app.atLeast(version)` | Whether the installed app is this version or newer, such as `'1.4.0'`. | `false` | Nothing. |
| `native.setTheme(theme)` | Makes the header, tab bar, and status bar follow your app's own setting: `'light'`, `'dark'`, or `'system'`. See [Following Your App's Dark Mode](/navigation/#following-your-apps-dark-mode). | Does nothing, as in the desktop app. | Nothing. Phones only. |
| `native.haptics.impact(style?)` | A tap. `style` is `'light'`, `'medium'` (the default), `'heavy'`, `'soft'`, or `'rigid'`. | Does nothing. | `haptics = true`. Phones only. |
| `native.haptics.success()`, `.warning()`, `.error()` | The haptic for a task that succeeded, needs attention, or failed. | Does nothing. | `haptics = true`. Phones only. |
| `native.haptics.selection()` | The light tick of a changing selection, such as a picker value. | Does nothing. | `haptics = true`. Phones only. |
| `native.haptics.vibrate(ms)` | Vibrates for `ms` milliseconds. | Does nothing. | `haptics = true`. Phones only. |
| `native.biometrics.method()` | `'face'`, `'fingerprint'`, or `'iris'` when biometrics are set up. `'passcode'` when the phone has only a passcode, PIN, or pattern, or the Mac only its password. `null` when it has none. | `null` | `biometric = true` and `permissions.biometrics`. |
| `native.biometrics.available()` | `true` when `method()` is not `null`. | `false` | `biometric = true` and `permissions.biometrics`. |
| `native.biometrics.authenticate(reason, options?)` | `true` once the user confirms, and `false` if they cancel or fail. `options` takes `title`, the Android prompt's title, which defaults to "Verify it's you". It also takes `allowDeviceCredential`, which defaults to `true` and falls back to the passcode, and `cancelTitle`, the cancel button's label. Your server can't check the answer. | `false` | `biometric = true` and `permissions.biometrics`. |
| `native.biometrics.verify(reason, options?)` | Asks as `authenticate` does, and says why when it fails: `{ verified: true }`, or `{ verified: false, reason }` with the reason `'cancelled'`, `'lockout'`, `'unavailable'`, or `'failed'`. | `{ verified: false, reason: 'unavailable' }` | `biometric = true` and `permissions.biometrics`. |
| `native.notifications.requestPermission()` | Asks the user to allow notifications, and resolves `true` or `false`. | The browser's prompt, or `false` where the browser has no notifications. | `permissions.notifications`, and `push-notifications = true` on phones. |
| `native.notifications.granted()` | Whether the user allows notifications. On a phone it is `false` until this page calls `requestPermission()`. | Whether the browser allows notifications. | `permissions.notifications`, and `push-notifications = true` on phones. |
| `native.notifications.send(title, options?)` | Shows a local notification if the user allows them. `options.body` sets its text. | Shows a web notification if the user allows them. | `permissions.notifications`, and `push-notifications = true` on phones. |
| `native.push.register()` | Asks the user to allow notifications, registers the phone, and resolves a `{ token, platform }` object to send to your server, or `null` if the user says no. Rejects with a `PushError`, whose `code` is `timeout`, when Apple or Google gives no token within 15 seconds. Tapping a notification whose data has a `url` opens that page. | `null` | `push-notifications = true` and `permissions.notifications`. Android also needs `resources/native/google-services.json`. |
| `native.push.registerWith(url)` | Registers as `register` does, then posts `{ token, platform }` to `url`, a route of your app, with the user's session. Rejects with the code `refused` when your server answers with an error or a redirect. See [Push Notifications](/push-notifications/). | `null`, and sends nothing. | The same as `register`. |
| `native.push.unregister()` | Stops push notifications to this phone. | Does nothing. | `push-notifications = true`. |
| `native.push.onTap(callback)` | Calls `callback` with each notification the user taps, including the tap that opened the app, instead of opening its `url`. Returns a function that stops listening. | Does nothing. | `push-notifications = true`. |
| `native.push.onReceive(callback)` | Calls `callback` with each push notification that arrives while the app is open, such as to reload the page. Returns a function that stops listening. | Does nothing. | `push-notifications = true`. |
| `native.storage.get(key, fallback?)`, `.put(key, value)`, `.has(key)`, `.forget(key)` | Small JSON values kept on the device between launches, like Laravel's cache. Not for secrets. | JSON values in `localStorage`. | `store = true`. Also works in the desktop app. |
| `native.clipboard.copy(text)` | Copies `text`, and resolves `true`. | Copies with the browser's clipboard, and resolves `false` if the browser refuses. | `clipboard-manager = true`. Also works in the desktop app. |
| `native.clipboard.read()` | The clipboard's text, or `null` when there is none. | The clipboard's text, or `null` if the browser refuses. | `clipboard-manager = true`. Also works in the desktop app. |
| `native.location.current()` | `{ latitude, longitude, accuracy }` after asking the user, or `null` if they say no or location is off. | The browser's location, or `null`. | `geolocation = true` and `permissions.location`. |
| `native.location.watch(callback)` | Calls `callback` with `{ latitude, longitude, accuracy }` each time the device moves, after asking the user. Returns a function that stops watching. If the user says no, it never calls back. | The browser's location, the same way. | `geolocation = true` and `permissions.location`. |
| `native.scanner.scan(options?)` | The first barcode or QR code the camera reads, or `null` if the user cancels or doesn't allow the camera. On iOS, the camera covers the page, with a Cancel button. On Android, it shows behind the page, so give the page a transparent background and its own Cancel button. `options` takes `windowed`, `camera`, and `timeout`. See [Scanning Barcodes](#scanning-barcodes). | `null` | `barcode-scanner = true` and `permissions.camera`. |
| `native.scanner.cancel()` | Closes the camera, resolving a pending `scan()` with `null` at once. | Does nothing. | `barcode-scanner = true`. |
| `native.browser.open(url, options?)` | Opens an `http` or `https` page, or a path on your server such as `/terms`, over the app, in a Custom Tab on Android and a Safari view on iOS. Resolves once the user closes it. `options` takes `toolbarColor`, such as `'#0f172a'`, and `colorScheme`, which is `'light'`, `'dark'`, or `'system'`. Throws a `BrowserError` with the `code` `busy`, `closed`, `unavailable`, or, for any other address, `notAllowed`. See [In-App Browser](/in-app-browser/#handling-errors). | Opens the page in a new tab; the desktop app opens the default browser. | `browser = true`. |
| `native.browser.close()` | Closes that page on iOS, such as after a payment, and resolves `true`. Resolves `false` when no page is open, and always on Android, where only the user can close it. | `false` | `browser = true`. |
| `native.camera.takePhoto(options?)`, `.recordVideo(options?)` | Opens the camera and resolves a `File`, or `null` when the user cancels. With `as: 'path'`, best for a long video, the file stays on the phone and you get `{ path, name, type, size }`. `options` also takes `camera`, for a photo `maxSize`, `quality`, and `keepLocation`, and for a video `maxDuration`. `quality` is `0.8` with `maxSize`, and `1` without it. Throws a `CameraError` with a `code`, such as `permissionDenied`. See [Camera and Photos](/camera/). | The file chooser, with the camera where the browser offers it. `as: 'path'` throws an `UnsupportedError`. | `camera = true` and `permissions.camera`. A video on iOS also needs `permissions.microphone`. |
| `native.camera.restored(options?)` | The photo or video your user took while Android had closed your app behind the camera, once, or `null`. Call it when the page loads. `options` takes `as`. Always `null` on iOS. See [Camera and Photos](/camera/#restoring-a-photo-after-android-closes-your-app). | `null` | `camera = true`. |
| `native.camera.checkPermissions()`, `.requestPermissions()` | Whether the user allows the camera, as `{ camera }`, which is `'granted'`, `'denied'`, or `'prompt'`. The first never asks, and the second asks without opening the camera. | `{ camera: 'prompt' }` | `camera = true` and `permissions.camera`. |
| `native.gallery.pickOne(options?)`, `.pick(options?)` | The system photo picker, resolving a `File`, or `null` when the user cancels, and from `pick` an array, empty when they cancel. `options` takes `type`, `maxSize`, `quality`, `keepLocation`, and `as: 'path'`, as the camera does. `pick` also takes `limit`, and `onFailed`, which hears `{ name, message }` for each photo that can't be read. HEIC photos come back as JPEGs, and photos lose their location unless you pass `keepLocation: true`. | The file chooser. `as: 'path'` throws an `UnsupportedError`. | `camera = true`. No permission. |
| `native.gallery.save(file)` | Saves a photo or video to the photo library, resolving `{ id, name }`. `file` is a `File`, a `Blob`, what `as: 'path'` gave, or the path of a file in the app's own folders, such as a download. Throws a `CameraError` with the code `permissionDenied` when the user refuses, and `unsupported` for a file that is neither. See [Camera and Photos](/camera/#saving-to-the-photo-library). | Downloads the file, resolving `{ id: null, name }`. | `camera = true` and `permissions.save_photos`. |
| `native.keyboard.onChange(callback)` | Calls `callback` with `{ open, height }` each time the keyboard opens, closes, or changes height. Returns a function that stops listening. See [The Keyboard](/keyboard/). | Never calls back. | `keyboard = true`. |
| `native.keyboard.hide()`, `.accessoryBar(visible)` | Closes the keyboard, and shows or hides the bar above it on iOS. | `hide` takes the focus off the field. | `keyboard = true`. |
| `native.device.installId()` | A random ID for this install of the app, the same on every launch. A reinstall, or a backup restored onto a new phone, gets a new one. See [The Device](/device/). | An ID kept in `localStorage`. | `device = true`. |
| `native.device.model()` | `{ manufacturer, model, simulator }`, such as `'Google'` and `'Pixel 8'`, or `'Apple'` and `'iPhone16,1'`. | `null`. | `device = true`. |
| `native.device.battery()` | `{ level, charging }`, with `level` from `0` to `1`, or `null` where the phone can't say. | The browser's battery where it has one, or `null`. | `device = true`. |
| `native.device.flashlight(on)` | Turns the flashlight on or off, resolving whether the phone has one. | `false`. | `device = true`. No permission. |
| `native.device.openSettings()` | Opens the app's own page in the phone's Settings. | Does nothing. | `device = true`. |
| `native.microphone.start()`, `.pause()`, `.resume()` | Records from the microphone as AAC in an `.m4a` file, asking the first time. A phone call pauses it, and `resume` carries on. See [The Microphone](/microphone/). | Records with `getUserMedia` and `MediaRecorder`, on https:// pages and localhost. | `microphone = true` and `permissions.microphone`. |
| `native.microphone.stop()` | Resolves `{ path, name, type, duration, size, file() }`. `file()` resolves a `File` for an Inertia form; `path` goes to `native.files.upload`. The phone keeps the recording until you delete it. Refusals throw a `MicrophoneError` with a `code`, such as `permissionDenied`. | The same, with a `path` of `null` and the browser's own `type`, often `audio/webm`. | `microphone = true`. |
| `native.microphone.recordings()` | The recordings the phone still has, newest first, each as `stop` resolves it. One that was running when the app closed is among them, so call this when your app starts. | `[]` | `microphone = true`. |
| `native.microphone.delete(path)` | Deletes a recording by its `path`. Call it once your server has the recording, as the phone doesn't clear them. | Does nothing. | `microphone = true`. |
| `native.microphone.onLevel(callback)`, `.onInterrupt(callback)` | Calls back about ten times a second with the level from `0` to `1`, and when a call or another app pauses the recording. Each returns a function that stops listening. | The same, from the browser's recording. | `microphone = true`. |
| `native.media.play({ url, title, artist, album, artwork })` | Plays audio that keeps playing in the background, with the title and controls on the lock screen and in the notification, replacing anything playing. Plays https:// addresses, paths on your server, and the app's own files. The phone sends no session cookie, so use a signed URL for private audio. See [Playing Media](/media/). | Plays through an `<audio>` element and the Media Session, after a tap on the page. | `media = true`. No permission. |
| `native.media.pause()`, `.resume()`, `.seek(seconds)`, `.stop()`, `.state()` | Controls playback. `state()` resolves `{ playing, position, duration, url }`. Refusals throw a `MediaError` with a `code`, such as `notPlaying`. | The same. | `media = true`. |
| `native.media.onChange(callback)` | Calls back with the state and an `event`, such as `playing`, `paused`, `ended`, `position` about once a second, or `interrupted` by a call. Returns a function that stops listening. | The same. | `media = true`. |
| `native.review.request()` | Asks the store for its review prompt, Google Play's on Android and StoreKit's on iOS, and resolves once it has asked. The stores limit how often it shows and never say whether it did, so ask after a good moment, not from a button. See [Store Reviews](/reviews/). | Does nothing. | `review = true`. No permission. |
| `native.files.download(url, options?)` | Downloads into the app's documents folder on a phone, and into Downloads on the desktop, resolving `{ path, name, size }`. Store the `name`, as the `path` is good for this launch only. `options` takes `name`, `headers`, `onProgress`, which hears `{ loaded, total }`, `signal` to cancel, `resume` to keep what arrived when the connection is lost, and `overwrite`, which is `true` on phones and `false` on the desktop, where a taken name becomes `report (1).pdf`. Sends no session cookie, so use a signed URL. Throws a `TransferError` when the server refuses, and otherwise a `NativeError` with the `code` `network`, `timeout`, `incomplete`, or `notAllowed`. See [Files](/files/). | Fetches with the session, and hands the file to the browser's downloads, with a `path` of `null`. Ignores `resume` and `overwrite`. | `transfer = true`. Also works in the desktop app. |
| `native.files.upload(url, file, options?)` | A `File` is posted as a form with the session, in `field` (default `'file'`) with `data`. A `path`, or a bare name such as `report.pdf`, is sent as the body, with no session. `options` also takes `method`, `headers`, `onProgress`, and `signal`. Resolves the answer as text, and throws a `TransferError` with `status` and `body` when the server refuses. By path, it fails with the same codes as `download`. See [Files](/files/#uploading-files). | Posts a `File` the same way. A `path` throws. | `transfer = true` for a `path`. |
| `native.files.move(from, to, options?)`, `.copy(from, to, options?)`, `.list(folder?)` | Moves, copies, and lists the app's own files: on a phone those in its documents folder, and everywhere those in its `lairport-files` folders. On the desktop, also the files your app saved in Downloads. A bare name is in the documents folder on a phone, and in `lairport-files` on the desktop. Any other path throws, and so it does in `upload` and `delete`. Replaces a file only with `{ overwrite: true }`. See [Files](/files/#which-files-your-pages-can-reach). | `list` resolves `[]`, and `move` and `copy` throw. | Nothing to add. Also works in the desktop app. |
| `native.files.delete(path)` | Deletes one of those files, by its path or a bare name. Throws when there is no such file, and for a folder. | Throws. | Nothing to add. Also works in the desktop app. |
| `native.files.read(path)`, `.readText(path)`, `.write(path, bytes)`, `.writeText(path, text)`, `.exists(path)`, `.makeFolder(path)` | Reads and writes the app's own files, as a `Uint8Array` or as text. A bare name is in `lairport-files`, on a phone too. `write` and `writeText` replace the file and resolve its full path, to pass to `upload`. See [Files](/files/#reading-and-writing-files). | Throws an `UnsupportedError`. | `fs = true`. Also works in the desktop app. |
| `native.network.online()` | Whether the device has a network connection. | The browser's `navigator.onLine`, and `true` during server-side rendering. | Nothing. |
| `native.network.onChange(callback)` | Calls `callback` with `true` or `false` when the connection comes or goes. Returns a function that stops listening. | The same, using the browser's `online` and `offline` events. | Nothing. |
| `native.dialog.alert(message, options?)` | Shows the system alert with an OK button, and resolves once the user closes it. `options` takes `title`, and `kind`, the icon on desktops: `'info'`, `'warning'`, or `'error'`. | `window.alert`. | `dialog = true`. Also works in the desktop app. |
| `native.dialog.confirm(message, options?)` | Shows the system confirm dialog, and resolves `true` when the user presses OK. `options` also takes `okLabel` and `cancelLabel`, such as `'Delete'` and `'Keep'`. | `window.confirm`, and `false` during server-side rendering. | `dialog = true`. Also works in the desktop app. |
| `native.dialog.pickFile(options?)`, `.pickFiles(options?)`, `.saveFile(options?)` | The desktop's file pickers. Each resolves the chosen path, or `null` when the user cancels, and `pickFiles` a list of paths. `options.filters` takes a list of `FileFilter`, each `{ name, extensions }`, and `saveFile` also takes a suggested `name`. On a phone, throws an `UnsupportedError`. See [Files](/files/#picking-files-on-the-desktop). | Throws an `UnsupportedError`. Use `<input type="file">`. | Nothing to pick a file. Reading or writing it needs `fs = true`. |
| `native.deepLink.onOpen(callback)` | Calls `callback` with each link that opens the app while the page is open, such as `'acme://receipts/42'`. The app then opens the link's page itself. Links to `<scheme>://lairport/`, which the app's own plugins use, are left out. Returns a function that stops listening. Alpha. | Never calls back. | `[deep_links]`. Also works in the desktop app. |
| `native.dialog.actionSheet({ title, message, actions, cancelLabel })` | Offers `actions`, each a label or `{ label, destructive }`, in a bottom sheet on Android and the system action sheet on iOS. Resolves the chosen label, or `null` when the user cancels. See [Toasts and Action Sheets](/toasts-and-action-sheets/). | A dialog in the page, the same way. The desktop app shows it too. | Nothing. |
| `native.toast(message, options?)` | Shows `message` briefly: a Snackbar on Android and a banner on iOS. `options.duration` is `'short'` (the default) or `'long'`. | A toast at the bottom of the page. The desktop app shows it too. | Nothing. |
| `native.app.onPause(callback)`, `.onResume(callback)` | Calls `callback` each time the app leaves the screen or comes back. Returns a function that stops listening. See [The App Lifecycle and Back](/app-lifecycle/). | Follows the page's visibility. | Nothing. |
| `native.app.onBack(handler)` | Calls `handler` when the user presses Back on Android or the header's Back, or swipes back on iOS. Closing a sheet doesn't call it. Return `true` to keep the page, such as to close its own menu. Returns a function that removes it. | Never calls back. | Nothing. |
| `native.navigation.reset()` | Forgets where each tab was, so a tab opens its own page again. The app does this by itself when the user changes, if your pages share `auth.user` with its `id`. See [Logging In as Another User](/navigation/#logging-in-as-another-user). | Does nothing, as in the desktop app. | Nothing. |
| `native.navigation.refreshOnBack(refresh)` | Whether Back in the app asks your server for a page again when a form was sent since that page came. It does unless you pass `false`, or a function that returns `false` for that page, such as `(page) => page.component !== 'Notes/Index'`. See [Going Back After a Form](/navigation/#going-back-after-a-form). | Does nothing. Back stays as Inertia has it. | Nothing. Also works in the desktop app. |
| `native.forgetPages()` | Deletes the pages that native screens [keep on the phone](/native-screens/#opening-without-a-connection) to open without a connection. The app does this by itself when the user logs out or changes, if your pages share `auth.user` with its `id`. | Does nothing, as in the desktop app. | Nothing. |
| `native.screen.lock(orientation)`, `.unlock()` | Locks the screen `'portrait'` or `'landscape'`, within `app.orientation`, until `unlock()`. See [Screen Orientation](/screen-orientation/). | Does nothing. | Nothing. Phones only. |
| `native.screen.keepAwake()`, `.allowSleep()` | Keeps the screen on, such as while a ticket shows, and lets it sleep again. Call `keepAwake` when the page mounts, and `allowSleep` when it unmounts. A full page load also lets the screen sleep. See [Keeping the Screen On](/screen-orientation/#keeping-the-screen-on). | The same, where the browser can. The desktop app does it too. | Nothing. |
| `native.opener.open(url)` | Opens an `http`, `https`, `mailto:`, or `tel:` link in the browser, mail, or phone app, outside your app. | Web pages in a new tab, and the others in their app. | Nothing: every app has the `opener` plugin. |
| `native.os.version()`, `.arch()` | The operating system's version in three parts, such as `'18.2.0'` or `'14.0.0'`, and the processor architecture, such as `'aarch64'`. | `null`. | `os = true`. Without it, `null` in the app too. |
| `native.os.locale()` | The user's language and region, such as `'en-US'`, or `null`. | The browser's language. | `os = true`. |
| `native.share(data)` | Opens the system share sheet for `title`, `text`, `url`, and `files`. Each file is a `File`, up to 100 MB together, or a file on the phone, of any size: its path, its bare name, or what the camera gave with `as: 'path'`. Resolves `true` once the user shares, and `false` if they cancel or no sheet opens. Throws a `ShareError` with a `code`, such as `nothingToShare` without text, a link, or files. See [Sharing](/sharing/). | The browser's Web Share API where it has one, or `false`, so you can fall back to copying the link. A file on the phone throws an `UnsupportedError`. | Nothing for text and links, though Android then resolves `true` once the sheet opens. Files need `share = true`, and throw an `UnsupportedError` without it. |
| `native.log.info(message)`, `.trace()`, `.debug()`, `.warn()`, `.error()` | Writes `message` to the app's log on the device. Never rejects, so you don't have to wait for it. See [Logging](/logging/). Alpha. | Writes to the console. | `log = true`. Without it, writes to the console. Also works in the desktop app. |
| `native.sql.open(name)` | Opens a SQLite database, creating it the first time, and resolves a `SqlDatabase`: `select(sql, bindings?)` resolves the rows, `execute(sql, bindings?)` runs any other statement and resolves `{ rowsAffected, lastInsertId }`, and `close()` closes it. The file isn't encrypted. `native.db` is the paid one, with migrations and transactions. See [Local Databases](/local-databases/#querying-a-database). Alpha. | Throws an `UnsupportedError`. | `sql = true`. Also works in the desktop app. |
| `native.vault.open(name, password)` | Opens an encrypted file of JSON values, and resolves a `Vault` with `get(key)`, `put(key, value)`, `forget(key)`, and `save()`. Only `save` writes to the disk. Rejects with the code `wrongPassword` when the password is wrong. A vault protects a lost or copied disk, not against a script on your pages, and a forgotten password can't be reset. See [Local Databases](/local-databases/#keeping-encrypted-values). Alpha. | Throws an `UnsupportedError`. | `stronghold = true`. Also works in the desktop app. |
| `native.http.fetch(url, init?)` | Works as `window.fetch` does, but the app sends the request, so the server needs no CORS headers. The app has its own cookies, so the request isn't signed in as the page is. Every script on your pages can use it. See [Network Requests](/network-requests/). Alpha. | `window.fetch`, where CORS applies. | `http = true`, and the server's host in [`network.hosts`](/configuration/#network), unless it is your own. Also works in the desktop app. |
| `native.websocket.connect(url, options?)` | Opens a WebSocket from the app, with the `headers` in `options`, which a browser can't send. Resolves a `NativeWebSocket` with `send(message)`, `onMessage(callback)`, `onClose(callback)`, and `close()`. Messages are text or a `Uint8Array`. `onClose` hears `{ code, reason }` when either side closes the socket or the connection breaks, so connect again there. Close it when your page unmounts. See [Network Requests](/network-requests/#opening-a-websocket). Alpha. | Throws an `UnsupportedError`. Use `new WebSocket(url)`. | `websocket = true`, and the server's host in [`network.hosts`](/configuration/#network), unless it is your own. Also works in the desktop app. |
| `native.nfc.available()` | Whether this phone can read NFC tags now. `false` when it has no NFC, or NFC is off. | `false` | `nfc = true` and `permissions.nfc`. Phones only. |
| `native.nfc.scan(options?)` | Waits for a tag, and resolves `{ id, kind, records }`. Each record has its `bytes`, and `text` or `url` when it is one. `options.message` is what the sheet on iOS says. Android shows nothing, so have your page ask for the tag. See [NFC Tags](/nfc/). Alpha. | Throws an `UnsupportedError`. | `nfc = true` and `permissions.nfc`. Phones only. |
| `native.nfc.write(records)` | Waits for a tag, and replaces what is on it with `records`, such as `[{ text: 'Pump 7' }, { url: 'https://acme.com/pumps/7' }]`. See [NFC Tags](/nfc/#writing-a-tag). Alpha. | Throws an `UnsupportedError`. | `nfc = true` and `permissions.nfc`. Phones only. |
| `native.invoke(command, args?)` | Calls one of your own Tauri commands in `apps/native/src/lib.rs`. When the command fails, rejects with a `NativeError`, whose `cause` is what your command returned. | Throws, so check `native.isNative()` first. | `sync` allows every command you register with `tauri::generate_handler!`, and any script on your pages can call them, so check each argument as you check a request. `sync` names each one your pages can newly call. List one under [`server.blocked_commands`](/auth-and-security/#limiting-your-own-commands) to keep it from them. |

In the desktop app, the phone-only features act as they do in a browser. Haptics do nothing, and `scanner.scan()` resolves `null`. On a Mac, `native.biometrics` asks for Touch ID, or for the Mac's password. Windows and Linux have no biometrics, so its methods answer there as they do in a browser. Storage, clipboard, and your own commands work as they do on phones. `location.current()` uses the WebView's location, `push.register()` resolves `null`, and notifications use the WebView's web Notification API.

### Desktop APIs

These methods work only in the [desktop app](/desktop-apps/). On a phone and in a browser, each one throws an `UnsupportedError`, so check for its plugin first, as in `native.supports('autostart')`. They are all in alpha. The [Desktop Plugins](/desktop-plugins/) guide has an example of each.

| Call | In the desktop app | Needs |
| --- | --- | --- |
| `native.updates.check()` | Resolves an `AppUpdate`, `{ version, notes, install(onProgress?) }`, when your server has a newer version, or `null`. `install` downloads and installs it, and `onProgress` hears `{ loaded, total }`. On macOS and Linux, call `native.process.restart()` afterwards. See [Desktop Apps](/desktop-apps/). | `updater = true`. |
| `native.process.exit()`, `.restart()` | Quits the app, or closes it and opens it again. The page gets no warning, so save the user's work first. | `process = true`. |
| `native.autostart.enable()`, `.disable()`, `.enabled()` | Opens the app when the user logs in to the computer, stops that, or resolves whether it does. Ask the user first. | `autostart = true`. |
| `native.window.moveTo(position)` | Moves the window to `'top-left'`, `'top-center'`, `'top-right'`, `'left-center'`, `'center'`, `'right-center'`, `'bottom-left'`, `'bottom-center'`, or `'bottom-right'` of its screen. | `positioner = true`. |
| `native.cli.matches()` | The arguments the app was opened with, by name. An argument with a value that wasn't given is left out. Rejects when the app was opened with one it doesn't know. | `cli = true`, and each argument under [`[[cli.args]]`](/configuration/#cli). |
| `native.shell.run(name, args?)` | Runs one of the programs you name in `lairport.toml`, and resolves `{ code, stdout, stderr }` when it ends. A program that fails still resolves, so check `code`. Every script on your pages can run it too. | `shell = true`, and the program under [`[shell.commands]`](/configuration/#shell). |
| `native.shortcuts.register(shortcut, callback)` | Calls `callback` when the user presses a shortcut such as `'CommandOrControl+Shift+K'`, also while another app is in front. Resolves a function that removes it. Rejects when another app has the shortcut. | `global-shortcut = true`. |

### Paid Plugin APIs

The paid plugins are not in the desktop app, so the desktop app treats them as a browser does. The table shows each method's behavior in the phone app and in a browser.

| Call | In your app | In a browser | Needs |
| --- | --- | --- | --- |
| `native.secureStorage.get(key, fallback?)`, `.has(key)` | The JSON secret stored under `key`, or `fallback`. `has` says whether one is stored. Secrets live in the iOS Keychain or the Android Keystore, and stay off backups. Every script on your pages can read them. On Android, `get`, `has`, and `put` can reject with the code `keystore_unavailable`; [try again](/native-plugins/#secure-storage). | `fallback`, and `has` resolves `false`. | `secure-storage = true`. A paid plugin. |
| `native.secureStorage.put(key, value)` | Stores `value`, which must be JSON, and resolves `true`. | Stores nothing, and resolves `false`. | `secure-storage = true`. A paid plugin. |
| `native.secureStorage.forget(key)` | Removes the secret stored under `key`. | Does nothing. | `secure-storage = true`. A paid plugin. |
| `native.biometricLogin.available()` | `true` when Face ID, Touch ID, or a fingerprint is enrolled. A phone with only a passcode resolves `false`. | `false` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.enabled()` | `true` when a login is protected by biometrics on this phone. | `false` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.account()` | The `account` you gave to `enable`, such as an email address, or `null`. | `null` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.enable(reason, options?)` | Protects the current login with biometrics once the user confirms, and resolves `true`. Resolves `false` if they cancel or the phone has no biometrics. `options` takes `title`, the Android prompt's title, and `account`, whose login it is. Rejects with the code `cookie_remains` when the phone can't take the login out of the WebView. | `false` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.login(reason, options?)` | Logs the user back in once they confirm, and resolves `true` when the next request will be logged in. Resolves `false` if they cancel or biometric login is not enabled. `options` takes `title`, and `verify`, a page that needs a login: the app checks the login with your server, and forgets it on a `401`. | `false` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.enableResult(reason, options?)`, `.loginResult(reason, options?)` | Do what `enable` and `login` do, and resolve `{ ok, reason, message }`. `reason` is `'cancelled'`, `'notEnabled'`, `'notAvailable'`, `'lockedOut'`, `'rejected'`, or `'failed'`. See [Biometric Login](/native-plugins/#biometric-login). | `{ ok: false, reason: 'notAvailable' }` | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.biometricLogin.disable()` | Forgets the protected login. Call it when the user logs out. | Does nothing. | `biometric-login = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.enable()`, `.disable()` | Hides the app in the app switcher, and on Android in screenshots and recordings. | Does nothing. | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.lockAfter(seconds)` | Locks the app when it comes back after `seconds` away, including after a restart. `null` or `0` turns the lock off. Either lock also hides the app as `enable` does, and needs a PIN or passcode on the phone. | Does nothing. | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.lockAfterIdle(seconds)` | Locks the app after `seconds` without a touch or a keystroke while it stays open, or when it comes back after that long since the last one. `null` or `0` turns this lock off. | Does nothing. | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.status()` | `{ enabled, lockAfter, lockAfterIdle, locked }`, describing the screen's current state. | `{ enabled: false, lockAfter: 0, lockAfterIdle: 0, locked: false }` | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.unlock(reason?)` | Asks for Face ID, a fingerprint, or the passcode, and resolves `true` once the app is unlocked or when it wasn't locked. | `true` | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.privacyScreen.onLock(callback)`, `.onUnlock(callback)` | Calls `callback` each time the app locks after time away or idle, or each time the user unlocks it. | Does nothing. | `privacy-screen = true` and `permissions.biometrics`. A paid plugin. |
| `native.oauth.redirectUri(options?)` | The URL the provider sends people back to, such as `acme://lairport/oauth`, which you add to its allowed callback URLs. With `{ https: true }` it is `https://acme.com/lairport/oauth`, on the first of your `deep_links.hosts` that has no wildcard, which needs iOS 17.4 or later. | `null` | `oauth = true` and `deep_links.schemes`. A paid plugin. |
| `native.oauth.signIn(provider)` | Signs in through the system's sign-in sheet with PKCE, and resolves the provider's tokens, or `null` if the user closes the sheet. Your server [must verify the ID token](/auth-and-security/#verifying-a-providers-sign-in). | `null`, so the page can sign in on the web instead. | `oauth = true` and `deep_links.schemes`. A paid plugin. |
| `native.oauth.pendingResult()` | The tokens of a sign-in that finished after Android restarted the app, once, or `null`. Call it when your login page mounts. Always `null` on iOS. | `null` | `oauth = true` and `deep_links.schemes`. A paid plugin. |
| `native.oauth.signOut(options)` | Revokes `refreshToken` at `revocationUrl`, opens the provider's logout page at `endSessionUrl`, or both, for `clientId`. `options` also takes `idToken` and `redirectUri`. Resolves `false` if the user closes the page. See [Signing Out](/native-plugins/#signing-out). | `false` | `oauth = true` and `deep_links.schemes`. A paid plugin. |
| `native.oauth.refresh(provider, refreshToken)` | Trades a refresh token for new tokens, without showing anything. | `null` | `oauth = true` and `deep_links.schemes`. A paid plugin. |
| `native.db.select(sql, bindings?)`, `.selectOne(sql, bindings?)` | The rows a query returns, as objects keyed by column name, or for `selectOne` the first row, or `null`. `bindings` is an array for `?` placeholders or an object for named ones. | Throws, because there is no database there. | `sqlite = true`. A paid plugin. |
| `native.db.insert(sql, bindings?)` | Runs an insert, and resolves the new row's ID. | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.update(sql, bindings?)`, `.delete(sql, bindings?)` | Runs the statement, and resolves how many rows it changed. | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.statement(sql, bindings?)` | Runs any other statement, such as `CREATE INDEX`. | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.transaction(queries)` | Runs every `[sql, bindings?]` pair in the list, or none of them. | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.migrate(migrations, options?)` | Runs the migrations that have not run yet, in the order given, records them, and resolves their names. With `{ newer: 'throw' }` it rejects with a `NewerSchemaError` when the phone has migrations that the page doesn't. The default, `'ignore'`, warns in the console. | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.use(name)` | Changes to the database called `name`, such as one for each user, or to the default one with `null`. Call it on each page load, before any query, and run none if it rejects. See [SQLite](/native-plugins/#a-database-for-each-user). | Throws. | `sqlite = true`. A paid plugin. |
| `native.db.wipe()` | Deletes the current database with all its rows. Migrate again before the next query. | Throws. | `sqlite = true`. A paid plugin. |
| `native.offline.post(url, data?)`, `.put`, `.patch`, `.delete` | Sends a JSON request with the session cookie and CSRF token. Resolves `{ status: 'sent', response }` with the server's final answer, which can be a refusal, or `{ status: 'queued', id, reason }` when the request waits on the phone. `reason` is `'offline'`, also after 15 seconds without an answer, `'signed-out'`, `'server'`, or `'waiting'`, behind earlier requests or while a login runs. Data with a file is refused. | Sends right away and never queues. Resolves `{ status: 'sent', response }`. | `offline = true`. A paid plugin. |
| `native.offline.queued()` | The signed-in user's queued requests, oldest first, including failed ones. Each has `id`, `owner`, `method`, `url`, `data`, `queuedAt`, `attempts`, `status`, and `response`, the server's last answer. A request with no owner has `owner: null`, and is listed as `failed` while a user is signed in. | `[]` | `offline = true`. A paid plugin. |
| `native.offline.sync()` | Sends the pending requests now, in order. Requests also go out by themselves, so call it only for something like a "Send now" button, or at startup in an app without Inertia. Resolves `{ sent, failed, pending, blocked }`, where `blocked` is the request that the others wait for, or `null`. | `{ sent: 0, failed: 0, pending: 0, blocked: null }` | `offline = true`. A paid plugin. |
| `native.offline.onSync(callback)` | Calls `callback` with the same summary after every `sync()` your page calls, and after an automatic sync that sent a request or marked one `failed`. Returns a function that stops listening. | Never called, since nothing is queued. | `offline = true`. A paid plugin. |
| `native.offline.retry(id)` | Puts a failed request back in the queue as the signed-in user's, and starts a sync. | Does nothing. | `offline = true`. A paid plugin. |
| `native.offline.forget(id)` | Removes a queued request, such as a failed one the user dismissed. | Does nothing. | `offline = true`. A paid plugin. |
| `native.offline.clear()` | Deletes the signed-in user's queued requests and those with no owner. Call it before the logout request, once the user agrees to lose them. | Does nothing. | `offline = true`. A paid plugin. |
| `native.offline.as(user)` | Says whose requests these are, by the user's ID, or `null` for nobody, in an app whose pages don't share `auth.user.id`. It holds until the next full page load. | Nothing is queued, so it changes nothing. | `offline = true`. A paid plugin. |

## Scanning Barcodes

`native.scanner.scan` opens the camera and resolves the first code it reads. The `windowed` option decides where the camera shows, and each phone has its own default:

- On iOS, `windowed` is `false`. The camera covers the page, and the app draws a Cancel button over it.
- On Android, `windowed` is `true`. The camera shows behind the page, so give the page a transparent background and a button that calls `native.scanner.cancel()`.

An iOS app built before Lairport 0.14 has no Cancel button of its own, so it scans behind the page too. Keep your page's transparent background and button for it.

> **Caution**
>
> Don't pass `windowed: true` on iOS. The scanner plugin can hang your app there once it reads a code, until [its fix](https://github.com/tauri-apps/plugins-workspace/pull/3349) ships.

By default, the camera stays open until it reads a code or the user cancels. To close it after a while, pass a `timeout` in milliseconds. It counts from when the user has allowed the camera, and `scan` then resolves `null`:

```ts
const code = await native.scanner.scan({ timeout: 30000 });

if (code) {
    router.visit(`/products/${code}`);
}
```

The `camera` option takes `'back'`, the default, or `'front'`.

## Using the Paid Plugins

Six groups of methods above come from paid plugins: `secureStorage`, `biometricLogin`, `privacyScreen`, `oauth`, `db`, and `offline`. Paid plugins come from the `lairport` Cargo registry, which needs a sign-in with `lairport login`, and they are part of a Lairport Cloud plan. The [Status](/status/) page lists the stage of each one.

If your app lacks a paid plugin, its call throws an error that names the line to add under `[plugins]`. The `lairport install` command adds that line for you and runs `lairport sync`, which adds the registry to `apps/native/.cargo/config.toml`. `offline` is different: in an app without it, `native.offline.post()` sends the request right away, and nothing is queued.

The `offline` plugin also needs the free `idempotent` middleware in the `web` group of your server, so that a request resent after a lost response runs once. The [Offline Requests](/native-plugins/#offline-requests) guide shows how to add it, and what to do when a request fails.

## Handling Errors

When a native call fails, it rejects with a `NativeError`. Its `code` says why, `plugin` is the plugin's key under `[plugins]`, or `null` for your own commands, and `cause` holds what the app answered. The `code` is the plugin's own when it has one, and otherwise one of these:

- `unsupported` means that the installed app lacks what you called. This error is an `UnsupportedError`.
- `denied` means that the app doesn't answer pages at this address. Set `server.url` to the address your pages load from. A release build can't tell this from a missing feature, so there the code is `unsupported`.
- `failed` covers everything else. Read the `message`.

Some features throw their own kind of `NativeError`, so you may check for one with `instanceof`:

| Error | Thrown by | Codes |
| --- | --- | --- |
| `BrowserError` | `native.browser` | `busy`, `closed`, `notAllowed`, `unavailable` |
| `CameraError` | `native.camera`, `native.gallery` | `busy`, `closed`, `invalidOption`, `noReason`, `permissionDenied`, `unavailable`, `unreadable`, `unsupported` |
| `MediaError` | `native.media` | `notAllowed`, `notPlaying`, `unavailable`, `unsupported` |
| `MicrophoneError` | `native.microphone` | `busy`, `noReason`, `notFound`, `notRecording`, `notSaved`, `permissionDenied`, `tooShort`, `unavailable`, `unsupported` |
| `NewerSchemaError` | `native.db.migrate` | `newer_schema`. Its `migrations` lists the names your page lacks. |
| `PushError` | `native.push.register`, `.registerWith` | `timeout` |
| `ShareError` | `native.share` | `busy`, `closed`, `nothingToShare`, `notAllowed`, `unavailable` |
| `TransferError` | `native.files.download`, `.upload` | `refused`. Its `status` and `body` are your server's answer. |

For example, a page may point the user to the phone's Settings when they don't allow the microphone:

```ts
import { MicrophoneError, native } from '@lairport/core';

try {
    await native.microphone.start();
} catch (error) {
    if (!(error instanceof MicrophoneError) || error.code !== 'permissionDenied') {
        throw error;
    }

    await native.dialog.alert('Allow the microphone in Settings to record a note.');
}
```

Many calls also have an answer for a user who says no, such as the `null` of `native.location.current()` or the `false` of `native.biometrics.authenticate()`. The tables above list it.

### Calling a Plugin You Haven't Enabled

If the installed app lacks the plugin that you call, the call throws an `UnsupportedError`. Its `feature` names what is missing, such as `'camera'` or `'files.list'`, and its message names the `[plugins]` line to add to `lairport.toml`. Add it, run `lairport sync`, and rebuild the app. When the app has an older version of the plugin, the message tells you to run `lairport upgrade` instead.

People who haven't updated your app yet get the same error, so [check for the feature](/updating-installed-apps/#checking-for-a-feature) or [catch the error](/updating-installed-apps/#handling-unsupported-features) in pages you deploy to them.

Some calls don't throw, so a missing extra never breaks your page:

- `native.haptics`, `native.screen`, `native.setTheme()`, `native.navigation.reset()`, `native.forgetPages()`, and `native.microphone.delete()` do nothing.
- `native.toast()` and `native.dialog.actionSheet()` show their version in the page.
- `native.log` writes to the console.
- `native.browser.close()`, `native.camera.restored()`, `native.microphone.recordings()`, `native.nfc.available()`, and `native.oauth.pendingResult()` answer as they do in a browser.
- `native.share()` still shares text and links. It throws only for files.
- `native.offline.post()` and its siblings send the request right away.
- Listeners, such as `native.keyboard.onChange()`, never call back, and warn in the console.

The network calls use the browser's own events, so they need no plugin.

## Full-Height Sections on Android

On Android, the page shrinks when the keyboard opens, so it stays above the keyboard. `100vh` and `100dvh` shrink with it. For a section that should keep the full screen height, use `100lvh` instead.

## Exported Types

The package also exports the TypeScript types for the values above:

- **The app and its chrome:** `Native`, `Platform`, `NativeProp`, `NativeChrome`, `AppInfo`, `HeaderItem`, `HeaderItems`, `TabIcon`, and `ScreenOrientation`.
- **Dialogs and sharing:** `AlertOptions`, `ConfirmOptions`, `ActionSheetOptions`, `SheetAction`, `ToastOptions`, `FileFilter`, `ShareData`, and `BrowserOptions`.
- **The device:** `ImpactStyle`, `AuthenticateOptions`, `VerificationMethod`, `VerificationFailure`, `VerificationResult`, `Coordinates`, `ScanOptions`, `DeviceModel`, `BatteryState`, `KeyboardState`, `NfcTag`, `NfcRecord`, and `NewNfcRecord`.
- **Notifications:** `NotificationOptions`, `PushToken`, and `PushNotification`.
- **The camera and photos:** `PhotoOptions`, `VideoOptions`, `PickOptions`, `AsFile`, `AsPath`, `MediaFile`, `FailedFile`, `CameraPermissions`, and `SavedToGallery`.
- **Sound:** `Recording`, `MediaItem`, `MediaState`, `MediaChange`, and `MediaEvent`.
- **Files:** `DownloadOptions`, `DownloadedFile`, `UploadOptions`, `TransferProgress`, `ListedFile`, and `MoveOptions`.
- **Data and connections:** `SqlDatabase`, `SqlResult`, `Vault`, `NativeWebSocket`, and `SocketClosed`.
- **The desktop app:** `AppUpdate`, `DesktopDownload`, `ShellOutput`, and `WindowPosition`.
- **Paid plugins:** `BiometricLoginOptions`, `BiometricLoginReason`, `BiometricLoginResult`, `PrivacyScreenState`, `OAuthProvider`, `OAuthTokens`, `OAuthSignOut`, `Bindings`, `OfflineRequest`, `OfflineReason`, `OfflineResult`, and `SyncSummary`.
- **Error codes:** `BrowserErrorCode`, `CameraErrorCode`, `MediaErrorCode`, `MicrophoneErrorCode`, `PushErrorCode`, and `ShareErrorCode`.

It exports these error classes, which [Handling Errors](#handling-errors) describes: `NativeError`, `UnsupportedError`, `BrowserError`, `CameraError`, `MediaError`, `MicrophoneError`, `NewerSchemaError`, `PushError`, `ShareError`, and `TransferError`.

The `nativeChrome()` function reads a `native` prop and returns the same values as `useNativeChrome()`.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide to see which features you can add to `lairport.toml`. The [Push Notifications](/push-notifications/) guide covers your server's side of `native.push`, and the [configuration](/configuration/#plugins) reference lists every plugin key.
