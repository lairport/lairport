# Laravel Server Integration

## Introduction

The `lairport-laravel` crate, which your code imports as `lairport`, is the server side of your mobile app. The `init` command adds it, so you don't write any of this yourself. It registers the `lairport:*` commands, serves the files that the app and the phone's operating system fetch from your server, and gives your pages a way to tell the app from a browser. It also has middleware that keeps a route to the app, asks people to update an old app, and runs a retried request once.

This guide describes the crate as it is in the latest release.

## Registering the Provider

The crate works through a service provider. The `init` command registers it in `src/app.rs`, and you can see the line it adds there:

```rust
use lairport::NativeServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(NativeServiceProvider);
    })
```

### When `lairport.toml` Has a Problem

The provider reads `lairport.toml` when your server starts, so deploy the file with your server, as [Deploying Your Server](/one-repository/#deploying-your-server) shows. In production, a problem in the file never takes your website down:

- **A key your server doesn't know**, such as one from a newer version of Lairport, is left out, with a warning in the log. So is a value it can't use, such as an unknown tab icon. The rest of the file works as usual.
- **A file it can't read or use** is logged as an error in production. Your website runs, but the server doesn't serve the app's links and rules, and `minimum_version` is off. In every other environment the application stops at boot, and the error lists each problem with its line, so you find it before you deploy.
- **No file at all** means there is no app yet. The provider still registers the commands, but it serves no routes. In production, the log has a warning that names the folder the server looked in.

To check the file yourself, run `lairport config check`.

### Choosing a Profile

Without any setting, your server reads `lairport.toml` as it is, which describes your production app. A staging server answers for another app, so name its `[profiles]` table in the server's `.env` file:

```ini title=".env"
LAIRPORT_PROFILE=staging
```

A name without a table counts as a file the server can't use, except `production` and `development`, which then mean the file as it is. [Setting Up the Staging Server](/building/#setting-up-the-staging-server) shows what the profile needs.

## Running the Lairport Commands

The provider registers these commands. Each one runs the `lairport` command of the same name in your application's folder, and passes along the arguments you give it. So `lairport:dev android` does what `lairport dev android` does.

| Command | What it does |
| --- | --- |
| `lairport:init` | Adds the iOS, Android, and desktop apps to your application. |
| `lairport:install` | Adds optional features to the app, such as tabs or a plugin. |
| `lairport:doctor` | Checks your computer and `lairport.toml` for building the app. |
| `lairport:dev` | Runs your application with the app on a phone, simulator, emulator, or the desktop. |
| `lairport:sync` | Writes the native files in `apps/native` again from `lairport.toml`. |
| `lairport:config` | Checks `lairport.toml`, and prints its schema or the generated config. |
| `lairport:build` | Builds the app for a simulator, a device, the desktop, or the stores. |
| `lairport:credentials` | Creates and checks the keys the app stores need. |
| `lairport:submit` | Uploads the newest store build to App Store Connect or Google Play. |
| `lairport:upgrade` | Moves an app from an earlier release to this version of Lairport. |
| `lairport:login` | Signs in to your Lairport account on this computer. |
| `lairport:logout` | Signs out of your Lairport account on this computer. |

The CLI has more commands, such as `lairport diff`, which you run with `lairport` itself. If the CLI isn't installed, the command says so and tells you to install it with `cargo install lairport --locked`. The [CLI reference](/cli-reference/) lists every command and its options.

## Serving the App's Files

The provider serves these routes for the app and the phone's operating system. You don't add them yourself. Each one is served only when the settings it needs are present:

| Route | Served when |
| --- | --- |
| `/.well-known/lairport/path-configuration.json` | `lairport.toml` is valid. The app reads your `[[rules]]` from it each time it starts, as the [navigation](/navigation/#where-the-navigation-comes-from) guide explains. It answers for the app version in the request's user agent, so a rule with a newer `minimum_version` is left out. The response has the headers `Vary: User-Agent`, `Cache-Control: private, no-cache`, and `Access-Control-Allow-Origin: *`, so don't let a CDN cache it. |
| `/.well-known/lairport/update` | `lairport.toml` is valid. This page asks the user to update the app, with a link to its store. The `lairport::minimum_version` middleware sends old apps there, and your own pages may link to it. |
| `/.well-known/assetlinks.json` | `deep_links.hosts` and `deep_links.android_fingerprints` are both set. Android checks it before opening your links in the app, and before your pages sign in with your site's passkeys. |
| `/.well-known/apple-app-site-association` | `deep_links.hosts` and `ios.team_id` are both set. iOS checks it before opening your links in the app. |
| `/lairport/oauth` | `oauth = true` is set under `[plugins]`. An OAuth provider sends people back to this address after they sign in, when you use an `https` redirect. The app takes the address itself. If a browser opens it instead, the page has a link that opens your app. See [OAuth Sign-In](/native-plugins/#oauth-sign-in). |

The [configuration reference](/configuration/) describes the `deep_links` keys.

## Telling the App from a Browser

Every request from the app says so in its user agent, and the crate reads that marker for you. The `Native` type holds what the marker says, and you share it with your pages as the `native` prop, as `lairport init` does in your Inertia middleware:

```rust
props! {
    native => lairport::Native::from(request),
}
```

The prop has these fields:

| Field | What it holds |
| --- | --- |
| `is_app` | Whether the request came from the app, on a phone or a desktop. |
| `platform` | `ios`, `android`, `macos`, `windows`, or `linux`. It is `null` for a browser. |
| `version` | The app's `app.version`, such as `1.2.0`. |
| `chrome` | Which parts of the current page's navigation the app draws: `header`, `tabs`, and `actions`, the buttons a page puts in the header. It is `null` for a browser. The [navigation](/navigation/#reading-the-chrome-in-your-pages) guide describes it in full. |
| `lairport_version` | The Lairport version that made the app, such as `0.14.0`. It is `null` for an app built before 0.14. |

The desktop app is an app too. It sends a marker such as `Lairport/1.2.0 (macos; none; lairport/0.14.0)`, with `windows` or `linux` on those systems. So `is_app` is `true` there, while every field of `chrome` is `false`, because the desktop app draws no header or tab bar. Use `chrome` to decide whether your layout draws a header, and the platform for what only a phone can do.

To branch on a request in your handlers, use the `NativeRequest` trait. This handler opens a camera page on a phone, and an ordinary form in a browser and in the desktop app:

```rust title="src/http/handlers/receipts.rs"
use lairport::NativeRequest as _;

pub async fn create(request: Request) -> Page {
    if request.is_phone_app() {
        return inertia::render("Receipts/Camera", ());
    }

    inertia::render("Receipts/Create", ())
}
```

The trait adds these methods to the request:

| Method | What it returns |
| --- | --- |
| `is_native_app()` | `true` for the app on a phone or a desktop. |
| `is_phone_app()` | `true` for the app on iOS or Android only. |
| `native_platform()` | The app's `Platform`, or `None` for a browser. Its `is_desktop()` method is `true` for macOS, Windows, and Linux. |
| `native_app_version()` | The app's version as a string, or `None` for a browser. |
| `native_app_at_least("1.4.0")` | `true` when the installed app is that version or newer. `false` for a browser. |

Use these methods rather than reading the user agent yourself. An app that people installed months ago may lack what your newest page needs, and [Updating Installed Apps](/updating-installed-apps/#checking-for-a-feature) shows how to check for it.

## Limiting a Route to the App

The `lairport::phone` middleware serves a route only to the app on iOS and Android. A browser and the desktop app get a `404`, as if the route did not exist. Use it for a page that only makes sense on a phone, such as one that scans with the camera:

```rust title="src/routes/web.rs"
use laravel::auth::Authenticate;

route.get("/scan", receipts::scan).middleware(Authenticate).middleware(lairport::phone);
```

If the page works in the desktop app too, use `lairport::native` instead. It turns away only browsers.

Both read the user agent, which anyone can send from any program. They shape your interface and are not authorization. So keep `Authenticate` beside them, as above, and check your policies in the handler as you do for any other page.

## Turning Away Old Versions

The `lairport::minimum_version` middleware asks people to update when their app is older than `app.minimum_version` in `lairport.toml`. Browsers always pass, and so does every app while the key isn't set. [Requiring a Minimum Version](/updating-installed-apps/#requiring-a-minimum-version) shows when to use it, and which routes to leave out.

## Running Retried Requests Once

The app can resend a request after the connection drops, so a request can reach your server twice. The `lairport::idempotent` middleware runs a request once, by its `Idempotency-Key` header. Add it to the `web` group in `src/app.rs`:

```rust
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(lairport::idempotent);
    });
})
```

The middleware acts only on `POST`, `PUT`, `PATCH`, and `DELETE` requests that send the header. Other requests run as usual. The key must be 16 to 255 letters, digits, dashes, or underscores, and any other key gets a `400`. A request body larger than 16 MiB gets a `413`.

The first successful (`2xx`) response is saved in your default cache store for 24 hours, or for 7 days when the request came from `native.offline`. The saved response keeps its status and headers, except `Set-Cookie`, and keeps its body when the body is at most 1 MiB and valid UTF-8. A retry with the same key, method, path, and query string gets the saved response back, with an `Idempotent-Replayed: true` header, and your handler does not run again. Error responses are not saved, so a retry runs your handler again.

A retry with the same key but a different request body gets a `422`, so generate a new key for each new request. A form that sends the same files again counts as the same body.

### Who a Key Belongs To

A key belongs to the logged-in user, so a retry still gets the saved response after they log out and in again. A guest's key belongs to the session, and the key of a request without a session belongs to its `Authorization` header. One user never receives another user's saved response. A request with none of these runs as usual.

### Redirects

What happens to a redirect depends on who sent the request. The answer of `inertia::location` counts as a redirect too:

- **An Inertia form** has its redirect saved and sent again unchanged. When the form had validation errors that no page has shown yet, a retry runs your handler again, so your user sees them. The `cookie` session driver can't keep those errors, so with that driver no redirect is saved, and a retry runs again. Set `SESSION_DRIVER` to `database`, `file`, or `redis` to run each form once.
- **An offline request** from a logged-in user gets a `204` in place of the redirect, because a page can't read one. The target is in an `X-Lairport-Redirect` header. The response is saved, and the request counts as sent.
- **Any other redirect** is not saved, so a retry runs your handler again. This includes a guest's offline request.

An offline request counts as sent even when its redirect reports a failure. So a handler that redirects `with_errors`, and middleware of yours that redirects a logged-in user, must answer an offline request with JSON instead. [Answering Offline Requests](/native-plugins/#answering-offline-requests) shows how.

### Retries While the First Attempt Runs

A retry that arrives while your handler is still running gets a `409` with a `Retry-After: 1` header. Your handler runs to its end even when the phone disconnects, and its response is saved for the retry. If your server crashes, the key is free again within a minute.

There is one exception. When the phone disconnects before the handler of an Inertia form ends, its redirect is not saved, and a retry runs the handler again. Where a second run would do harm, such as a payment, protect the data itself too, for example with a unique index.

SQLite lets one connection write at a time. With your cache or sessions in the same SQLite file as your data, a retry during a long transaction can get a `500` instead of a `409`, and after 20 seconds it can run your handler again. Redis, PostgreSQL, and MySQL don't have this limit.

### Sending the Header

The offline plugin sends the `Idempotency-Key` header with every request, and native screens send it with their forms. For a form on a web page, [Saving a Form Once](/one-repository/#saving-a-form-once) shows how to send it. The [status](/status/) page lists the stage of the offline plugin.

## Showing an Error Page

When a handler fails, or a page doesn't exist, Laravel Rust answers with a plain error page. In a browser your user can go back or reload. In the app that page is a dead end, so render errors with an Inertia page of your own. The starter kits already do.

First, name the page in your Inertia middleware:

```rust title="src/http/middleware/handle_inertia_requests.rs"
impl inertia::Middleware for HandleInertiaRequests {
    // ...

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
```

Then create the page. It receives an `error` prop with the `status` and a `message`, and gives your user a way out:

```tsx title="resources/js/pages/Error.tsx"
export default function Error({ error }: { error: { status: number; message: string } }) {
    return (
        <main>
            <h1>{error.message}</h1>
            <p>Error {error.status}</p>
            <button onClick={() => location.reload()}>Try again</button>
            <a href="/">Home</a>
        </main>
    );
}
```

Keep this page simple, and give it no layout that needs your shared props: a prop that failed is missing here. With `APP_DEBUG=true`, a `5xx` error still shows Laravel Rust's debug page, so set it to `false` to see yours.

In the app, this page opens when your user visits a page. A form that gets a `5xx` stays on the screen with a message instead, as [Forms on a Bad Connection](/one-repository/#forms-on-a-bad-connection) describes. An error in your page's own JavaScript never reaches your server, so [catch it in the page](/troubleshooting/#a-page-turns-blank-after-an-error).

## Sending Push Notifications

The `lairport::push` module sends push notifications to the phones that register for them, through a notification channel named `Push`. Its `Device`, `PushMessage`, and `DeviceGone` types are the parts you use in your code. The [Push Notifications](/push-notifications/) guide shows the setup, and push is Stable on Android and Alpha on iOS.

## Next Steps

To see how your pages use the `native` prop, read [Navigation and Native Chrome](/navigation/). To send the app's device calls from your pages, read the [JavaScript Adapter](/js-adapter/). To check what the app protects with sessions and CSRF, read [Authentication and Security](/auth-and-security/).
