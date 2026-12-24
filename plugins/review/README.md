# Lairport Review

The store's review prompt for [Lairport](https://lairport.app) apps: Google Play's in-app review card on Android, and StoreKit's review prompt on iOS. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
review = true
```

Then use it from an Inertia page with `@lairport/core`, after a good moment such as a finished order, never from a button:

```js
import { native } from '@lairport/core';

await native.review.request();
```

The stores limit how often the prompt shows and never say whether it did, so the call resolves once the app has asked. Read the [Store Reviews](https://docs.lairport.app/reviews/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.8 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-review@0.2.0-alpha.1
npm install @lairport/plugin-review
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_review::init())
```

Then grant `lairport-review:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { request } from '@lairport/plugin-review';

await request();
```

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where `native.review.request()` does nothing on the web.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
