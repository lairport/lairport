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

The plugin works in any Tauri 2 app, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-camera@0.1.0-alpha.3
npm install @lairport/plugin-camera
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_camera::init())
```

Then grant `camera:default` in your capability, such as `src-tauri/capabilities/default.json`. The camera needs a reason on each phone: `NSCameraUsageDescription` in your `Info.plist` (and `NSMicrophoneUsageDescription` to record video), and `<uses-permission android:name="android.permission.CAMERA" />` in your `AndroidManifest.xml`. Picking from the photo library needs neither. Saving to it with `save` needs `NSPhotoLibraryAddUsageDescription` on iOS, and `<uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE" android:maxSdkVersion="28" />` for Android 9 and earlier.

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
    await save(video.path);
}
```

The file is in the app's cache, in `lairport-files/camera`, until the app next starts. Upload it or save it before then.

`save` takes a path only in these folders of your app, and refuses any other:

- The documents folder.
- `lairport-files` in the data folder and in the cache folder.
- `lairport-microphone`, where the [microphone plugin](https://docs.lairport.app/microphone/) keeps recordings: in the cache folder on Android and the temporary folder on iOS.

`save` reads the type from the file's first bytes, never from its name. It takes JPEG, PNG, GIF, WebP, HEIC and AVIF photos, and MP4, MOV, M4V, 3GP and WebM videos.

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.camera.takePhoto()` opens the file chooser.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
