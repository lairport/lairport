# Updating Installed Apps

## Introduction

When you deploy your website, everyone gets the new version at once. An app is different: people keep the version they installed until their phone updates it, and some never do. Your server therefore answers several versions of your app at the same time, each with the plugins and tabs it was built with.

Thankfully, most of what you build lives on your server, so it reaches every installed app the moment you deploy. This guide shows you which changes do, how to release the ones that don't, and how to retire a version that is too old.

## What Reaches Installed Apps

Each kind of change reaches the people who already have your app at one of three times:

| What you change | When installed apps get it |
| --- | --- |
| Pages, handlers, CSS, and `@lairport/core` | When you deploy |
| `minimum_version` under `[app]`, and `app_store_id` under `[ios]` | When you deploy |
| `[[rules]]` | The next time the app starts after a deploy |
| `[[tabs]]`, `[header]`, `[[menu]]`, and `[splash]` | In a new build |
| `[plugins]` and `[permissions]` | In a new build |
| Swift, Kotlin, and your own commands in `apps/native` | In a new build |
| `url`, `next_url`, and `allowed_hosts` under `[server]` | In a new build |
| The offline page | In a new build |
| `crates/shared` | The server's copy when you deploy, and the app's copy in a new build |

An app that stays open also asks for your `[[rules]]` again when someone comes back to it after an hour or more. Apps made with Lairport 0.8 or earlier keep the rules they were built with.

To find out which kind of change you have made, run the `diff` command before you deploy. It compares your app with your last release, which is the newest `app-v*` tag, or with a commit you name:

```sh
lairport diff origin/main
```

When nothing needs a new build, the command says so:

```text
◆ Web only. Installed apps get these changes when you deploy.
```

Otherwise, it lists each change that needs a store release:

```text
▲ These changes need a store release:
  server.allowed_hosts changed. Installed apps keep the old hosts until people update.
```

The `lairport submit` command adds the `app-v*` tag for you when you provide the `--tag` option.

## Releasing the App First

A page that calls a new plugin fails in every app that was built without it. So when a feature needs both a page and a new build, release them in this order:

1. Release a build that has the new plugin, command, or host.
2. Wait until the stores offer it to everyone, staged rollouts included.
3. Deploy the page, with a check that gives older apps something else.
4. Remove the check once the older versions are gone.

The same order applies to `allowed_hosts`. If your site is about to use a new sign-in or payment host, release the build that lists the host before your site sends anyone there.

## Checking for a Feature

To check whether the installed app has a feature, call `native.supports` with a key from `[plugins]`. Here, an app without the `camera` plugin opens a file input instead, and so does a browser:

```tsx title="resources/js/pages/Receipts/Create.tsx"
import { native } from '@lairport/core';
import { router } from '@inertiajs/react';
import { useRef } from 'react';

export default function Create() {
    const input = useRef<HTMLInputElement>(null);

    const save = (photo?: File | null) => {
        if (photo) router.post('/receipts', { photo });
    };

    const addPhoto = async () => {
        if (native.supports('camera')) {
            save(await native.camera.takePhoto());
        } else {
            input.current?.click();
        }
    };

    return (
        <>
            <button onClick={addPhoto}>Add a Photo</button>
            <input ref={input} type="file" accept="image/*" hidden onChange={(event) => save(event.target.files?.[0])} />
        </>
    );
}
```

You may also pass the name of a method, such as `'gallery.save'`, or one of your own commands:

```js
native.supports('gallery.save');
native.supports('check_amount');
```

> **Caution**
>
> Those apps don't say which plugins they have, so `native.supports` returns `false` in every one of them, even for a plugin they do have. Use it for features you add from now on. Don't wrap a feature that people already use, or it disappears from the app on their phone.

### Handling Unsupported Features

If your page calls a feature the app lacks, most methods throw an `UnsupportedError`. Its `feature` property names what is missing. You may catch it to say something helpful:

```js
import { UnsupportedError, native } from '@lairport/core';

try {
    await native.files.download('/reports/42.pdf');
} catch (error) {
    if (!(error instanceof UnsupportedError)) throw error;

    setNotice('Update the app to download this report.');
}
```

Features that only add polish never throw it. Haptics, `native.setTheme`, and the screen lock do nothing in an app without them, and `native.toast` and `native.dialog.actionSheet` show in the page instead.

## Checking the App's Version

To check for a version of your app rather than a feature, call `native.app.atLeast` with a `version` from your `lairport.toml` file:

```js
if (native.app.atLeast('1.4.0')) {
    await native.camera.takePhoto();
}
```

This works in the apps you have already released, because every app made with Lairport 0.5 or later sends its version to your server and your pages. Use it when an app from before 0.14 may have the feature. It returns `false` in a browser.

On the server, `native_app_at_least` answers the same question about a request, so a handler may choose the page:

```rust title="src/http/handlers/receipts.rs"
use lairport::NativeRequest as _;

pub async fn create(request: Request) -> Page {
    if request.is_phone_app() && request.native_app_at_least("1.4.0") {
        return inertia::render("Receipts/Camera", ());
    }

    inertia::render("Receipts/Create", ())
}
```

## Asking People to Update

Your server has an update page at `/.well-known/lairport/update`, which links to your app in the store. The link to Google Play works by itself. For the App Store, add your app's Apple ID, which App Store Connect shows under App Information:

```toml title="lairport.toml"
[ios]
app_store_id = "123456789"
```

Once a new version is in every store, you may show a banner to everyone who has an older one:

```tsx title="resources/js/components/update-banner.tsx"
import { native } from '@lairport/core';
import { useEffect, useState } from 'react';

export function UpdateBanner() {
    const [outdated, setOutdated] = useState(false);

    useEffect(() => setOutdated(native.isNative() && !native.app.atLeast('1.4.0')), []);

    return outdated ? <a href="/.well-known/lairport/update">A new version is available. Update the app.</a> : null;
}
```

Use a plain `<a>` here, not Inertia's `<Link>`, because the update page isn't an Inertia page. The page is in English.

## Requiring a Minimum Version

Sometimes a page can no longer work in an old app at all. First, try to guard that one feature with `native.supports` or `native.app.atLeast`, so people keep the rest of your app. Turning away a whole version is the last resort.

When you need to, set the oldest version your server still serves:

```toml title="lairport.toml"
[app]
version = "1.4.0"
minimum_version = "1.2.0"
```

Then add the `lairport::minimum_version` middleware to the routes it protects:

```rust title="src/routes/web.rs"
route.middleware(lairport::minimum_version).group(|route| {
    route.get("/dashboard", dashboard::show);
    route.get("/receipts", receipts::index);
});

// Outside the group, so what an old app saved offline still arrives.
route.post("/sync/receipts", sync::store).middleware(lairport::idempotent);
```

After you deploy, an app older than `1.2.0` gets the update page in place of these routes. Browsers always pass, and so does every app while `minimum_version` is not set. Raise it only when every store offers that version to everyone.

[Lairport Preview](/running/#the-qr-code-and-the-preview-link) sends its own version, not your app's. A Preview built with Lairport 0.14 or later always passes, but an earlier one, such as 1.0.0, is refused when its version is below your minimum. To open your pages in it while you develop, turn the check off in a profile:

```toml title="lairport.toml"
[profiles.development]
app.minimum_version = "0.0.0"
```

Then choose that profile in your local `.env` file:

```ini title=".env"
LAIRPORT_PROFILE=development
```

> **Caution**
>
> Version 0.13 of `lairport-laravel` refuses a `lairport.toml` file with a key it doesn't know. Deploy 0.14 before you add `minimum_version`, `app_store_id`, or `next_url`.

### Routes to Leave Out

Some routes must keep answering old apps, so leave them outside the middleware:

- Routes that receive offline requests. An old app may still hold what someone saved without a connection. A request that is turned away waits in the app until they update.
- Scripts, styles, and images that a route serves, when your login page loads them.

The update page and the other routes under `/.well-known/` always pass, even if you add the middleware to every route.

### Desktop Apps

The update page can't link to your desktop app, because Lairport doesn't know where you offer it. It asks people to get the new version where they downloaded the app. If you have a download page of your own, send them there with a middleware:

```rust title="src/http/middleware/update_desktop_app.rs"
use lairport::{NativeRequest as _, Platform};
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::http::handlers::downloads;

#[middleware]
pub async fn update_desktop_app(request: Request, next: Next) -> Response {
    let on_desktop = request.native_platform().is_some_and(Platform::is_desktop);

    if on_desktop && !request.native_app_at_least("1.2.0") {
        return redirect!(downloads::show).into_response();
    }

    next.run(request).await
}
```

Add it before `lairport::minimum_version`, and keep the download page outside both.

## Keeping Old Paths Working

An installed app opens some paths by itself: each tab, each menu link, and `start_path`. Links in emails and notifications that you have already sent open others. Treat all of them as a promise. If you rename `/receipts` to `/expenses`, keep a route that renders the page at the old path:

```rust title="src/routes/web.rs"
route.get("/expenses", expenses::index);

// Version 1.3.0 and older have a tab that opens this path.
route.get("/receipts", expenses::index_for_old_apps);
```

Give the old route a handler of its own, because `redirect!` and `route` can't tell two routes with the same handler apart. It only calls the new one:

```rust title="src/http/handlers/expenses.rs"
pub async fn index_for_old_apps(user: Authenticated<User>) -> laravel::Result<Page> {
    index(user).await
}
```

A redirect isn't enough. The tab bar shows only on pages under a tab's path, so an old app that lands on `/expenses` hides its tab bar, and people can't get back to the other tabs.

Both `lairport diff` and `lairport doctor --release` warn you when a path that installed apps open is gone.

## Moving to a New Domain

The address of your site is part of each build, and only pages on that address may use the app's native features. If you redirect your site to a new domain without preparing the app, its plugins stop working. So move in this order:

First, point the new domain at your server too, without a redirect. Then release a build that knows both addresses. Add the new one as `next_url`, and to `deep_links.hosts` if your links open the app:

```toml title="lairport.toml"
[server]
url = "https://acme.com"
next_url = "https://acme.io"

[deep_links]
hosts = ["acme.com", "acme.io"]
```

Next, wait until your users have that build. Until then, keep serving your site on the old domain with no redirect, because older apps can't use their plugins on the new one.

Then move the site, by redirecting the old domain to the new one. Apps with the new build follow the redirect and keep their tabs and plugins. Your users need to log in again, because their session cookie belongs to the old domain.

Last, set `url` to the new address, remove `next_url`, and release another build. Keep the redirect for as long as people have a build that opens the old domain.

Adding the new domain to `allowed_hosts` doesn't replace `next_url`. Pages on an allowed host open inside the app, but they can't use its native features.

## Next Steps

Read [Releasing to the Stores](/releasing-to-the-stores/) to send a new build to Google Play and the App Store, and [Navigation and Native Chrome](/navigation/) for the tabs and rules in `lairport.toml`. The [configuration](/configuration/) reference describes `minimum_version`, `app_store_id`, and `next_url`, and [Sharing Rust Code](/shared-rust/) covers the code that your server and your app both compile.
