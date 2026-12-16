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

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
