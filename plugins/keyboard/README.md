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

## Keeping Content Clear of the Keyboard

On both phones, the plugin sets the `--keyboard-inset` CSS variable on your page to how much of it the keyboard covers, so you may keep a footer or a send button above the keyboard:

```css
.composer {
    position: fixed;
    bottom: var(--keyboard-inset, 0px);
}
```

On iOS, the keyboard lies over the page. On Android, a Lairport app makes the page end above the keyboard, so the inset stays at `0px`. In another Tauri app, where the keyboard may lie over the page, it's what the keyboard covers there. The same CSS works in each.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-keyboard@0.2.0-alpha.1
npm install @lairport/plugin-keyboard
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_keyboard::init())
```

Then grant `lairport-keyboard:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { onChange, hide } from '@lairport/plugin-keyboard';

const listener = await onChange(({ open, height }) => console.log(open, height));
await hide();
```

The plugin runs on iOS and Android only. On the desktop, `hide()` and `accessoryBar()` reject with "The keyboard plugin runs on iOS and Android only.", and `onChange()` rejects too. Outside Tauri, such as in a browser, there's no app to call, so each call rejects. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.keyboard.onChange()` does nothing.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
