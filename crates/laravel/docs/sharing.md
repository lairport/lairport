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

Then pass the files as JavaScript `File` objects. A file you fetch from your Laravel Rust app works, and so does one your user picks with a file input:

```js
const response = await fetch('/receipts/42/pdf');
const receipt = new File([await response.blob()], 'Receipt 42.pdf', { type: 'application/pdf' });

await native.share({ title: 'Receipt 42', files: [receipt] });
```

The app your user shares to sees each file under the name you gave it, so give it a name they'll recognise. If you pass `text` or `url` as well, apps that take both, such as email and messages, receive them alongside the files.

Each file is copied into your app's cache while the sheet is open, so keep them to a few megabytes. Your app deletes the copies the next time it launches.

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

## Running in a Browser

Your pages keep working in a browser. There, `native.share` uses the browser's own share sheet where it has one, as on phones and in Safari, and resolves `false` where it doesn't, as in most desktop browsers and the desktop app on Linux. A browser that can't share the files you pass resolves `false` too, rather than sharing without them.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
