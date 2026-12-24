# Store Reviews

## Introduction

Ratings help people find your app, and the best time to ask for one is right after your app has done something good for your user, such as finishing an order or reaching a goal. Both stores give apps their own review prompt for this: Google Play shows a review card over your app on Android, and StoreKit shows a rating prompt on iOS. Your user picks a star rating and may write a review without leaving your app. `native.review` lets your Inertia pages ask for it.

> **Caution**
>
> The review plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission:

```toml title="lairport.toml"
[plugins]
review = true
```

Of course, you may also run `lairport install review`, which adds the line and syncs the app for you.

## Asking for a Review

Once your user has had a good moment in your app, call `native.review.request`:

```js
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

router.post('/orders', form, {
    onSuccess: async () => {
        await native.review.request();
    },
});
```

The promise resolves once your app has asked. Neither store tells your app whether the prompt appeared or whether your user left a rating, so there is nothing to check afterwards: carry on with your page as usual.

## Choosing the Moment

Apple and Google both decide whether the prompt actually appears, and both limit how often it does. On iOS, a person sees it at most three times a year for your app. Google Play keeps a quota of its own that it doesn't publish, and skips the prompt once your app has asked recently. So when your page asks too often, most requests show nothing.

For that reason, ask after a good moment your app recognizes on its own, such as a third finished order, and never from a button. A "Rate this app" button would do nothing for anyone over the limit. If you would like a button anyway, link it to your app's page in the store with `native.opener.open`, which always works:

```js
const store = native.platform() === 'ios'
    ? 'https://apps.apple.com/app/id1234567890?action=write-review'
    : 'https://play.google.com/store/apps/details?id=com.acme.receipts';

await native.opener.open(store);
```

Both stores also forbid asking "Do you like the app?" before showing their prompt, or offering anything in return for a rating.

## Testing the Prompt

The prompt only appears where the store allows it, so you won't see it everywhere you run your app:

- On iOS, a development build, such as one in the simulator or from `lairport dev ios`, shows the prompt every time, though its Submit button does nothing. A TestFlight build never shows it.
- On Android, the review card appears only in an app installed from Google Play. Upload a build to an internal test track, or share it through internal app sharing, and install it from Play with an account that hasn't reviewed your app yet. A debug build, or an emulator without the Play Store, shows nothing, and the request still resolves.

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser and the desktop app, `native.review.request` resolves at once and shows nothing.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [Releasing to the Stores](/releasing-to-the-stores/) guide covers getting your app onto Google Play and the App Store, where your ratings will appear.
