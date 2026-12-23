# Lairport Browser

An in-app browser for [Lairport](https://lairport.app) apps: a web page over the app, such as your terms or a help article, that the user closes to come straight back. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
browser = true
```

Then open a page from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

await native.browser.open('https://acme.com/terms');
```

Read the [In-App Browser](https://docs.lairport.app/in-app-browser/) guide.

## In Any Tauri App

The plugin works in any app on Tauri 2.13 or later, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-browser@0.2.0-alpha.1
npm install @lairport/plugin-browser
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_browser::init())
```

Then grant `lairport-browser:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { open } from '@lairport/plugin-browser';

await open('https://acme.com/terms');
```

Give the browser your app's colors with a second argument. `toolbarColor` is a hex color. `colorScheme` is `light`, `dark`, or `system`, which follows the phone:

```js
await open('https://acme.com/terms', { toolbarColor: '#0f172a', colorScheme: 'dark' });
```

`open` resolves once the page closes. To close it yourself, such as after a payment, call `close`:

```js
import { close } from '@lairport/plugin-browser';

const closed = await close();
```

It resolves `true` when it closed a page. On Android it always resolves `false`, since only your user can close a Custom Tab.

When the plugin refuses, `open` throws a `BrowserError` whose `code` says why:

| Code | Why |
| --- | --- |
| `busy` | A page, or another plugin's screen, is already open. |
| `closed` | The app's screen closed while the page was open. |
| `notAllowed` | The address isn't an `http` or `https` page, or `toolbarColor` or `colorScheme` has a value the browser can't use. |
| `unavailable` | The in-app browser can't open. |

The plugin runs on iOS and Android only. On the desktop it has no commands, and outside Tauri, such as in a browser, there's no app to call, so each call rejects there. If your frontend also runs elsewhere, check `isTauri()` from `@tauri-apps/api/core` and your platform first. A Lairport app calls it through `@lairport/core` instead, where the web gets its own version: `native.browser.open()` opens the page in a new tab.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
