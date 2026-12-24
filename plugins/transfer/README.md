# Lairport Transfer

Downloads to a file and uploads from one for [Lairport](https://lairport.app) apps, with progress. A page reaches only the app's own folders, never its cookies or the user's other files. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
transfer = true
```

Then call `native.files` from `@lairport/core` in your Inertia pages. Read the [Transfers](https://docs.lairport.app/transfers/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport, on iOS, Android, macOS, Windows and Linux. Add the crate:

```sh
cargo add lairport-transfer@0.1.0-alpha.1
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_transfer::init())
```

Then grant `lairport-transfer:default` in your capability, such as `src-tauri/capabilities/default.json`. There is no JavaScript package. Call the commands with `invoke`:

```js
import { Channel, invoke } from '@tauri-apps/api/core';

const onProgress = new Channel(({ loaded, total }) => console.log(loaded, total));

const { path, name, size } = await invoke('plugin:lairport-transfer|download', {
    id: 'invoice-42',
    url: 'https://acme.com/invoices/42.pdf',
    name: 'invoice-42.pdf',
    headers: { Authorization: `Bearer ${token}` },
    onProgress,
});

const answer = await invoke('plugin:lairport-transfer|upload', {
    id: 'tour',
    url: 'https://acme.com/recordings',
    path: 'tour.mp4',
    method: 'PUT',
    headers: { 'Content-Type': 'video/mp4' },
    onProgress,
});

await invoke('plugin:lairport-transfer|cancel', { id: 'tour' });
```

Progress arrives at most every 100 ms, and the last message has the final size. `total` is `null` when the server gives no length.

A transfer runs only while the app is open. Ask your user to keep the app open during a long one.

### Download

`download` takes a file name, never a path, and answers the `path`, `name` and `size` of the file it saved. The file gets its name only once it is complete, so a download that fails leaves an older copy whole.

A name can be up to 240 bytes long. A name that is taken gets a number, such as `invoice-42 (1).pdf`, so use the `name` in the answer. Pass `overwrite: true` to replace the file instead. That is the default on phones, where the folder is the app's own. On the desktop the folder is the user's, so `init()` refuses to replace a file there.

Store the `name`, not the `path`: iOS can move the app's folder in an update. Downloads on iOS are left out of backups, so your app must be able to fetch them again.

### Resume

Pass `resume: true` to keep what arrived when the connection is lost. Call `download` again with the same `url` and `name`, and it fetches only the rest:

```js
await invoke('plugin:lairport-transfer|download', { id: 'tour', url, name: 'tour.mp4', resume: true, onProgress });
```

This needs a server that sends a strong `ETag` and accepts `Range` requests. With any other server, or when the file has changed, the download starts again. After a refusal, a full disk or `cancel`, nothing is kept.

Until the download is complete, the unfinished file waits beside its final name as `.tour.mp4.part`. When the app is closed during a download that can't be resumed, the plugin deletes the unfinished file at the next start. One that can be resumed waits for your next call: up to 7 days on phones, and on the desktop until you download that name again.

### Upload

`upload` sends the file as the body of the request and answers the server's response as text. `path` is a full path or a bare name. `method` is `POST` by default, or `PUT` or `PATCH`.

### Cancel

`cancel` ends the transfer with that `id` and deletes the unfinished file. The call that started it rejects with the code `cancelled`. An `id` that isn't running is not an error. `id` is your own text, and two transfers can't use the same one at the same time. Leave it out when you don't need to cancel.

### Folders

| | Phones | Desktop |
| --- | --- | --- |
| Downloads are saved in | The documents folder | A new file in Downloads |
| Uploads may come from | The documents folder and `lairport-files` | `lairport-files` |
| A bare name to upload is in | The documents folder | `lairport-files` in the app's data folder |

`lairport-files` is a folder in the app's data folder, and another in its cache folder. Save a file there from Rust to let a page upload it.

To choose the folders yourself, pass your own functions to `lairport_transfer::with_rules(Rules { upload, download, saved })`.

### Errors

A call that fails rejects with `{ message, code }`:

| Code | Meaning |
| --- | --- |
| `cancelled` | Your app cancelled the transfer. |
| `http` | The server refused. The error also has its `status` and `body`. |
| `incomplete` | The server sent only part of the file. |
| `network` | The server could not be reached, or the connection was lost. |
| `notAllowed` | The app may not use that file, address, header, method or `id`, or could not create the file or its folder. The `message` says which. |
| `timeout` | The server did not accept the connection in 30 seconds, sent or took nothing for 60 seconds, or did not answer within 5 minutes of the end of an upload. |

A problem with the disk during the transfer, such as no free space, has a `message` and no `code`.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
