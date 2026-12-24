# Lairport Media

Audio that keeps playing in the background for [Lairport](https://lairport.app) apps, such as podcasts, music, and audiobooks. Play, pause, and seek from the lock screen and the notification, and the player pauses for phone calls and when headphones are unplugged. It plays with Media3 on Android and AVPlayer on iOS. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it, along with the `audio` background mode iOS needs:

```toml
[plugins]
media = true
```

Then use it from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

const stop = native.media.onChange((change) => setPosition(change.position));

await native.media.play({
    url: 'https://cdn.acme.com/episodes/42.mp3',
    title: 'Episode 42',
    artist: 'The Acme Show',
    artwork: 'https://cdn.acme.com/covers/acme.jpg',
});
```

The player plays https:// addresses, http:// on localhost and on your app's own server, and files in these folders of your app:

- The documents folder, where downloads go.
- `lairport-files` in the app's data and cache folders. The microphone plugin keeps its recordings there.
- `lairport-microphone`, where older versions of the microphone plugin recorded: in the cache folder on Android, and the temporary folder on iOS.

The `artwork` follows the same rule. A file anywhere else in the app doesn't play, since the rest of the data and cache folders holds cookies, preferences, and databases.

The player sends no session cookie, so a route behind a login refuses it. Play a signed URL instead, and let it last longer than the audio, since the player asks for more of the file as it plays. When the server answers 401 or 403, the `error` change's `message` says so.

On Android, only your app chooses what plays. The system's own controls, Bluetooth, and apps the user gave access to notifications, such as a watch's app, can pause and seek. Any other app is refused.

On Android, the audio ends when the user swipes your app away from the recent apps.

Recording with the microphone plugin while audio plays pauses the player, and your page hears an `interrupted` change. Once the recording stops, Android carries on by itself. On iOS, call `resume()`.

Playing during a recording differs too. iOS refuses `play()` and `resume()` with the code `unavailable` until the recording stops, even while it is paused. Android plays, and pauses the recording. To do the same on both, stop the recording before you play.

Read [Playing Media](https://docs.lairport.app/media/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-media@0.2.0-alpha.1
npm install @lairport/plugin-media
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_media::init())
```

Then grant `lairport-media:default` in your capability, such as `src-tauri/capabilities/default.json`, and add `audio` to `UIBackgroundModes` in iOS's `Info.plist`, so the audio keeps playing with the app in the background. On Android, the plugin's own manifest adds the foreground service.

Now call it from your frontend:

```js
import { onChange, play, seek } from '@lairport/plugin-media';

const listener = await onChange((change) => console.log(change.event, change.position));
await play({ url: 'https://cdn.acme.com/episodes/42.mp3', title: 'Episode 42' });
await seek(90);
await listener.unregister();
```

### Releasing to Google Play

Google Play asks about the foreground service before it accepts your app. In Play Console, open **App content**, then **Foreground service permissions**, choose the use case **Media Playback**, and add a link to a video. In the video, start the audio in your app, leave the app, and lock the phone while it plays.

### Errors

A refusal throws a `MediaError` whose `code` says why, such as `notAllowed`. The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. A Lairport app calls it through `@lairport/core` instead, where the web and the desktop app play with an `<audio>` element and the Media Session API.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
