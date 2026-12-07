# Lairport Camera

Photos and videos for [Lairport](https://lairport.app) apps: the phone's camera, and its photo library through the system picker. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
camera = true

[permissions]
camera = "Take photos of your receipts."
```

Then take a photo from an Inertia page with `@lairport/core`, and upload it with your form:

```js
import { native } from '@lairport/core';

form.setData('photo', await native.camera.takePhoto({ maxSize: 2000 }));
```

Read the [Camera and Photos](https://docs.lairport.app/camera/) guide.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
