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

## In Any Tauri App

The plugin works in any Tauri 2 app, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-microphone@0.1.0-alpha.1
npm install @lairport/plugin-microphone
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_microphone::init())
```

Then grant `microphone:default` in your capability, such as `src-tauri/capabilities/default.json`, and give the microphone a reason: `NSMicrophoneUsageDescription` in iOS's `Info.plist`, and the `RECORD_AUDIO` permission in Android's manifest. Now call it from your frontend:

```js
import { onLevel, start, stop } from '@lairport/plugin-microphone';

const meter = await onLevel((level) => console.log(level));
await start();

const recording = await stop();
await meter.unregister();
const file = await recording.file();
```

A refusal throws a `MicrophoneError` whose `code` says why, such as `permissionDenied`. The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. A Lairport app calls it through `@lairport/core` instead, where the web and the desktop app record with `MediaRecorder`.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
