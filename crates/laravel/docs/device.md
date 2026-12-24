# The Device

## Introduction

Sometimes your pages need to know a little about the phone they run on. A support form may send the phone's model with each ticket, a sync screen may wait until the battery is charging, and a scanner may want the flashlight. When your user turns down a permission, your page should send them to the one place they can turn it back on: your app's page in the phone's Settings. `native.device` gives your Inertia pages each of these.

> **Caution**
>
> The device plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission:

```toml title="lairport.toml"
[plugins]
device = true
```

Of course, you may also run `lairport install device`, which adds the line and syncs the app for you.

## Identifying the Install

`native.device.installId` resolves a random ID that the app makes the first time you ask and keeps from then on, so each launch gets the same one:

```js
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

const id = await native.device.installId();

router.post('/devices', { id, platform: native.platform() });
```

The ID names one install of your app, not a person or a phone. Reinstalling the app gives it a new ID, and so does moving to a new phone through a backup, because the app keeps it out of backups. That makes it a good key for a phone's push token, or for a list of signed-in devices on your settings page.

## Reading the Model

`native.device.model` resolves the phone's `manufacturer`, its `model`, and whether it is a `simulator`. In a browser and the desktop app, it resolves `null`:

```js
const device = await native.device.model();

if (device) {
    // "Google Pixel 8" on Android, "Apple iPhone16,1" on iOS.
    form.setData('device', `${device.manufacturer} ${device.model}`);
}
```

On Android, `model` is the name the maker gives the phone, such as `'Pixel 8'`. On iOS, it is Apple's model identifier, such as `'iPhone16,1'` for an iPhone 15 Pro, because iOS gives apps no friendlier name. The iOS simulator reports the identifier of the phone it simulates.

## Checking the Battery

`native.device.battery` resolves how full the battery is, as a `level` from `0` to `1`, and whether it is `charging`. It resolves `null` where there is no way to tell, as in a browser that doesn't report the battery:

```js
const battery = await native.device.battery();

if (battery && battery.level !== null && battery.level < 0.2 && !battery.charging) {
    setNotice('Your battery is low, so photos will sync once you plug in.');
}
```

The `level` is `null` when the phone can't say, as in the iOS simulator. A full battery that is still plugged in counts as `charging`.

## Using the Flashlight

To turn the flashlight on, pass `true` to `native.device.flashlight`, and pass `false` to turn it off again. It resolves whether the phone has a flashlight, so you may hide your button on phones without one:

```js
const lit = await native.device.flashlight(true);

if (!lit) {
    setTorchButtonVisible(false);
}
```

The flashlight needs no camera permission. The flashlight stays on until your page turns it off, so turn it off when your user leaves the page.

## Supporting Older Apps

If you add this plugin to an app people already have, they get your new page before they get the new build. Check for the plugin first, so an older app doesn't show a button that can't work:

```js
if (native.supports('device')) {
    setTorchButtonVisible(true);
}
```

The [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) guide explains when to use this check.

## Opening Your App's Settings

Once your user turns down a permission, such as the camera, iOS won't ask them again, and Android stops after they say no twice. Thankfully, `native.device.openSettings` opens your app's own page in the phone's Settings, where they can turn it back on. The camera throws a `CameraError` with the code `permissionDenied` when your user doesn't allow it, and resolves `null` when they only cancel, so you ask just the right people:

```js
import { CameraError, native } from '@lairport/core';

try {
    const photo = await native.camera.takePhoto();

    if (photo) form.setData('photo', photo);
} catch (error) {
    if (!(error instanceof CameraError) || error.code !== 'permissionDenied') {
        throw error;
    }

    if (await native.dialog.confirm('Allow the camera in Settings to take a photo.', { okLabel: 'Open Settings' })) {
        await native.device.openSettings();
    }
}
```

In an app built before Lairport 0.14, the camera resolves `null` in both cases. [Handling Errors](/camera/#handling-errors) lists the camera's other codes.

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `installId` keeps its ID in the browser's storage, `battery` uses the browser's battery information where it has some and resolves `null` where it doesn't, `model` resolves `null`, `flashlight` resolves `false`, and `openSettings` does nothing.

The plugin also works in a Tauri app that doesn't use Lairport. [Its README](https://crates.io/crates/lairport-device) shows how to add it.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
