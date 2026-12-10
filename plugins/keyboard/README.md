# Lairport Keyboard

The on-screen keyboard for [Lairport](https://lairport.app) apps: hear when it opens and closes, read its height, hide it, and hide the bar above it on iOS. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
keyboard = true
```

Then use it from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

native.keyboard.onChange(({ open, height }) => console.log(open, height));
await native.keyboard.hide();
```

Read the [Keyboard](https://docs.lairport.app/keyboard/) guide.

## In Any Tauri App

The plugin works in any Tauri 2 app, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-keyboard@0.1.0-alpha.3
npm install @lairport/plugin-keyboard
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_keyboard::init())
```

Then grant `keyboard:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { onChange, hide } from '@lairport/plugin-keyboard';

const listener = await onChange(({ open, height }) => console.log(open, height));
await hide();
```

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
