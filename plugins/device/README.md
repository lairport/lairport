# Lairport Device

The device for [Lairport](https://lairport.app) apps: an ID for this install, the phone's model, the battery's level and charging, the flashlight, and opening the app's page in Settings. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
device = true
```

Then use it from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

const id = await native.device.installId();
const { level, charging } = await native.device.battery();
await native.device.openSettings();
```

Read [The Device](https://docs.lairport.app/device/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.8 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-device@0.2.0-alpha.1
npm install @lairport/plugin-device
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_device::init())
```

Then grant `lairport-device:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { battery, installId, openSettings } from '@lairport/plugin-device';

const id = await installId();
const { level, charging } = await battery();
await openSettings();
```

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. To read the model or the battery on the desktop, use [`tauri-plugin-device-info`](https://crates.io/crates/tauri-plugin-device-info).

A Lairport app calls the plugin through `@lairport/core` instead, where the web gets its own version: `native.device.installId()` keeps an ID in the browser's storage.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
