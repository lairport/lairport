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

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.camera.takePhoto()` opens the file chooser.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
