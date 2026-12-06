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
