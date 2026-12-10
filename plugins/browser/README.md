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

The plugin works in any Tauri 2 app, without Lairport. Add the crate to your app and the JavaScript package to its frontend:

```sh
cargo add lairport-browser@0.1.0-alpha.2
npm install @lairport/plugin-browser
```

Register the plugin with your app's builder:

```rust
tauri::Builder::default().plugin(lairport_browser::init())
```

Then grant `browser:default` in your capability, such as `src-tauri/capabilities/default.json`. Now call it from your frontend:

```js
import { open } from '@lairport/plugin-browser';

await open('https://acme.com/terms');
```

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
