# The Keyboard

## Introduction

When your user taps a field, the phone's keyboard slides up over the bottom of the screen. Most of the time your pages need do nothing: Lairport already shrinks the page above the keyboard on Android. But some screens want to know, such as a chat that scrolls to its newest message, or a form that hides its footer while your user types. `native.keyboard` tells your Inertia pages when the keyboard opens and closes, and lets them close it.

> **Caution**
>
> The keyboard plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission:

```toml title="lairport.toml"
[plugins]
keyboard = true
```

## Listening for the Keyboard

To hear the keyboard open and close, pass a callback to `native.keyboard.onChange`. It receives whether the keyboard is `open` and its `height` in CSS pixels, and returns a function that stops listening, which fits neatly into a React effect:

```tsx title="resources/js/pages/Chats/Show.tsx"
import { native } from '@lairport/core';
import { useEffect, useRef } from 'react';

export default function Show({ messages }: { messages: { id: number; body: string }[] }) {
    const bottom = useRef<HTMLDivElement>(null);

    useEffect(() => {
        return native.keyboard.onChange(({ open }) => {
            if (open) {
                bottom.current?.scrollIntoView({ behavior: 'smooth' });
            }
        });
    }, []);

    return (
        <>
            {messages.map((message) => <p key={message.id}>{message.body}</p>)}
            <div ref={bottom} />
        </>
    );
}
```

## Hiding the Keyboard

Once your user sends a message or submits a search, you may close the keyboard with `native.keyboard.hide`. The field keeps its text:

```js
router.post('/chats/42/messages', form, {
    onSuccess: () => native.keyboard.hide(),
});
```

On iOS, the keyboard has a bar of arrows and a Done button above it. If your form doesn't need it, you may hide it with `native.keyboard.accessoryBar(false)`, and bring it back with `native.keyboard.accessoryBar(true)`. Android's keyboard has no such bar, so the call does nothing there.

## Keeping Content Clear of the Keyboard

On both phones, the plugin sets the `--keyboard-inset` CSS variable to how much of your page the keyboard covers. On iOS, the keyboard lies over your page rather than shrinking it, so use the variable to keep a footer or a send button above it:

```css title="resources/css/app.css"
.composer {
    position: fixed;
    bottom: var(--keyboard-inset, 0px);
}
```

On Android, Lairport resizes the page to end above the keyboard, so `--keyboard-inset` stays at `0px` and the same CSS works on both.

## Supporting Older Apps

If you add this plugin to an app people already have, they get your new page before they get the new build. Check for the plugin before you call it, so your page does nothing in an older app rather than throwing an error:

```js
if (native.supports('keyboard')) {
    await native.keyboard.hide();
}
```

The [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) guide explains when to use this check.

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `native.keyboard.hide` takes the focus off the field, and `onChange` never calls back.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
