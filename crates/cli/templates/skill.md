---
name: building-native-apps
description: Builds and configures this app's native iOS, Android, and desktop apps with lairport, the Laravel way. Use when building pages that should feel native, changing lairport.toml, adding native plugins, permissions, tab bars, headers, deep links, Info.plist or manifest entries, or secure storage, writing code in apps/native or crates/shared, running lairport commands, or checking the app works with lairport verify.
---

`lairport sync` rewrites this file and the files in `references`, in both `.agents/skills` and `.claude/skills`. Put your team's rules in a skill of your own.

# Building native apps

This app ships to iOS and Android, and as a desktop app for macOS, Windows, and Linux, with lairport. It is a small Tauri v2 shell that loads the same Inertia pages the browser does, so most work is ordinary Laravel Rust work. Reach for native code only for what a web page cannot do.

Read the reference for the work at hand before you start it:

- [references/cloud-builds.md](references/cloud-builds.md): Lairport Cloud, desktop installers and signing, profiles, automations, agent runs, and sending builds to Google Play.
- [references/paid-plugins.md](references/paid-plugins.md): secure storage, biometric login, SQLite, offline requests, the privacy screen, and OAuth.
- [references/device-apis.md](references/device-apis.md): every call on `native` and its plugin, installed apps, the header, failed requests, translations, native screens, security, native settings, custom plugins, purchases, push, media, and files.
- [references/mobile-review.md](references/mobile-review.md): reviewing an app for mobile, and the format of `mobile-suggestions.json` and `mobile-applied.json`.
- [references/verify.md](references/verify.md): what `lairport verify` checks, and its options.

## Consult the installed docs

The `lairport-laravel` crate bundles the Markdown docs for the exact version this app depends on. Check the guide before you change `lairport.toml`, plugins, or builds, rather than guessing from other frameworks or plain Tauri:

```sh
lairport docs                     # list the guides
lairport docs configuration       # print one guide
lairport docs tabs                # print every section about a topic
lairport docs --path              # the folder of the files
```

Start with `configuration` for every `lairport.toml` key, `cli-reference` for commands, `running` and `requirements` for phones and simulators, `native-plugins`, `custom-plugins`, and `js-adapter` for plugins and device APIs, `auth-and-security` for sessions and links, `updating-installed-apps` before a deploy or release, `building` for builds, `shared-rust` for shared code, and `troubleshooting` for problems.

`lairport <command> --help` describes the installed CLI, which may be newer than the docs.

## Where things go

- `lairport.toml`: the only native configuration. App name and ID, `server.url`, permissions, plugins, tabs, and navigation rules. Run `lairport config check` after editing it; errors point at the line and suggest the fix.
- `apps/native/src/lib.rs`: your own Tauri commands and plugin setup. Keep it small.
- `crates/shared`: Rust that the server and the app both need. See "Sharing Rust" below.
- `resources/native/icon.png`: the 1024×1024 app icon. Every platform size is generated from it.
- `resources/native/offline.html`: optional. Your own page for when the server cannot be reached. Without it, the app shows a generated one.
- `resources/native/android/`: optional. Your [entries for the Android project](references/device-apis.md#native-settings): `manifest.xml`, `build.gradle.kts`, and `assets/`.
- Generated, never edit: `apps/native/tauri.conf.json`, `tauri.<os>.conf.json` (`ios`, `macos`, `windows`, `linux`), `build.rs`, `capabilities/`, `permissions/app-commands.toml`, `Info.ios.plist`, `Info.plist` and `Entitlements.plist` (macOS), `PrivacyInfo.xcprivacy`, `path-configuration.json`, `src/plugins.rs`, `ios/LairportPlugin.swift`, `ios/LairportScreens.swift`, `offline.html`, `connect/`, `lairport.schema.json`, `.lairport-version`, `icons/`, and everything in `apps/native/gen/`. Change `lairport.toml` instead, then run `lairport sync`.

## Commands

- `lairport dev` serves the app on your network and prints a QR code. `lairport dev ios`, `dev android`, or `dev desktop` runs the native app with live reload, and `lairport dev ios android` runs both with one server. `dev --tunnel` reaches a phone on another network (see `running.md`). `dev` shows the app's own logs and every warning and error; `--verbose` shows Gradle's and the device's whole output.
- `lairport build ios --simulator`, `build ios`, or `build android` builds on this machine.
- `lairport build desktop` builds this computer's installers. Share them yourself: `submit` uploads to the phone stores only. A plain build is a test build, which macOS and Windows warn people about. On a Mac, `lairport build desktop --release` needs a Developer ID and notarization, and `lairport doctor desktop --release` checks both. Read [desktop builds](references/cloud-builds.md#desktop-builds) before you sign one, cover both kinds of Mac, or add `updater`.
- `lairport build android --cloud` builds on Lairport Cloud, with no Android SDK here. It uses the account's build credits, so ask the user before you run it. Read [cloud builds](references/cloud-builds.md) before you use `--cloud`, `--profile`, `builds`, `profiles`, `environments`, `link`, `agent pull`, or `destinations`.
- `submit`, `build --submit`, `promote`, and `rollout` publish to a store, even on a testing track. Ask the user before you run each one. A production release asks first, and stops with `submit::needs_force` where nobody can answer, as when you run it. Pass `--force` only once the user has agreed to that release.
- Ask too before you `delete` a profile, an environment, or a destination, before you link the app to GitHub, and before any other `--force`.
- When a store build stops because `server.url` is localhost, ask the user for their production URL rather than guessing one. Tell them when `build` warns of a quick tunnel: that build stops working when `dev` stops.
- `lairport doctor` checks the toolchain and prints each fix. `--fix --yes` runs the fixes that install and add things, including `rustup component add llvm-tools` when Xcode 27 needs it. It never deletes your files.
- `doctor --fix --yes` leaves the commands under "Next steps": `lairport init`, the Android SDK licenses, and new keys and accounts. Ask the user before you run any of them, and never accept a license for them.
- `lairport devices` lists the simulators, emulators, and phones the app can run on, and which are running. `--device` takes a name, part of one (`--device moto`), or a serial; quote a name with spaces. With `dev ios android`, pass it once for each.
- `lairport dev android --device emulator` uses a running emulator or starts one (`[dev] emulator`, or the only one), waits for it to boot, and stops it when `dev` ends. `lairport emulator create` makes one. `lairport screenshot` saves what the running device shows.
- `lairport auth status` says who is signed in to Lairport Cloud, the builds left this month (`credits` with `--json`), and whether the plan includes the paid plugins. `lairport login` waits for a person to approve it in a browser, so ask the user to run it.
- `lairport sync --check` fails when generated files are stale or the app's packages are from another Lairport release. `init` adds `.github/workflows/lairport.yml` to an app that uses GitHub Actions, which runs it with `cargo test -p shared` and `cd apps/native && cargo check` when a push changes native files; keep those passing.
- `lairport upgrade` moves the app to the installed CLI's version: `lairport-laravel`, `@lairport/core`, the native files, and the version workflows install. It then installs the npm packages. With `--no-install` it only edits `package.json`, so run the install yourself.
- `lairport diff`, before a deploy, says whether the changes since the newest `app-v*` tag need a store release. Pages, server code, and `[[rules]]` don't; an app reads new rules at its next start.
- For Google Play or TestFlight, load the `releasing-to-the-stores` skill. It covers `lairport doctor --release`, `credentials`, `build --release`, and `submit`.
- Every command takes `--json`: one JSON document on stdout with `ok`, the command's data, its `messages`, `next_steps`, and on failure an `error` with a stable `code`, `help`, and every `lairport.toml` problem in `issues`, with its line. Nothing prompts under `--json`. Without it, messages go to stderr; when that isn't a terminal, each starts with `DONE`, `STEP`, `INFO`, `WARN`, or `ERROR`. Read every `WARN` line: each names its fix.
- Stable: Android builds, on Linux and on Lairport Cloud, and `submit android`. Beta: the CLI on Linux, and iOS. Alpha: push notifications on iOS, desktop, the CLI on macOS and Windows, biometric login, secure storage, `submit ios`, and Destinations (`build android --cloud --submit`, `submit android --build`, `destinations`, `promote`, `rollout`). The CLI prints one warning line when a command uses an alpha feature, except for Destinations. When you suggest an alpha feature, say it is in alpha.

## Conventions

- Configure, don't code. A permission, plugin, tab, or deep link is a `lairport.toml` change, not Swift, Kotlin, or JSON. For example, the camera:

  ```toml
  [permissions]
  camera = "Scan receipts to attach them to expenses."

  [plugins]
  barcode-scanner = true
  ```

- Add optional features with `lairport install <feature>...`, never by hand. It takes several at once, such as `lairport install header haptics barcode-scanner`, and `--dry-run` shows the changes first. Alone, it lists every feature. It updates `lairport.toml` without touching your comments, adds the permission a plugin needs with a reason to reword, adds files only where you have none, and runs `sync`. `init --with tabs,sqlite` adds them at the start.
- On a new `laravel new --rust` app only, `init --starter-kit` (Alpha) also adds login, registration, settings, and shadcn's interface, with the native tab bar and `[header]`. It refuses an app that has pages of its own. `--starter-kit=native` is the same kit with the dashboard and login as SwiftUI and Compose screens.
- Permission text is the sentence iOS shows the user. Say why the app needs it, in plain words.
- Leave `server.url` as the production URL. `lairport dev` points the app at this machine for you.
- Don't build a separate mobile API. Handlers, validation, auth, and sessions stay the same; the app is another browser for your Laravel Rust server.
- Write the Rust in `apps/native` and `crates/shared` the way the rest of this app is written: expressive names, short functions, no speculative layers, comments only for a non-obvious why.

### Native settings and plugins

- A setting that `lairport.toml` has no key for goes in `[ios.info_plist]`, `[ios.entitlements]`, `[ios.privacy]`, `[android.meta_data]`, or the files in `resources/native/android`, never in a generated file. Read [native settings](references/device-apis.md#native-settings) first.
- Ask the user before you turn on `shell`, `http`, or `fs`. Every script on your pages can then use it.
- A community plugin, one you write yourself, or an extra Tauri permission goes in `[plugins.custom.<name>]`. Read [custom plugins](references/device-apis.md#custom-plugins).
- In-app purchases, Sign in with Apple, and Google sign-in have no key in this version. Follow [their recipes](references/device-apis.md#purchases-and-social-sign-in).

### Tabs, header, and native screens

- The native tab bar from `[[tabs]]` shows only on pages under a tab's path, so a login page under no tab hides it. Tapping the current tab reloads it. When pages sit under a value from the URL, such as `/{household}/lists`, put that route parameter in the tab's path instead of a fixed value such as `/sunny-house/lists`: the tab fills it from the last page that had one.
- `[[rules]]` apply in order, the way CSS cascades: a page takes each key from the last matching rule that sets it, so a later rule changes only the keys it names. Put broad patterns first and exceptions after.
- Pull to refresh is on for every page. Set `pull_to_refresh = false` in a rule for a page where a reload would lose input.
- `[header]` adds a native header with the page's `<Head title>`, a back button below a tab's own page, and the links in `[[menu]]`. Hide it on pages with their own branding, such as the login page, with `header = false` in a rule. A page adds its own buttons with [`<NativeHeader>`](references/device-apis.md#header-buttons).
- A native screen (Alpha) draws one page with SwiftUI and Compose from the page's own Inertia props. Each costs a Swift view, a Kotlin view, the web page, and a store release per change. In a hybrid app, keep them for maps, scanners, media, and heavy gestures; start a mostly native app from `--starter-kit=native`. Never remove the web page: browsers, older apps, and every fallback use it. Read [native screens](references/device-apis.md#native-screens) before you add or change one.
- When a page the user opens can't reach the server, the app shows its offline page, which returns once the server answers. A failed reload, poll, or prefetch leaves the page as it is, and a failed form stays with its text and [a message](references/device-apis.md#failed-requests).
- The app takes the titles of tabs and the menu, and its own texts, from the server's `lang/*.json`. See [translations](references/device-apis.md#translations).

### Pages and the server

- Keep one Inertia frontend. Call device APIs through `@lairport/core`, as [device APIs](references/device-apis.md) shows. In a browser they use the matching web API or do nothing, so the same page works everywhere. Branch only when the experience must differ.
- `native.invoke` calls your own commands in `apps/native/src/lib.rs`. `sync` lets your server's pages call every one you register with `tauri::generate_handler!`, except those in `server.blocked_commands`. Check their arguments as you check a request's.
- Every page on `server.url`, and any script on it, can use every enabled plugin and command. A path is not a boundary, so serve user content from another host. Read [page security](references/device-apis.md#page-security) before you add a command, show user content, or store a token.
- On the server, `lairport::Native::from(request)` is the `native` prop that `init` shares from `HandleInertiaRequests`. `use lairport::NativeRequest as _;` adds `request.is_native_app()`, `is_phone_app()`, `native_platform()`, `native_app_version()`, and `native_app_at_least("1.4.0")`. Add `.middleware(lairport::phone)` to a route only phones should reach, such as a camera page; a browser and the desktop app get a 404. `lairport::native` lets the desktop app in too. Neither is authorization.
- The app's user agent ends with a [marker](references/device-apis.md#the-user-agent). Read it through the `native` prop (`is_app`, `platform`, `chrome`), never by parsing the user agent yourself.
- The desktop app runs the same pages in a resizable window. `is_native_app()` is true there, and `chrome.header` and `chrome.tabs` are false. Choose the layout by `chrome`, which keeps the sidebar, and phone-only pages by `is_phone_app()`. In a page, use `native.isDesktop()`. Phone-only features, such as `native.haptics` and `native.scanner`, do nothing there. Links to other hosts open in the browser, and `deep_links.schemes` open the app.

### Installed apps

A deploy reaches every installed app at once, but plugins, tabs, the header, `allowed_hosts`, and code in `apps/native` need a new build. Read [installed apps](references/device-apis.md#installed-apps) before you add one to a live app, rename a tab's path, or set `minimum_version`.

- Release the app first, wait until every store offers it to everyone, then deploy the page that needs it.
- Test with `native.supports('camera')` before a page uses something new, and give older apps something else.
- Keep the path of each released tab, menu link, and `start_path` rendering its page. A redirect hides an older app's tab bar.

### Paid plugins

Read [paid plugins](references/paid-plugins.md) before you add or change one.

- `secure-storage`, `biometric-login`, `sqlite`, `offline`, `privacy-screen`, and `oauth` need `lairport login` with a Starter or Pro plan. Run `lairport auth status --json` first: `paid_plugins` says whether this machine can download them. Tell the user before you enable one.
- `sync` then gives `apps/native` its own Cargo workspace and `Cargo.lock`, so the server builds without the registry. Commit both. When `sync` warns that it stays in the server's workspace, tell the user before a deploy: the reference has the two variables the server needs.
- Every `native.offline` caller handles `status: 'queued'` by telling the user, never silently. Never reload or visit a page after a `queued` result: the offline page would replace it.
- `native.offline` needs a web page that is already open, and a request belongs to the user who made it.
- Your server must verify an OAuth `idToken` before it logs anyone in. Never trust one that is only decoded, or the page.

### Trying a change on a phone

- An APK built for the production `server.url` has only the native changes (`lairport.toml`, `apps/native`). Page and server changes reach it once they are deployed there, so try them first with `lairport dev android`, or set the built-in `staging` profile's server so agent runs' APKs load it.
- An APK signed with a different key than the installed app, such as a cloud build over a local one, fails to install with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`. Run `adb uninstall <app.id>` once to switch, which deletes the app's data on the phone, so ask the user first.
- When a link opens in the browser during `lairport dev`, the output says so. Add the host to `server.allowed_hosts` if it should stay in the app.

## Reviewing an app for mobile

When asked to review the app for mobile, or to apply chosen suggestions, follow [the mobile review](references/mobile-review.md). Suggest features as a short list, and say which are paid. Run a command only once the developer agrees. When asked for suggestions only, change nothing but the suggestions file.

## Building pages that feel native

The app shows your Inertia pages, so a page feels native when it follows these rules. Check each new page against them.

- **Chrome.** When the app draws a header or tab bar, hide every copy the page has: a web header, a bottom navigation bar, and the page's own Back link. `useNativeChrome()` from `@lairport/core/react` or `@lairport/core/vue` returns `{ header, tabs, actions }` (a computed ref in Vue), and `<AppOnly>` and `<WebOnly>` show their children in one place only. All three read the `native` prop, so nothing flashes. Never hide chrome on `native.is_app` alone: an app without `[header]` still needs the page's title.
- **Titles.** The native header shows each page's `<Head title>`, so give every page a short one.
- **Touch targets.** Make buttons and fields at least 44 points tall in the app: `app:min-h-11` beside `min-h-9`. A fixed `h-9` clips large text. For that variant, add `@custom-variant app (&:where([data-app], [data-app] *));` to `app.css`, and `{% if page.props.native and page.props.native.platform in ["ios", "android"] %} data-app{% endif %}` to the `<html>` tag in `resources/views/app.html`. Set it there, not in `app.tsx`, which runs after an SSR page paints.
- **Safe areas.** The app keeps the page clear of the status bar, notch, and home indicator. If you add `viewport-fit=cover` to the viewport meta tag, pad fixed headers and footers with `env(safe-area-inset-top)` and `env(safe-area-inset-bottom)`.
- **Keyboard.** On Android the page shrinks when the keyboard opens, so it stays above it, and `100vh` and `100dvh` shrink with it. Use `100lvh` for a section that must keep the full screen height.
- **Large text.** Page text follows the phone's text size. `var(--lairport-text-scale, 1)` in CSS is how much larger it is, such as `1.3`, to loosen a tight layout.
- **Dark mode.** Pages follow the phone's appearance like the browser's. Set `[splash] background` and `dark_background` to the pages' own background colors, so the launch screen and, on Android, the tab bar and the strips behind the system bars match them.
- **Feedback.** Call `native.haptics.impact('light')` on a tap that changes something, `success()` when a form saves, and `error()` when it fails. They do nothing in a browser.
- **Lists and forms.** Keep one column, full-width fields, and the primary action at the end of the form. Use `type="email"`, `inputmode="numeric"`, and `autocomplete` so the right keyboard opens.
- **Links.** Links to `server.url` and `server.allowed_hosts` stay in the app. On macOS and Linux, also list hosts that pages embed in iframes, or their content opens in the browser; phones and Windows need no entry. Other hosts, `window.open`, and `target="_blank"` open the browser, and only `http`, `https`, `mailto`, and `tel` links leave the app. Use ordinary `<Link>`s: Inertia visits keep the native header and tabs in step.
- **Log out.** Keep it reachable from a page a tab opens, since the sidebar that held it is hidden.
- **Email links.** A verification link opens in the phone's browser unless `deep_links.hosts` lists the server's host, so the verify-email page needs a button that reloads it to see the change.
- **Coming back.** The page was never closed while the app was in the background, so reload stale data with `document.addEventListener('visibilitychange', ...)` and `router.reload({ only: [...] })`.
- **Service workers.** Register one only when `usePage().props.native?.is_app` is false. It answers requests itself, so the server never sees the app's user agent and sends the web version of the page. Check the prop, not `native.isNative()`, which is `false` in `lairport verify browser`.
- **Bottom sheets.** In the starter kit, use `resources/js/components/ui/drawer.tsx`. Never put `fixed bottom-0` or `transition-transform` on `@ui-sdk/react`'s `DrawerContent`: on a phone the drawer places its content itself, and `bottom-0` squeezes it to its handle. Keep the drawer rules in `resources/css/app.css`.
- **Visits nobody tapped.** Android and iOS skip a history entry the page added without a tap, so Back can jump past several pages at once. Redirect from the server, never with `router.visit()` in a mount effect or a timer. A visit the user didn't start by tapping the page, such as in `native.push.onTap` or `native.deepLink.onOpen`, uses `router.visit(url, { replace: true })`.

## Checking your work

Check every change in the app itself before you call it done:

```sh
lairport config check --json      # lairport.toml is valid
lairport sync --check             # generated files are up to date
lairport verify                   # open the app and check its pages
```

- `lairport verify` (Alpha) visits the start page and every tab and menu page on the running simulator, emulator, or phone, or the pages you pass with `--path /receipts`. Read the screenshots in `target/lairport/verify/<target>` to see each page as the user would. [Verify](references/verify.md) has what it checks, logging in, and dark mode.
- With no device, as in CI and containers, use `lairport verify browser`. It can't call plugins, so ask the user to run `lairport verify` with a device for those.
- `lairport verify desktop` takes focus on Linux while it runs, and a notification shown at that moment can appear in a screenshot. Tell the user first.
- Server code is checked as usual with `cargo test`. Send `User-Agent: Lairport/1.0.0 (android; header; tabs; actions; lairport/0.14.0)` in a feature test to get the app's version of a page. `cd apps/native && cargo check` checks the app's own Rust without a phone toolchain. Cargo commands at the root skip the native shell, but `--workspace` and rust-analyzer build it unless it has its own workspace.

## Sharing Rust

Share a rule when the server and a page would otherwise each keep a copy. `crates/shared` starts empty, and it also compiles for phones, so never add `laravel-rust` or other server-only crates to it. Put the rule in `crates/shared/src/lib.rs`, such as `pub fn severity_label(severity: u8) -> &'static str`.

Add `shared = { path = "crates/shared" }` to the root `Cargo.toml`'s `[dependencies]` for the server, or `shared = { path = "../../crates/shared" }` to `apps/native/Cargo.toml` for the app. Add it only where you call it: Cargo warns about a dependency nothing uses.

Call it where the server builds the page's props, such as `label: shared::severity_label(log.severity)`, and have the page render `log.label` instead of its own thresholds. Don't add code nothing calls yet.
