# Uploads and Downloads

## Introduction

A small photo goes up with an ordinary Inertia form. But a video, a podcast episode, or a folder of reports takes long enough that your user wants to see it move. `native.files` downloads files onto the phone and uploads files to your server, calling you back as each part goes so you can draw a progress bar. It is built on Tauri's official [upload plugin](https://v2.tauri.app/plugin/upload/).

> **Caution**
>
> Transfers are in alpha. Their options may change before they are stable, so try them in a test app first.

## Enabling Transfers

To get started, enable transfers in the `plugins` section of your `lairport.toml` file. They need no permission:

```toml title="lairport.toml"
[plugins]
transfer = true
```

Of course, you may also run `lairport install transfer`, which adds the line and syncs the app for you.

## Downloading Files

To download a file, pass its URL to `native.files.download`. The app saves it in its own documents folder and resolves the file's `path`, `name`, and `size` in bytes. The `onProgress` callback receives how many bytes have arrived as `loaded`, and the whole size as `total`, which is `null` when the server doesn't say:

```tsx title="resources/js/pages/Episodes/Show.tsx"
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';
import { useState } from 'react';

export default function Show({ episode }: { episode: { id: number; download_url: string } }) {
    const [progress, setProgress] = useState<number | null>(null);

    const download = async () => {
        const file = await native.files.download(episode.download_url, {
            onProgress: ({ loaded, total }) => setProgress(total ? loaded / total : null),
        });

        router.post(`/episodes/${episode.id}/downloaded`, { path: file.path });
    };

    return <button onClick={download}>{progress === null ? 'Download' : `${Math.round(progress * 100)}%`}</button>;
}
```

The file is named after the last part of its URL, such as `episode-12.mp3`. If you would like another name, you may provide the `name` option. A file with the same name is replaced.

The `total` is `null` when the server doesn't send the file's size, such as when it compresses the response.

### Downloading Your Own Routes

The app downloads the file itself, outside the page, so the request carries no session cookie. For a route behind your login, hand the page a signed URL instead, just as you would link to a file from an email:

```rust title="src/http/handlers/episodes.rs"
use laravel::prelude::*;
use laravel::url;

let download_url = url::temporary_signed_route(episodes::download, 30.minutes(), episode.id)?;
```

Then add the `ValidateSignature` middleware to the download route, so Laravel checks the signature before your handler runs. For files on S3 or Laravel Cloud, `storage::temporary_url` gives a URL that downloads straight from your bucket. If you would rather send a token, you may provide the `headers` option with an `Authorization` header.

## Uploading Files

To upload a file, pass the URL and a `File` to `native.files.upload`, such as a photo from [the camera](/camera/). It is posted as a form with your session, just as an Inertia form is, so your handler takes it as an `UploadedFile`. It resolves your handler's answer as text. Here, `recordVideo` resolves `null` when your user cancels, so the page uploads only a video it has:

```js
const video = await native.camera.recordVideo();

if (video) {
    await native.files.upload('/albums/4/videos', video, {
        field: 'video',
        data: { caption: 'Our first steps' },
        onProgress: ({ loaded, total }) => setProgress(total ? loaded / total : null),
    });
}
```

The file goes in the `file` field unless you name another with the `field` option, and the `data` option adds other fields. A `File` is always posted. If your route takes `PUT` or `PATCH`, provide the `method` option, and the form carries `_method`, as Inertia's forms do.

### Uploading Downloaded Files

You may also upload a file the app downloaded by passing its `path`. The app sends the file itself as the request's body, with no form around it, which is just what a presigned upload URL expects. Use the URL, method, and headers that `storage::temporary_upload_url` gives you. In a browser, `path` is `null`, since only the app has a file of its own:

```js
const { url, method, headers } = await fetch('/recordings/upload-url').then((response) => response.json());

if (recording.path) {
    await native.files.upload(url, recording.path, { method, headers, onProgress });
}
```

## Supporting Older Apps

If you add this plugin to an app people already have, they get your new page before they get the new build. An ordinary Inertia form uploads a file in every app and in a browser, so you may fall back to one:

```js
if (native.supports('transfer')) {
    await native.files.upload('/albums/4/photos', photo, { field: 'photo', onProgress });
} else {
    router.post('/albums/4/photos', { photo });
}
```

The [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) guide explains when to use this check.

## Handling Errors

When the server answers with an error, such as `422` for a file that fails validation or `403` for an expired signature, `upload` and `download` throw a `TransferError`. Its `status` and `body` hold the server's answer:

```js
import { TransferError, native } from '@lairport/core';

try {
    await native.files.upload('/albums/4/photos', photo, { field: 'photo' });
} catch (error) {
    if (error instanceof TransferError && error.status === 422) {
        setErrors(JSON.parse(error.body).errors);
    }
}
```

## Moving, Copying, and Listing Files

Once a file is on the phone, you may rename it, keep a copy, or show your user what they have downloaded. These methods work in every app, with no plugin to enable:

```js
const files = await native.files.list();
// [{ name: 'episode-12.mp3', path: '/…/Documents/episode-12.mp3', size: 48213004, folder: false, modified: 1766073600000 }]

await native.files.move('episode-12.mp3', 'Show 12 - Launch day.mp3');
await native.files.copy('report.pdf', 'report-backup.pdf');
```

A bare name, such as `report.pdf`, means a file in the app's documents folder, where `download` saves. You may also pass a `path` that `download` or `list` gave you. A file that already exists at the destination is kept, and the call throws, unless you pass `{ overwrite: true }`. `move` and `copy` resolve the file's new path.

`list` reads the documents folder unless you name another of the app's folders. The app only reaches its own folders: its documents, data, and cache folders, and Downloads on the desktop. Any other path is refused, so a page can never read or move your user's other files.

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser, `download` fetches the file with your session and hands it to the browser's own downloads, resolving a `path` of `null`, and `upload` posts a `File` the same way the app does. Only the app may upload by `path`, and only the app has files to `move` and `copy`; `list` resolves an empty list in a browser. The desktop app saves downloads to your user's Downloads folder.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
