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

The plugin works in any Tauri 2 app, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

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

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
