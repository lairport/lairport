# Example App

## Introduction

Receipts is a small app for keeping a photo of each receipt. It's the reference app for Lairport, and it shows how the guides in this documentation work together. It began as an ordinary Laravel Rust project, and `lairport init` added the native app, so the same pages serve the web version and the iOS and Android apps.

You may open the web version at [receipts.meirdick.com](https://receipts.meirdick.com). Its code isn't public yet, so this page shows the parts worth copying into your own app.

## What It Shows

Each feature in Receipts is a short piece of code. The table names the file it lives in, which is where it would go in your app too, and the guide that explains it:

| Feature | Where it lives | Guide |
| --- | --- | --- |
| Registration, login, and a session that survives relaunches | `src/http/handlers/auth.rs`, with Laravel Rust's session guard | [Authentication and Security](/auth-and-security/#sessions-and-cookies) |
| Deleting an account with everything in it, which both stores require | `src/http/handlers/settings.rs` and `resources/js/pages/Settings.tsx` | [App Store Readiness](/app-store-readiness/#deleting-accounts) |
| A photo from the camera | `<input type="file" capture>` in `resources/js/pages/Receipts/Create.tsx`, and `camera` under `[permissions]` in `lairport.toml` | [Native Plugins](/native-plugins/#using-the-camera) |
| One amount rule for the server and the app | `crates/shared/src/lib.rs` | [Shared Rust](/shared-rust/) |
| Face ID or a fingerprint before deleting | `native.biometrics` in `resources/js/pages/Receipts/Show.tsx` | [JavaScript Adapter](/js-adapter/) |
| A push notification when a receipt is saved | `src/notifications.rs`, sent by your server from `src/http/handlers/receipts.rs` | [Push Notifications](/push-notifications/#sending-notifications-from-laravel) |
| A haptic when a receipt is saved | `native.haptics` in `resources/js/pages/Receipts/Create.tsx` | [JavaScript Adapter](/js-adapter/) |
| A native tab bar, and a form that opens in a sheet | `[[tabs]]` and `[[rules]]` in `lairport.toml` | [Navigation](/navigation/) |

In a browser, the same pages work without the native parts. Deleting asks with `confirm()`, and the amount is checked when you submit the form.

## Checking an Amount in Two Places

The server and the app read an amount with the same function, `parse_amount` in `crates/shared`. When you save a receipt, the server's handler rejects an amount the function can't read:

```rust title="src/http/handlers/receipts.rs"
let Some(amount_cents) = shared::parse_amount(&form.amount) else {
    invalid!(amount => "Enter an amount such as 12.50.");
};
```

The app calls the same function from a command of its own, which returns the amount as the server will store it:

```rust title="apps/native/src/lib.rs"
#[tauri::command]
fn check_amount(amount: &str) -> Option<String> {
    shared::parse_amount(amount).map(shared::format_amount)
}
```

The page runs that command as you type. In a browser it skips the check, and the server still validates the form:

```ts title="resources/js/pages/Receipts/Create.tsx"
async function formatted(amount: string) {
    return native.isNative() ? await native.invoke<string | null>('check_amount', { amount }) : null;
}
```

## Confirming Before Deleting

Receipts asks for Face ID, a fingerprint, or the phone's passcode before it deletes a receipt. Where none of them is set up, and in a browser, it asks with `confirm()` instead:

```ts title="resources/js/pages/Receipts/Show.tsx"
async function destroy(receipt: { id: number; merchant: string }) {
    const question = `Delete the receipt from ${receipt.merchant}`;
    const confirmed = (await native.biometrics.available())
        ? await native.biometrics.authenticate(question, { allowDeviceCredential: true })
        : confirm(`${question}?`);

    if (confirmed) {
        void native.haptics.impact('light');
        router.delete(`/receipts/${receipt.id}`);
    }
}
```

## Building Your Own

To start an app like Receipts, create a Laravel Rust project, then add Lairport with the features it uses:

```sh
laravel new receipts --rust
cd receipts
lairport init --with tabs,biometric,haptics
```

The `init` command writes a reason for Face ID under `[permissions]` in your `lairport.toml` file. Of course, you should replace it with your own words, because iOS shows it to your users. Push notifications also need a Firebase project, so add them later with [Push Notifications](/push-notifications/).

Then follow [Quick Start](/quick-start/) to set up the database and open the app on your phone.

## Next Steps

- [Shared Rust](/shared-rust/) explains how `crates/shared` compiles into both the server and the app.
- [Authentication and Security](/auth-and-security/) covers sign-in and which links stay inside the app.
- [Native Plugins](/native-plugins/) lists every plugin you can add.
