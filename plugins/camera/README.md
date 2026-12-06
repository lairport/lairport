# Lairport Camera

Photos and videos for [Lairport](https://lairport.app) apps: the phone's camera, and its photo library through the system picker. In alpha.

You don't add this crate yourself. Enable it in your app's `mobile.toml`, and `lairport sync` adds it:

```toml
[plugins]
camera = true

[permissions]
camera = "Take photos of your receipts."
```

Then take a photo from an Inertia page with `@lairport/core`, and upload it with your form:

```js
import { mobile } from '@lairport/core';

form.setData('photo', await mobile.camera.takePhoto({ maxSize: 2000 }));
```

Read the [Camera and Photos](https://docs.lairport.app/camera/) guide.
