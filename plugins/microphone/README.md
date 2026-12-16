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

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
