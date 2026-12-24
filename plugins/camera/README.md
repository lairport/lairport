# Lairport Camera

Photos and videos for [Lairport](https://lairport.app) apps: the phone's camera, and its photo library through the system picker. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
camera = true

[permissions]
camera = "Take photos of your receipts."
```

Then take a photo from an Inertia page with `@lairport/core`, and upload it with your form:

```js
import { native } from '@lairport/core';

form.setData('photo', await native.camera.takePhoto({ maxSize: 2000 }));
```

Read the [Camera and Photos](https://docs.lairport.app/camera/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-camera@0.2.0-alpha.1
npm install @lairport/plugin-camera
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_camera::init())
```

Then grant `lairport-camera:default` in your capability, such as `src-tauri/capabilities/default.json`. The camera needs a reason on each phone: `NSCameraUsageDescription` in your `Info.plist` (and `NSMicrophoneUsageDescription` to record video), and `<uses-permission android:name="android.permission.CAMERA" />` in your `AndroidManifest.xml`. Picking from the photo library needs neither. Saving to it with `save` needs `NSPhotoLibraryAddUsageDescription` on iOS, and `<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE" android:maxSdkVersion="28" />` for Android 9 and earlier.

Now call it from your frontend:

```js
import { takePhoto, pick, save } from '@lairport/plugin-camera';

const photo = await takePhoto({ maxSize: 2000 });
const photos = await pick({ limit: 5 });
await save(photo);
```

A `File` holds the whole photo or video in memory. For a video, or many photos at once, pass `as: 'path'` to `takePhoto`, `recordVideo`, `pickOne` or `pick`. The file then stays on the phone, and you get its `path`, `name`, `type` and `size`:

```js
import { recordVideo, save } from '@lairport/plugin-camera';

const video = await recordVideo({ as: 'path' });

if (video) {
    await save(video);
}
```

The file is in the app's cache, in `lairport-files/camera`, until the app next starts. Upload it or save it before then. `save(video)` keeps the video's `name` in the photo library, and `save` also takes the path of a file by itself.

`save` takes a path only in these folders of your app, and refuses any other:

- The documents folder.
- `lairport-files` in the data folder and in the cache folder.
- `lairport-microphone`, where older versions of the microphone plugin recorded: in the cache folder on Android, and the temporary folder on iOS.

`save` reads the type from the file's first bytes, never from its name. It takes JPEG, PNG, GIF, WebP, HEIC and AVIF photos, and MP4, MOV, M4V, 3GP and WebM videos. An MP4 file can hold only sound, so `save` looks for a picture track in it, and refuses a file without one. It also refuses a video whose type is `audio/*` or whose name ends as a sound file's does, such as `.m4a`, as a WebM recording starts as a video does.

### Size, Format and Location

`takePhoto`, `pickOne` and `pick` take these options for photos:

| Option | Default | What it does |
| --- | --- | --- |
| `maxSize` | Full size | The longest side in pixels. A larger photo is scaled down, and saved as a JPEG. |
| `quality` | `0.8` with `maxSize`, `1` without it | The JPEG quality, from 0 to 1, when the photo is saved as a new JPEG. |
| `keepLocation` | `false` | Whether the photo keeps the location it was taken at. |

A picked HEIC photo comes back as a JPEG on both phones, as most browsers and servers can't show HEIC. Android 8.1 and earlier can't read HEIC, so there the plugin refuses it, unless you pass `keepLocation: true`, which gives you the original.

By default, photos lose their location, so your app doesn't upload where your user was. The rest of a picked photo's metadata stays, such as its orientation. When the location can't be taken out of the file, the photo is saved as a new JPEG. So is a motion photo, as the short video behind it can hold the location too: you get the picture without the video, unless you pass `keepLocation: true`. When Android can't read the photo to do that, such as a TIFF with a location, the plugin refuses it, unless you pass `keepLocation: true`. A new JPEG has no metadata, so with `maxSize`, or from HEIC, there is no location left to keep. A photo from `takePhoto` on iOS never has one, and Android's photo picker may remove it before your app gets the photo, even with `keepLocation: true`.

Videos keep their location. Remove it on your server if you don't want it.

### Photos That Can't Be Saved

When some of the photos your user picks can't be read, `pick` gives you the others, and names the rest in `onFailed`:

```js
const photos = await pick({
    onFailed: (failed) => alert(failed.map(({ message }) => message).join('\n')),
});
```

When none of them can be read, `pick` throws `unreadable`.

### When Android Closes Your App

The camera is another app on Android, and a phone that is low on memory may close yours while your user takes the photo. When they come back, your page loads again, and the call that opened the camera is gone. Call `restored` when the page loads to get the photo or video:

```js
import { restored } from '@lairport/plugin-camera';

const photo = await restored();

if (photo) {
    form.photo = photo;
}
```

It gives the last photo or video once, with the options you passed to `takePhoto`, and `null` otherwise. Only `as` is not remembered, so if you record videos, call `restored({ as: 'path' })` to keep the video out of memory. On iOS it always gives `null`, as the camera opens inside your app. Your form's other fields are gone too, so keep a draft of them if they matter.

If your app has Android backups on, leave out the plugin's record of the open camera, as it means nothing on another phone. Add this to your backup rules, inside `cloud-backup` and `device-transfer`:

```xml
<exclude domain="sharedpref" path="lairport_camera.xml" />
```

### Permissions and Errors

`takePhoto` and `recordVideo` ask for the camera the first time. They resolve `null` only when the user cancels. When the plugin refuses, it throws a `CameraError` whose `code` says why:

```js
import { takePhoto, CameraError } from '@lairport/plugin-camera';

try {
    const photo = await takePhoto();
} catch (error) {
    if (error instanceof CameraError && error.code === 'permissionDenied') {
        // Tell your user how to allow the camera in Settings.
    }
}
```

| Code | Why |
| --- | --- |
| `busy` | The camera, the picker or another plugin's screen is already open. |
| `closed` | The app's screen closed while the camera or the picker was open. |
| `invalidOption` | An option is out of range, such as `quality: 2`, or `save` got no file. |
| `noReason` | The app gives no reason for the camera, the microphone or the photo library. |
| `permissionDenied` | The user doesn't allow the camera, or saving to the photo library. |
| `unavailable` | The device has no camera, or the camera, the picker or the photo library failed. |
| `unreadable` | The photo or video can't be read, was read before, or is outside the app's own folders. |
| `unsupported` | `save` got a file that is neither a photo nor a video. |

`maxSize`, `limit` and `maxDuration` must be at least 1, and `quality` from 0 to 1.

To know before you open the camera, call `checkPermissions`, which never asks, or `requestPermissions`, which does. Both resolve `{ camera }`, which is `'granted'`, `'denied'` or `'prompt'`:

```js
import { checkPermissions, requestPermissions } from '@lairport/plugin-camera';

let { camera } = await checkPermissions();

if (camera !== 'granted') {
    ({ camera } = await requestPermissions());
}

if (camera === 'denied') {
    // Tell your user how to allow the camera in Settings.
}
```

Ask even when `checkPermissions` gives `'denied'`. Android doesn't say whether it would still ask, such as after your user closed its question without an answer. When the phone no longer asks, `requestPermissions` gives `'denied'` again.

Ask for one permission at a time. While another plugin's question is open, such as the microphone's, Android doesn't show the camera's. `takePhoto` and `recordVideo` then throw `permissionDenied`, and `requestPermissions` resolves the state unchanged, such as `'prompt'`. Ask again once your user has answered the other question.

### Platforms

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.camera.takePhoto()` opens the file chooser.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
