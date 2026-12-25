# Push Notifications

## Introduction

Push notifications reach your users when the app isn't open. Your app registers its phone for push from JavaScript and sends the token to your server. Laravel then sends each notification through a `Push` notification channel, which uses Firebase Cloud Messaging on Android and the Apple Push Notification service, or APNs, on iOS.

On the phone, push uses [`tauri-plugin-notifications`](https://github.com/Choochmeque/tauri-plugin-notifications), a community crate that Choochmeque maintains. It isn't one of Tauri's official plugins, so Lairport pins it at version `=0.4.6`, and your app gets a newer version only with a new release of Lairport. The [status](/status/) page lists the stage of push on each platform.

## Installing Push Notifications

If you would like to add push notifications to an existing app, run the `install` command with the feature's name:

```sh
lairport install push-notifications
```

The command sets `push-notifications = true` under `[plugins]` and `notifications = true` under `[permissions]` in your `lairport.toml`, then runs `sync`. If you are setting up a new app, you may pass the same feature to `init` with `--with push-notifications` instead.

Both commands also write the server side of push, which is four files:

| File | Purpose |
| --- | --- |
| `database/migrations/<time>_create_devices_table.rs` | The table of your users' phones. |
| `src/models/device.rs` | The `Device` model. |
| `src/http/handlers/devices.rs` | The handler that saves a phone. |
| `src/listeners/forget_gone_device.rs` | The listener that deletes a phone that is gone. |

A file that your app already has stays as it is. Lairport never edits your own server files. Instead, it prints the lines that connect the new files to them, and [Storing Phones on Your Server](#storing-phones-on-your-server) shows those lines. If your app has no database feature, Lairport writes none of these files and tells you how to add one.

## Adding Firebase for Android

Android phones receive push through Firebase. In the Firebase console, open your project's Android app, download its `google-services.json` file, and save it as `resources/native/google-services.json`. The app builds without this file, but Android phones can't receive push notifications until it exists.

iOS doesn't use Firebase, so the APNs settings below are all it needs.

### The Notification Icon

Android shows only the shape of a notification's small icon, in one colour. `lairport sync` draws it for you from your app icon: whatever differs from the icon's background colour becomes the white shape. If your icon is a photo or a gradient, save your own white-on-transparent PNG as `resources/native/notification-icon.png` and run `lairport sync` again.

## Storing Phones on Your Server

This section shows the files that `lairport install push-notifications` writes, and the lines that you add yourself. The migration gives each phone one row, with a unique token:

```rust
// database/migrations/2026_12_04_160000_create_devices_table.rs
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("devices", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("token").unique();
            table.string("platform");
            table.timestamps();
        })
        .await
}
```

The model reads that table. Lairport gives `user_id` the type of your `User` model's `id`, which is `i64` in a new app:

```rust
// src/models/device.rs
use laravel::model::model;
use laravel::time::Timestamp;

/// A phone that registered for push notifications.
#[model]
pub struct Device {
    pub id: i64,
    pub user_id: i64,
    pub token: String,
    pub platform: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

The handler saves the phone for the user who is logged in:

```rust
// src/http/handlers/devices.rs
use laravel::auth::Authenticated;
use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Device, User};

/// The `{ token, platform }` that `native.push.registerWith('/devices')` posts.
#[laravel::input]
#[validate(authenticated)]
pub struct StoreDevice {
    #[validate(required, max_length(4096))]
    token: String,
    #[validate(required, one_of(["android", "ios"]))]
    platform: String,
}

/// Remembers the phone for this user. A token moves to whoever signed in on the phone last.
pub async fn store(user: Authenticated<User>, Valid(device): Valid<StoreDevice>) -> laravel::Result<NoContent> {
    Device::query().filter(Device::token.eq(&device.token)).delete().await?;
    create!(Device {
        user_id: user.id,
        token: &device.token,
        platform: &device.platform
    })
    .await?;

    Ok(NoContent)
}
```

The handler deletes any row with the same token before it adds the new one. A session can end without a logout, such as when it expires, so the row may still belong to the last person who used the phone. The next person to log in must take the token over, or the phone would keep showing someone else's notifications.

### Connecting the Files

Next, add the new modules to your own files:

```rust
// src/models/mod.rs
mod device;
pub use device::Device;

// src/http/handlers/mod.rs
pub mod devices;

// src/listeners/mod.rs
mod forget_gone_device;
```

Then add the route in `src/routes/web.rs`. It belongs with the routes that need a login:

```rust
use laravel::auth::Authenticate;

use crate::http::handlers::devices;

route.middleware(Authenticate).group(|route| {
    route.post("/devices", devices::store);
});
```

The route must not answer with a redirect. Your page couldn't tell it from the redirect to the login page, so it counts as a refusal. The handler above returns `NoContent`.

Finally, tell Laravel which phones a user has. Add the relation to your `User` model, and implement `Receives<Push>` to turn each row into a `push::Device`:

```rust
// src/models/user.rs
use lairport::push::{self, Push};
use laravel::model::HasMany;
use laravel::notification::Receives;

use crate::models::Device;

#[model]
#[derive(Authenticatable)]
pub struct User {
    // Your own fields...
    #[has_many]
    pub devices: HasMany<Device>,
}

impl Receives<Push> for User {
    fn route(&self) -> Option<Vec<push::Device>> {
        let devices = self.devices.iter().filter_map(|device| {
            let platform = device.platform.parse().ok()?;
            Some(push::Device::new(&device.token, platform))
        });
        Some(devices.collect())
    }
}
```

Your own model is `Device`, and the crate's type is `push::Device`. Run `laravel migrate` to create the table.

## Registering a Phone

Call `native.push.registerWith()` from your JavaScript after the user logs in, with the route that saves the phone:

```js
await native.push.registerWith('/devices');
```

It asks the user to allow notifications, unless they already have. Then it posts `{ token, platform }` to your route, with the user's session and CSRF token, and resolves the same object. It resolves `null` if the user says no, or if the page isn't running in the phone app.

Call it on every launch, not once. Tokens change when the app is reinstalled or the phone is restored, so your server needs the latest one each time.

The call rejects when the phone could not be registered, so catch the error and try again on the next page. If Apple or Google gives no token within 15 seconds, the error is a `PushError` whose `code` is `timeout`. If your server refuses the token or answers with a redirect, it is a `NativeError` whose `code` is `refused`:

```js
try {
    await native.push.registerWith('/devices');
} catch (error) {
    // The next page tries again.
    console.error(error);
}
```

A tapped notification opens a page when its data includes a `url`, such as `/orders/42`. Only addresses on your app's own origin open, so a notification can't send the user to another website.

### Sending the Token Yourself

If you would like to send the token another way, such as with more fields, you may call `native.push.register()`. It resolves the same `{ token, platform }` object and sends nothing. Your request then needs the CSRF header, and you need to check the answer:

```js
const device = await native.push.register();

if (device) {
    const csrf = document.cookie.match(/(?:^|; )XSRF-TOKEN=([^;]*)/)?.[1] ?? '';
    const response = await fetch('/devices', {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json',
            Accept: 'application/json',
            'X-XSRF-TOKEN': decodeURIComponent(csrf),
        },
        body: JSON.stringify({ ...device, language: navigator.language }),
        // A redirect to the login page isn't a success.
        redirect: 'error',
    });

    if (!response.ok) {
        throw new Error(`The server answered POST /devices with ${response.status}.`);
    }
}
```

### Logging Out

When a user logs out, the phone should stop receiving their notifications. Call `native.push.unregister()` on the phone, and send its token with the logout form so your server can delete it too. This layout registers the phone and keeps its token for the form:

```tsx
import { Form } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect, useState, type ReactNode } from 'react';

export default function AppLayout({ children }: { children: ReactNode }) {
    const [token, setToken] = useState<string | null>(null);

    useEffect(() => {
        native.push
            .registerWith('/devices')
            .then((device) => setToken(device?.token ?? null))
            .catch(console.error);
    }, []);

    return (
        <>
            {children}
            <Form action="/logout" method="post" onStart={() => void native.push.unregister().catch(console.error)}>
                {token && <input type="hidden" name="device" value={token} />}
                <button>Log out</button>
            </Form>
        </>
    );
}
```

Use `onStart` here, because Inertia's `<Form>` never calls an `onSubmit` of your own.

On the server, delete the phone before you log the user out:

```rust
use laravel::auth::{Auth, Authenticated};
use laravel::prelude::*;

use crate::models::{Device, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Logout {
    /// The phone's push token, so it stops receiving this user's push.
    #[validate(max_length(4096))]
    device: Option<String>,
}

pub async fn logout(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(form): Valid<Logout>,
) -> laravel::Result<Redirect> {
    if let Some(token) = &form.device {
        Device::query()
            .filter(Device::token.eq(token))
            .filter(Device::user_id.eq(user.id))
            .delete()
            .await?;
    }
    auth.logout().await?;

    Ok(Redirect::to("/"))
}
```

## Sending Notifications from Laravel

Give a notification a `#[via(Push)]` method that returns a `PushMessage`. Its `url` is the page the phone opens when the user taps the notification:

```rust
use lairport::push::{Push, PushMessage};
use laravel::notification;

use crate::models::User;

pub struct ReceiptApproved {
    pub id: i64,
    pub merchant: String,
}

#[notification]
impl ReceiptApproved {
    #[via(Push)]
    fn push(&self, _user: &User) -> PushMessage {
        PushMessage::new("Receipt approved")
            .body(format!("{} was approved.", self.merchant))
            .url(format!("/receipts/{}", self.id))
    }
}
```

Then load the user's phones and send the notification from the queue. Without the `load`, reading `user.devices` panics:

```rust
use laravel::notification;

user.load(User::devices).await?;

notification::to(&user)
    .queue(ReceiptApproved { id: receipt.id, merchant: receipt.merchant })
    .await?;
```

Your queue worker, `laravel queue:work`, sends it. If one phone's push fails, the others are still sent, and the queue tries again when another try can help. The next try skips the phones that already got the push. Your default cache store remembers them for an hour, so if you run several workers, set `CACHE_STORE` to a store they share, such as `database` or `redis`.

If only Firebase or only Apple is set up, the phones of the other platform are skipped, and Laravel reports the missing `.env` key.

### Setting the Badge

If you would like to show a number on the app's icon, such as unread messages, you may call the `badge` method. A badge of `0` clears it:

```rust
PushMessage::new("New message").badge(3)
```

On Android, only launchers that show a count display it.

### Adding Data

The `data` method adds a key and a value that your app can read, such as in `native.push.onTap()`:

```rust
PushMessage::new("Receipt approved").data("receipt", self.id.to_string())
```

Apple and Firebase keep some keys for themselves: `aps`, `from`, `message_type`, and any key that starts with `google.` or `gcm.`. A notification with one of them fails before it is sent, and the error names the key. So does a notification that is larger than 4096 bytes, the most a phone accepts.

### Delivery Options

A phone that is off gets its notifications later. If a notification is only useful for a while, you may set how long Apple and Firebase keep it with `ttl`. `Duration::ZERO` tries once, and Firebase accepts at most 28 days:

```rust
use std::time::Duration;

PushMessage::new("Your driver is here").ttl(Duration::from_secs(600))
```

If a new notification should replace an earlier one, give both the same `collapse` key, of at most 64 bytes. A phone that was off gets only the last one, and an iPhone also replaces the one it already shows:

```rust
PushMessage::new("2 - 1").collapse("score-42")
```

To play a sound of your own, pass the name of a sound file that is part of the app to `sound`. Give the iOS file's name with its extension, such as `.sound("goal.wav")`. Android 7 plays the file with that name in `res/raw`, whatever its extension. From Android 8 on, the notification's channel picks the sound instead.

Android users can turn each channel on or off in their settings. If you would like to use a channel of your own, pass its ID to `channel`:

```rust
PushMessage::new("Receipt approved").channel("receipts")
```

The channel must exist in the app before the notification arrives, so create it when your page loads. Creating it again is harmless. iPhones have no channels and ignore the ID, and Android 7 has none either:

```js
if (native.platform() === 'android') {
    await native
        .invoke('plugin:notifications|create_channel', {
            channel: { id: 'receipts', name: 'Receipts', vibration: true },
        })
        .catch(console.error);
}
```

For any other setting, `apns` merges a JSON object over what Apple gets, and `fcm` merges one over Firebase's `message`:

```rust
use serde_json::json;

PushMessage::new("Your table is ready")
    .apns(json!({ "aps": { "interruption-level": "time-sensitive" } }))
    .fcm(json!({ "android": { "priority": "high" } }))
```

Silent push isn't supported. Every notification needs a title, and nothing in the app runs for a push that shows nothing.

### Forgetting Uninstalled Phones

When Firebase or Apple says a phone is gone, because the app was uninstalled or its token was replaced, Laravel skips it and dispatches a `DeviceGone` event. The listener that Lairport writes deletes the phone, so you stop sending to it:

```rust
// src/listeners/forget_gone_device.rs
use lairport::push::DeviceGone;
use laravel::event::{Event, listener};

use crate::models::Device;

/// Firebase or Apple said this phone's token no longer works, so it gets no more push.
#[listener]
pub async fn forget_gone_device(event: Event<DeviceGone>) -> laravel::Result<()> {
    Device::query()
        .filter(Device::token.eq(&event.device.token))
        .delete()
        .await?;
    Ok(())
}
```

A wrong `APNS_PRODUCTION` doesn't make your server forget an iPhone. Apple must say that the phone is gone, or refuse its token in both of its [push environments](#choosing-the-apns-environment).

## Configuring Credentials

Set the credentials in your `.env` file. `FIREBASE_CREDENTIALS` and `APNS_KEY` each take either a path, relative to your application, or the file's contents:

| Key | Purpose |
| --- | --- |
| `FIREBASE_CREDENTIALS` | The Firebase service account's JSON key, for Android. |
| `APNS_KEY` | The `.p8` key from Apple, for iOS. |
| `APNS_KEY_ID` | The ID of the `.p8` key. |
| `APNS_TEAM_ID` | Your Apple team ID. Defaults to `ios.team_id` in `lairport.toml`. |
| `APNS_TOPIC` | The bundle ID to send to. Defaults to `app.id` in `lairport.toml`. |
| `APNS_PRODUCTION` | The Apple environment to try first: `true` for App Store and TestFlight builds, `false` for development builds. Defaults to `false`. |

### Choosing the APNs Environment

Apple has two push environments, and an iPhone's token works in only one of them. App Store and TestFlight builds use production, and development builds use the other. Set `APNS_PRODUCTION=true` on your production server.

If Apple refuses a token in the environment you picked, Laravel tries the other one once. When the push arrives there, it counts as sent, and your log gets this warning, once per process:

```text
an iPhone's token belongs to Apple's other push environment. Set `APNS_PRODUCTION=true` for App Store and TestFlight builds, or remove it for development builds.
```

So one server may send to both kinds of builds, at the cost of a second request for each phone of the other kind. For this, your `.p8` key must work in both environments, which you choose when you create the key in your Apple developer account. If the key doesn't work in the environment that `APNS_PRODUCTION` picks, the send fails with an error that names both settings, and the phone is kept.

### Testing Without Sending

If you would like to test your notifications without sending them, fake the HTTP client with `laravel::http::client::fake()`, as the package's own tests do.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide to see the other features you can add to `lairport.toml`. The [JavaScript Adapter](/js-adapter/) guide describes `native.push` alongside the device APIs, and the [configuration](/configuration/#plugins) reference lists every plugin key.
