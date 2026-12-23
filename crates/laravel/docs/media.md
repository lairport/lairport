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

The `url` may be an `https://` address, a path on your app's server such as the one above, or a file in your app's own folders, such as a [download](/transfers/)'s `path` or a [recording](/microphone/)'s `path`. Plain `http://` plays only from `localhost` and your app's own server, so [`lairport dev`](/running/) works over your Wi-Fi.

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
| `interrupted` | A phone call, another app, or unplugged headphones paused it. After a short interruption, such as a navigation prompt, it carries on by itself. |
| `stopped` | Your page called `stop`. |
| `error` | It couldn't play the address. The change's `message` says why. |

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
| `notAllowed` | The address isn't one the app plays, such as plain `http://` to another server or a file outside the app's folders. In a browser, it also means your user hasn't tapped the page yet. |
| `notPlaying` | `pause`, `resume`, or `seek` was called with nothing playing or paused. |
| `unavailable` | A phone call holds the audio, or the audio couldn't start. |
| `unsupported` | The browser can't play audio here. |

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `native.media` plays through a single `<audio>` element with the same methods, events, and errors, and, where the browser supports its Media Session, shows the title, artwork, and controls in the system's media controls. It also plays `blob:` addresses there.

Browsers only start audio after your user taps the page, so call `play` from a tap, such as a button's click handler. Otherwise it throws a `MediaError` with the `notAllowed` code.

For a video, or a short sound inside a page, keep using `<video>` and `<audio>` yourself: full-screen video already works in the app. Reach for `native.media` when the audio should keep playing with the screen off.

## Next Steps

Read the [Uploads and Downloads](/transfers/) guide to download episodes for listening offline, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
