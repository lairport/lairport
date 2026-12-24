# Laravel Server Integration

## Introduction

The `lairport-laravel` crate, which your code imports as `lairport`, is the server side of your mobile app. The `init` command adds it, so you don't write any of this yourself. It registers the `lairport:*` commands, serves the files that the app and the phone's operating system fetch from your server, and gives your pages a way to tell the app from a browser.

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

Without a `lairport.toml` file, the provider still registers the commands, but it serves no routes, because there is no app yet. If `lairport.toml` exists but is invalid, the application stops at boot, and the error names `lairport config check`, which shows the line to fix.

## Running the Lairport Commands

The provider registers six commands: `lairport:init`, `lairport:doctor`, `lairport:dev`, `lairport:sync`, `lairport:build`, and `lairport:submit`. Each one runs the `lairport` command of the same name in your application's folder, and passes along the arguments you give it. So `lairport:dev android` does what `lairport dev android` does.

If the `lairport` CLI isn't installed, the command says so and tells you to install it with `cargo install lairport --locked`. The [CLI reference](/cli-reference/) lists every option that each command accepts.

## Serving the App's Files

The provider serves three files from your application's base path. You don't configure these routes. Each one is served only when the settings it needs are present:

| Route | Served when |
| --- | --- |
| `/.well-known/lairport/path-configuration.json` | `lairport.toml` is valid. The app reads your `[[rules]]` from it each time it starts, as the [navigation](/navigation/#where-the-navigation-comes-from) guide explains. It answers for the app version in the request's user agent, so a rule with a newer `minimum_version` is left out. The response has the headers `Vary: User-Agent`, `Cache-Control: private, no-cache`, and `Access-Control-Allow-Origin: *`, so don't let a CDN cache it. |
| `/.well-known/assetlinks.json` | `deep_links.hosts` and `deep_links.android_fingerprints` are both set. Android checks it before opening your links in the app, and before your pages sign in with your site's passkeys. |
| `/.well-known/apple-app-site-association` | `deep_links.hosts` and `ios.team_id` are both set. iOS checks it before opening your links in the app. |

The [configuration reference](/configuration/) describes the `deep_links` keys.

## Telling the App from a Browser

Every request from the app says so in its user agent, and the crate reads that marker for you. The `Native` type holds what the marker says, and you share it with your pages as the `native` prop, as `lairport init` does in your Inertia middleware:

```rust
props! {
    native => lairport::Native::from(request),
}
```

The prop has four fields. The `is_app` field tells you whether the request came from the app, `platform` is `ios` or `android` for an app request, `version` is the app's `app.version`, and `chrome` says which parts of the navigation the app draws. The [navigation](/navigation/#reading-the-chrome-in-your-pages) guide describes `chrome` in full.

To branch on a request in your handlers, use the `NativeRequest` trait. It adds three methods to the request:

```rust
use lairport::NativeRequest as _;

if request.is_native_app() {
    return Ok(inertia::render("Receipts/Camera", ()));
}
```

The `native_platform()` method returns the app's `Platform`, or `None` for a browser. The `native_app_version()` method returns the app's version as a string, or `None` for a browser. Use these methods rather than reading the user agent yourself.

## Limiting a Route to the App

The `lairport::native` middleware serves a route only to the app. A browser gets a `404`, as if the route did not exist. Attach it to a route with `middleware`:

```rust
route.get("/scan", receipts::scan).middleware(lairport::native);
```

Use it for pages that only make sense on a phone, such as a camera screen.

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

A key belongs to the session that sent it. A request without a session belongs to its `Authorization` header instead, so one user never receives another user's saved response. A request with neither runs as usual.

The first successful (`2xx`) response is saved for 24 hours, in your default cache store. The saved response keeps its status and headers, except `Set-Cookie`, and keeps its body when the body is at most 1 MiB and valid UTF-8. A retry with the same key, method, path, and query string gets the saved response back, with an `Idempotent-Replayed: true` header, and your handler does not run again.

A retry with the same key but a different request body gets a `422`, so generate a new key for each new request. A retry that arrives while the first attempt is still running gets a `409` with a `Retry-After: 1` header, and the running marker expires after one minute. The redirect of an Inertia form is saved too, unless the form had validation errors or your sessions use the `cookie` driver. Other redirects and error responses are not saved, so a retry runs your handler again.

The offline plugin sends this header on the requests it queues, and native screens send it with their forms. For a form on a web page, [Saving a Form Once](/one-repository/#saving-a-form-once) shows how to send it. The [status](/status/) page lists the stage of the offline plugin.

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
