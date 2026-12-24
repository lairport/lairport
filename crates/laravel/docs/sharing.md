# Sharing

## Introduction

The share sheet lets your users send something from your app to any other app on their phone: a link in a message, a receipt to their accountant's email, a photo to their family. `native.share` opens it from your Inertia pages. Text and links work in every app, and the `share` plugin adds files.

> **Caution**
>
> The share plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Sharing a Link

To share text or a link, call `native.share` with a `title`, `text`, or `url`. It resolves `true` once your user shares, and `false` when they close the sheet, so you may thank them or fall back to copying the link:

```tsx title="resources/js/pages/Receipts/Show.tsx"
import { native } from '@lairport/core';

async function shareReceipt() {
    const shared = await native.share({ title: 'Receipt 42', url: 'https://acme.com/receipts/42' });

    if (!shared) {
        await native.clipboard.copy('https://acme.com/receipts/42');
    }
}
```

Sharing text and links needs no plugin. Without the `share` plugin, Android resolves `true` as soon as the sheet opens, since it can't tell whether your user went on to share.

## Sharing Files

To share files, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission:

```toml title="lairport.toml"
[plugins]
share = true
```

Then pass the files as JavaScript `File` objects, up to 100 MB together. A file you fetch from your Laravel Rust app works, and so does one your user picks with a file input:

```js
const response = await fetch('/receipts/42/pdf');
const receipt = new File([await response.blob()], 'Receipt 42.pdf', { type: 'application/pdf' });

await native.share({ title: 'Receipt 42', files: [receipt] });
```

The app your user shares to sees each file under the name you gave it, so give it a name they'll recognise. If you pass `text` or `url` as well, apps that take both, such as email and messages, receive them alongside the files.

### Sharing a File on the Phone

A file that is already on the phone doesn't have to pass through your page. Give its name or its path instead, and it may be as large as you like. The name of a [download](/files/#downloading-files) is enough:

```js
await native.files.download(signedUrl, { name: 'Tour.mp4' });

await native.share({ title: 'The tour', files: ['Tour.mp4'] });
```

You may also pass what the camera gave you with [`as: 'path'`](/camera/). The other app sees the video under its `name`:

```js
const video = await native.camera.recordVideo({ as: 'path' });

if (video) {
    await native.share({ files: [video] });
}
```

To choose the name yourself, pass an object with the file's `path` and a `name`. A `name` without an extension gets the file's own.

A bare name is a file in your app's documents folder, where downloads go. For any other file, such as a [recording](/microphone/), pass its full `path`. The file must be in the documents folder or in one of your app's `lairport-files` folders, which [Which Files Your Pages Can Reach](/files/#which-files-your-pages-can-reach) describes.

A file on the phone needs an app built with Lairport 0.14 or later. In a browser, in the desktop app, and in an older app, `native.share` throws an `UnsupportedError` for one.

### How Long the Copies Stay

The other app gets a copy of each file, which your app keeps in its cache. When your user cancels, your app deletes the copies a minute later. When they share, the copies stay for at least a day, since the other app may still be reading them. They go the next time your app starts after that. Your own file stays where it is.

### Supporting Older Apps

If you add the `share` plugin to an app people already have, they get your new page before they get the new build. An app without the plugin can still share a link, so check before you share a file:

```js
if (native.supports('share')) {
    await native.share({ title: 'Receipt 42', files: [photo] });
} else {
    await native.share({ title: 'Receipt 42', url: 'https://acme.com/receipts/42' });
}
```

A browser shares the link too. The [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) guide explains when to use this check.

## Handling Errors

On a phone, `native.share` resolves `false` when your user cancels. When the sheet can't do its work, it throws a `ShareError`, whose `code` says why:

```js
import { ShareError, native } from '@lairport/core';

try {
    await native.share({ files: ['Tour.mp4'] });
} catch (error) {
    if (!(error instanceof ShareError) || error.code !== 'notAllowed') {
        throw error;
    }

    setMessage('Download the tour before you share it.');
}
```

The codes are these:

| Code | Meaning |
| --- | --- |
| `busy` | The share sheet, or another plugin's screen, is already open, such as after a double tap. |
| `closed` | Your app's screen closed while the sheet was open. Your user may still choose an app, so the copies stay for a day here too. |
| `nothingToShare` | You passed no text, link, or files. A `title` alone isn't enough. |
| `notAllowed` | The `File`s are over 100 MB together, or a file on the phone doesn't exist or is outside your app's folders. |
| `unavailable` | The sheet couldn't open, or a file couldn't be copied, such as on a full phone. |

## Running in a Browser

Your pages keep working in a browser. There, `native.share` uses the browser's own share sheet where it has one, as on phones and in Safari, and resolves `false` where it doesn't, as in most desktop browsers and the desktop app on Linux. A browser that can't share the files you pass resolves `false` too, rather than sharing without them.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
