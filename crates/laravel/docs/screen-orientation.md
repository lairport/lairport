# Screen Orientation

## Introduction

By default, your app turns with the phone, upright or on its side. Many apps only make sense one way, such as a checklist that stays upright, and some screens want to turn on their own, such as a video player. The `orientation` key in `lairport.toml` sets the ways your app turns, and `native.screen.lock` locks it at runtime.

> **Caution**
>
> Orientation is in alpha. Its options may change before it is stable, so try it in a test app first.

## Choosing How Your App Turns

To keep your app upright, set `orientation` in the `app` section of your `lairport.toml` file, then run `lairport sync` and rebuild the app:

```toml title="lairport.toml"
[app]
name = "Acme"
id = "com.acme.app"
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

## Next Steps

- See every `[app]` key in the [configuration reference](/configuration/).
- Hear when the app leaves the screen with [the app lifecycle and Back](/app-lifecycle/).
