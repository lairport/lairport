# Lairport Device

The device for [Lairport](https://lairport.app) apps: an ID for this install, the phone's model, the battery's level and charging, the flashlight, and opening the app's page in Settings. In alpha.

You don't add this crate yourself. Enable it in your app's `lairport.toml`, and `lairport sync` adds it:

```toml
[plugins]
device = true
```

Then use it from an Inertia page with `@lairport/core`:

```js
import { native } from '@lairport/core';

const id = await native.device.installId();
const { level, charging } = await native.device.battery();
await native.device.openSettings();
```

Read [The Device](https://docs.lairport.app/device/) guide.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
