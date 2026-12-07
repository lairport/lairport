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

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
