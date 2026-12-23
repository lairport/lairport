# Lairport Share

The system share sheet for [Lairport](https://lairport.app) apps: text, links, and files such as a photo or a PDF. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
share = true
```

Then share from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

await native.share({ title: 'Receipt 42', files: [receipt] });
```

Read the [Sharing](https://docs.lairport.app/sharing/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-share@0.2.0-alpha.1
npm install @lairport/plugin-share
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_share::init())
```

Then grant `lairport-share:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { share } from '@lairport/plugin-share';

await share({ title: 'Receipt 42', files: [receipt] });
```

`share` resolves `true` once your user shares, and `false` when they cancel. The `File`s of one share may hold 100 MB together.

Share a file that is already on the phone by its path, however large it is. Pass its full path, or its name in the documents folder:

```js
await share({ files: ['report.pdf', { path: video.path, name: 'Tour.mp4' }] });
```

The file must be in one of the app's own folders: the documents folder, `lairport-files` in the app's data or cache folder, or `lairport-microphone`, where older versions of the microphone plugin recorded.

The other app gets a copy from your app's cache. The copy goes a minute after your user cancels, or after `share` throws. When your user shares, or `share` throws `closed`, it stays for at least a day, and goes the next time the app starts. After `closed` the sheet may still be open, so your user can still choose an app.

When the plugin refuses, `share` throws a `ShareError` whose `code` says why:

| Code | Why |
| --- | --- |
| `busy` | The share sheet, or another plugin's screen, is already open. |
| `closed` | The app's screen closed while the sheet was open. |
| `nothingToShare` | There is no text, url, or file. |
| `notAllowed` | A file is too large, doesn't exist, or is outside the app's own folders. |
| `unavailable` | The share sheet can't open, or a file can't be copied. |

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.share()` uses the browser's share sheet.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
