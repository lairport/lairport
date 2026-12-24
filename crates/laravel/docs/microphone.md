# The Microphone

## Introduction

Voice notes, interviews, and spoken answers all start with the microphone. `native.microphone` lets your Inertia pages start a recording, pause and resume it, show its level on a meter while it runs, and stop it to get a file your Laravel app can store, just like a photo from [the camera](/camera/).

On the phone, the app records itself, as AAC in an `.m4a` file, through Android's `MediaRecorder` and iOS's `AVAudioRecorder`. A phone call pauses the recording rather than ending it, so your user can carry on afterwards.

> **Caution**
>
> The microphone plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file, and say why your app records in the `permissions` section. iOS shows this sentence when the app first asks for the microphone, and setting it also adds Android's `RECORD_AUDIO` permission:

```toml title="lairport.toml"
[plugins]
microphone = true

[permissions]
microphone = "Record voice notes for your jobs."
```

Of course, you may also run `lairport install microphone`, which adds both lines, with a reason for you to reword, and syncs the app for you.

## Recording Audio

The `start` method asks for the microphone the first time and starts recording. The `stop` method stops it and resolves the recording:

```js
import { native } from '@lairport/core';

await native.microphone.start();

// Later, when your user taps Stop...
const recording = await native.microphone.stop();
```

The recording has a `name`, such as `recording-20261216-142501.m4a`, its `type`, which is `audio/mp4` on the phone, its `duration` in seconds, its `size` in bytes, and the `path` where the app saved it. One recording runs at a time, so calling `start` while one is running throws an error.

### Pausing and Resuming

The `pause` method pauses the recording, and `resume` carries on in the same file. The recording's `duration` leaves out the time it was paused:

```js
await native.microphone.pause();

await native.microphone.resume();
```

## Showing a Level Meter

The `onLevel` method calls you back about ten times a second while recording, with the sound's level from `0`, silence, to `1`, as loud as the microphone hears. It returns a function that stops listening, so it fits neatly into a React effect:

```jsx
import { useEffect, useState } from 'react';
import { native } from '@lairport/core';

export function Meter() {
    const [level, setLevel] = useState(0);

    useEffect(() => native.microphone.onLevel(setLevel), []);

    return <div className="h-2 rounded bg-green-500" style={{ width: `${level * 100}%` }} />;
}
```

The level follows the 60 decibels a meter usually shows, so a quiet room sits near `0` and speaking up close reaches past `0.7`.

## Handling Interruptions

A phone call, Siri, an alarm, or another app that starts recording takes the microphone from your app. The recording pauses, and the `onInterrupt` method tells your page, so it can show a way to carry on. The same happens when your app leaves the screen, since phones don't let it record from the background:

```js
native.microphone.onInterrupt(() => setPaused(true));

// When your user taps Resume...
await native.microphone.resume();
```

While the call goes on, `resume` throws a `MicrophoneError` with the `unavailable` code, so your user may simply try again once it ends.

## Uploading the Recording

The recording's `file` method resolves it as a `File`, which you may post with Inertia, just as you would a photo:

```js
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

const recording = await native.microphone.stop();

router.post('/notes', { audio: await recording.file(), seconds: Math.round(recording.duration) });
```

Your handler receives it as an `UploadedFile`, validates it, and stores it:

```rust title="src/http/handlers/notes.rs"
#[laravel::input]
pub struct StoreNote {
    #[validate(max_kilobytes(20480))]
    audio: Option<UploadedFile>,
}
```

For a long recording, you may upload it with a progress bar instead by passing its `path` to [`native.files.upload`](/files/#uploading-files-from-the-device), which needs `transfer = true` under `[plugins]`. The app sends the file as the request's body, which suits a `storage::temporary_upload_url`. In a browser, `path` is `null`, so post the `file` there instead:

```js
if (recording.path) {
    await native.files.upload(url, recording.path, { method, headers, onProgress });
}
```

## Handling Errors

When the microphone refuses, `start`, `pause`, `resume`, and `stop` throw a `MicrophoneError`. Its `code` says why, and its `message` says it in a sentence you may show:

```js
import { MicrophoneError, native } from '@lairport/core';

try {
    await native.microphone.start();
} catch (error) {
    if (error instanceof MicrophoneError && error.code === 'permissionDenied') {
        setMessage('Allow the microphone in Settings to record a note.');
    }
}
```

The codes are these:

| Code | Meaning |
| --- | --- |
| `permissionDenied` | Your user doesn't allow the microphone. Only they can turn it back on, in your app's page in Settings, which [`native.device.openSettings()`](/device/) opens. |
| `noReason` | `[permissions] microphone` is missing from your `lairport.toml` file. Add it, run `lairport sync`, and rebuild the app. |
| `unavailable` | A phone call or another app is using the microphone. |
| `busy` | A recording is already running. |
| `notRecording` | `pause`, `resume`, or `stop` was called with no recording running. |
| `tooShort` | The recording stopped before it held any sound, so nothing was saved. |
| `unsupported` | The browser can't record on this page. |

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `native.microphone` records through the browser's own `getUserMedia` and `MediaRecorder`, with the same methods, levels, and errors. The recording's `path` is `null` there, since it stays in memory, so upload it with its `file`. Its `type` is what the browser records: `audio/mp4` in Safari, and usually `audio/webm` elsewhere, so accept both in your validation if your pages also run in browsers.

Browsers only record on a secure page, one served over `https://` or from `localhost`. So in a browser, and on an iPhone during [`lairport dev`](/running/), which loads your pages over plain `http://`, `start` throws a `MicrophoneError` with the `unsupported` code.

If you already record with `getUserMedia` and `MediaRecorder` yourself, that keeps working in release builds of your app. Reach for `native.microphone` when you want an `.m4a` file every phone plays, recordings that survive a phone call, or recording during `dev` on an iPhone. Keep your own `MediaRecorder` when you need the live stream itself, such as for a video call or speech recognition in the page.

## Next Steps

Read the [Files](/files/) guide to upload long recordings with progress, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
