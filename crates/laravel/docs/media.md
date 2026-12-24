# Playing Media

## Introduction

Podcasts, music, audiobooks, and recorded lessons need to keep playing when your user locks the phone or switches apps. An `<audio>` element in your page stops when the app leaves the screen, so `native.media` plays through the phone's own player instead, with the title, artwork, and play, pause, and seek controls on the lock screen and in the notification.

On Android, the app plays through Media3 in a foreground service, and on iOS through `AVPlayer` with the `audio` background mode. Both pause for a phone call and when headphones are unplugged, just like the phone's own music app.

> **Caution**
>
> The media plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission, and Lairport adds the `audio` background mode to your iOS app for you:

```toml title="lairport.toml"
[plugins]
media = true
```

Of course, you may also run `lairport install media`, which adds the line and syncs the app for you. Rebuild the app afterwards, since the player is native code.

## Playing Audio

The `play` method starts playing, replacing anything already playing. Give it the address and the title the lock screen shows, and optionally the artist, the album, and a square cover image:

```js
import { native } from '@lairport/core';

await native.media.play({
    url: '/storage/episodes/42.mp3',
    title: 'Episode 42: Shipping on a Friday',
    artist: 'The Deploy Show',
    artwork: 'https://example.com/covers/deploy-show.jpg',
});
```

The `url` may be an `https://` address, a path on your app's server such as the one above, or [a file on the phone](#playing-a-file-on-the-phone). Plain `http://` plays only from `localhost` and your app's own server, so [`lairport dev`](/running/) works over your Wi-Fi.

The audio goes on when your user locks the phone or opens another app. Don't count on it after they swipe your app away from the recent apps, as the phone may end the audio with the app.

### Playing Private Audio

The phone's own player fetches the audio, not your page, so the request carries no session cookie. A route behind your login refuses it. Hand the page a signed URL instead:

```rust title="src/http/handlers/episodes.rs"
use laravel::prelude::*;
use laravel::url;

let audio_url = url::temporary_signed_route(episodes::audio, 12.hours(), episode.id)?;
```

Then add the `ValidateSignature` middleware to the audio route, so Laravel checks the signature before your handler runs. For files on S3 or Laravel Cloud, `storage::temporary_url` gives a URL that plays straight from your bucket.

Let the URL last longer than the episode and any pauses your user may take. The player asks for more of the file as it plays, so a URL that expires halfway stops the audio there. When your server answers `401` or `403`, the [`error` event](#showing-progress)'s `message` says that the player sends no session cookie.

The player fetches the `artwork` in the same way, so give it a public address or a signed URL too.

### Playing a File on the Phone

To play a file that is already on the phone, pass its full `path`. For a [recording](/microphone/), that is the recording's `path`. For a [download](/files/#downloading-files), find the path by the file's name, since a path is good for one launch only:

```js
const files = await native.files.list();
const episode = files.find((file) => file.name === 'episode-42.mp3');

if (episode) {
    await native.media.play({ url: episode.path, title: 'Episode 42' });
}
```

The player reads files only from your app's documents folder, where downloads go, and from the `lairport-files` folders in its data and cache folders, where recordings go. It refuses any other file with the code `notAllowed`. [Which Files Your Pages Can Reach](/files/#which-files-your-pages-can-reach) describes each folder.

### Pausing, Resuming, and Seeking

The `pause` and `resume` methods pause and carry on, and `seek` moves to a position in seconds. Calling `resume` once the audio has ended plays it again from the start. The `stop` method stops playing and takes the controls off the lock screen:

```js
await native.media.pause();
await native.media.resume();
await native.media.seek(90);
await native.media.stop();
```

The lock screen and the notification offer the same controls, with buttons that skip back and forward 15 seconds.

## Showing Progress

The `state` method resolves where playback is: whether it is `playing`, its `position` and `duration` in seconds, and the `url` it plays. The `duration` is `null` until the player knows it, and for a live stream:

```js
const { playing, position, duration } = await native.media.state();
```

The `onChange` method calls you back whenever that changes, including when your user taps a control on the lock screen. Each change has the same fields as `state`, plus an `event` that says what happened. It returns a function that stops listening, so it fits neatly into a React effect:

```tsx
import { useEffect, useState } from 'react';
import { native, type MediaState } from '@lairport/core';

export function Progress() {
    const [state, setState] = useState<MediaState | null>(null);

    useEffect(() => native.media.onChange(setState), []);

    if (!state?.duration) {
        return null;
    }

    return <progress value={state.position} max={state.duration} />;
}
```

The bar shows only once the duration is known, so a live stream has none.

The events are these:

| Event | When |
| --- | --- |
| `playing` | Playback started or carried on. |
| `paused` | Your page, the lock screen, or the notification paused it. |
| `position` | About once a second while it plays, and after a seek. |
| `ended` | It played to the end. |
| `interrupted` | A phone call, another app, or unplugged headphones paused it. After a short interruption, such as a navigation prompt, it carries on by itself. A recording pauses it too, as [Playing and Recording](#playing-and-recording) explains. |
| `stopped` | Your page called `stop`. |
| `error` | It couldn't play the address. The change's `message` says why. |

## Playing and Recording

If your app also records with [`native.microphone`](/microphone/), the two share the phone's audio, and each phone has its own rules:

| Your page | Android | iOS |
| --- | --- | --- |
| Starts a recording while audio plays | The audio pauses with the `interrupted` event, and carries on once the recording stops. | The audio pauses with the `interrupted` event, and stays paused until you call `resume`. |
| Plays or resumes audio during a recording | The audio plays. The recording pauses, and your `native.microphone.onInterrupt` callback runs. | `play` and `resume` throw a `MediaError` with the code `unavailable`, even while the recording is paused. |

To do the same on both, stop the recording before you play, and resume the audio yourself:

```js
const { playing } = await native.media.state();

await native.microphone.start();

// Later, when your user taps Stop...
const recording = await native.microphone.stop();

if (playing) {
    await native.media.resume();
}
```

## Handling Errors

When the player refuses, its methods throw a `MediaError`. Its `code` says why, and its `message` says it in a sentence you may show:

```js
import { MediaError, native } from '@lairport/core';

try {
    await native.media.play({ url, title });
} catch (error) {
    if (error instanceof MediaError && error.code === 'notAllowed') {
        setMessage(error.message);
    }
}
```

The codes are these:

| Code | Meaning |
| --- | --- |
| `notAllowed` | The address isn't one the app plays, such as plain `http://` to another server or a file outside [the folders it plays from](#playing-a-file-on-the-phone). In a browser, it also means your user hasn't tapped the page yet. |
| `notPlaying` | `pause`, `resume`, or `seek` was called with nothing playing or paused. |
| `unavailable` | A phone call holds the audio, or the audio couldn't start. On iOS, also while a recording with `native.microphone` is running or paused. |
| `unsupported` | The browser can't play audio here. |

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `native.media` plays through a single `<audio>` element with the same methods, events, and errors, and, where the browser supports its Media Session, shows the title, artwork, and controls in the system's media controls. It also plays `blob:` addresses there.

Browsers only start audio after your user taps the page, so call `play` from a tap, such as a button's click handler. Otherwise it throws a `MediaError` with the `notAllowed` code.

For a video, or a short sound inside a page, keep using `<video>` and `<audio>` yourself: full-screen video already works in the app. Reach for `native.media` when the audio should keep playing with the screen off.

## Releasing to Google Play

On Android, the audio plays on in a foreground service, and Google Play asks you to declare why your app needs one. In the Play Console, open the **App content** page, find **Foreground service permissions**, and fill in the form for media playback:

| Question | Sample answer |
| --- | --- |
| Use case | Media Playback. |
| What your app uses it for | "People listen to our podcast episodes. The audio keeps playing when they lock the phone or open another app, and a notification lets them pause, seek, or stop it." |
| What happens if the system delays or interrupts it | "The episode doesn't start when the user taps Play, or it stops while they are listening." |
| Video | A link to a video that shows the feature. |

Record the video on a phone, with your app's release build. It should show your user:

1. Open an episode and tap Play.
2. Leave the app, with the audio still playing.
3. Lock the phone, with the controls on the lock screen.

Your user must start the audio. Google doesn't accept audio that starts by itself when the app opens. [Google's page about the declaration](https://support.google.com/googleplay/android-developer/answer/13392821) has the full rules.

`lairport doctor --release` and `lairport submit android` remind you of this form. They can't see whether you have filled it in, so the reminder stays after you have.

## Next Steps

Read the [Files](/files/) guide to download episodes for listening offline, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
