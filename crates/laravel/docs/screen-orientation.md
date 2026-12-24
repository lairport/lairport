# Screen Orientation

## Introduction

By default, your app turns with the phone, upright or on its side. Many apps only make sense one way, such as a checklist that stays upright, and some screens want to turn on their own, such as a video player. The `orientation` key in `lairport.toml` sets the ways your app turns, and `native.screen.lock` locks it at runtime. You can also [keep the screen on](#keeping-the-screen-on) while a page shows.

> **Caution**
>
> Orientation is in alpha. Its options may change before it is stable, so try it in a test app first.

## Choosing How Your App Turns

To keep your app upright, set `orientation` in the `app` section of your `lairport.toml` file, then run `lairport sync` and rebuild the app:

```toml title="lairport.toml"
[app]
name = "Acme"
id = "com.acme.receipts"
orientation = "portrait"
```

The `orientation` key accepts `portrait`, `landscape`, which turns either way on its side, and `any`, the default, which turns with the phone. Lairport writes it to the Android manifest and to the iPhone's `Info.plist`. iPads always turn with the iPad, as iPadOS expects of apps that fill the screen.

## Locking the Screen at Runtime

To lock the screen while a page needs it, call `native.screen.lock` with `'portrait'` or `'landscape'`, then `native.screen.unlock` to let the app turn again:

```tsx title="resources/js/pages/Videos/Show.tsx"
import { native } from '@lairport/core';
import { useEffect } from 'react';

export default function Show({ video }: { video: { url: string } }) {
    useEffect(() => {
        native.screen.lock('landscape');

        return () => void native.screen.unlock();
    }, []);

    return <video src={video.url} controls autoPlay />;
}
```

A lock lasts until you unlock it or the app restarts. It stays within the ways `lairport.toml` allows, since iOS refuses the others, so an app with `orientation = "portrait"` can't lock to `landscape`: the call throws an error that says to set `orientation = "any"`. In a browser and the desktop app, `lock` and `unlock` do nothing.

## Keeping the Screen On

A phone turns its screen off after a short while without a touch. To keep it on while a page shows, such as a ticket at the door or a recipe, call `native.screen.keepAwake` when the page mounts, and `native.screen.allowSleep` when it unmounts:

```tsx title="resources/js/pages/Tickets/Show.tsx"
import { native } from '@lairport/core';
import { useEffect } from 'react';

export default function Show({ ticket }: { ticket: { code: string } }) {
    useEffect(() => {
        native.screen.keepAwake();

        return () => void native.screen.allowSleep();
    }, []);

    return <img src={`/tickets/${ticket.code}.svg`} alt="Your ticket" />;
}
```

In Vue, call them in `onMounted` and `onUnmounted`.

An Inertia visit keeps the screen on until you call `allowSleep`, so don't leave that out. A full page load lets the screen sleep again by itself. You need no plugin or permission.

A browser and the desktop app keep the screen on where they can, on `https` pages and `localhost`. An app built before Lairport 0.14 does nothing, and its screen turns off as usual.

## Next Steps

- See every `[app]` key in the [configuration reference](/configuration/).
- Hear when the app leaves the screen with [the app lifecycle and Back](/app-lifecycle/).
