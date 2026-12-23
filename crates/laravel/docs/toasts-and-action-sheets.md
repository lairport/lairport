# Toasts and Action Sheets

## Introduction

Some feedback shouldn't stop your user: "Receipt saved" can show for a moment and go. And some choices fit best in a list that slides up from the bottom of the screen, such as Share, Duplicate, or Delete. `native.toast` and `native.dialog.actionSheet` show the phone's own versions of both: a Snackbar and a bottom sheet on Android, and a banner and the system action sheet on iOS.

Every app has them, so there's nothing to enable. In the desktop app and in a browser, your page shows its own toast and a small dialog instead, so the same code works everywhere.

> **Caution**
>
> Toasts and action sheets are in alpha. Their options may change before they are stable, so try them in a test app first.

## Showing a Toast

To show a short message, pass it to `native.toast`. On Android it appears at the bottom of the screen, above the tab bar, and on iOS as a banner at the top. Both go away by themselves after about two seconds:

```ts
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';

router.post('/receipts', form, {
    onSuccess: () => native.toast('Receipt saved'),
});
```

If you would like the message to stay a little longer, about three and a half seconds, you may pass the `duration` option:

```ts
await native.toast('Uploaded 12 photos', { duration: 'long' });
```

## Offering Actions

To offer a list of actions, call `native.dialog.actionSheet` with a `title`, an optional `message`, and the `actions` to choose from. It resolves the label of the action your user chose, or `null` when they cancel:

```ts
const choice = await native.dialog.actionSheet({
    title: 'Receipt',
    message: 'Lunch, $12.40',
    actions: ['Share', 'Duplicate', { label: 'Delete', destructive: true }],
});

if (choice === 'Delete') {
    router.delete(`/receipts/${receipt.id}`);
}
```

An action with `destructive: true` shows in red, for actions such as Delete. On iOS, the sheet ends with a Cancel button, which you may rename with the `cancelLabel` option. On Android, your user cancels by tapping outside the sheet, swiping it down, or pressing Back.

## Next Steps

- Ask a yes or no question with `native.dialog.confirm`, from the [JavaScript API](/js-adapter/#available-methods).
- Handle Back yourself with [the app lifecycle and Back](/app-lifecycle/).
