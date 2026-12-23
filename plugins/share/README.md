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
cargo add lairport-share@0.1.0-alpha.2
npm install @lairport/plugin-share
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_share::init())
```

Then grant `share:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { share } from '@lairport/plugin-share';

await share({ title: 'Receipt 42', files: [receipt] });
```

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.share()` uses the browser's share sheet.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
