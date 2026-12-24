# NFC Tags

## Introduction

An NFC tag is a sticker or a card with a tiny chip that a phone reads when held against it. Put one on a machine, a shelf, or a door, and your user opens the right page with a tap instead of a search. `native.nfc` lets your Inertia pages read the text and links on a tag, and write new ones.

> **Caution**
>
> The `nfc` plugin is in alpha, and Lairport has no recorded test with a real tag yet. Try it with your own tags and phones before you depend on it.

## Enabling the Plugin

To get started, enable the plugin in your `lairport.toml` file, and say why your app reads tags. iOS wants this reason from every app that uses NFC:

```toml title="lairport.toml"
[plugins]
nfc = true

[permissions]
nfc = "Read the tag on your equipment."
```

You may also run `lairport install nfc`, which adds both lines, with a reason for you to reword, and syncs the app for you.

The plugin is `tauri-plugin-nfc`, maintained by the Tauri team. It works on iOS and Android, and the desktop app leaves it out. It lets your pages ask whether the phone has NFC, scan a tag, and write one. On Android, it adds the `NFC` permission, which the system grants without asking.

### Setting Up iOS

The `sync` command adds the entitlement that iOS wants, `com.apple.developer.nfc.readersession.formats`, with the value `TAG`. You don't edit anything in Xcode.

Your App ID needs the matching capability too. In your [Apple developer account](https://developer.apple.com/account), open the identifier of your app and turn on **NFC Tag Reading**. Without it, Apple won't sign the build.

## Checking for NFC

Not every phone can read a tag. Many cheaper Android phones have no NFC, and neither do iPads, iPhones before the iPhone 7, or the simulators. On Android, your user may also have turned it off.

So ask two questions before you show a button. `native.supports('nfc')` says whether this version of your app has the plugin, and `native.nfc.available()` says whether the phone can read a tag now:

```ts
async function findProblem(): Promise<string | null> {
    if (!native.supports('nfc')) {
        return 'Open this page in the newest version of our phone app to read a tag.';
    }

    if (!(await native.nfc.available())) {
        return 'This phone has no NFC, or it is off in the settings.';
    }

    return null;
}
```

`available` never throws. In a browser and in the desktop app, both answers are `false`. Always leave another way to the same page, such as a search field or a [QR code](/js-adapter/).

## Reading a Tag

The `scan` method waits for a tag, and resolves what is on it. This component opens the page that a tag links to:

```tsx title="resources/js/components/scan-tag.tsx"
import { router } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useState } from 'react';

export function ScanTag() {
    const [message, setMessage] = useState('');

    async function scan() {
        setMessage('Hold the back of your phone to the tag.');

        try {
            const { records } = await native.nfc.scan({ message: 'Hold your iPhone to the tag.' });
            const url = records.find((record) => record.url)?.url;

            // Anyone can write a tag, so open only your own pages.
            if (url?.startsWith(`${location.origin}/`)) {
                router.visit(url);
            } else {
                setMessage("This tag isn't one of ours.");
            }
        } catch {
            setMessage("The tag couldn't be read. Try again.");
        }
    }

    return (
        <>
            <button onClick={scan}>Scan a tag</button>
            <p>{message}</p>
        </>
    );
}
```

Each record has its `bytes`, and `text` or `url` when it is one of those. A blank tag has no records. The tag's `id` is its own number, or `null`, and `kind` lists what the phone calls this type of tag.

Don't use the `id` as proof of anything. Some tags give a new one each time, and others can be copied. Treat everything on a tag as input from a stranger, and check on your server what your user may open.

### Differences Between Phones

The two systems behave differently while they wait:

| | iOS | Android |
| --- | --- | --- |
| What your user sees | The system's own sheet, with your `message`. | Nothing. Your page must ask for the tag. |
| Which tags it finds | Tags formatted for records, which is called NDEF, blank ones too. | Every tag. One without NDEF has no records. |
| How it stops | Your user closes the sheet, and `scan` rejects. | It waits until a tag comes. A new `scan` or `write` takes its place. |

On an iPhone, `scan` and `write` may never answer when a tag fails, such as when your user takes it away too soon. The sheet shows the error and closes, but your page isn't told. So don't turn off your button while you wait: let your user press it again.

On Android, a phone may also offer your app when your user holds a tag to it outside your app. Your app then opens as usual, and doesn't receive what is on the tag.

## Writing a Tag

The `write` method waits for a tag, and puts your records on it. A record is a `text` or a `url`:

```ts
async function writeTag(pump: { id: number }) {
    setMessage('Hold the tag to your phone until this says it is done.');

    try {
        await native.nfc.write([{ url: `${location.origin}/pumps/${pump.id}` }]);
        setMessage('Done. You can take the tag away.');
    } catch {
        setMessage("The tag couldn't be written. It may be read-only or too small.");
    }
}
```

Writing replaces everything the tag had. The tag must stay at the phone until `write` resolves, or the write fails, so tell your user when to take it away. On an iPhone, the sheet shows no text of yours here.

Small tags hold little more than a short link. Write a link to a page, and keep the details on your server, where you can change them without touching the tag.

## Next Steps

Read [Updating Installed Apps](/updating-installed-apps/) before you add NFC to an app that people already have, and [Links in Emails](/auth-and-security/#links-in-emails) to open your app from other links. The [JavaScript Adapter](/js-adapter/) guide covers the rest of `@lairport/core`.
