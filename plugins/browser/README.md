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

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
