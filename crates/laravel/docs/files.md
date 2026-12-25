# Files

## Introduction

A small photo goes up with an ordinary Inertia form. But a video, a podcast episode, or a folder of reports takes long enough that your user wants to see it move. `native.files` downloads files onto the device and uploads files to your server, calling you back as each part goes so you can draw a progress bar.

Once a file is on the device, `native.files` also moves, copies, lists, and deletes it. With one more plugin, your pages can read and write files of their own.

> **Caution**
>
> Files are in alpha. Their options may change before they are stable, so try them in a test app first.

## Enabling Files

To get started, enable transfers in the `plugins` section of your `lairport.toml` file. They need no permission:

```toml title="lairport.toml"
[plugins]
transfer = true
```

Of course, you may also run `lairport install transfer`, which adds the line and syncs the app for you.

Moving, copying, listing, and deleting files work in every app, with no plugin to enable. [Reading and writing files](#reading-and-writing-files) needs the `fs` plugin.

## Downloading Files

To download a file, pass its URL to `native.files.download`. The app saves it and resolves the file's `path`, `name`, and `size` in bytes. The `onProgress` callback receives how many bytes have arrived as `loaded`, and the whole size as `total`, which is `null` when the server doesn't say, such as when it compresses the response:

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

        router.post(`/episodes/${episode.id}/downloaded`, { name: file.name });
    };

    return <button onClick={download}>{progress === null ? 'Download' : `${Math.round(progress * 100)}%`}</button>;
}
```

On a phone, the file goes in your app's documents folder. On the desktop, it goes in your user's Downloads folder.

Store the file's `name`, never its `path`. The `path` is good for this launch only, since iOS can move your app's folder in an update. The name on your server doesn't mean the file is here, either: your user may have a second phone, or may have reinstalled the app. So check `native.files.list` before you offer to open it:

```js
const files = await native.files.list();
const isHere = files.some((file) => file.name === 'episode-12.mp3');
```

### Links to a File

In a browser, in the desktop app, and on Android, a link to a route that answers with laravel-rust's `Download` saves the file in your user's Downloads folder. Use a plain `<a>`, not Inertia's `<Link>`. Android shows the file in the phone's notifications, where a tap opens it in an app that can read it. The page stays open and receives the [`lairport:download` event](/desktop-apps/#downloading-files) when the download ends.

The link sends your session cookie, so it works for a route behind your login. Android asks your server for the file twice, so don't delete the file, or end its link, on the first request.

An iPhone doesn't save the file. Give the link a handler that calls `native.files.download` there:

```tsx title="resources/js/pages/Posts/Index.tsx"
import { native } from '@lairport/core';

export default function Index({ export_url }: { export_url: string }) {
    const save = async (event: React.MouseEvent) => {
        if (native.platform() !== 'ios') {
            return;
        }

        event.preventDefault();

        const file = await native.files.download(export_url);

        native.toast(`Saved ${file.name}.`);
    };

    return <a href={export_url} onClick={save}>Export CSV</a>;
}
```

This method needs a signed URL, as [Downloading Your Own Routes](#downloading-your-own-routes) explains.

In an Android app built with Lairport 0.13 or earlier, the link does nothing. Before Android 10, the file goes in your app's own folder, and your user opens it from the notification.

### Naming the File

The file is named after the last part of its URL, such as `episode-12.mp3`. If you would like another name, you may provide the `name` option, which can be up to 240 bytes long.

On a phone, a download replaces a file of the same name, because the folder is your app's own. On the desktop, it never replaces a file: a second `report.pdf` is saved as `report (1).pdf`, so use the `name` that `download` resolves.

To choose for yourself, you may provide the `overwrite` option. With `false`, a phone picks a free name too. With `true`, the desktop app replaces the file, but only one that your app saved. It refuses to replace any other file in Downloads:

```js
await native.files.download(signedUrl, { name: 'report.pdf', overwrite: true });
```

### Downloading Your Own Routes

The app downloads the file itself, outside the page, so the request carries no session cookie. For a route behind your login, hand the page a signed URL instead, just as you would link to a file from an email:

```rust title="src/http/handlers/episodes.rs"
use laravel::prelude::*;
use laravel::url;

let download_url = url::temporary_signed_route(episodes::download, 30.minutes(), episode.id)?;
```

Then add the `ValidateSignature` middleware to the download route, so Laravel checks the signature before your handler runs. For files on S3 or Laravel Cloud, `storage::temporary_url` gives a URL that downloads straight from your bucket. If you would rather send a token, you may provide the `headers` option with an `Authorization` header.

### Resuming a Download

A file gets its name only once it is complete, so a download that fails leaves an older copy whole. By default, what had arrived is deleted. For a large file, pass `resume: true` to keep it when the connection is lost. The next download with the same URL and name then fetches only the rest:

```js
await native.files.download(signedUrl, { name: 'tour.mp4', resume: true, onProgress });
```

Your server must send a strong `ETag` header and accept `Range` requests, as S3 does. Otherwise, or when the file has changed, the download starts again. The URL must be exactly the same, and a signed URL is different each time you make one. So try again with the URL the page already has, rather than reloading the page for a new one.

An unfinished download waits up to 7 days on a phone. When your user cancels, nothing is kept.

## Uploading Files

To upload a file, pass the URL and a `File` to `native.files.upload`, such as a photo or video from [the camera](/camera/). It is posted as a form with your session, just as an Inertia form is, so your handler takes it as an `UploadedFile`. It resolves your handler's answer as text. Here, `recordVideo` resolves `null` when your user cancels, so the page returns early:

```js
const video = await native.camera.recordVideo({ maxDuration: 60 });

if (!video) return;

await native.files.upload('/albums/4/videos', video, {
    field: 'video',
    data: { caption: 'Our first steps' },
    onProgress: ({ loaded, total }) => setProgress(total ? loaded / total : null),
});
```

The file goes in the `file` field unless you name another with the `field` option, and the `data` option adds other fields. A `File` is always posted. If your route takes `PUT` or `PATCH`, provide the `method` option, and the form carries `_method`, as Inertia's forms do.

### Uploading Files From the Device

A `File` holds the whole video in memory. For a long one, ask the camera for its path instead, and pass that to `upload`. The app then sends the file itself, as the request's body, with no form around it and no session cookie. That is just what a presigned upload URL expects, and the video goes straight to your bucket:

```js
const video = await native.camera.recordVideo({ as: 'path', maxDuration: 600 });

if (!video) return;

const { url, method, headers } = await fetch('/videos/upload-url').then((response) => response.json());

await native.files.upload(url, video.path, { method, headers, onProgress });
```

On your server, `storage::temporary_upload_url` makes the URL, along with the method and headers to send. Choose where the file goes in your handler, never from the request, so nobody can replace another user's file:

```rust title="src/http/handlers/video_uploads.rs"
use std::collections::BTreeMap;

use laravel::prelude::*;
use laravel::{storage, str};
use serde::Serialize;

use crate::models::User;

#[derive(Serialize)]
pub struct VideoUpload {
    url: String,
    method: String,
    headers: BTreeMap<String, String>,
}

pub async fn show(user: Authenticated<User>) -> laravel::Result<Json<VideoUpload>> {
    let path = format!("videos/{}/{}", user.id, str::uuid());
    let upload = storage::temporary_upload_url(&path, 30.minutes()).await?;

    let mut headers = BTreeMap::new();
    for (name, value) in &upload.headers {
        headers.insert(name.to_string(), value.to_str()?.to_owned());
    }

    Ok(Json(VideoUpload {
        url: upload.url,
        method: upload.method.to_string(),
        headers,
    }))
}
```

Then add the route behind your login:

```rust title="src/routes/web.rs"
route.get("/videos/upload-url", video_uploads::show).middleware(Authenticate);
```

Your server doesn't hear when an upload to a bucket ends. You may save the path in a model before you answer, then have the page post that model's ID once `upload` resolves.

You may also upload a [recording](/microphone/) by its `path`, or a file you downloaded by its `path`. On a phone, the name of a download is enough, such as `report.pdf`. The `as: 'path'` option works only in the phone app, so in a browser and the desktop app, upload a `File` instead.

## Cancelling a Transfer

To let your user stop a download or an upload, pass the `signal` of an `AbortController`. When you call `abort`, the promise rejects with an `AbortError`, and a cancelled download leaves no file behind:

```tsx title="resources/js/components/download-button.tsx"
import { native } from '@lairport/core';
import { useRef, useState } from 'react';

export function DownloadButton({ url }: { url: string }) {
    const controller = useRef<AbortController | null>(null);
    const [downloading, setDownloading] = useState(false);

    const download = async () => {
        controller.current = new AbortController();
        setDownloading(true);

        try {
            await native.files.download(url, { signal: controller.current.signal });
        } catch (error) {
            if (!(error instanceof DOMException && error.name === 'AbortError')) throw error;
        } finally {
            setDownloading(false);
        }
    };

    if (downloading) {
        return <button onClick={() => controller.current?.abort()}>Cancel</button>;
    }

    return <button onClick={download}>Download</button>;
}
```

Once the whole file has arrived, it is too late to cancel, and the promise resolves as usual.

## Keeping the App Open

A transfer runs only while your app is open. When your user locks the phone or opens another app, the phone may pause yours, and the transfer fails. So ask them to keep the app open during a long one, and pass `resume: true` to a large download.

You may also stop the screen from locking by itself. Call `native.screen.keepAwake` before the transfer and `native.screen.allowSleep` after it:

```js
await native.screen.keepAwake();

try {
    await native.files.download(signedUrl, { resume: true, onProgress });
} finally {
    await native.screen.allowSleep();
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

The [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) guide explains when to use this check. Apps built before Lairport 0.14 ignore `resume` and `overwrite`. When you abort a transfer by path there, the promise rejects, but the app finishes the transfer.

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

When a download, or an upload by path, fails without an answer from the server, the app throws a `NativeError`. Its `code` says why:

| Code | Meaning |
| --- | --- |
| `network` | The server couldn't be reached, or the connection was lost. |
| `timeout` | The server didn't accept the connection within 30 seconds, nothing moved for 60 seconds, or the server didn't answer within 5 minutes of the end of an upload. A long transfer that still moves has no limit. |
| `incomplete` | The server sent only part of the file. |
| `notAllowed` | Your app may not use that file, name, or address, or couldn't create the file. The `message` says which. |

## Moving, Copying, and Listing Files

Once a file is on the device, you may rename it, keep a copy, or show your user what they have downloaded:

```js
const files = await native.files.list();
// [{ name: 'episode-12.mp3', path: '/…/Documents/episode-12.mp3', size: 48213004, folder: false, modified: 1766073600000 }]

await native.files.move('episode-12.mp3', 'Show 12 - Launch day.mp3');
await native.files.copy('report.pdf', 'report-backup.pdf');
```

A file that already exists at the destination is kept, and the call throws, unless you pass `{ overwrite: true }`. `move` and `copy` resolve the file's new path.

These examples use bare names, which mean a file in the documents folder on a phone. On the desktop, a bare name means a file in your app's own folder, not in Downloads, so pass the `path` that `download` or `list` gave you. `list` shows both: the files in your app's own folder, and those your app saved in Downloads.

## Deleting Files

Downloads stay on the device until your app deletes them, so give your user a way to free the space. To delete a file, pass its `path` or a bare name to `native.files.delete`:

```js
for (const file of await native.files.list()) {
    if (!file.folder) await native.files.delete(file.path);
}
```

It throws when there is no such file, and it doesn't delete folders.

### Downloads and Backups

Downloads are left out of the phone's backups on iOS and Android, so a large one doesn't fill your user's iCloud or Google storage. When they move to a new phone, the files don't come along. Keep the originals on your server, so your app can download them again.

## Reading and Writing Files

To read and write files from your pages, enable the `fs` plugin:

```toml title="lairport.toml"
[plugins]
fs = true
```

Then `writeText` saves text, and `readText` reads it back. A bare name means a file in `lairport-files`, a folder of your app's own:

```js
await native.files.writeText('notes.txt', 'Call the supplier.');

const notes = await native.files.readText('notes.txt');
```

For bytes, such as an image, use `write` and `read`, which take and resolve a `Uint8Array`. The whole file passes through memory, so keep these methods for small files.

To keep files in a folder, make it first with `makeFolder`. The `exists` method says whether a file or folder is there:

```js
if (!(await native.files.exists('drafts'))) {
    await native.files.makeFolder('drafts');
}

await native.files.writeText('drafts/42.txt', 'Dear customer,');
```

These methods work in the phone and desktop apps, and throw an `UnsupportedError` in a browser.

### Bare Names on a Phone

On a phone, a bare name means two different folders. In `read`, `write`, and the other `fs` methods, it is a file in `lairport-files`. In `upload`, `move`, `copy`, and `delete`, it is a file in the documents folder, where `download` saves.

To pass a file from one group to the other, use its full path. `write` and `writeText` resolve the path of the file they saved:

```js
const path = await native.files.writeText('notes.txt', 'Call the supplier.');

await native.files.upload(url, path, { method: 'PUT' });
```

### Reading a Download

On a phone, `read` and `readText` take the `path` of a download. On the desktop, they don't reach Downloads, so move the file into your app's own folder first. In a browser, `path` is `null`:

```js
const { path, name } = await native.files.download(signedUrl);

if (path) {
    const report = native.isDesktop() ? await native.files.move(path, name, { overwrite: true }) : path;
    const text = await native.files.readText(report);
}
```

## Picking Files on the Desktop

In the desktop app, `native.dialog` opens the system's own file pickers. `pickFile` resolves the path your user chose, or `null` when they cancel. The `filters` option limits what they can choose:

```js
const path = await native.dialog.pickFile({
    filters: [{ name: 'Spreadsheets', extensions: ['csv'] }],
});

if (path) {
    const rows = await native.files.readText(path);
}
```

To let them choose more than one, use `pickFiles`, which resolves a list of paths, empty when they cancel. To ask where to save a file, use `saveFile`. It only asks, so write the file yourself:

```js
const path = await native.dialog.saveFile({ name: 'report.csv' });

if (path) {
    await native.files.writeText(path, 'Month,Total\nMay,1200');
}
```

The pickers work in every desktop app, and reading or writing the file needs `fs = true`. A picked file is open to `read` and `write` only, so `upload`, `move`, `copy`, and `delete` refuse its path.

On a phone and in a browser, the pickers throw an `UnsupportedError`. Use `<input type="file">` there, which gives your page a `File` and works in the desktop app too. To hand a file to your user on a phone, pass it to [`native.share`](/sharing/).

### Keeping Picked Files Open

Your app may use a picked file until it closes. If you would like to open the same file after a restart, such as a list of recent documents, enable the `persisted-scope` plugin, which needs `fs`:

```toml title="lairport.toml"
[plugins]
fs = true
persisted-scope = true
```

## Which Files Your Pages Can Reach

Your pages reach only these folders, and every other path is refused:

| Folder | Phones | Desktop |
| --- | --- | --- |
| The app's documents folder | Yes. Downloads are saved here. | No. Your user's Documents folder is never reached. |
| `lairport-files` in the app's data folder | Yes. `write` and the microphone save here. | Yes. `write` saves here. |
| `lairport-files` in the app's cache folder | Yes, except with the `fs` methods. The camera's `as: 'path'` files are here until the app next starts. | Yes, except with the `fs` methods. |
| `lairport-microphone`, with recordings from older versions of the microphone plugin | Yes, except with the `fs` methods. | No. |
| Your user's Downloads folder | No. | New files, and the files your app saved there. Not with the `fs` methods. |

The rest of the app's data and cache folders is out of reach, because it holds cookies, preferences, and databases. The system may empty the cache folder when the device is low on space.

In Downloads, a page may create a new file. It may upload, move, copy, delete, or replace only a file that your app saved. It can't read, list, or replace anything else your user keeps there.

> **Caution**
>
> Any script that runs on your pages can read, change, and upload these files, and with `fs`, the files your user picked. With `persisted-scope`, that lasts after a restart. A transfer is also sent by the app, not the browser, so a script can use one to reach other devices on the phone's network, such as a router. Load only scripts you trust.

On Android, the documents folder is on shared storage. On Android 10 and older, other apps with the storage permission can read it. So don't download a private file there if you support those versions. Show it in the page instead, or keep small secrets in [secure storage](/native-plugins/#secure-storage).

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser, `download` fetches the file with your session and hands it to the browser's own downloads, resolving a `path` of `null`, and `upload` posts a `File` the same way the app does. Only the app has files of its own, so in a browser `upload` by path, `move`, `copy`, and `delete` throw, and `list` resolves an empty list.

The desktop app has every method in this guide.

## Next Steps

Read [Camera and Photos](/camera/) and [The Microphone](/microphone/) for photos, videos, and recordings to upload, and [Sharing](/sharing/) to send a file to another app. The [JavaScript Adapter](/js-adapter/) guide covers the rest of `@lairport/core`, and the [configuration](/configuration/#plugins) reference lists every plugin key.
