# Crash Reporting

## Introduction

Your app can fail in three places, and each one reports in its own way:

- **Your Inertia pages** run in the app's web view. An error tracker for browsers catches their errors.
- **Your Laravel server** logs its own errors, and can send them to the same tracker.
- **The native app** around your pages can crash as a whole. Google Play and Apple collect those crashes, and you need no code for it.

This guide uses [Sentry](https://sentry.io) for the first two. Another tracker works the same way: set it up in the same places, and add the same tags. Lairport itself sends no reports to anyone.

## Reporting Errors in Your Pages

To get started, create a Sentry project for your pages and install Sentry's React package:

```sh
npm install @sentry/react
```

Next, add the project's DSN to your `.env` file. Vite puts it into your pages when it builds them, so set it where you run `npm run build` too:

```ini title=".env"
VITE_SENTRY_DSN=https://examplePublicKey@o0.ingest.sentry.io/0
```

Your server sends the pages, so a page's release is your server's release. Share it from your Inertia middleware, next to the `native` prop. The `release_name!` macro comes from the `sentry` crate, which [Reporting Errors on Your Server](#reporting-errors-on-your-server) adds, and gives your crate's name and version, such as `acme@1.4.0`:

```rust title="src/http/middleware/handle_inertia_requests.rs"
Ok(props! {
    native => lairport::Native::from(request),
    release => sentry::release_name!(),
    // ...
})
```

Then start Sentry in your Inertia entry. The `native` prop says which app the page is in, so every error carries the platform and the app version:

```tsx title="resources/js/app.tsx"
import { createInertiaApp } from '@inertiajs/react';
import type { NativeProp } from '@lairport/core';
import * as Sentry from '@sentry/react';

void createInertiaApp({
    withApp(app, { page, ssr }) {
        if (!ssr) {
            const { native, release } = page.props as { native?: NativeProp; release?: string };

            Sentry.init({
                dsn: import.meta.env.VITE_SENTRY_DSN,
                release,
                initialScope: {
                    tags: {
                        'app.platform': native?.platform ?? 'web',
                        'app.version': native?.version ?? undefined,
                    },
                },
            });
        }

        return app;
    },
    // ...
});
```

If your `withApp` already wraps the app, such as in an error boundary, keep that and add only the `if` block above it. In Vue, use `@sentry/vue` and pass the `app` that `withApp` receives to `Sentry.init` as well.

In Sentry, you may now search for `app.platform:android` or `app.version:1.2.0`. An error in a browser has the platform `web` and no app version. An error before the first page has loaded isn't reported, because Sentry starts with that page.

### Reporting From an Error Boundary

React doesn't pass an error on once an error boundary catches it, so the boundary must report it. If you use the starter kits, or the boundary from [A Page Turns Blank After an Error](/troubleshooting/#a-page-turns-blank-after-an-error), report the error in `componentDidCatch`:

```tsx title="resources/js/components/error-boundary.tsx" nocheck
componentDidCatch(error: Error, info: ErrorInfo) {
    this.failedUrl = location.href;
    Sentry.captureReactException(error, info);
}
```

Import `ErrorInfo` from `react`, and `Sentry` as in the entry above.

## Reporting Errors on Your Server

Laravel Rust logs every server failure for you. To send them to Sentry too, create a second Sentry project for your server, and add the `sentry` crate:

```sh
cargo add sentry@0.49
```

Set `SENTRY_DSN` in your `.env` file to this project's DSN. Then write a middleware that notes which app a request came from. Values in Laravel's context also appear on every log line of the request, and go along with the jobs it queues:

```rust title="src/http/middleware/mod.rs"
use lairport::NativeRequest as _;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

#[middleware]
pub async fn tag_native_app(request: Request, next: Next) -> Response {
    if let Some(platform) = request.native_platform() {
        laravel::context::add("app_platform", platform);
    }
    if let Some(version) = request.native_app_version() {
        laravel::context::add("app_version", version);
    }

    next.run(request).await
}
```

Import it in `src/app.rs`, and add it to the `web` group before your other middleware. Start Sentry in the same file, and report each failure with the two values as tags:

```rust title="src/app.rs"
.with_services(|app| {
    app.singleton(|_| async {
        Ok(sentry::init(
            sentry::ClientOptions::new().maybe_release(sentry::release_name!()),
        ))
    });
})
.booted(|app| async move { app.resolve::<sentry::ClientInitGuard>().await.map(drop) })
.with_errors(|errors, _| {
    errors.report_all(|error| {
        let tag = |name| laravel::context::get::<String>(name);

        sentry::with_scope(
            |scope| {
                if let Some(platform) = tag("app_platform") {
                    scope.set_tag("app.platform", platform);
                }
                if let Some(version) = tag("app_version") {
                    scope.set_tag("app.version", version);
                }
            },
            || sentry::capture_message(&format!("{error:#}"), sentry::Level::Error),
        );
    });
})
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(tag_native_app);
        // ...
    });
})
```

Sentry reads `SENTRY_DSN` itself, and sends nothing while it isn't set. Only server failures are reported: a `404` or a failed validation is not.

Both projects now show the same release name and the same tags, so you can compare an error in a page with the errors on your server from the same app version.

## Finding Native Crashes

A crash of the app itself never reaches your pages or your server. The stores collect these crashes from people who agreed to share them, so expect fewer reports than crashes, and expect them later. An app that you installed yourself, without a store, isn't included.

### Google Play

Open your app in the Play Console, then **Monitor and improve > Android vitals > Crashes & ANRs**. An ANR is a moment when the app stopped responding.

To name the code that crashed, Google Play needs symbols. A bundle from `lairport build android --release` always holds the mapping file for Kotlin and Java code. To see whether it also holds a symbols file for the Rust code, list what is in your bundle:

```sh
unzip -l target/lairport/builds/production/1.2.0-42/app-universal-release.aab | grep '\.so'
```

A line that ends in `libnative_lib.so.sym` for each architecture means that you have nothing to do. Without those lines, Google Play may warn that you haven't uploaded debug symbols. The function names are then still in the app's own library, so you can make the file from the bundle:

```sh
unzip target/lairport/builds/production/1.2.0-42/app-universal-release.aab 'base/lib/*' -d symbols
cd symbols/base/lib && zip -r ../../../native-debug-symbols.zip .
```

In the Play Console, open **Test and release > Latest releases and bundles**, choose the same version, and upload `native-debug-symbols.zip` under **Assets** on the **Downloads** tab. These symbols name Rust functions, but not files or line numbers.

### Xcode

On your Mac, open **Window > Organizer** in Xcode, choose your app, and select **Crashes**. It shows crashes from TestFlight and from the App Store.

Xcode names functions with the dSYM files in the archive of your build, which is in `apps/native/gen/apple/build`. Lairport's iOS builds are alpha, and this step has no recorded check yet. If the Organizer shows addresses in place of names, first check that the archive has a `dSYMs` folder with files in it.

### Sentry's Tauri Plugin

The community plugin `tauri-plugin-sentry`, from the `sentry-tauri` repository, doesn't replace the stores' reports on a phone. We checked version 0.9.0 on December 24, 2026. It captures native crashes on macOS, Windows, and Linux only, and its documentation lists crashes of the web view as not supported on Android. Its automated tests run on desktop systems only, and with the setup from its README it didn't compile for Android. So Lairport has no `[plugins]` key for it.

## Declaring What You Collect

An error tracker collects data about the people who use your app, so say so in your store listings. For Apple, declare it in `lairport.toml` as well:

```toml title="lairport.toml"
[[ios.privacy.collected_data]]
type = "CrashData"
purposes = ["AppFunctionality"]
```

If you tell the tracker who the user is, also set `linked = true`. Google Play asks the same under Data safety. [App Store Readiness](/app-store-readiness/) covers both forms.

An error message can hold what your user typed. Keep passwords, tokens, and personal data out of your errors, as you would [keep them out of your log](/logging/#what-not-to-log).

## Next Steps

To write your own lines on the device while you look for a problem, read [Logging](/logging/). To give your users a way out of a broken page, read [A Page Turns Blank After an Error](/troubleshooting/#a-page-turns-blank-after-an-error) and [Showing an Error Page](/laravel-server/#showing-an-error-page). To ship the fix, read [Updating Installed Apps](/updating-installed-apps/).
