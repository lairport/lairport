# Lairport Microphone

Microphone recording for [Lairport](https://lairport.app) apps: start, pause, resume, and stop a recording, with the sound's level for a meter. Recordings are AAC in an `.m4a` file, ready to upload to your Laravel app. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, with the reason your users see when the app asks for the microphone, and `lairport sync` adds it:

```toml
[plugins]
microphone = true

[permissions]
microphone = "Record voice notes."
```

Then use it from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

const stop = native.microphone.onLevel((level) => setLevel(level));
await native.microphone.start();

const recording = await native.microphone.stop();
stop();
router.post('/notes', { audio: await recording.file() });
```

Read [The Microphone](https://docs.lairport.app/microphone/) guide.

The app keeps each recording until you delete it. If the phone closes the app during a recording, or while it is paused, `native.microphone.recordings()` still lists the sound up to then.

With the media plugin on as well, starting a recording pauses the audio that plays. Playing audio during a recording depends on the phone: iOS refuses until you stop the recording, and Android pauses the recording and calls `native.microphone.onInterrupt()`. The recording isn't lost, and `native.microphone.resume()` carries on.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-microphone@0.2.0-alpha.1
npm install @lairport/plugin-microphone
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_microphone::init())
```

Then grant `lairport-microphone:default` in your capability, such as `src-tauri/capabilities/default.json`, and give the microphone a reason: `NSMicrophoneUsageDescription` in iOS's `Info.plist`, and the `RECORD_AUDIO` permission in Android's manifest. Now call it from your frontend:

```js
import { onLevel, start, stop } from '@lairport/plugin-microphone';

const meter = await onLevel((level) => console.log(level));
await start();

const recording = await stop();
await meter.unregister();
const file = await recording.file();
```

The files stay in the app's data folder, in `lairport-files/recordings`, until your app deletes them. So delete each one once you have uploaded it:

```js
import { recordings, remove } from '@lairport/plugin-microphone';

for (const recording of await recordings()) {
    await upload(await recording.file());
    await remove(recording.path);
}
```

`recordings()` lists the newest first. A recording that was running or paused when the app closed is among them, so call it when your app starts. Ask again at each start rather than keep a path, as iOS may move the app's files when it updates the app. iOS leaves the folder out of its backups. On Android, exclude `lairport-files/recordings/` from the `root` domain in your backup rules to do the same.

A refusal throws a `MicrophoneError` whose `code` says why, such as `permissionDenied`. Ask for one permission at a time: while another plugin's question is open, such as the camera's, Android doesn't show the microphone's, and `start()` throws `permissionDenied`.

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. A Lairport app calls it through `@lairport/core` instead, where the web and the desktop app record with `MediaRecorder`.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
