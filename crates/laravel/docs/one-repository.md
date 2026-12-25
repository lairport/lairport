# Working in One Repository

## Introduction

Your web app and your phone app live in one repository. The server, the Inertia frontend, and the shared Rust are the same code for every platform, and Lairport adds one more directory for the native shell. This guide shows you how that repository is laid out, which files you change to add Lairport to an existing app, and how to decide when a page should work on every platform and when it should split.

Most of your app needs no change at all. Routes, controllers, models, sessions, CSRF protection, and Inertia pages work in the phone app the same way they work in the browser, because the app loads your server's own address. You only write platform code where a screen should look or behave differently.

## The Repository Layout

When you run `lairport init` in an application that `laravel new --rust` created, it adds a few things and moves nothing. Here is the repository with Lairport added:

```text
my-app/
├── Cargo.toml                  # The server crate, and the workspace members
├── lairport.toml               # One config file for iOS, Android, and desktop
├── package.json                # Adds @lairport/core and @tauri-apps/cli
├── src/                        # The Laravel Rust server, for every platform
├── resources/
│   ├── js/                     # The Inertia frontend, for every platform
│   ├── css/app.css             # Styles, including the phone's touch sizing
│   └── native/                 # Your app's icon, offline page, and Google config
├── crates/
│   └── shared/                 # Rust that the server and the app both compile
└── apps/
    └── native/                 # The Tauri shell for the phone and desktop apps
```

The directories fall into three groups. The server and the frontend are the parts you already had, and they serve every platform. The `crates/shared` directory holds Rust that both sides need, such as validation rules. The `apps/native` directory is the native shell, which loads your pages in the phone's own WebView and in the desktop window.

Most of `apps/native` is generated. You edit `src/lib.rs` to add your own Tauri commands, and you change everything else through `lairport.toml`. Run `lairport sync` after you change `lairport.toml`, as [Directory Structure](/structure/) explains.

## Building Only the Server

The root `Cargo.toml` is both a package and a workspace, and it does not set `default-members`. Cargo therefore builds only the root package when you run a command from the root, so `cargo build` and `cargo test` compile your Laravel Rust server and nothing else. Your backend developers need neither Xcode nor the Android SDK to work on features.

To build or test the native shell, name it explicitly:

```sh
cargo test -p native
```

An app upgraded from an earlier version keeps the package name `mobile`, so there you run `cargo test -p mobile`.

With a [paid plugin](/native-plugins/#keep-the-servers-build-independent) on, `lairport sync` gives `apps/native` its own Cargo workspace and `Cargo.lock`, so that your server builds without the registry the plugin comes from. Run Cargo in that folder instead:

```sh
cd apps/native && cargo test
```

### In Your Editor

An editor is different. By default, rust-analyzer checks every crate in the workspace each time you save, the native shell too. So does any Cargo command with `--workspace`. On Linux, both need the [desktop libraries](/desktop-apps/#checking-your-computer).

If you don't work on `apps/native`, tell rust-analyzer to check only the crate you're editing. In VS Code, add this to your settings:

```json title=".vscode/settings.json"
{
    "rust-analyzer.check.workspace": false
}
```

Other editors take the same setting, `check.workspace`, in their rust-analyzer options. When it opens your project, rust-analyzer still reads the whole workspace and runs its build scripts, so the first start takes a while. Leave the setting on if you edit `apps/native`, or a change in `crates/shared` could break the app without your editor saying so. That is why `init` doesn't set it for you. A new Laravel Rust app keeps `.vscode` out of Git, so each person on your team chooses for themselves.

## Updating Dependencies

Your server and the native app share one `Cargo.lock`, so a plain `cargo update` also moves Tauri and the plugins in your phone app. The server's tests don't compile those, so a problem with them shows up only in the next native build. For work on the web, update the crate you need by name:

```sh
cargo update -p serde
```

If you use Dependabot, put the native crates in a group of their own. They then arrive in one pull request, which you can try on a phone before you merge it:

```yaml title=".github/dependabot.yml"
version: 2
updates:
    - package-ecosystem: cargo
      directory: /
      schedule:
          interval: weekly
      groups:
          native:
              patterns: ['tauri*', 'wry', 'tao', 'lairport*']

    - package-ecosystem: npm
      directory: /
      schedule:
          interval: weekly
      groups:
          native:
              patterns: ['@tauri-apps/*', '@lairport/*']
```

Dependabot changes versions only, not the files that Lairport generates. When a pull request moves Lairport to a new minor version, close it and run [`lairport upgrade`](/upgrading/) instead.

With a paid plugin, `apps/native` has a `Cargo.lock` of its own, which this example leaves alone. Run `cargo update` in that folder when you want newer versions there.

## Resolving Merge Conflicts

When two branches both change `lairport.toml`, Git may also report conflicts in the files that Lairport generates from it. Don't resolve those line by line:

1. Resolve `lairport.toml` by hand, along with any file of your own, such as `apps/native/src/lib.rs` or `apps/native/Cargo.toml`.
2. Take either side of each generated file, such as with `git checkout --ours`. It doesn't matter which side, because the next step writes the file again.
3. Run `lairport sync`, and commit the result.

For example, after two branches each added a permission:

```sh
git checkout --ours apps/native/Info.plist apps/native/Info.ios.plist apps/native/Entitlements.plist
lairport sync
git add lairport.toml apps/native
git commit
```

[What Sync Rewrites](/upgrading/#what-sync-rewrites) lists the generated files. For a conflict in `Cargo.lock`, take either side too, then run `cargo check`, which adds what is missing.

## Adding Lairport to an Existing App

Adding Lairport to an app that already works in the browser takes a few short changes, and none of them moves code. The `init` command makes the ones in your server for you. When a file of yours looks different from a new app's, `init` leaves it alone and prints the line to add, so check that these are in place.

In `src/app.rs`, `init` registers the service provider. The provider serves the files that connect your app to the phone, such as the links for universal links, and it adds the `lairport:*` Artisan commands:

```rust
.with_providers(|providers| {
    providers.add(lairport::NativeServiceProvider);
})
```

In the same file, it trusts proxies on your own computer while your app runs locally, so that forms work through `lairport dev --tunnel`:

```rust
.with_middleware(|middleware, config| {
    // `lairport dev --tunnel` forwards https from this machine.
    if config.app.env.is_local() {
        middleware.trust_proxies(["127.0.0.1", "::1"]);
    }
    // ...your existing middleware
})
```

In `src/http/middleware/handle_inertia_requests.rs`, it shares the device's details with every page, as a `native` prop next to your existing props. The prop reads the app's user agent, so a page can tell whether it runs in the app, and on which platform, without a flash of the wrong layout:

```rust
Ok(props! {
    native => lairport::Native::from(request),
    // ...your existing props, such as auth and status
})
```

Three steps are left for you.

First, mark the phone in your root view. In `resources/views/app.html`, add `data-app` to the `<html>` element when the `native` prop says the page runs on a phone. Because the server writes the attribute, a page rendered with SSR has it from the first paint too:

```html
<html{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %} lang="en">
```

Then add a variant to `resources/css/app.css` that styles that attribute:

```css
@custom-variant app (&:where([data-app], [data-app] *));
```

With this variant in place, a class such as `app:min-h-11` beside `min-h-9` gives a control a 44-point touch target on a phone and leaves it alone on the web. Use a minimum height, because a fixed height clips large text.

Second, let one layout choose the navigation. In your main layout, such as `resources/js/layouts/app/app-sidebar-layout.tsx`, test the platform in the `native` prop. On a phone, the layout leaves out the sidebar. When `useNativeChrome()` says that the native shell draws a header on this page, the layout leaves out its own header too:

```tsx
const platform = usePage().props.native?.platform;
const chrome = useNativeChrome();

if (platform === 'ios' || platform === 'android') {
    return (
        <div className="flex min-h-svh flex-col bg-background">
            {!chrome.header && <AppMobileHeader breadcrumbs={breadcrumbs} />}
            <main className="flex flex-1 flex-col">{children}</main>
        </div>
    );
}

// The web and desktop layout, unchanged.
```

Third, describe the native shell in `lairport.toml`. Add a `[plugins]` section for the device features you use, and `[[tabs]]` if the app has a tab bar. The [configuration](/configuration/) reference lists every key.

The hybrid starter kit already has all of these changes, so you can read them working together. See [Starting from a Starter Kit](/installation/#starting-from-a-starter-kit).

## Desktop Apps Use the Sidebar

The desktop app reports `macos`, `windows`, or `linux` as its platform, and draws no native header or tabs. The layout above therefore shows the same sidebar as the web there, with no extra code. The desktop app still reaches your Tauri commands and the device APIs that work on a computer, as [Desktop Apps](/desktop-apps/) describes.

## Shipping Web and App Changes

One commit can change your website and your app, but the two reach people at different times. A deploy brings your pages, handlers, and styles to every installed app at once, and your `[[rules]]` the next time each app starts. Everything that is built into the app needs a store release: tabs, the header, the menu, plugins, permissions, `allowed_hosts`, and the code in `apps/native` and `crates/shared`.

Before you deploy, run `lairport diff` to see whether your changes need a store release. Without an argument, it compares your app with your newest `app-v*` tag:

```sh
lairport diff
```

When they do, release the app first, wait until the stores offer it to everyone, and only then deploy the page that needs it. The same goes for a web change that sends people to a new host, such as a payment page: release the app with that host in `allowed_hosts` first. Until the older versions are gone, check for the feature in your page:

```js
if (native.supports('camera')) {
    await native.camera.takePhoto();
}
```

The [Updating Installed Apps](/updating-installed-apps/) guide covers each step, along with asking people to update, retiring an old version, and moving to a new domain. [Releasing Web and Native from One Repository](/releasing-web-and-native/) covers the tags, and how to fix a released app while `main` moves on.

### What CI Checks

If your app uses GitHub Actions, `init` adds two workflows. One checks the generated files, `crates/shared`, and the app's Rust on each pull request, and the other builds the Android app when a native file changes. [The GitHub Workflows](/structure/#the-github-workflows) describes both. They compile the app you have now. They don't open it, and they can't tell you whether your new pages still work in the app that people installed months ago.

### Trying New Pages in an Old App

Before you deploy a large change to your pages, open them in the oldest version of your app that you still support. That is your `minimum_version`, if you have set one. Build that version from its tag, in a folder beside your project:

```sh
git worktree add ../my-app-old app-v1.2.0+42
cd ../my-app-old
npm ci
```

Then install the Lairport version that made it, in a folder of its own so that your usual CLI stays. A newer CLI would write the native files again, and you would no longer test the old app:

```sh
cargo install lairport --version "$(cat apps/native/.lairport-version)" --locked --root target/cli
```

An app from before Lairport 0.14 has no `.lairport-version` file. Use the version of `lairport-laravel` in its `Cargo.lock` instead. Next, build it with the `development` profile, which picks its server on the phone and needs Lairport 0.9 or later:

```sh
target/cli/bin/lairport build android --profile development
```

On a Mac, `build ios --simulator --profile development` makes one for the iOS simulator. Install the build on an emulator or a test phone. It has the same app ID as your released app, so [remove that one first](/troubleshooting/#an-apk-wont-install-over-the-app) if it's there.

Finally, run `lairport dev` in your project, where the new pages are, and scan its code from the old app's connect screen. Go through your main screens, above all the ones you changed. Where the old app lacks a feature, the page should offer something else, as [Checking for a Feature](/updating-installed-apps/#checking-for-a-feature) shows. When you're done, remove the folder:

```sh
git worktree remove --force ../my-app-old
```

## Deploying Your Server

You deploy your server as you would without an app: a release build of the root package, with your frontend's assets beside it. The app needs one more file there, `lairport.toml`.

Put `lairport.toml` in your application's base path, which is the folder that holds `public` and `resources`. Your server reads it from there when it starts. Without it your website works, but your server doesn't serve the app's links and rules, and in production the log has a warning that names the folder.

The build needs more than the running server. When Cargo builds the root package, it also reads the `Cargo.toml` of every other crate in the workspace, though it doesn't compile them. Keep `apps/native` and `crates/shared` in the folder you build from, or Cargo stops with `failed to load manifest for workspace member`.

### Building a Docker Image

This `Dockerfile` builds the assets and the server in stages of their own, and copies only what your server reads into the last one. Change `my-app` to the package name in your `Cargo.toml`:

```dockerfile title="Dockerfile"
FROM node:24-slim AS assets
WORKDIR /app
COPY . .
RUN npm ci && npm run build

FROM rust:1-slim-trixie AS server
WORKDIR /app
COPY . .
RUN cargo build --release --locked

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server /app/target/release/my-app ./
COPY --from=assets /app/public ./public
COPY resources/views ./resources/views
COPY lairport.toml ./
RUN mkdir storage && chown www-data storage
USER www-data
ENV APP_ENV=production APP_DEBUG=false SERVER_HOST=0.0.0.0
EXPOSE 8000
CMD ["./my-app"]
```

If your app has a `lang` folder, or uses server-side rendering, copy `lang` or `bootstrap/ssr` into the last stage too.

A `.dockerignore` file keeps your secrets and your own build output out of the image. Don't list `apps/native` or `crates/shared` in it:

```text title=".dockerignore"
.git
.env*
node_modules
target
public/build
public/hot
apps/native/gen
```

Since `.env` stays out, `npm run build` doesn't see its `VITE_` variables. If your pages use any, set them in the `assets` stage with `ENV`.

The `--locked` option builds the exact versions in your `Cargo.lock`. The `init` command adds crates to `Cargo.toml` but doesn't run Cargo, so run `cargo check` once afterwards and commit the `Cargo.lock` it updates. Then build the image:

```sh
docker build -t my-app .
```

Your server's settings come from environment variables when the container starts. Set at least `APP_KEY`, `APP_URL`, and `DATABASE_URL`, such as in a file that you keep out of Git. Migrate the database first, then start the server:

```sh
docker run --rm --env-file .env.production my-app ./my-app migrate --force
docker run -d --env-file .env.production -p 8000:8000 my-app
```

In production, your server answers only for the host in `APP_URL`, and sends a `400` for any other, such as `localhost`.

Phones need HTTPS, which usually ends at a load balancer or proxy in front of the container. Trust that proxy with `middleware.trust_proxies` in `src/app.rs`, or your server redirects to `http://` addresses and forms fail in the app. The lines that `init` adds there count only while your app runs locally.

### With a Paid Plugin

A [paid plugin](/native-plugins/#premium-plugins) changes nothing here in most apps. `lairport sync` gives `apps/native` a workspace of its own, so the server's build doesn't read the plugin's registry and needs no token. An app that stays in one workspace does need one. Pass it to Docker as a build secret, as [On a Server With One Workspace](/native-plugins/#on-a-server-with-one-workspace) shows.

### Checking a Deploy

After a deploy, fetch the three files that the app and the phones' operating systems read from your server:

```sh
curl -i https://acme.com/.well-known/lairport/path-configuration.json
curl -i https://acme.com/.well-known/assetlinks.json
curl -i https://acme.com/.well-known/apple-app-site-association
```

Each one answers with a `200` and JSON, without a redirect. If the first is a `404`, your server didn't find `lairport.toml` or couldn't use it, and its log says why. The other two are for [links that open your app](/laravel-server/#serving-the-apps-files), so they answer with a `404` until you set `deep_links.hosts`, along with `deep_links.android_fingerprints` for Android and `ios.team_id` for iOS.

## What Works Without Changes

Much of an existing app works on every platform with no changes at all:

- Routes, handlers, models, validation, and sessions work as they do in the browser. The app loads your server's own address, so session cookies and CSRF tokens behave the same way.
- An `<input type="file" accept="image/*" capture="environment" />` can open the camera on a phone. The Android manifest declares the camera intents for it, and the file picker opens on the web and the desktop.
- Links to other websites open in the browser. `mailto:` links open the mail app, and `tel:` links open the phone app.
- When a page can't load, the app shows its [offline page](#the-offline-page) instead of the system's error page, and returns on its own when your server answers.
- Push notifications that your server sends with the `Push` channel reach the phones that registered for them, whether the send comes from a web request or a queued job.

Test these on a phone before you rely on them, since some depend on the device's own browser features.

## When the Connection Is Bad

Phones lose their connection in lifts, trains, and basements, and your server is away for a moment during a deploy. The app handles the common cases for you. This part covers your web pages. [Native screens](/native-screens/#when-a-form-fails) show messages of their own.

### Forms on a Bad Connection

When a form can't reach your server, or your server answers with a `5xx` error, the page stays as it is with everything your user typed. The app shows one of these messages:

| What happened | What the app says |
| --- | --- |
| No answer from the server | Couldn't reach the server. Your changes are still here, so try again. |
| A `5xx` error | Something went wrong on the server. Your changes are still here, so try again. |
| No answer yet after 10 seconds | Still sending. Keep this page open. |

You don't write any code for this, as long as the form is sent with Inertia 3. In the desktop app, the messages need an import from `@lairport/core/react` or `@lairport/core/vue`, or a call to `connectRouter(router)`. With only `@lairport/core`, a form there fails without a message.

A background refresh is different. When a `router.reload()`, a poll, or a prefetch fails, the page stays as it is, and the app says nothing.

To show your own message, listen for the `lairport:form-failed` event on `window`, and call `preventDefault()` to leave out the app's. The event's `detail` holds the form's `url`, `method`, and `status`. The `status` is `0` when no answer came, and `500` or more otherwise:

```ts title="resources/js/app.tsx"
window.addEventListener('lairport:form-failed', (event) => {
    const { status } = (event as CustomEvent<{ url: string; method: string; status: number }>).detail;

    event.preventDefault();
    setMessage(status === 0 ? 'No answer from the server. Check your connection, then try again.' : 'We could not save your receipt.');
});
```

For a single form, use Inertia's own `onNetworkError` and `onHttpException` callbacks. They run first, and when one returns `false`, the app shows no message and sends no event.

#### Saving a Form Once

A form that looks failed may have reached your server: only the answer was lost. If your user then tries again, your handler runs twice. The `lairport::idempotent` middleware runs it once, by the `Idempotency-Key` header of the request. [Native screens](/native-screens/#saving-a-form-once) send this header by themselves. On a web page, you send it.

First, add the middleware as [Running Retried Requests Once](/laravel-server/#running-retried-requests-once) shows. Then give the form a key. Keep the key while your user tries the same form again, and take a new one when the form's data changes or your server has answered:

```tsx title="resources/js/pages/receipts/Create.tsx"
import { useForm } from '@inertiajs/react';
import { useEffect, useRef } from 'react';

export default function Create() {
    const form = useForm({ title: '' });
    const key = useRef('');
    const newKey = () => {
        key.current = crypto.getRandomValues(new Uint32Array(4)).join('-');
    };

    useEffect(newKey, [form.data]);

    function save(event: React.FormEvent) {
        event.preventDefault();
        form.post('/receipts', {
            headers: { 'Idempotency-Key': key.current },
            onSuccess: newKey,
            onError: newKey,
        });
    }

    return (
        <form onSubmit={save}>
            <input value={form.data.title} onChange={(event) => form.setData('title', event.target.value)} />
            <button disabled={form.processing}>Save</button>
        </form>
    );
}
```

The middleware can't help in two cases. With the `cookie` session driver, a form that ends in a redirect runs again, so set `SESSION_DRIVER` to `database`, `file`, or `redis`. And when the connection drops while your handler is still running, the next try runs it again. Where a second run would do harm, such as a payment, protect the data itself too, for example with a unique index.

### The Offline Page

When your user opens a page and it can't load, the app shows its offline page. The page has a text for each reason, `offline`, `busy`, `secure`, or `failed`:

| Reason | When it opens | What it says |
| --- | --- | --- |
| `offline` | The phone has no connection, or your server can't be reached. | You're offline |
| `busy` | A proxy in front of your server answers with a `502`, `503`, or `504`, such as during a deploy. | Acme is not answering |
| `secure` | On a phone, your server's certificate is not valid, or the phone's clock is wrong. | No secure connection |
| `failed` | On a phone, your server answers and the page still can't load, such as a page that redirects to itself. On Android, also an error without a page, such as a `404` with an empty body. | This page can't open |

Your own Inertia error page still shows when your app sends one with these statuses. In the desktop app, `busy` opens only for Inertia visits, so a page that loads in full shows the proxy's own answer. The app never offers a way past an invalid certificate.

The offline page checks your server after 2 seconds, then waits longer each time, up to about 30 seconds, and returns as soon as your server answers. With `failed` it doesn't check, because the fault is in the page: the "Try again" button opens the page again. On Android, `adb logcat -s Lairport` says why a page didn't load. With the other reasons, the "Try again" button checks at once, and leaves the page only when your server is back. For this, the page reads the navigation rules that `lairport-laravel` serves. If your server has a version older than 0.14, or doesn't use the crate, the page returns after about a minute instead, or about three minutes for `busy`.

To design your own page, copy it to `resources/native/offline.html`:

```sh
lairport install offline-page
```

Your copy gets the `[splash]` colors from `lairport.toml` as CSS variables, so set your colors there once:

```css
body { background: var(--lairport-background); color: var(--lairport-text); }
@media (prefers-color-scheme: dark) {
    body { background: var(--lairport-dark-background); color: var(--lairport-dark-text); }
}
```

The text colors are black or white, whichever reads better on the background. Without `dark_background`, the dark ones match the light ones.

The texts come as `window.lairportStrings`, in the phone's language when you have [translated them](#translating-the-apps-own-text). It holds `offline`, `busy`, `secure`, and `failed`, each with a `title` and a `message`, along with `try_again`, `lang`, and `dir`. The page's address holds the `reason`. Your copy also sets `window.lairportStrings` in a `<script>` of its own, with the texts of the day you copied it. Remove that `<script>`, and your page always has the newest ones.

An upgrade doesn't change your copy, so it keeps its old script. To get the new one, move your file away, run `lairport install offline-page` again, and make your changes in the new copy.

### Working Offline

Lairport apps are online first: your pages and their scripts come from your server, so a web page can't open without a connection. Here is what your user can still do:

- A page that is already open stays open, along with what was typed there.
- A native screen with `save_offline = true` in its rule opens again with the data it last had, as [Opening Without a Connection](/native-screens/#opening-without-a-connection) shows.
- With the paid `offline` plugin, requests wait on the phone and go out later. [Offline Requests](/native-plugins/#offline-requests) shows how, and lists its limits.

To change a page while there is no connection, such as to turn off a button, use `native.network.online()` and `native.network.onChange(callback)`.

## Translating the App's Own Text

Your pages choose their own language. The app itself has text too: the titles in `[[tabs]]` and `[[menu]]`, the buttons and messages it shows, and the offline page. It takes their translations from the JSON files in your Laravel Rust app's `lang` folder. The key is the English text, as in any Laravel translation file, and `:app` stands for your app's name:

```json title="lang/es.json"
{
    "Home": "Inicio",
    "Receipts": "Recibos",
    "Back": "Atrás",
    "Close": "Cerrar",
    "Cancel": "Cancelar",
    "Try again": "Reintentar",
    "You're offline": "Sin conexión",
    ":app will continue when you're connected again.": ":app continuará cuando vuelva la conexión.",
    "Couldn't reach the server. Your changes are still here, so try again.": "No se pudo conectar con el servidor. Tus cambios siguen aquí, inténtalo de nuevo."
}
```

These texts are built into the app. After a change, run `lairport sync` and make a new build:

```sh
lairport sync
```

The app follows the phone's language. On a phone set to Brazilian Portuguese it looks in `lang/pt_BR.json`, then in `lang/pt.json`, and a text that neither has stays in English. With a language that reads from right to left, such as `lang/ar.json`, iOS mirrors the header and the tab bar too.

Besides the titles in your `lairport.toml`, these are all the texts you may translate:

```text
Back
Close
Cancel
OK
Menu
Try again
Change server
Update
Not now
Continue on the web page
You're offline
:app will continue when you're connected again.
:app is not answering
It may be updating. This page will continue by itself.
No secure connection
Check the date and time on this device, and the network you're on.
This page can't open
Something is wrong on the server. Try again, or come back later.
Couldn't reach the server. Your changes are still here, so try again.
Something went wrong on the server. Your changes are still here, so try again.
Something went wrong on the server. Try again.
Still sending. Keep this page open.
This is still being sent. Wait a moment.
That file is too large to send.
This page had expired. Try again.
Too many attempts. Wait a moment, then try again.
You're offline. Connect to the internet, then try again.
Saved. It will send when you're back online.
Offline. This is the page as you last saw it.
That page stopped working, so the app opened its first page.
Update Android System WebView to use this app's features.
Update Chrome to use this app's features.
Allow Nearby devices for this app in Settings to reach your computer.
```

Permission prompts, such as the reason your app gives for using the camera, can't be translated yet. They show the text from `lairport.toml` in every language.

## Following the Phone's Text Size

Many people set larger text in their phone's settings. The text of your pages follows that setting on both phones, with no work from you. On an iPhone it grows and shrinks with Dynamic Type, between 80 and 200 percent. On Android it follows the font size in the system's settings. On an iPad, only the header and the tab bar follow the setting, and the text of your pages keeps its size.

Only the text changes, not the widths and heights around it, so a tight layout can cut large text off. Your styles can read the size as `--lairport-text-scale`, which is `1.3` for text that is 30 percent larger. Use it to give the text more room, with `1` as the default for browsers:

```css title="resources/css/app.css"
.receipt-card {
    min-width: calc(11rem * var(--lairport-text-scale, 1));
}
```

Set your phone to its largest text and walk through your main screens before each release.

## Choosing Between One Page and Two

Every screen falls into one of four levels. The further down the list you go, the more the platforms differ, and the more code you write for each.

| Level | Where the code lives | Use it when |
| --- | --- | --- |
| 1. One page, with small conditions | Your existing pages and layouts | The screen is the same on every platform, and you only hide a header or make a button larger on a phone. |
| 2. One route, with a server-side branch | Your handlers and routes | A route should behave differently in the app, such as skipping a landing page, or existing only in the app. |
| 3. Native shell settings and Rust commands | `lairport.toml`, `apps/native/src/lib.rs`, and `crates/shared` | The app needs a tab bar, a native header, local storage, or a device feature that `@lairport/core` doesn't provide. |
| 4. Native SwiftUI and Compose screens | `apps/native/ios/Screens` and `apps/native/android/screens` | A screen gains a lot from native code, such as a map, a scanner, or heavy gestures, and the web page stays for the browser. Alpha |

Keep one page whenever the information on it is the same on every platform, such as a form, a list, or a settings page. Use `useNativeChrome()`, the `app:` variant, and the `@lairport/core` calls, which fall back to web APIs in a browser.

Split a screen into a second Inertia page only when its layout is fundamentally different on a phone, such as a dense web table that becomes a card list on a phone. Both pages still share the same handler, validation, models, and TypeScript components. In your handler, choose the page with `request.is_phone_app()`, from the `lairport::NativeRequest` trait:

```rust
use lairport::NativeRequest as _;

inertia::render(if request.is_phone_app() { "Mobile/Feed" } else { "Feed" }, props)
```

The desktop app gets the web page here, because its window has room for it. The `is_native_app()` method is `true` in the desktop app too, so use it only for what every app shares.

Add a native Rust command only when you need an operating-system feature that `@lairport/core` doesn't cover, or code that should run offline. Register the command with `tauri::generate_handler!` in `apps/native/src/lib.rs`. `lairport sync` finds it and lets your pages call it with `native.invoke`. Any script on your pages can call it too, so check each argument as you check a request. To keep a command from your pages, list it under [`server.blocked_commands`](/auth-and-security/#limiting-your-own-commands). Put any Rust that the server also needs in `crates/shared`. An installed app keeps the copy it was built with, so [keep old apps working](/shared-rust/#keeping-old-apps-working) when you change it.

## Native Screens

A native screen draws one page with SwiftUI on iOS and Compose on Android, from the same props that your handler sends to the web page. The [Native Screens](/native-screens/) guide shows how to add one, and when it is worth its cost. Alpha

## Next Steps

Read [Directory Structure](/structure/) for each generated file and what it is for, and [Navigation and Native Chrome](/navigation/) for the tab bar, header, and menu that the layout reads. The [Laravel Server Integration](/laravel-server/) guide covers the middleware and routes that the server provides.
