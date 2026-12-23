# The App Lifecycle and Back

## Introduction

A phone app comes and goes: your user switches to another app, takes a call, or locks the phone, then comes back. And on Android, they press Back all the time. Lairport already handles Back for you: it closes an open `<dialog>` or popover, walks back through the pages of the current tab, and supports the predictive back gesture. But sometimes a page knows better, such as a page with its own slide-out menu that Back should close first. `native.app` lets your Inertia pages hear the app leave and return, and take a Back press for themselves.

Every app has `native.app`, so there's nothing to enable.

> **Caution**
>
> The app lifecycle and Back hooks are in alpha. Their behavior may change before they are stable, so try them in a test app first.

## Hearing the App Leave and Come Back

To run code when the app leaves the screen, pass a callback to `native.app.onPause`. To run code when it comes back, pass one to `native.app.onResume`. Both return a function that stops listening, which fits neatly into a React effect:

```tsx title="resources/js/pages/Inbox.tsx"
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';
import { useEffect } from 'react';

export default function Inbox({ messages }: { messages: { id: number; body: string }[] }) {
    useEffect(() => {
        const stopPause = native.app.onPause(() => saveDraft());
        const stopResume = native.app.onResume(() => router.reload({ only: ['messages'] }));

        return () => {
            stopPause();
            stopResume();
        };
    }, []);

    // ...
}
```

The app pauses when it goes to the background, such as when your user goes home or opens another app, and resumes when it comes back to the front. A permission prompt or the notification shade over your app doesn't count. In a browser and the desktop app, `onPause` and `onResume` follow the page's own visibility instead.

## Handling Back Yourself

To decide what Back does on a page, pass a handler to `native.app.onBack`. Return `true` when your page took care of the Back press, and the app stays where it is. Return nothing, and the app goes back as usual:

```tsx title="resources/js/components/AppShell.tsx"
import { native } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function AppShell({ children }: { children: React.ReactNode }) {
    const [menuOpen, setMenuOpen] = useState(false);

    useEffect(() => {
        return native.app.onBack(() => {
            if (menuOpen) {
                setMenuOpen(false);

                return true;
            }
        });
    }, [menuOpen]);

    // ...
}
```

Your handler hears Android's Back button and gesture, and the Back button in the [native header](/navigation/#adding-a-native-header) on both phones. When several handlers are listening, the one added last goes first, and the first to return `true` takes the Back. On Android, Back still closes an open `<dialog>` or popover before it asks your handlers, so your own dialogs need no handler at all.

Keep handlers quick and synchronous: the app waits for the answer before it goes back. Always remove the handler when the page or component goes away, as the effect above does, so a page you left doesn't keep taking Back.

## Visiting Pages Without a Tap

Android and iOS skip any history entry a page adds without a tap from your user, so a site can't trap people with pages they never asked for. In your app, that means a visit nobody tapped can make Back jump past several pages at once. Thankfully, the fix is small. Redirect from your server instead of calling `router.visit` in an effect or a timer, and when your code visits a page on its own, such as when your user taps a notification, replace the current page instead of adding one:

```tsx title="resources/js/app.tsx"
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

native.push.onTap(({ data }) => {
    router.visit(data.url ?? '/inbox', { replace: true });
});
```

Ordinary `<Link>`s and forms need no change: your user tapped them.

## Next Steps

- Show a quick message with [toasts and action sheets](/toasts-and-action-sheets/).
- Read about the [native header and tab bar](/navigation/), which Back walks through.
