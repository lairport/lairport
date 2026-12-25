# Release Notes

Every Lairport release ships the same version of `lairport` (the CLI), `lairport-laravel` (the library your app uses), `lairport-config`, and `@lairport/core` (the JavaScript package). Before 0.6.0 they had their own version numbers, which each section names.

New features are Alpha until the [status page](https://docs.lairport.app/status/) says otherwise.

## [v0.14.1](https://github.com/lairport/lairport/compare/v0.14.0...v0.14.1) - 2026-12-25

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.14.1.

### Upgrading

- Run `cargo install lairport --locked --force` and `lairport upgrade`, then build your app again. The Android fixes are in the app itself, so your users get them with the new build. Your server needs no deploy.

### Fixed

- On Android, a list that scrolls inside the page scrolls back up, and a drawing canvas or a map takes a stroke down. Before, pull to refresh took that swipe and reloaded the page, when the page itself couldn't scroll, such as a chat under a header. An element with `touch-action: none` keeps the pull too. If you set `pull_to_refresh = false` for such a page, you can remove that rule after your users have the new build.
- On Android, Back closes the open list of a select from packages such as Radix and Reka UI, as it closes their dialogs and menus. Before, Back left the page.
- `lairport build` no longer stops with `icon ... is not RGBA` when `resources/native/icon.png` has no alpha channel. `lairport sync` gives the app's copy one, and leaves your picture as it is.
- On Android, the phone's own "Web page not available" page shows less often before your offline page when the connection is gone.
- The troubleshooting page says what to do about [`window.print()`](https://docs.lairport.app/troubleshooting/#windowprint-does-nothing-on-android) and a [PDF in a frame](https://docs.lairport.app/troubleshooting/#a-pdf-stays-blank-on-android), which Android's WebView doesn't support.

## [v0.14.0](https://github.com/lairport/lairport/compare/v0.13.1...v0.14.0) - 2026-12-25

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.14.0. New free plugin `lairport-transfer` 0.1.0-alpha.1. The free plugins `lairport-browser`, `lairport-camera`, `lairport-device`, `lairport-keyboard`, `lairport-media`, `lairport-microphone`, `lairport-review`, and `lairport-share`, with their JavaScript packages, are 0.2.0-alpha.1, and the six paid plugins are 0.2.0.

This release ties offline requests to the user who made them, limits what a script on your page can reach, moves an app to a new version with one command, and adds native screens in alpha. Read Upgrading before you deploy: the order matters.

### Upgrading

#### Moving Your App

- Run `rustup update`, because `lairport-laravel` needs Rust 1.99, as Laravel Rust does. Then run `cargo install lairport --locked --force` and `lairport upgrade`. Read `git diff`, and commit everything it changed, lock files and `apps/native/.lairport-version` included. The [upgrade guide](https://docs.lairport.app/upgrading/) has each step.
- **Deploy your web app first, then release the new build.** The new `@lairport/core` works with the new app and with the apps people already have. Lairport's own plugins have new names in the new app, which also answers to the old names that `@lairport/core` 0.13.1 and older send. So a server that is still on 0.13 keeps its device features in a 0.14 app, Lairport Preview included.
- The deploy alone gives installed apps the offline request fixes, your server's push and `lairport::idempotent` fixes, `native.app.atLeast()`, and the `lairport::minimum_version` middleware. The guards on files and stores, native screens, and every new native method need a new build.
- Stop `lairport dev` before you upgrade, and ask everyone on your team to install 0.14. Lairport 0.13 and older don't read `apps/native/.lairport-version`, and can still overwrite newer files.
- With a paid plugin on, `lairport upgrade` gives `apps/native` its own Cargo workspace. Commit `Cargo.toml`, both `Cargo.lock` files, and `apps/native/.cargo/config.toml`. Then remove `CARGO_REGISTRIES_LAIRPORT_TOKEN` and `CARGO_REGISTRIES_LAIRPORT_CREDENTIAL_PROVIDER` from your server's build, unless `upgrade` says that your app keeps one workspace. Run your own Cargo commands for the app in `apps/native`.
- If your app is locked to a Tauri version before 2.13, which the paid plugins and most free ones need, run `cargo update -p tauri --precise 2.13.1` in the folder with your native app's `Cargo.lock`.
- `lairport sync` adds a `server.fs.deny` list to `vite.config.ts` once, so commit it. If your config has `server.fs` options of its own, `sync` leaves them alone and `lairport doctor` prints the list to add.
- `sync`, `dev`, `build`, and `verify` overwrite your changes to the `building-native-apps` and `releasing-to-the-stores` skills. Put your team's rules in a skill of your own.

#### Native Projects and Builds

- The first `dev` or `build` makes the projects in `apps/native/gen` again, once. Your old Xcode project moves to `target/lairport/replaced/apple`. The Android project is deleted, so first move any file of your own out of `apps/native/gen/android`, such as an upload key.
- Move changes you made by hand in `gen` to where they last: entitlements to `[ios.entitlements]`, and Android entries to `manifest.xml` and `build.gradle.kts` in `resources/native/android`. Your App ID may need new capabilities, such as Associated Domains for an `https` OAuth sign-in or NFC Tag Reading for `nfc`.
- `lairport submit` needs a build made by this version, because older ones have no record. Build again, or pass the file with `--path`. If you build with `--profile staging`, add `--profile staging` to `submit` too.
- `lairport submit ios` refuses an `.ipa` without a privacy manifest, or built with an SDK older than iOS 26. Update Xcode and build again.
- `lairport build android --profile development` makes only an APK, because a development build can't go to Google Play.
- On a Mac, `lairport build desktop --release` needs a Developer ID and the variables that notarize the app. Set `APPLE_SIGNING_IDENTITY`, `APPLE_API_ISSUER`, `APPLE_API_KEY`, and `APPLE_API_KEY_PATH`, or drop `--release` for a test build.
- `lairport dev ios` over your network needs Tauri CLI 2.9 or later. Run `npm install --save-dev @tauri-apps/cli@^2`, then `cargo update -p tauri-utils` in `apps/native`.
- To serve your app on your own network, use `lairport dev --host`. `--url`, `[dev] url`, and `LAIRPORT_DEV_URL` now refuse private addresses and `.test`, `.internal`, and `.local` names. A tunnel program that runs in a container needs your computer's network, such as with `docker run --network host`.

#### CI and Scripts

- Releasing to Google Play's production track now asks first. In CI, add `--force` to `submit android`, `build android --cloud --submit`, `promote`, or `rollout`, or the command stops with `submit::needs_force`. Testing tracks need no change.
- If your CI changes files before `lairport build android --cloud --submit`, commit them first or add `--allow-dirty`. Without it, the command stops with `cloud::uncommitted_changes`.
- A submission from Lairport Cloud that is still pending after 20 minutes exits with 3, not 0. Allow exit code 3 if your CI should accept that.
- If your CI builds an unsigned AAB in the cloud on purpose, add `--allow-unsigned`.
- `lairport sync --check` fails when part of your app is from another minor version of Lairport, and when any profile in `lairport.toml` has a mistake.
- `lairport doctor --fix` needs `--yes` where there is no terminal, and no longer accepts the Android SDK licenses. Run `yes | sdkmanager --licenses` yourself first.
- `lairport init --force` stops when a file it replaces has changes you haven't committed.
- A script that looks for `process::failed` after `lairport build` can now get a more exact code, such as `build::no_ndk`. One that reads `apps/native/tauri.conf.json` after a build with a profile finds the profile's values in `lairport-build.json`, beside the build in `target/lairport/builds`.
- `lairport upgrade` changes only the install line in an existing `lairport.yml`. For the other changes to the workflows, copy `lairport.yml` and `lairport-android.yml` from a new app.
- If your app has a paid plugin and its repository is public, delete the caches under Actions, Caches on GitHub, and remove the `Swatinem/rust-cache` step from `lairport.yml`. Pull requests from forks can read that cache.

#### What Your Pages May Reach

- `native.files` reaches only the app's own folders: `lairport-files` in the app's data and cache folders and, on phones, the documents folder and recordings. A page that lists or opens another folder there now gets an error.
- On the desktop, `native.files.list()` no longer shows files that an earlier version kept in Documents or saved in Downloads. They are still on the user's disk.
- A page that calls the `store` plugin itself must name the store with one file name that ends in `.json`, such as `draft.json`. A page that opens `settings.dat` gets an error. One that calls the `upload` plugin itself must pass a full path from `native.files` or `native.microphone`.
- Your pages may call only the Tauri core commands that `@lairport/core` uses, no longer all of `core:default`. List the permission of any other command, such as `plugin:app|version`, or of `revealItemInDir` from the `opener` plugin, in a table under `[plugins.custom]`.
- If you name the permission of one of Lairport's plugins in a capability file, use the new name, such as `lairport-camera:default`. In `native.invoke()`, change `plugin:camera|pick` to `plugin:lairport-camera|pick`. The old name still works there. Under the new name, a refusal from the `browser`, `camera`, `microphone`, or `share` plugin is an object with `message` and `code`, not a string.
- `native.gallery.save()` and `native.media.play()` take a path only in the app's own folders. Save files in `lairport-files` first.

#### Pages and `@lairport/core`

- Share `auth.user` with its `id`, as the starter kits do. Without it, call `native.offline.as(user.id)` on each page load, `native.navigation.reset()` after a login or logout, and `native.forgetPages()` on logout.
- Offline requests queued before this version have no owner. `native.offline.queued()` lists them as `failed`, and they aren't sent by themselves. Before you deploy, show failed requests in your app, with `native.offline.retry(id)`, which sends one as the present user, and `native.offline.forget(id)`.
- Add `lairport::idempotent` to your `web` middleware if a handler answers offline requests with a redirect, or can take longer than 15 seconds. Without it, a request that got a redirect does not count as sent in a sync, and is marked `failed`.
- Check `result.response.ok` when `native.offline.post()` answers `sent`, and tell the user to log in when a queued result's `reason` is `signed-out`.
- **Breaking:** When your user doesn't allow the camera or the photo library, `native.camera` and `native.gallery.save()` throw a `CameraError` with the code `permissionDenied`, where they gave `null`. Catch it, and keep the check for `null`, which means that they cancelled and which older apps still give for both.
- **Breaking:** Photos no longer hold the location they were taken at. If you read it, pass `keepLocation: true`.
- **Breaking:** `native.invoke()` rejects with a `NativeError`. Read `error.message` or `error.cause` where you compared a string. For a missing plugin, check `error instanceof UnsupportedError`, not the text.
- `native.biometrics.authenticate()` rejects when the app lacks the plugin, where it gave `false`. `native.push.register()` rejects after 15 seconds without an answer from the push service. `native.secureStorage.get()` on Android can reject for a moment: try again, and don't treat it as signed out.
- Store the `name` of a downloaded file, not its `path`, which iOS can change in an update. Delete each recording with `native.microphone.delete(recording.path)` once you have uploaded it, because the phone no longer clears them.
- `useNativeChrome()` and `native.chrome` describe the current page, so `chrome.tabs` is `false` on a page under no tab. A layout that shows your sidebar then does so in the phone app too. [Test the platform instead](https://docs.lairport.app/upgrading/#layouts-that-test-chrometabs).
- `ON DELETE CASCADE` no longer runs inside a SQLite migration. If a migration deletes parent rows, delete their child rows in it too.
- Your own `resources/native/offline.html` keeps its old script. To get the new one, move your file away, run `lairport install offline-page`, and make your changes again.
- Check your pages on an iPhone with large text, as they now follow the phone's text size. With a right to left language in `lang/`, such as `ar.json`, iOS also mirrors the header and tab bar.
- Keep your page's own Cancel button for the barcode scanner. Android and older iOS apps need it.

#### `lairport.toml`

- Deploy `lairport-laravel` 0.14 before you add a key that is new in this release. A server on 0.13 refuses to boot with a key it doesn't know.
- `server.url` and `dev.url` can't hold a user name or password, because the file ships inside the app. Remove them before you upgrade, and change that password if you have shipped a build with it.
- If `server.url` redirects to another host, such as from `acme.com` to `www.acme.com`, set it to the final address. Pages of another host show no tabs.
- If a form posts to another host, such as a payment page, add that host to `server.allowed_hosts`, or redirect to it. On Android, the browser now opens the address without what the form sent.
- If a plugin of your own reads the photo library on Android, set `photo_library = true` under `[android]`. `permissions.photos` no longer adds the Android permissions. If your app can't work without a camera, microphone, or GPS, name the feature in `required_features` under `[android]`.
- Move `NFCReaderUsageDescription` from `[ios.info_plist]` to `nfc` under `[permissions]`. An `app.id` with a Java keyword in it, such as `com.new.app`, is refused, also for a desktop app.
- If `lairport doctor` warns about your iOS version with Tailwind CSS 4, set `minimum_version = "16.4"` under `[ios]`. Phones on iOS 15 to 16.3 then keep the version they have.
- `ipad = false` under `[ios]` is a choice for before your first release. Apple refuses an update that drops the iPad.

#### Your Rust Code

- **Breaking:** `push::Device`, `PushMessage`, `PushSettings`, `DeviceGone`, `Platform`, `Native`, and `Chrome` can get new fields and variants in later versions. Replace `push::Device { token, platform }` with `push::Device::new(token, platform)`, build a message with `PushMessage::new()`, and add a `_` arm to a `match` on `Platform`.
- Sending the same `PushMessage`, or a clone of it, again within an hour skips the phones it reached. Make a new message for a new push.
- If your server only decodes the ID token from `native.oauth.signIn()`, anyone can log in as anyone. Verify it with `lairport::oauth::IdTokenVerifier`, and pass a nonce from your server.
- `lairport::native` also lets the desktop app in. Use `lairport::phone` for a route that needs a phone.
- Idempotency keys saved before this update belong to the session, so a retry that crosses your deploy can run once more.
- On the desktop, `get_webview_window("main")` is `None` in your app's own `setup` and in `RunEvent::Ready`. To change the window as it opens, [register a small plugin](https://docs.lairport.app/desktop-apps/#changing-the-window-from-rust) with `on_window_ready`. If you register `tauri-plugin-window-state` yourself, remove that line.
- Code that compares the whole user agent marker needs to allow for its new parts, as in `Lairport/1.2.0 (ios; header; tabs; actions; lairport/0.14.0)`.

#### Old Android WebViews and Test Builds

- On a phone with a very old Android System WebView, your pages work but can't use device features until the user updates it. The app asks them to.
- Development and Preview builds no longer show the secrets, SQLite data, and queued requests they stored before. Sign in again. Store builds keep theirs. In these builds, only the servers you open on the connect screen have native access.

#### Lairport Cloud

- API tokens with the Builds scope that you made earlier can still release to production. Replace them with a new Builds token, or with a Releases token for a job that releases. A server that only downloads paid plugins needs only a "Paid plugins only" token.
- `lairport login` ends after 180 days. Run it again now to get the token for Cargo that only downloads paid plugins.
- If a branch protection rule requires the `Lairport Cloud` check, require the new names, such as `Lairport Cloud / com.acme.notes / Nightly`. The old name goes on in 0.14, for the first automation on a commit, and stops in the version after it.
- Cloud builds make no `.msi`. Share the `-setup.exe` instead.
- To send a staging build to production, name its profile with `--profile staging`. If you stored an upload key for a staging app ID, that app's next cloud build is signed with it, and phones that have the old staging app must uninstall it first.
- If your `.npmrc` or `.yarnrc.yml` holds a token, cloud builds no longer get the file. Write `${NPM_TOKEN}` in its place, and set `NPM_TOKEN` with `lairport environments set`.
- `paths` and `ignore_paths` need 0.14 on your server and for everyone on the app. If you set them and have a `lang` folder, add `"lang/**"`.

#### Starter Kit Fixes to Copy

`lairport init` doesn't change an app you already made. To get these fixes in yours:

- In `src/http/handlers/auth/sessions.rs`, replace the `rate_limit` calls with `auth.attempt(&form.email, &form.password).remember(form.remember).throttle(Limit::per_minute(5)).await?`. Wrong passwords sent at the same moment were all checked before.
- Add `#[transform(lowercase)]` above `#[validate(...)]` on the email field in `sessions.rs`, `registrations.rs`, `password_reset_links.rs`, `password_resets.rs`, and `settings/profile.rs`. **Before you deploy that, lowercase the emails you already store, or those users can't log in.** First look for accounts that differ only in case: `select lower(email), count(*) from users group by 1 having count(*) > 1`. Merge or rename them, then run `update users set email = lower(email)` in a migration.
- To keep people logged in after they register in the app, take `form: ValidRequest<Registration>` in `registrations.rs`, add `use lairport::NativeRequest as _;`, and log in with `auth.login(&user).remember(form.request().is_native_app()).await?`. In `Login.tsx`, set `defaultChecked={usePage().props.native?.is_app ?? false}` on the "Remember me" checkbox.
- To send a content security policy, add `lairport::content_security_policy` to the `web` group in `src/app.rs`, and `nonce="{{ csp_nonce() }}"` to the inline scripts in `resources/views/app.html`. Remove `media="print" onload="this.media='all'"` from the font link there, or the policy keeps your font from loading.
- To show an error page in place of a blank screen, copy `error-boundary.tsx`, `Error.tsx`, and the changes in `app.tsx` from a new app.
- For large text in the hybrid kit, change `h-9` and `app:h-11` to `min-h-9` and `app:min-h-11` in `components/ui/button.tsx` and `input.tsx`, and remove `whitespace-nowrap` from the button.
- For forms through `lairport dev --tunnel`, add `if config.app.env.is_local() { middleware.trust_proxies(["127.0.0.1", "::1"]); }` to `.with_middleware(|middleware, config| ...)` in `src/app.rs`.
- To stay on one version of shadcn's UI SDK while it is in beta, set `@ui-sdk/core` and `@ui-sdk/react` to `0.1.0-beta.26` in `package.json`.
- If you copied the logout form of the Receipts example, change its `onSubmit` to `onStart`. Inertia's `<Form>` never calls an `onSubmit` of your own, so the phone stayed registered for push.
- If you made an app with `LAIRPORT_PREVIEW_NATIVE_KIT`, take the kit's screens from a new app, with the new `Screens.kt` and `Screens.swift` and the files beside them, and `src/http/handlers/dashboard.rs`. Give each screen of your own a type for its props: `props.text()` is gone. For a list that uses `inertia::scroll` with numbered pages, such as the kit's notes, add `.match_on("data.id")` to its prop, so a new row doesn't repeat another.

### Added

#### Native Screens

- Native screens, in alpha: a `[[rules]]` entry with `presentation = "native"` shows your own SwiftUI or Compose screen for a page, drawn from the props its Inertia handler already sends. Each visit is still an Inertia visit, so the session, redirects, validation errors, the header, the tabs, and Back need no API. A page with no screen, or with props that don't fit, opens as the web page. `lairport install native-screens` adds the two files that list your screens, and `lairport doctor` checks them. See [Native Screens](https://docs.lairport.app/native-screens/).
- A screen declares its props as a type, `screen<ReceiptProps>` in Kotlin and `screen(ReceiptProps.self)` in Swift. Its `navigator` visits, posts forms with files up to 10 MB in total, reloads some props, loads the next page of an `inertia::scroll` list, replaces a page, and says why a form failed. `FormErrors` shows the errors of fields the screen doesn't draw, with a button that opens the web page.
- `save_offline = true` on a rule keeps a native page's props on the phone, so its screen opens without a connection: the last 50 pages, for 7 days at most, deleted when the user logs out. With the `offline` plugin, a form on such a screen waits on the phone and goes out later. A form with files, or on a page that names no user, with `auth.user` or `native.offline.as()`, asks the user to connect first.
- `minimum_version` on a rule names the oldest version of your app that gets it, so you can deploy a rule for a new screen before everyone has updated.
- `lairport init --starter-kit=native` starts an app with native screens for login, registration, password reset, email verification, the dashboard, the settings, and notes, a small example of a real feature with its model, handlers, search, and tests.

#### The CLI

- `lairport upgrade` moves an app from any release since 0.5 to the version of your CLI. It raises the server crate, `@lairport/core`, and the plugins, writes the native files again, has your GitHub workflows install the same version, and lists the old `mobile` names left in your code. `--dry-run` shows the plan, and `--no-install` leaves out the package manager.
- `apps/native/.lairport-version` records the CLI version that made your native files, and an older CLI stops with `project::older_cli` in place of overwriting them.
- `lairport diff` says whether your changes since a release need a new build, or reach installed apps when you deploy. It compares with your newest `app-v*` tag, which `lairport submit --tag` makes, or with a commit you name. New apps run it on pull requests.
- `lairport dev ios android` runs several platforms at once, with one server and one Vite. `lairport devices` lists connected iPhones and iPads.
- `lairport build` keeps each finished phone build in `target/lairport/builds` with a record of its app ID, profile, server, version, and commit. `lairport submit` shows the record before it uploads, and takes `--profile`.
- `--build-number auto` uses one above the highest build number in Google Play or App Store Connect.
- `lairport builds` lists your cloud builds. `lairport builds follow <number>` picks up a build's log, download, and submission, and `lairport builds download <number>` downloads it again.
- `lairport build --cloud --dry-run` lists each file the upload would have. `lairport promote` and `lairport rollout` take `--dry-run` too, and `--json` gives every dry run's `steps`.
- `lairport submit ios` checks the `.ipa` before the upload, and `--no-wait` finishes without waiting for Apple. `lairport credentials` and `lairport doctor --release` take `--profile`, for a profile with its own `app.id`.
- `lairport sync --fresh` has the next `dev` or `build` make the Xcode and Gradle projects again, such as after an Xcode update.
- `lairport dev` and `lairport build` keep their output in `target/lairport/logs`, without passwords or tokens.
- `lairport doctor` compares the versions of all your app's parts, and checks your server's build, Vite's file access, `lairport::idempotent`, your plan for paid plugins, and Rust. With `--release` it also checks your live server, the routes of your tabs, and what App Review and Google Play ask of your app.
- `lairport install push-notifications` writes the server side of push: a migration, a model, the handler that saves a phone, and the listener that deletes a phone that is gone.
- `lairport init` finishes a run that stopped halfway, and writes a second workflow, `lairport-android.yml`, that builds a debug APK when a native file changes and once a week.

#### Pages and `@lairport/core`

- `native.supports('camera')` says whether the installed app has a plugin, a method, or a command of yours. It is `false` in apps built before 0.14. `native.app.atLeast('1.4.0')` works in every app you have released, and `native.app.info()` gives the versions for a support form.
- Typed errors: `NativeError`, with a `code`, the `plugin`, and the `cause`, and `UnsupportedError`, `CameraError`, `BrowserError`, `ShareError`, and `PushError`. See [Handling Errors](https://docs.lairport.app/js-adapter/#handling-errors).
- `<NativeHeader>` in `@lairport/core/react` and `@lairport/core/vue` puts a page's buttons and menu items in the native header.
- On iOS, a swipe from the edge of the screen goes back, and on both phones a new page slides in, unless the phone is set to reduce motion.
- A form that can't be sent stays on screen with a message. The `lairport:form-failed` event lets you show your own.
- When the phone closed your app in the background, it opens again on the page the user left, for 30 minutes.
- `native.offline.retry(id)`, `clear()`, and `as(user)`. A queued result has a `reason`, a request has an `owner`, and `sync()` and `onSync()` name the request that blocks the others.
- `as: 'path'` in `native.camera` and `native.gallery` keeps a photo or video on the phone, to upload by its path, so a long video no longer has to fit in memory. `native.camera.restored()` gives back what the user took when Android closed your app behind the camera, and `checkPermissions()`, `requestPermissions()`, and `onFailed` are new.
- `native.files.download()` and `upload()` take a `signal` to cancel, and `download()` takes `resume` and `overwrite`. `native.files.delete()` deletes one of the app's files. The new `lairport-transfer` plugin, which any Tauri 2 app can use, does the work.
- `native.share()` takes files by path or name. It and `native.gallery.save()` also take what `as: 'path'` gives, and keep its `name`. `native.microphone.recordings()` and `delete()` manage the recordings the phone still has.
- `native.browser.open()` takes `toolbarColor` and `colorScheme`, and `native.browser.close()` closes the page on iOS.
- `native.screen.keepAwake()` and `allowSleep()`, `native.push.registerWith('/devices')`, a `timeout` for `native.scanner.scan()`, and Touch ID in the Mac app with `native.biometrics`.
- `native.biometrics.verify()`, `native.biometricLogin.enableResult()`, and `loginResult()` say why a check failed. `native.biometricLogin.login()` can check the login with your server, and `account()` names whose login it is.
- `native.oauth.signOut()`, `pendingResult()`, for a sign-in that ended after Android restarted the app, and `https` redirects with `redirectUri({ https: true })`, on iOS 17.4 or later.
- `native.db.use(name)` opens a SQLite database for each person who shares a phone, and `native.db.wipe()` deletes the current one. `migrate()` takes `{ newer: 'throw' }`.
- `--lairport-text-scale` in your CSS is the phone's text size.

#### Plugins

- 15 more of Tauri's plugins, all alpha: `fs`, `http`, `log`, `sql`, `stronghold`, and `websocket` on every system, `nfc` on phones, and `autostart`, `cli`, `global-shortcut`, `persisted-scope`, `positioner`, `process`, `shell`, and `updater` on the desktop. Your pages use them through `native`, such as `native.sql.open('notes')`, `native.nfc.scan()`, or `native.updates.check()`, and each checks what a page asks for. [Native Plugins](https://docs.lairport.app/native-plugins/#available-plugins) lists every plugin.
- `[plugins.custom.<name>]` adds any other Tauri plugin, from crates.io, Git, or a folder in your project. See [Writing Your Own Plugins](https://docs.lairport.app/custom-plugins/).
- `lairport install updater` makes the key that signs your desktop app's updates, and `lairport build desktop` then writes the files to deploy. Back up `~/.lairport/updater`, because installed apps take only updates signed with that key.
- `@lairport/plugin-device`, the device plugin's own JavaScript package.
- Each paid plugin has a README, and comes with its license, the [Lairport Premium Plugin License](https://lairport.app/premium-license/). After a plan of 12 months in a row, you keep the versions from your plan with no end date. A shorter plan gives you 30 days after it ends.

#### `lairport.toml`

- `[app] minimum_version`, with the `lairport::minimum_version` middleware, asks people on an older version to update. It works for apps already in the stores.
- `[server] next_url` keeps your app working while your site moves to a new domain, and `blocked_commands` names commands of yours that pages may not call.
- iOS apps have a privacy manifest. Add to it under `[ios.privacy]`. `[ios.entitlements]` adds any entitlement, and `app_store_id` links to your app in the App Store.
- `[desktop]` sets the window's first size, and `[desktop.windows]` signs the Windows app. The desktop app also opens where the user left it, zooms, and has a Go menu on macOS.
- `resources/native/android/manifest.xml` and `build.gradle.kts` add your own entries to the Android app.
- `credentials = false` under `[deep_links]` keeps the Android app from using your site's passkeys and saved passwords.
- The app's own text, such as tab titles, buttons, and the offline page, follows the phone's language, from your `lang/*.json` files.
- `paths` and `ignore_paths` under `[[cloud.automations]]` choose which pushes start a build.
- Five more icons for tabs and menus: `check`, `edit`, `filter`, `share`, and `trash`.

#### Your Server

- `lairport::oauth::IdTokenVerifier`, with the `oauth` feature of `lairport-laravel`, checks the ID token of a sign-in on your server.
- The `lairport::content_security_policy` middleware sends a policy that keeps a script someone puts on your page from running. New apps from a starter kit use it.
- `request.is_phone_app()`, `request.native_app_at_least("1.4.0")`, and the `lairport::phone` middleware. The `native` prop has `lairport_version` and `chrome.actions`.
- `PushMessage` has `ttl`, `collapse`, `channel`, and `sound`, and `apns` and `fcm` for every other setting.
- `LAIRPORT_PROFILE=staging` has your staging server answer for the staging app in the files that phones check.

#### Lairport Cloud

- Invite people to your account as owners or members, belong to several accounts, and move an app between accounts you own.
- API tokens for releases, or for paid plugins only. Builds and submissions name the token that started them.
- A build uses the Lairport version your app names. Cloud keeps two minor versions.
- A push that can't start a build, such as when you are out of credits, fails its check on GitHub with the reason. Without a matching file in `paths`, it gets a skipped check and uses no credits.
- Build logs show `***` in place of your environment's secrets, and downloads come with their SHA-256.
- An owner can turn the agent off for the account, and gets an email when a signing key is deleted or downloaded.

#### Guides

- New guides: [Updating Installed Apps](https://docs.lairport.app/updating-installed-apps/), [Native Screens](https://docs.lairport.app/native-screens/), [Writing Your Own Plugins](https://docs.lairport.app/custom-plugins/), [Releasing Web and Native from One Repository](https://docs.lairport.app/releasing-web-and-native/), [Crash Reporting](https://docs.lairport.app/crash-reporting/), [Local Databases](https://docs.lairport.app/local-databases/), [Network Requests](https://docs.lairport.app/network-requests/), [NFC Tags](https://docs.lairport.app/nfc/), [Logging](https://docs.lairport.app/logging/), [Desktop Plugins](https://docs.lairport.app/desktop-plugins/), [Purchases](https://docs.lairport.app/purchases/), and [Social Sign-In](https://docs.lairport.app/social-sign-in/).
- [App Store Readiness](https://docs.lairport.app/app-store-readiness/) is a checklist for both stores, and [Releasing from GitHub Actions](https://docs.lairport.app/releasing-to-the-stores/#releasing-from-github-actions) has a workflow that builds and uploads your apps when you push a tag. Its iOS job has not run with a real Apple account.

### Changed

- Offline requests go out by themselves when the app starts, comes back, or gets its connection back. `native.offline.post()` queues a request the server can't take now, such as a 401, a 429, or any 5xx, where it answered `sent` and lost the data. It refuses files.
- After a form, Back in the app asks your server for the page again, so a list no longer shows what the user just deleted. It works on phones and the desktop, also in installed apps, when your layout imports from `@lairport/core/react` or `@lairport/core/vue`. A browser keeps Inertia's own Back. Turn it off with `native.navigation.refreshOnBack(false)`, or pass a function to leave out single pages, such as one with a long list. See [Going Back After a Form](https://docs.lairport.app/navigation/#going-back-after-a-form).
- On Android, Back past a form's own page returns to the list where the user left it, with its rows loaded again. Before, the list opened anew at its top, also when `native.navigation.refreshOnBack` left it out. After a tab switch, Back shows the page before as the user left it too. On iOS, Back past a form's page still opens the list anew.
- A haptic, a screen lock, or `native.setTheme()` does nothing in an app without it, and a toast or action sheet shows in the page. Before, they rejected and could break a form in an older app.
- On iOS, `native.scanner.scan()` covers the page with the camera and has its own Cancel button.
- `native.files.download()` on the desktop saves `report (1).pdf` when the name is taken, in place of replacing the file.
- On Android, a HEIC photo from the photo library comes back as a JPEG, as on iOS. `quality` defaults to `1` without `maxSize`.
- Recordings stay in the app's data folder until your app deletes them, and on Android they and downloads are no longer in the user's backups.
- `native.privacyScreen.lockAfter()` and `lockAfterIdle()` also block screenshots and hide the app in Android's app switcher.
- A link that your proxy answers with a 502, 503, or 504, such as during a deploy, opens the offline page. Your app's own error page still shows.
- The app keeps the last `[[rules]]` from your server for its next launch, and asks for them again when the user comes back after an hour. On Android, Close and a tap above a sheet close the whole sheet.
- Pages of a host in `server.allowed_hosts` show the header with Back, but no tab bar or menu. On iOS, a page can embed any host in an iframe without listing it there.
- `lairport::idempotent` keeps responses to offline requests for 7 days, and the redirect of an Inertia form. Other responses are still kept for 24 hours.
- Push goes to 8 phones at a time. When only Firebase or only Apple is set up, the other platform's phones are skipped and the missing `.env` key is reported.
- In production, a `lairport.toml` your server can't use no longer stops it. The log says why, and your website runs. Elsewhere it still stops the boot.
- `lairport-laravel` accepts every Laravel Rust from 0.2 up to 1.0, so a new minor version no longer waits for a Lairport release.
- Plugins are pinned to the versions tested with this release, and `lairport sync` raises older ones. The free alpha plugins use an exact version.
- `lairport dev` listens on `127.0.0.1` when no phone needs the network, prints one QR code, and refuses a second run for the same platform. `lairport dev ios` opens your connected iPhone, or else a simulator.
- A failed build shows its last error lines and the fix for seven common causes. Ctrl+C at a prompt exits with 130.
- `lairport agent pull` merges the agent's changes with commits you made since, and writes nothing when a file conflicts.
- Your editor marks unknown keys and bad values in `lairport.toml`, and `lairport config check` reports every mistake in every profile at once.
- `lairport init` sets `minimum_version = "16.4"` under `[ios]` in new apps, which Tailwind CSS 4 needs, and suggests `com.acme.mobile` for a package named `app`. The starter kits need Laravel Rust 0.5.
- The starter kits keep people logged in on the phone, never show the web sidebar there, and show an error page in place of a blank screen. The agent skills are shorter, with references for each subject.
- Lairport Cloud refunds failed builds up to 10 times a day, and up to 60 build minutes a day on Free, 120 on Starter, and 360 on Pro. Failures on our side are always refunded. Failed and canceled agent reviews count toward the free ones, and agent runs have a daily limit by plan.
- A newer push cancels and refunds an automation's older builds of that branch that are still in the queue. Each branch has its own compile cache, so its first build is slower.
- After your plan ends, your apps and web deploys still download the paid plugin versions published before that date.

### Fixed

#### Pages and the App

- On Android, a page that uses `native.files` as it loads no longer freezes the app.
- On Android, a page has the focus from the start and in a sheet, so its toasts close by themselves. Before, that took a tap on the page.
- A deep link that started the app opens its page again when you follow it a second time. Before, the second time did nothing.
- A deep link opens its page in Lairport Preview and in development builds, on the server you opened last. When the link starts the app, the connect page asks first. Before, the link did nothing.
- One offline request that always gets a `500` no longer blocks the queue: after 8 in a row, over at least an hour, it is marked `failed`. A handler that answers with a redirect no longer runs again on every sync, and a request survives the app closing during a slow send.
- After a logout, or a login as another user, tabs open their own page, not the last user's. Back skips pages you replaced, and closing a sheet returns to the page under it.
- A tab such as `/{household}` no longer takes the pages of `/settings`. The more exact tab wins.
- A `router.reload()`, poll, or prefetch that fails no longer replaces a half-filled form with the offline page. On iOS, connection errors that left a blank screen open the offline page.
- On Android, a page that keeps crashing, or a rule pattern the phone can't read, no longer stops the app at each launch.
- On iOS, reading a barcode no longer hangs the app by default, `native.dialog` shows in release builds, haptics run on the main thread, and pages follow the phone's text size. The app asks your server for the start page once, not twice.
- `native.dialog.confirm()` with only a `cancelLabel` resolves `true` when the user presses OK.
- On Android, opening the share sheet, the camera, or the in-app browser while another is open is refused with `busy`, in place of a call that waits forever.
- One photo that can't be read no longer loses the others your user picked, and picking many photos uses less memory.
- On iOS, a recording pauses the audio of `native.media` and no longer ends its session. A recording that runs when the phone closes the app is kept.
- On iOS, `--keyboard-inset` is right in an app with a native tab bar.
- `native.keyboard.onChange()`, `native.media.onChange()`, and the microphone's listeners no longer leave a native listener behind on each visit.
- TalkBack stays inside an open sheet, and VoiceOver names the header's Back button.
- The macOS app downloads a link to a file, prints, and shows the offline page when it starts without a connection.
- Google Play no longer hides an app that asks for the camera, microphone, or location from devices without that hardware, and `permissions.photos` no longer adds permissions that Google Play restricts.
- On Android, a link to a file, such as a CSV export, saves it in Downloads and sends the page the `lairport:download` event, as in the desktop app. Before, the tap did nothing.
- On Android, a file field opens its picker again after a page loaded behind an open picker, such as from a notification or a reload by Vite. Before, no file field worked until the app restarted.
- A page that can't load although the server answers, such as one that redirects to itself, no longer says "You're offline". The offline page has its own text for it, and the phone's log names the reason.
- The offline page returns once the server is back, also when a server without `lairport-laravel` sends a `Cross-Origin-Resource-Policy` header. Before, only a restart of the app helped.
- On Android, Back no longer goes round in a loop between two pages when one of them is a `<dialog>` with its own URL that visits the other as it closes. When Back opened that page and the user hasn't touched it since, the next Back goes one page further back.
- On Android, Back closes the dialogs and menus of packages such as Radix, also when they are plain elements and not a `<dialog>` or a popover. Before, Back left the page while one was open.

#### Paid Plugins

- A SQLite migration that rebuilds a table no longer deletes the rows that point at it, and one that leaves rows pointing at missing ones is rolled back.
- `secure-storage` on Android keeps a secret when the phone's Keystore fails for a moment. On iOS, it and `biometric-login` keep what they stored when iOS starts the app before the first unlock.
- On Android, cancelling `native.biometricLogin.enable()` no longer deletes the login that was already protected.
- An OAuth sign-in on Android goes on when the user taps the app's icon, or when Android stops the app meanwhile.

#### Your Server

- `lairport::idempotent` finishes a handler when the phone disconnects, never starts a slow one twice, and accepts the same files again without a `422`.
- A wrong `APNS_PRODUCTION` no longer makes your server forget valid iPhones: it tries the other environment and logs a warning. iPhones it deleted come back when the app registers again.
- A queued push that is tried again no longer goes to phones that already got it, and a failed sign-in to Firebase no longer keeps iPhones from their push.
- A key in `lairport.toml` that your server's version doesn't know is left out with a warning, and no longer stops the server.

#### The CLI

- `lairport doctor` accepts a server that takes the paid plugins from a folder that `cargo vendor` made.
- The rules that `lairport init --starter-kit=native` writes pass the app's own `npm run check`.
- The Android workflow also runs for a change in `lang/`. In an app you already have, add `lang/**` to the `paths` of `.github/workflows/lairport-android.yml`.
- `lairport submit android --build 8 --dry-run` no longer sends the build. `lairport submit` no longer uploads a staging, debug, or development build because it is the newest file, and store builds stop when `server.url` is any local or private address.
- `lairport build --profile staging` puts your files back when it ends, so a staging app ID is no longer committed by accident. An interrupted write no longer leaves half a file.
- `lairport init` works in a project that has its own `crates/shared`, and never writes in it. `init --force` and `--starter-kit` no longer replace work you haven't committed.
- `lairport sync` no longer removes a Tauri plugin crate you added yourself.
- `lairport dev` stops what it started after Ctrl+C, a closed terminal, or a crash, and never another program. It forwards the ports of a phone again after its cable is reconnected.
- `lairport dev ios` lets an iPhone with iOS 17 or later load the app from your computer, and no longer repeats Tauri's device prompt forever.
- Uploads and cloud builds go on after a dropped connection. Starting a cloud build again after one no longer charges a second build, and a server that stops answering ends in an error, not an endless wait.
- `lairport submit ios` no longer fails when Apple takes longer than 20 minutes, and gives your TestFlight groups the build it uploaded.
- `lairport doctor` checks the Java that Gradle uses, and `lairport verify` no longer deletes a folder it didn't write.
- `lairport build <platform> --cloud` names every Cargo path that leaves your app's folder before it uploads.

#### Starter Kits

- The login limit holds when many requests arrive at once, and shows its message under the email.
- `Taylor@Laravel.com` and `taylor@laravel.com` are one account.
- Pages work with the phone's text at 200 percent, open dark without a light flash, and reload once when a deploy removed one of their scripts. The web font no longer keeps the first page waiting on a slow network.

#### Lairport Cloud

- One push builds each automation once, a slow fetch from GitHub no longer loses a build, and a trigger URL builds only commits on the automation's branch.
- Builds and submissions that got stuck end by themselves. A build you canceled is no longer submitted, and a build that is already on Google Play goes to a second track without a second upload.
- A build whose profile has its own `app.id` goes to its own app on Google Play.

### Security

- Offline requests are sent only as the user who made them. Before, requests queued on a shared phone could be sent as the next user to log in. Your next deploy fixes this in installed apps.
- With `transfer = true` or `store = true`, a script on your page could read or replace files outside the app's own. `native.files` could also reach the app's cookies, preferences, and databases. This is fixed in the app, so release a new build.
- On a phone with a very old Android System WebView, an iframe from another website could call native code as if it were your page.
- In Lairport Preview and development builds, a website that a link led to could call native code.
- `lairport dev` no longer serves your Rust source, `lairport.toml`, databases, signing keys, and logs to your network through Vite, and no longer opens your server and Reverb to the network when no phone needs it.
- Cargo gets a token that only downloads paid plugins, and only for Lairport's own registry. Before, it got the token that can do everything in your account.
- Cloud uploads leave out more files that hold secrets, such as `.pfx` files, SSH keys, `.netrc`, Google service account keys, and an `.npmrc` with a login in it.
- `lairport agent pull` refuses changes to Git's own folder and changes that leave your app's folder. Agent runs no longer get variables that change how a shell, Git, Node, or npm starts.
- `lairport verify --login` no longer writes the password to `target/`, and `PushSettings` no longer prints your Firebase and Apple keys in its `Debug` output.
- The privacy screen stays locked after a force quit, and covers dialogs and action sheets. On Android, other apps can no longer control the media player or read the address it plays.
- Biometric login checks the server of the page that is running, so a page that starts to open another server can't ask for that server's login.
- On Lairport Cloud, a build of another branch, an upload, or an agent run can no longer change the compiled code that a Google Play bundle reuses.
- To report a vulnerability in private, use the security policy on GitHub.

## [v0.13.1](https://github.com/lairport/lairport/compare/v0.13.0...v0.13.1) - 2026-12-22

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.13.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.13.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.5.0 came out on 22 December work with Lairport again. `lairport-laravel` accepts `laravel-rust` 0.2, 0.3, 0.4 and 0.5, and `lairport init` and `doctor` accept the same versions. Before, `init` stopped with "this app uses laravel-rust 0.5, which came out after this lairport". Apps on 0.2, 0.3 and 0.4 stay where they are.

## [v0.13.0](https://github.com/lairport/lairport/compare/v0.12.2...v0.13.0) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.13.0. New free plugin `lairport-media` 0.1.0-alpha.1, with its JavaScript package `@lairport/plugin-media`.

### Upgrading

- Install the new CLI with `cargo install lairport`. In your app, change the `lairport` dependency's version to `"0.13"` in `Cargo.toml`, run `cargo update -p lairport-laravel`, and install `@lairport/core@^0.13.0`. Run `lairport sync` before rebuilding to pick up the new file commands.

### Added

- `native.files.move(from, to)`, `copy(from, to)`, and `list(folder)` move, copy, and list the app's own files: documents (where `download` saves), app data, the cache, and Downloads on the desktop. A bare name means a file in documents, any other path is refused, and an existing file is replaced only with `{ overwrite: true }`. Run `lairport sync` to add it.
- `native.media` plays audio that keeps playing in the background, such as podcasts, music, and audiobooks, with play, pause, and seek on the lock screen and in the notification. `media = true` adds the new free plugin `lairport-media` (MIT or Apache-2.0), which plays through Media3 on Android and `AVPlayer` on iOS, pauses for phone calls and unplugged headphones, and adds the `audio` background mode to the iOS app. In a browser and the desktop app it plays through an `<audio>` element. Any Tauri 2 app may use it through `@lairport/plugin-media`. See [Playing Media](https://docs.lairport.app/media/).
- The agent's review in Lairport Cloud gives every page and form in `src/routes/` a verdict: open as a sheet, no header, pull to refresh or not, an offline form, SQLite, leave as is, or a native screen later. Pick rows in the review's Routes table and they apply as one page rules, `offline`, or `sqlite` suggestion. `mobile-suggestions.json` gains a `routes` list and stays version 1.

## [v0.12.2](https://github.com/lairport/lairport/compare/v0.12.1...v0.12.2) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.12.2` in your app.

### Fixed

- On Android, the bars behind the status bar and the navigation bar take the connect page's own color, so Lairport Preview's navy introduction no longer sits between two white bars. A server's pages get your app's colors back. Run `lairport sync` and rebuild a development build to pick it up.

## [v0.12.1](https://github.com/lairport/lairport/compare/v0.12.0...v0.12.1) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.1, with the new JavaScript packages `@lairport/plugin-microphone` and `@lairport/plugin-review` 0.1.0-alpha.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.12.1` in your app.

### Added

- `@lairport/plugin-microphone` and `@lairport/plugin-review` 0.1.0-alpha.1, the microphone and review plugins' own JavaScript packages, so any Tauri 2 app can use them without `@lairport/core`. Each crate's README shows how.

### Changed

- The connect page that Lairport Preview opens counts the live demo's 32 native features, with the microphone, the store review prompt, and saving photos.

## [v0.12.0](https://github.com/lairport/lairport/compare/v0.11.1...v0.12.0) - 2026-12-18

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.12.0. New free plugins `lairport-microphone` and `lairport-review` 0.1.0-alpha.1, and `lairport-camera` 0.1.0-alpha.3.

### Upgrading

- Install the new CLI with `cargo install lairport`. In your app, change the `lairport` dependency's version to `"0.12"` in `Cargo.toml`, run `cargo update -p lairport-laravel`, and install `@lairport/core@^0.12.0`. Run `lairport sync` before rebuilding to include the new native plugins and photo-saving permission. `sync` keeps the version of a plugin your app already has, so with the `camera` plugin on, also run `cargo update -p lairport-camera`, or `native.gallery.save` is missing from the app.

### Added

- `native.microphone`, with `microphone = true` under `[plugins]` or `lairport install microphone`, records from the microphone as AAC in an `.m4a` file: `start()`, `pause()`, `resume()`, and `stop()`, which resolves the recording's `path`, `name`, `type`, `duration`, and `size`, and a `file()` to post with Inertia. `onLevel(callback)` hears the level from `0` to `1` for a meter, and `onInterrupt(callback)` hears a phone call or another app pausing the recording, which `resume()` carries on. It needs `[permissions] microphone`, and refusals throw a `MicrophoneError` with a `code`, such as `permissionDenied`. In a browser and the desktop app it records with `getUserMedia` and `MediaRecorder`. It comes from the new free plugin `lairport-microphone` 0.1.0-alpha.1, licensed under MIT or Apache-2.0.
- `native.review.request()`, with `review = true` under `[plugins]` or `lairport install review`, asks the store for its own review prompt: Google Play's in-app review card on Android and StoreKit's rating prompt on iOS. Neither store says whether the prompt appeared, so the call resolves once the app has asked, and in a browser and the desktop app it resolves at once. Both stores limit how often the prompt shows, so ask after a good moment, such as a finished order, never from a button. It comes from the new free plugin `lairport-review` 0.1.0-alpha.1, licensed under MIT or Apache-2.0.
- `native.gallery.save(file)` saves a photo or video to the phone's photo library: a `File` or `Blob` from your page, or the `path` of a file `native.files.download` saved. It resolves where the file went, or `null` when your user doesn't allow it, and in a browser and the desktop app it downloads the file instead. It needs the new `[permissions] save_photos`, which `lairport install camera` now adds: iOS shows it when asking to add photos, never to read them, and Android 9 and earlier ask for storage. Android 10 and later ask for nothing. It comes from `lairport-camera` 0.1.0-alpha.3.

### Fixed

- The `[deep_links]` check in `doctor --release` and after each send passes when every host's live `assetlinks.json` lists Google Play's keys, whoever serves it, instead of asking for them in `android_fingerprints`. Lairport Cloud keeps every app signing key Google Play reports, and never drops one it read before.

## [v0.11.1](https://github.com/lairport/lairport/compare/v0.11.0...v0.11.1) - 2026-12-16

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.11.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.11.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.4.0 came out on 16 December work with Lairport again. `lairport-laravel` accepts `laravel-rust` 0.2, 0.3 and 0.4, and `lairport init` and `doctor` accept the same versions. Before, `init` stopped with "this app uses laravel-rust 0.4, which came out after this lairport". Apps on 0.2 and 0.3 stay where they are.
- `lairport::idempotent` leaves Precognition checks alone. On `laravel-rust` 0.4, a route marked `precognitive()` runs its middleware for a live validation check, and a check that carried the same `Idempotency-Key` as the form's real submission was kept and replayed in its place, so the submission appeared to succeed without saving anything.

## [v0.11.0](https://github.com/lairport/lairport/compare/v0.10.0...v0.11.0) - 2026-12-14

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.11.0.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app, set the `lairport` dependency's `version` to `"0.11"` in `Cargo.toml`, or in `[workspace.dependencies]` for a virtual workspace, since `cargo update` stays on 0.10. Then run `npm install @lairport/core@^0.11.0` and `lairport sync`.
- The built-in `preview` profile is now `staging`. Point your staging server at the `lairport/staging` branch, or it stays on the last agent run from before. The test app's ID is now `<app.id>.staging`, so it installs as a second app: ask your testers to install it and remove the old one. With push notifications, add an Android app with the new ID to your Firebase project and save the new `google-services.json` in `resources/native`.
- With `deep_links.android_fingerprints` set, the `assetlinks.json` your server serves now also lets the Android app use your site's passkeys and saved passwords. An app signed with any key you list there gets that access, so list only the keys of your release builds.
- Push notifications in `lairport-laravel` are now its default `push` feature. If your app turns off the crate's default features and sends push, add `features = ["push"]` to its `lairport` dependency.

### Added

- Passkeys work in the Android app: your pages can create and sign in with your site's passkeys, on phones whose WebView supports them. The `assetlinks.json` that `lairport-laravel` serves now lets the app use your site's passkeys and saved passwords, so serve it from your sign-in domain with `[deep_links]`.
- `lairport init` adds Lairport to an app that is a member of a larger Cargo workspace. It adds `lairport-laravel` to the app's own `Cargo.toml` and `apps/native` and `crates/shared` to the parent workspace's members, and `doctor` reads the parent workspace. An app without a `package.json` gets one with `@lairport/core` and the Tauri CLI.
- `lairport verify --login-path /auth/sign-in` logs in on a page other than `/login`. `verify` skips `npm run build` when your app has no `build` script, such as one whose pages come prebuilt in a crate.

### Changed

- The built-in `preview` profile is now `staging`, so it isn't confused with the Lairport Preview app. Agent runs push their steps to `lairport/staging` and build their APK as `<app.id>.staging`, named `<app.name> Staging`. `preview` still works as its old name in `lairport profiles`, `--profile`, `[profiles.preview]`, and the dashboard. Point your staging server at the `lairport/staging` branch.
- The `building-native-apps` skill shows how a page offers its web version of a feature that exists only in the app, since those calls resolve `null` or `false` in a browser. `lairport sync` updates it.
- `lairport docs` outside an app prints the address of the online docs instead of failing.

### Fixed

- On Android, swiping down a page's own sheet, such as a modal `<dialog>` or a popover from a package like Inertia Modal, no longer also pulls to refresh and reloads the page beneath. A page that opens in a native sheet shows its own title in the sheet's bar.
- On Android, Back closes the menus and sheets that packages such as Radix open as manual popovers, letting the package animate them closed, and pull to refresh leaves them alone. Toast stacks stay out of the way of both.
- `lairport dev --tunnel` shows its address only once cloudflared has connected, so the QR code no longer opens a tunnel that isn't ready, and it tries again over HTTP/2 when QUIC is blocked. With `--no-server`, it reminds you to restart your server with the tunnel's `APP_URL`.
- `lairport build android --apk` warns when the APK is unsigned, which Android won't install, and names the ways to sign it.

## [v0.10.0](https://github.com/lairport/lairport/compare/v0.9.1...v0.10.0) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.10.0, with the paid plugins `lairport-biometric-login`, `lairport-offline`, `lairport-privacy-screen`, `lairport-secure-storage`, and `lairport-sqlite` at 0.1.1.

### Upgrading

- Run `cargo install lairport` for the new CLI, then set the `lairport` dependency's `version` to `"0.10"` in your app's `Cargo.toml`, since `cargo update` stays on 0.9. Run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.10.0`. With paid plugins, also run `cargo update` for each one you use.

### Added

- `lairport dev` prints a second QR code, which opens the app in Lairport Preview, or offers to install Preview first.
- Releases on Google Play after the upload: `lairport promote 42 --to production` releases a version code Lairport Cloud sent on another track without building again, `--rollout 10%` on `build --cloud --submit`, `submit android`, and `promote` starts a staged rollout, and `lairport rollout production 50%` widens it, with `--halt`, `--resume`, and `--complete`. `--notes` and `--notes-file` add release notes in your store listing's language. The dashboard's Submissions page shows each release's review state and notes with a Promote button, and Destinations shows what's live on each track with rollout controls.
- Lairport Cloud reads Google Play's app signing key after the first send and shows it on the Signing page. `doctor --release` and each send check that every `[deep_links] hosts` link file lists it, and print the `assetlinks.json` to serve when it doesn't.
- The Android project asks Gradle to put the native libraries' symbol tables in release bundles. Correction: the bundles still have no separate symbols file, so Google Play can go on warning about debug symbols. [Crash Reporting](https://docs.lairport.app/crash-reporting/) shows how to make the file and upload it.
- Cloud bundles are numbered above the highest version code Google Play has for the app, and a `--build-number` Google Play already used is refused before the build is charged.

### Fixed

- `lairport build --cloud` stops before it uploads anything when a `path` dependency in one of the app's `Cargo.toml` files lies outside the app, which the cloud never receives, or when your plan doesn't include a paid plugin the app uses, so neither costs a credit.
- A new Google Play app's first bundle goes up from `build android --cloud --submit` like any other, with no hand upload in Play Console first.
- `doctor --release` fails only on what a release needs: the toolchain for building on this machine shows as warnings, it reads `target_sdk` from `lairport.toml` before the Android project is generated instead of skipping the check, and it lists the fixes `--fix` would run. `credentials android setup --separate` keeps the key of an app on another Play developer account in `~/.lairport/google-play/<app.id>.json`, which that app's uploads use first. A cloud command for an app Lairport Cloud doesn't have yet says which commands add it.
- `credentials android setup` waits while Google accepts a new key instead of asking you to invite the account again, says when Play has no app with your package name yet, and points to Users and permissions on the developer account page. The `releasing-to-the-stores` skill now covers Android developer verification, the whole Create app form, app content, the app signing key for deep links, version codes above earlier test builds, and reusing one service account for a second app.
- The paid plugins `lairport-privacy-screen` and `lairport-sqlite` 0.1.1 ship the code their docs describe. `lairport-biometric-login`, `lairport-secure-storage`, and `lairport-offline` also move to 0.1.1, with only their comments updated to the new names. privacy-screen 0.1.0 lacked the idle lock, so `native.privacyScreen.lockAfterIdle()` did nothing, and sqlite 0.1.0 still let page SQL `ATTACH` other files and change the schema. Run `cargo update -p lairport-privacy-screen -p lairport-sqlite` in your app.

## [v0.9.1](https://github.com/lairport/lairport/compare/v0.9.0...v0.9.1) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.9.1. The plugins keep their 0.9.0 versions.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.9.1` in your app.

### Fixed

- `lairport build --release` and `--aab`, locally and with `--cloud`, build an app with `[server] preview = true` for the stores again. 0.9.0 took it for a development build and stopped with `build::development_for_stores`. Only the `development` profile makes a development build, and a preview app gets the same production server checks as any store build.

## [v0.9.0](https://github.com/lairport/lairport/compare/v0.8.1...v0.9.0) - 2026-12-11

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.9.0, with the new free plugin `lairport-device` 0.1.0-alpha.1 and `lairport-keyboard` 0.1.0-alpha.3. The free plugins `lairport-browser`, `lairport-camera`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then set the `lairport` dependency's `version` to `"0.9"` in your app's `Cargo.toml`, since `cargo update` stays on 0.8. Run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.9.0`.
- The names from before Lairport 0.5 are gone. An app with `mobile.toml`, `apps/mobile`, or `resources/mobile` stops at every command but `lairport upgrade`, which renames them, and its server refuses to boot with only `mobile.toml`. The `mobile:*` Artisan commands, `MobileServiceProvider`, `lairport::mobile`, `Mobile`, `MobileRequest`, `MobileConfig`, the `mobile` Inertia prop, and `mobile`, `useMobile()`, `Mobile`, and `MobileProp` in `@lairport/core` are removed; [Upgrading](https://docs.lairport.app/upgrading/) lists each new name.
- Run `lairport sync` and rebuild your app so it has the native side of `native.app`, `native.toast`, `native.dialog.actionSheet`, and `native.screen`. An app synced with an older CLI throws an error that says so.

### Added

Everything in this section is Alpha.

- Destinations on Lairport Cloud: saved store targets, such as Google Play internal testing, each with the builds sent there. `lairport build android --cloud --submit="QA testers"` sends to one by name (a track name still works), `lairport submit android --build 9 --to "QA testers"` sends a cloud build you already made without downloading it, and `lairport destinations` lists, creates, and deletes them. Every destination uses your app's one Google Play service account. In the dashboard, the Destinations page sets them up, with a small mark for each one's store, and the Submissions page lists every build sent, filtered by destination. Earlier submissions appear under a destination for their track.
- `lairport credentials android setup` makes the Google Play service account that `submit android` and `build android --cloud --submit` upload with. Using the gcloud CLI, it creates a Google Cloud project, enables the Play Developer API, creates the account, and saves its key to `~/.lairport/google-play.json`. It then shows how to invite the account in Play Console, which only you can do, waits until the account can reach your app, and sends the key to Lairport Cloud when you're signed in.
- `resources/native/android/assets/` for files in the Android app's `assets` folder, such as the `adi-registration.properties` Google Play asks for when you register your package name. `sync` copies them into the Android project, reports a stale copy with `--check`, and removes a copy once you delete its file.
- The `releasing-to-the-stores` agent skill, which `init` installs and `sync` keeps current beside `building-native-apps`. It walks your coding agent from no store accounts to `lairport build android --cloud --submit`: the Play account, upload key, first upload and package ownership, service account, and TestFlight from a Mac.
- `native.device`, with `device = true` under `[plugins]` or `lairport install device`: `installId()` resolves a random ID for this install of the app, which a reinstall or a backup restored onto a new phone replaces; `model()` resolves the maker, the model, and whether it's a simulator; `battery()` resolves the level from 0 to 1 and whether it's charging; `flashlight(on)` turns the flashlight on or off and resolves whether the phone has one; and `openSettings()` opens the app's own page in the phone's Settings, where people turn a refused permission back on. It comes from the new free plugin `lairport-device` 0.1.0-alpha.1, licensed under MIT or Apache-2.0. In a browser, the install ID lives in `localStorage`.
- `native.files.download()` and `native.files.upload()`, with `transfer = true` under `[plugins]` or `lairport install transfer`, on Tauri's official upload plugin. A download goes into the app's documents folder (Downloads in the desktop app) and resolves its `path`, `name`, and `size`. An upload posts a `File` as a form with your session and CSRF token, so a handler takes it as an `UploadedFile`, or sends a downloaded `path` as the request's body, for `storage::temporary_upload_url`. Both take an `onProgress` callback with `{ loaded, total }`, and throw a `TransferError` with the server's `status` and `body` when it refuses. Downloads carry no session cookie, so use a signed URL for your own routes.
- `@lairport/plugin-browser`, `@lairport/plugin-camera`, `@lairport/plugin-keyboard`, and `@lairport/plugin-share`, the free plugins' own JavaScript packages, so any Tauri 2 app can use the plugins without `@lairport/core`. Each crate's README shows how to add it. They keep their crates' versions: 0.1.0-alpha.3 for the keyboard and 0.1.0-alpha.2 for the others.
- `native.app.onPause()` and `onResume()` tell a page when the app leaves the screen and comes back. In a browser and the desktop app they follow the page's visibility. See [The App Lifecycle and Back](https://docs.lairport.app/app-lifecycle/).
- `native.app.onBack(handler)` lets a page take a Back press, such as to close its own menu: a handler that returns `true` keeps the page. It hears Android's Back button and predictive back gesture, and the header's Back on iOS. Back still closes an open `<dialog>` or popover first, and walks each tab's own history as before.
- `native.toast(message)` shows a Snackbar on Android and a banner on iOS, and `native.dialog.actionSheet({ title, actions })` a bottom sheet on Android and the system action sheet on iOS. The desktop app and a browser show both in the page. See [Toasts and Action Sheets](https://docs.lairport.app/toasts-and-action-sheets/).
- `orientation` under `[app]` in `lairport.toml` keeps the app `portrait` or `landscape` on phones, in the Android manifest and the iPhone's `Info.plist`; `any`, the default, turns with the phone. `native.screen.lock()` and `unlock()` lock it at runtime, within those ways. See [Screen Orientation](https://docs.lairport.app/screen-orientation/).
- The paid `privacy-screen` and `oauth` plugins are available, on the Starter and Pro plans, with `lairport install privacy-screen` and `lairport install oauth`.
- `native.privacyScreen.lockAfterIdle(seconds)` locks the app after that long without a touch or a keystroke while it stays open. `lockAfter(seconds)` still locks it when it comes back after that long away.
- The app fetches `/.well-known/lairport/path-configuration.json` from its server at launch and uses those `[[rules]]` instead of the ones built into it, so deploying a changed `lairport.toml` changes which pages get a header, pull to refresh, or a sheet, without a new build. The built-in rules stay when the server can't be reached or serves none.
- `[server] preview = true`, for Lairport Preview, lets any server the app opens call native code, keeps its pages in the app, and takes each server's own `[[rules]]`. The header menu gets Change server, and Back on a server's first page returns to the connect page, where Android's Back leaves the app. On iOS, Info.plist tells people why the app asks for the local network. The connect page shows no header or tab bar.
- An app with `[server] preview = true` opens a link from one of its `[deep_links]` that names a server, such as `https://preview.lairport.app/open?url=<server>`, on its connect page, which asks before loading that server.
- Android 17 blocks the local network, where `lairport dev` runs, until the user allows Nearby devices. `dev android`'s debug builds now declare that permission and ask for it at launch when the app's first page is on the Wi-Fi, then load it again. Apps with `[server] preview = true` and `development` builds ask before their connect page opens a server on the Wi-Fi. Release and store builds of other apps never ask.

### Changed

- Android builds, on Linux and on Lairport Cloud, are stable, so `lairport build android --cloud` no longer warns that cloud builds are in beta. Uploading to Google Play with `submit android` is stable too, so it and `doctor --platform android --release` no longer warn that they're in alpha. Uploading to TestFlight with `submit ios` and sending builds to Google Play from Lairport Cloud stay alpha. iOS moves to beta, so iOS commands no longer warn that it is in alpha, except for push notifications on iOS, which stay alpha. The CLI on Linux stays beta, and desktop stays alpha. See [Status](https://docs.lairport.app/status/).
- From this release on, the framework (`lairport-laravel`), `lairport-config`, and `@lairport/core` are MIT licensed. The CLI (`lairport` and `lairport-cli`) is under the Functional Source License with an MIT future (FSL-1.1-MIT), so each release becomes MIT two years after it is published, and the files it copies into your app, such as the starter kits and stubs, are MIT. Paid plugins and Lairport Cloud keep their own terms. Earlier releases keep the Lairport Source License.
- The app skill and the Back docs explain how visits nobody tapped make Back skip pages, and how to avoid them. See [Visiting Pages Without a Tap](https://docs.lairport.app/app-lifecycle/#visiting-pages-without-a-tap).
- Release builds on Android keep what the barcode scanner's ML Kit needs, so scanning no longer crashes on the first frame in a release or development build. `lairport sync` writes the rules to `proguard-lairport.pro` beside `build.gradle.kts`.
- On Android, the app no longer closes when Android stops its WebView's renderer, such as for memory while the app is in the background. It ends quietly, or starts again if it's on screen, and the next launch reopens the page you were on.
- `lairport dev` with a tunnel warns when your app trusts no proxies, because its redirects then go to `http://` and forms fail. The starter kit trusts this machine while it runs locally. See [Forms Fail Through a Tunnel](https://docs.lairport.app/troubleshooting/#forms-fail-through-a-tunnel).
- A build with the built-in `development` profile picks its server on the phone. It opens on a connect screen that offers `LAIRPORT_DEV_URL` and `[dev] url` first, so one development build serves a whole team, and `--release` and `--aab` refuse it with `build::development_for_stores`. `lairport build android --cloud` makes one when `server.url` is localhost, with or without a terminal. A `server.url` in `[profiles.development]` still bakes that server in. See [Build Profiles](https://docs.lairport.app/building/#build-profiles).
- When an Android check fails, `lairport doctor` says that `lairport build android --cloud` builds the APK on Lairport Cloud with no SDK, NDK, or JDK on your machine.
- When `APP_URL` is `localhost`, `lairport init` first asks for the production URL the app should load, and suggests the bundle ID from your answer. <kbd>Enter</kbd> keeps the local address.
- `lairport profiles set development --url <url> --cloud` also saves your tunnel as the app's dev URL in Lairport Cloud, so development builds started from the dashboard load it.

### Fixed

- `lairport-keyboard` 0.1.0-alpha.3 allows its `remove_listener` command, so a listener from `@lairport/plugin-keyboard` stops when you unregister it. Before, Tauri refused the call. `@lairport/core` never makes it, so Lairport apps weren't affected.

## [v0.8.1](https://github.com/lairport/lairport/compare/v0.8.0...v0.8.1) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.8.1. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.8.1` in your app.

### Fixed

- Apps made with `laravel new --rust` since `laravel-rust` 0.3.0 came out on 8 December compile again after `lairport init`. `lairport-laravel` accepts `laravel-rust` 0.2 and 0.3, so Cargo builds one copy of the framework, your app's own. Before, a new app built 0.2 for Lairport and 0.3 for itself, and failed with trait errors. Apps on 0.2 stay on 0.2. If yours hit this, see [Troubleshooting](https://docs.lairport.app/troubleshooting/#your-server-builds-two-copies-of-laravel-rust).
- `lairport doctor` fails the `laravel-rust` check when `Cargo.lock` holds two versions, and gives `cargo update -p lairport-laravel` as the fix.
- Offline requests that `native.offline.sync()` sends recover from an expired CSRF token on `laravel-rust` 0.3, which answers with `403` and an `X-CSRF-Error: token-mismatch` header instead of `419`. `@lairport/core` fetches a fresh token and sends the request once more, as it did for `419`. Before, the request was marked failed. A `403` without the header still fails, as an authorization denial should.

## [v0.8.0](https://github.com/lairport/lairport/compare/v0.7.0...v0.8.0) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.8.0. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app's `Cargo.toml`, set the `lairport` dependency's version to `"0.8"`, then run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.8.0`.
- Everyone who builds the app, and its CI, needs this CLI once `lairport.toml` has `[cloud]`: 0.7.0 rejects it as an unknown key. Lairport Cloud never adds `[cloud]` on its own; `lairport link` does.
- `lairport-config`'s `Config` has a new `cloud` field, so code that builds a `Config` by hand adds `cloud: None`.

### Added

Everything in this section is Alpha.

- Lairport Cloud's settings live in `lairport.toml` too, in both directions. `[cloud]` holds the linked repo and branch, `[[cloud.automations]]`, and `[cloud.environments.<name>]` with the names of each environment's variables and secrets, never their values. `lairport link` adds `[cloud]` to a file without one, and on a new account or machine creates the automations and environments it lists and asks for each missing value, hidden for secrets; it never removes what only Lairport Cloud has. A push to the linked branch applies additions and changes at once, and the dashboard asks before it removes what the file dropped. A change in the dashboard takes effect at once, shows "Not in lairport.toml yet", and comes back to the file in one pull request on `lairport/settings`; closing it without merging puts Lairport Cloud back to the file. When the two disagree, the file on the linked branch wins.
- `lairport config set <key> <value>` sets one key in `lairport.toml`, keeping its comments, and checks the file afterwards.
- `lairport doctor` lists where `lairport.toml` and Lairport Cloud differ, and warns when `[dev] url` is your own `LAIRPORT_DEV_URL`, which belongs in `.env`.
- Lairport Cloud posts each build from a linked GitHub repo as the "Lairport Cloud" check on its commit: queued, building, then passed, failed, or canceled, with a link to the build. When an APK builds, each open pull request on that commit gets one comment with a QR code that installs it on an Android phone, and later builds update the same comment. It needs the GitHub App's new Checks permission, which you accept on GitHub; until then, builds run as before.

### Changed

- A build profile in both `lairport.toml` and the dashboard no longer fails the cloud build: the dashboard's keys go over the file's until its settings pull request merges.

### Fixed

- On Android, `native.scanner.scan()` shows the camera instead of a black screen. The page now sits in a frame of its own inside pull to refresh, so the scanner's camera preview, which goes beside the page, gets laid out. Run `lairport sync` to pick it up.
- The hybrid starter kit sets `<html data-app>` in `resources/views/app.html` from the `native` prop, instead of in `app.tsx`, so with Inertia's SSR on, the app's `app:` styles, such as its larger touch targets, apply from the first paint. The one-repository guide shows the same, and [Troubleshooting](https://docs.lairport.app/troubleshooting/#app-styles-appear-a-moment-late-with-ssr) shows how to move an existing app to it.

## [v0.7.0](https://github.com/lairport/lairport/compare/v0.6.1...v0.7.0) - 2026-12-08

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.7.0. The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` stay at 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI. In your app's `Cargo.toml`, set the `lairport` dependency's version to `"0.7"`, then run `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.7.0`.
- Run `lairport sync`, so path-configuration.json follows the new `[[rules]]` order below.
- Read the `[[rules]]` change below if a later rule in your `lairport.toml` relies on resetting a key an earlier rule set.
- The `mobile` names from before 0.5 still work, with a warning. A later release removes them, so run `lairport upgrade` if `doctor` still lists any.

### Added

Everything in this section is Alpha.

- `lairport install` warns that a premium plugin's registry is read by your server's build too, and names the two `CARGO_REGISTRIES_LAIRPORT_*` variables a host without `lairport`, such as Laravel Cloud, needs. [Troubleshooting](https://docs.lairport.app/troubleshooting/#server-builds-fail-running-lairport-registry-token) shows them.
- The built-in `preview` profile loads a server that deploys your repository's `lairport/preview` branch. Once `lairport profiles set preview --url` gives it an address, each Lairport Cloud agent run pushes every suggestion it applied to that branch and builds its APK with the profile, as `<app.id>.preview` beside your production app, so you can try pages and server code on a phone before you merge.
- Your own `resources/native/offline.html` gets the `[splash]` colors as CSS variables: `--lairport-background`, `--lairport-text`, `--lairport-dark-background`, and `--lairport-dark-text`, so the app sets its colors once in `lairport.toml`.
- `lairport verify` opens each dialog, drawer, and menu on a page, from its `aria-haspopup` buttons, and screenshots it. A page fails when one runs off the screen, and warns when one cuts off its buttons.
- `lairport verify browser` gives each page the height the Android header and tab bar leave it, following `[header]`, `[[tabs]]`, and `[[rules]]`, and draws a stand-in for both around its screenshot, so a page with its own header shows two. `--bare` screenshots the page alone.
- A `book` tab icon: SF Symbol `book` on iOS and Material `menu_book` on Android.
- The hybrid starter kit has `components/ui/drawer.tsx`, a bottom drawer that follows your finger on a phone.
- The building-native-apps skill's suggestions list the files each one changes, in `files`, so applying one starts there instead of searching the app again.
- `lairport link` links your app to the GitHub repo Lairport Cloud builds it from, so an app you built with `build --cloud` can also build from the dashboard and from automations. It reads the repo from your `origin` remote, or takes one such as `lairport link acme/notes --branch main`. `lairport unlink` removes the link, and `build --cloud` suggests `lairport link` when your checkout is on GitHub but the app isn't linked. The dashboard's new Integrations page does the same, and New app can add an app from a repo without building it.

### Changed

- `[[rules]]` cascade: a page takes each key from the last matching rule that sets it, and a key no rule sets keeps its default. Before, the last matching rule won outright, so a rule that only set `pull_to_refresh = false` turned an earlier rule's `header = false` back on. If a later rule relied on that reset, set `header = true` in it. The app's path-configuration.json, both native shells, and the server's `/.well-known/lairport/path-configuration.json` all follow the new order; a rule there lists only the keys it sets. In `lairport-config`, `Rule`'s `presentation`, `pull_to_refresh`, `header`, and `large_title` are now `Option`s.

### Fixed

- `lairport config check` warns when a tab's `material_icon` isn't one Lairport ships, and lists the ones it does. Before, the tab quietly showed its `icon`, and only `sync` said so.
- The hybrid starter kit's drawers and sheets keep their size on a phone when their content has `bottom-0`, and a closed sheet's backdrop no longer shows before its script runs. The drawer rules from `@ui-sdk/core` are now in `resources/css/app.css`.
- `lairport build android` runs the build once more when a plugin's build script fails with `failed to copy tauri-api to the plugin project`. That happens now and then when several Android targets build at once, and a second run passes. [Troubleshooting](https://docs.lairport.app/troubleshooting/#android-builds-fail-with-failed-to-copy-tauri-api) explains it.

## [v0.6.1](https://github.com/lairport/lairport/compare/v0.6.0...v0.6.1) - 2026-12-07

`lairport`, `lairport-laravel`, `lairport-config`, `@lairport/core`, and `lairport-cli` 0.6.1, and the free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` 0.1.0-alpha.2.

### Upgrading

- Run `cargo install lairport` for the new CLI, then `cargo update -p lairport-laravel` and `npm install @lairport/core@^0.6.1` in your app.
- Run `lairport sync`, so your app gets the `dialog` and `os` plugins every app now has, and the Gradle settings that quiet Android builds.

### Added

Everything in this section is Alpha.

- Build profiles: a `[profiles.<name>]` table in `lairport.toml` changes any of its keys, such as `server.url`, `app.id`, or `app.name`, for `lairport build --profile <name>`. A staging app can install beside the production one. A bad value in a profile is reported at the profile's line, and an unknown profile name suggests the closest one.
- `lairport profiles` and `lairport environments` list, set, unset, and delete the profiles and environments your Lairport Cloud dashboard keeps, so you don't need the browser. `profiles set` checks a profile against `lairport.toml` before it saves it, and `environments set --secret` reads the secret from standard input.
- `lairport agent pull <run>` writes what a Lairport Cloud agent run applied into your checkout, as uncommitted changes, so an app built from the CLI gets the agent's work without GitHub. It won't replace uncommitted work without `--force`, and `--dry-run` lists the changes first.
- When `lairport build android --cloud` finishes an APK, it prints the same install QR code as the build's page in the dashboard, so your phone's camera installs it. With `--json`, the link and its expiry are under `install`.
- Before a cloud build of an app with no upload key, `lairport build android --cloud` says so and offers to send this machine's key, create one in the cloud, or build anyway. Without an upload key, a test key signs the APK: it installs on phones but not on Google Play.
- `lairport install camera`, `share`, `browser`, and `keyboard`, and `init --with` the same. Before, these plugins were turned on only by editing `[plugins]`. `install camera` also adds the camera's `[permissions]` reason.
- The free plugins `lairport-browser`, `lairport-camera`, `lairport-keyboard`, and `lairport-share` are licensed under MIT or Apache-2.0, at your option, from 0.1.0-alpha.2, so any Tauri app can use them.
- `lairport install` on its own lists every feature, grouped: navigation, notifications, camera, sign-in, sharing and links, device, and paid.
- `lairport dev android --device emulator` uses a running emulator, or starts one and waits for it to boot, then builds and opens the app on it, and stops it when `dev` ends. A stopped emulator's name starts it too, `[dev] emulator` in `lairport.toml` names the one to start, and `dev android` with nothing connected offers to start one. On iOS, `--device simulator` boots a simulator and opens Simulator.
- `lairport emulator create` makes a Pixel 9 emulator from the newest system image the SDK has, in the folder `doctor` and `dev` look in. `doctor` suggests it when there is no emulator, and prints the `sdkmanager` line when there is no image either.
- `lairport completions bash`, `zsh`, or `fish` completes commands and options, and `--device` with the connected devices, `emulator`, and your emulators. `doctor` says whether it's set up.
- `lairport auth status` shows the plan credits and bonus Android builds you have left this month, and any pack credits. `--json` adds them under `credits`.
- `[dev]` `url` in `lairport.toml`, or `lairport dev --url`, runs `dev` at your own tunnel's lasting address, such as a Cloudflare named tunnel, Tailscale Funnel, or an ngrok static domain, without starting a quick tunnel. Builds may load that address, and the dashboard's Build profiles page shows it and puts it in a profile.
- Build profiles have two built in: `production`, which is `lairport.toml` itself, and `development`, which loads your own tunnel. `lairport profiles set production --url` sets `server.url`, and `lairport profiles set development --url` saves your tunnel as `LAIRPORT_DEV_URL` in `.env`, for you alone; neither needs a sign-in, and `profiles set <name> --url` works for any profile. When `server.url` is `localhost`, `lairport build --cloud` asks what to load instead of stopping, or, without a terminal, loads the tunnel in your own `.env`, never a committed `dev.url`. `--host` serves `dev` on that address instead of your tunnel. The dashboard's Build profiles page shows both, each environment names the profile it pairs with, and New build offers `development`.

### Changed

- `lairport init` asks about six features most apps want: tabs, header, push notifications, camera, share, and biometrics. `--with` still takes any of them.
- Every app has the `dialog` and `os` plugins, as it already had `opener`, so `native.dialog` and `native.os` work without a `[plugins]` line. Run `lairport sync` after upgrading.
- `lairport build` warns when `server.url` is a quick tunnel's address (`*.trycloudflare.com` or `*.sharedwithexpose.com`), because that address stops working when `lairport dev` stops. A store build, with `--release` or `--aab`, refuses one with `build::tunnel_server_url`.

### Fixed

- `lairport dev android` opens the app on a phone whose Bluetooth name doesn't contain its model, such as a Nothing Phone. Before, Tauri didn't match the phone, then looked for an emulator and tried to open Android Studio. With one device connected, Tauri now gets no device name, and with several it gets the name Tauri itself gives the device.
- `lairport dev android` says the app is running once it opens on the device, not when the server starts.
- When Tauri finds no Android device, `lairport dev android` stops right away with an error that names the devices adb sees, instead of building the app and trying to open Android Studio.
- `lairport dev --android` and `lairport dev -- --android` say to run `lairport dev android`.
- `lairport devices` labels its columns in a terminal, so the ID to pass to `--device` is clear.
- `lairport dev android` says the app is running once the device has the new build installed and open, not after the Rust build.
- `--device` matches part of a name, ignoring case, such as `--device moto`, and lists the devices when several match. An unquoted name with spaces says to quote it.
- `lairport dev android` shows the app's own logs and the device's warnings and errors, without Gradle's warnings about Tauri's template or the graphics driver's, WebView's, and Android's routine messages. `--verbose` shows everything. `sync` writes Gradle settings that quiet those warnings in builds too.
- `lairport doctor` no longer says "No problems found" beside warnings; it says how many need a look.
- Android 13 and newer get the predictive back gesture: the manifest turns on `enableOnBackInvokedCallback`.
- `lairport dev` names the files it updates from `lairport.toml`.
- When another program also listens on Vite's port on an IPv6 address, which `localhost` may reach first, `dev` names it, its process ID, and its folder.
- `lairport --version` adds the commit it was built from, such as `0.6.1 (abc1234)`.
- The starter kit and the receipts example depend on `lairport-laravel` 0.6 and `@lairport/core` 0.6, and their CI installs the `lairport` crate.
- The installation guide covers the Linux desktop packages and PostgreSQL for a new app.
- The docs use the 0.6 crate names throughout: `cargo install lairport` for the CLI and `lairport-laravel` for your app.

## [v0.6.0](https://github.com/lairport/lairport/compare/v0.5.0...v0.6.0) - 2026-12-06

`lairport`, `lairport-laravel`, `lairport-config`, and `@lairport/core` 0.6.0. `lairport-cli` 0.6.0 installs the same command.

### Upgrading

- The CLI is now the `lairport` crate: `cargo install lairport`. `cargo install lairport-cli` still works and installs the same command.
- Your app's library is now `lairport-laravel`. Your code still imports it as `lairport`, so nothing in `src/` changes.
- Run `lairport upgrade`. It switches your `Cargo.toml` to `lairport-laravel` and moves `@lairport/core` to `^0.6.0`. Then run `lairport sync`, so the generated native files match.
- The `mobile` names from before 0.5 still work through 0.6 and stop working in 0.7. Every command warns while an app uses them, and `lairport upgrade` moves you off them.

### Added

Everything in this section is Alpha.

- Native navigation that keeps your Inertia app feeling like one app:
  - Tapping a tab is an Inertia visit, so your layout keeps its state. Your layout needs to import from `@lairport/core/react` or `@lairport/core/vue`; without that import, a tab tap loads the page in full.
  - Each tab keeps its own history. Switching back to a tab opens the page it last showed. Back walks down that tab's pages and never crosses into another tab. On Android, Back on another tab's own page goes to the first tab, and on the first tab's own page it leaves the app.
  - `presentation = "modal"` in a `[[rules]]` entry opens matching pages in a native sheet over the page before it, such as the form for a new record. Close, a swipe down on iOS, or Back on Android goes back to that page. When the sheet's form redirects to a page that isn't `modal`, the sheet closes and that page opens under it.
- `native.setTheme('light' | 'dark' | 'system')` makes the native header, tab bar, and status bar follow your app's own Appearance setting instead of the phone's. The app remembers it for the next launch. The hybrid starter kit calls it from its Appearance settings.
- `native.location.watch()` calls back each time the device moves, and `native.deepLink.onOpen()` tells the open page about each link that opens the app. Both return a function that stops listening.
- `native.dialog.alert()` and `.confirm()`, `native.opener.open()`, and `native.os.version()`, `.arch()`, and `.locale()`, for the `dialog`, `opener`, and `os` plugins.
- `@lairport/core/vue` has `useNativeChrome()`, `<AppOnly>`, and `<WebOnly>`, as React does. In Vue, `useNativeChrome()` returns a computed ref that follows the page.
- The desktop app names itself in its user agent, like the phone apps, so `request.is_native_app()` is true there too. `lairport::Platform` knows `Macos`, `Windows`, and `Linux`, and `is_desktop()` tells them from phones.

### Changed

- On iOS, the tab bar hides while the keyboard is open and takes the header's colors.
- Without `[splash] dark_background`, Android's header, tab bar, and system bars turn dark in dark mode, as iOS's already did.
- `lairport init` and `lairport upgrade` pin `lairport-laravel` and `@lairport/core` to the CLI's own version.
- While offline, the offline page asks your server for headers only.

### Fixed

- On iOS, a page that can't reach your server shows the offline page instead of a blank page.
- On Android, a page that ends on the WebView's "Web page not available" page shows the offline page instead.
- When the connection comes back, the offline page waits for your server to answer before it leaves, so a network with no data doesn't land on the system's error page.
- Behind a proxy that blocks the app's direct check, the offline page no longer loops.
- On iOS, pull to refresh works.
- `@lairport/core/react` and `@lairport/core/vue` load during server-side rendering.
- `lairport dev desktop` opens the start page from your machine's server.
- `lairport build desktop --no-sign` no longer prints the ad-hoc signing message.
- `lairport upgrade` shows its hint about the `mobile` prop only while your middleware still shares it.

## [v0.5.0](https://github.com/lairport/lairport/releases/tag/v0.5.0) - 2026-12-06

`lairport-cli` 0.5.0, `lairport-config` 0.4.0, `lairport` 0.3.0, and `@lairport/core` 0.3.0.

### Upgrading

- `mobile.toml` is now `lairport.toml`, `apps/mobile` is now `apps/native`, and `resources/mobile` is now `resources/native`. The Inertia prop and the JavaScript object are now `native`, and the Artisan commands are now `lairport:*`. In Rust, `MobileServiceProvider` is now `NativeServiceProvider`, and `is_mobile_app()` is now `is_native_app()`.
- Run `lairport upgrade --dry-run` to see the changes, then `lairport upgrade` to make them. It moves the files and updates `Cargo.toml`, `src/app.rs`, `package.json`, your Vite config, and `.gitignore`. The old names keep working, with a warning, until 0.7.

### Added

Everything in this section is Alpha.

- Four free plugins, each turned on under `[plugins]` in `lairport.toml`:
  - `browser = true` adds `native.browser.open`, which shows a web page over your app.
  - `camera = true` adds `native.camera.takePhoto()`, `native.camera.recordVideo()`, and `native.gallery.pick()`. Each resolves a `File` you may upload with an Inertia form.
  - `keyboard = true` adds `native.keyboard`, which hears the keyboard open and close and hides it.
  - `share = true` lets `native.share` share files, such as a photo or a PDF.
- `lairport build desktop --cloud` builds unsigned Linux and Windows installers on Lairport Cloud and downloads them to your machine.
- Artisan names for every everyday command: `lairport:install`, `lairport:config`, `lairport:credentials`, `lairport:upgrade`, `lairport:login`, and `lairport:logout`.
- `lairport init` adds a GitHub Actions workflow that checks your native files match `lairport.toml`, your `crates/shared` tests pass, and the native app compiles.

### Changed

- `--working-dir` replaces `--cwd`. `--cwd` still works.
- Every CLI error has a stable code, which `--json` reports.
- The generated `build.rs` and `plugins.rs` already pass `cargo fmt --check`, so you can run it beside `lairport sync --check`.
- `[[rules]]` refuses the `replace` and `external` presentations, which never worked.
- `lairport init --starter-kit` no longer asks you to point tabs the kit has already set.

### Fixed

- `lairport dev ios` and `lairport build ios` install rustup's `llvm-tools` on Xcode 27 when it's missing. Without it, apps with push notifications failed to link.
- `lairport build android --cloud` keeps following the build through brief network failures, resumes uploads with their settings, and shows upload progress.
- `lairport verify` takes real Android screenshots, and on the desktop it captures only the app's own window.

## lairport-cli 0.4.1, lairport-config 0.3.1, lairport 0.2.2, and @lairport/core 0.2.2

This security release changes how the app and your server handle a few things. Run `lairport sync` after you update, so the generated files match.

- The `lairport::idempotent` middleware keeps each saved response for the user who sent the request. Before, a second user who sent the same `Idempotency-Key` to the same path got the first user's response, and redirects were kept too. Keys now belong to a session, or to the `Authorization` header when there is no session, and only `2xx` responses are kept. A reused key with a different body gets a `422`. See [Laravel Server Integration](https://docs.lairport.app/laravel-server/#running-retried-requests-once).
- Links that leave the app reach the system only as `http`, `https`, `mailto`, or `tel`. Other schemes, such as `file:`, are dropped.
- The offline page sends a Content-Security-Policy, and it returns only to a page of the app. `data:` pages no longer stay inside the app, and store builds load pages from other hosts only over `https`.
- A plain `http` cloud URL is refused, unless it points to this machine. The check for a signing secret file ignores case and covers `*.key` files.
- An iOS device token that isn't hexadecimal is never sent to Apple, and that device is forgotten, as Apple's `BadDeviceToken` response does.

## lairport-cli 0.4.0, lairport-config 0.3.0, lairport 0.2.1, and @lairport/core 0.2.1

- The native header draws a title bar above each page, in the splash screen's colors. It shows the page's title, which you set with Inertia's `<Head title>`, and a back button on pages you reached from another. Add a `[header]` table to `mobile.toml` to turn it on, add links to its menu with `[[menu]]`, and hide it on a page with `header = false` in `[[rules]]`. See [The Native Header](https://docs.lairport.app/native-plugins/#the-native-header).
- The app's user agent says what it draws, such as `Lairport/0.4.0 (android; header; tabs)`. The `mobile` prop reports the same as `chrome`, which `useNativeChrome()` reads, so a layout can leave out its own header or sidebar. Apps built before this report no chrome.
- `@lairport/core` 0.2.1 adds the React helpers `useNativeChrome()`, `<AppOnly>` and `<WebOnly>`. See [Using the Native Chrome](https://docs.lairport.app/js-adapter/#using-the-native-chrome).
- `lairport init --starter-kit` adds the hybrid starter kit to a new `laravel new --rust` app: login, registration, settings, and a layout for the web and the app. It is Alpha. See [Starting from a Starter Kit](https://docs.lairport.app/installation/#starting-from-a-starter-kit).
- An invalid `mobile.toml` now gets an error from the server that names `lairport config check`, which points at the line to fix.
- Apps that add `[header]` need `lairport` 0.2.1 on the server. Version 0.2.0 rejects the new table.
- The native header is beta on Android. On iOS it is alpha: it typechecks against the iOS SDK, but it hasn't yet run on an iOS simulator or device.

## lairport-cli 0.3.0

- `lairport build android --cloud` builds your Android app on Lairport Cloud, so you don't need the Android SDK. It downloads the APK to `target/mobile-cloud`, and `--aab` or `--release` gives an AAB for Google Play. Android cloud builds are beta. `credentials android create --cloud` keeps the upload key in the cloud, and `credentials android push` sends the key you made on this machine. A failed cloud build is refunded. See [Building on Lairport Cloud](https://docs.lairport.app/building/#building-on-lairport-cloud).
- Android's notification icon is drawn from your app icon, or from `resources/mobile/notification-icon.png` when you supply one. A device that Firebase or Apple reports as gone raises a `DeviceGone` event, so you can delete it, and a refused device no longer stops the others from receiving a push. See [Push Notifications](https://docs.lairport.app/push-notifications/).
- The [status](https://docs.lairport.app/status/) page lists each paid plugin with its stage: secure storage and biometric login are alpha, and SQLite and offline sync are beta. The Starter and Pro plans include all four. The `lairport::idempotent` middleware runs a request that offline sync resends only once.
- Every feature has a release stage, beta or alpha, on the [status](https://docs.lairport.app/status/) page. The CLI is beta on Linux with the Android SDK, and alpha on macOS and Windows. Desktop, iOS, store submission, and the biometric login and secure storage plugins are alpha.
- New guide: [Troubleshooting](https://docs.lairport.app/troubleshooting/).
- New guide: [Push Notifications](https://docs.lairport.app/push-notifications/). `lairport install push-notifications` (or `init --with push-notifications`) adds push through Firebase on Android and APNs on iOS, `mobile.push.register()` on the phone, and a `Push` notification channel for Laravel.
- `lairport dev --tunnel` reaches the app at a public HTTPS address, for a phone on another network. It uses `cloudflared` or Expose, whichever is installed, or the one you name. See [Running Your App](https://docs.lairport.app/running/).
- After `init`, a terminal asks whether to have your coding agent review the app for mobile features, and prints the prompt to paste.
- `lairport install <feature>` adds `tabs` (a Home and a Settings tab), `offline-page` (your own copy of the offline page, to edit), or a paid feature: `biometric-login`, `secure-storage`, `offline`, or `sqlite`. It keeps your comments in `mobile.toml`, never overwrites your files, and runs `sync`. `init --with tabs,sqlite` adds features during setup, and in a terminal `init` shows them as a checklist.
- A tapped Inertia link that can't reach the server goes to the offline page, and returns once the server answers. A form post stays on the page, so typed input is kept.
- On Android, the Back button closes an open `<dialog>` on the page first. Back from the offline page goes to the page before the one that failed, instead of showing the offline page again, and Back from the first page sends the app to the background.
- `dev desktop` runs the app in a window, and `build desktop` writes installers for this computer, on macOS, Windows, and Linux. `submit desktop` explains that desktop apps aren't uploaded to a store. See [Running Your App](https://docs.lairport.app/running/#running-on-your-computer) and [Building for Desktop](https://docs.lairport.app/building/#building-for-desktop).
- On macOS, `build desktop` signs the app ad-hoc, so a downloaded copy asks to be allowed in Privacy & Security instead of showing as damaged. `sync` writes `Entitlements.plist` with the camera, microphone, location, and contacts entitlements your `[permissions]` need. Set `APPLE_SIGNING_IDENTITY` to sign with your Developer ID. See [Opening Unsigned Installers](https://docs.lairport.app/desktop-apps/#opening-unsigned-installers).
- On Linux, `build desktop` also lists the `PKGBUILD` that installs the app on Arch with `makepkg -si`. `app.description`, `app.category`, and `app.license` describe, file, and license the app in Linux menus and package managers, and its icons land in the sizes they look for. Linux no longer needs libxdo, and deep links reach the app through `xdg-open` on desktops other than GNOME and KDE.
- A bundled offline page. When a page of the app can't reach its server within 5 seconds, the app shows `offline.html` instead of the system's error page, and checks the server every two seconds, returning as soon as it answers. Put your own page at `resources/mobile/offline.html`.
- `[ios.info_plist]` sets any extra `Info.plist` key, such as `LSApplicationQueriesSchemes = ["comgooglemaps"]`. Keys that `mobile.toml` already sets are rejected with the key to use instead, such as `app.build` for `CFBundleVersion`.
- `[android.meta_data]` writes `<meta-data>` entries inside `<application>`, and `sync` keeps them. A value that starts with `@`, such as `@xml/config`, refers to a resource.
- `${NAME}` in an `[android.meta_data]` value reads the environment first, then `.env`, so API keys stay out of `mobile.toml`. The value is written only into the generated Android manifest, which isn't committed. A missing variable stops `sync`, `dev android`, and `build android`. `[ios.info_plist]` doesn't accept `${...}`, because `Info.ios.plist` is committed.
- The `notification` plugin is now described as local-only. For push through APNs and FCM, use `push-notifications`.
- A free release path from your own machine: `credentials` and `submit`, both on `main` for 0.1.2.

## lairport-cli 0.2.2

- `init` shows your app's name, bundle ID, and production URL together, and one Enter accepts all three. Answer no to edit any of them. The bundle ID comes from your `APP_URL` domain, reversed, plus your package name, so `https://acme.com` and `my-app` suggest `com.acme.myapp`. See [Installation](https://docs.lairport.app/installation/).

## lairport-cli and lairport-config 0.2.1

- On Android, the Back button closes an open popover, such as a sheet or a menu, before it closes a dialog. Toasts stay open.
- `init` stops and asks you to upgrade when your app uses `laravel-rust` 0.1, because Lairport needs 0.2. `doctor` reports the `laravel-rust` version your app uses and fails below 0.2. See [Installation](https://docs.lairport.app/installation/).

## @laravel-rust-mobile/core 0.1.0

- Published the JavaScript adapter to npm as `@laravel-rust-mobile/core`, formerly `@laravel-rust/mobile`. Install it with `npm install @laravel-rust-mobile/core`. See [JavaScript Adapter](https://docs.lairport.app/js-adapter/).

## laravel-mobile-cli 0.1.1

Released on crates.io, together with `laravel-mobile-config` 0.1.1.

- `init` adds `@laravel-rust-mobile/core` to `package.json` dependencies and `@tauri-apps/cli` to dev dependencies, and installs them with npm, pnpm, Yarn, or Bun, so there's no `cargo install tauri-cli`. `--no-install` skips the install. `dev`, `build`, and `doctor` use the project's copy, and fall back to a global `cargo tauri`.
- `doctor` checks the Tauri CLI in the Project group, and `doctor --fix` runs each distinct fix once, from the project root.
- `build --release`, `--build-number`, Android upload-key signing, and the `[release]` table.
- Android pages stay below the status bar and above the keyboard.
- `dev android --device` accepts an adb serial as well as a device name.
- Tauri runs with its own Cargo build directory, `target/mobile-build`, so two apps on one machine no longer break each other's Android builds.
- With `permissions.camera` set, `sync` declares Android's camera intents, so a file input with `capture` opens the camera on Android 11 and later.
- `dev` and `build` recreate an Android project generated by a different Tauri CLI, so Gradle no longer calls a `cargo tauri` that isn't installed.
- `dev` shows the Tauri command it starts.
- `doctor` counts your Android emulators, and warns when there are none, or when they're under `$XDG_CONFIG_HOME/.android/avd`, where the emulator doesn't look.
- `build` warns when your upload key's properties file is readable by other users.

Known issue: with two or more Android devices connected and no `--device`, `dev android` loops on Tauri's device prompt, writes a very large log, and ignores Ctrl+C. Pass `--device`, or disconnect the extra device, until 0.1.2.
- `dev ios` and `dev android` keep sessions and CSRF cookies, so login, Inertia forms and multipart uploads work on a device.
- `dev android` reaches a phone or emulator connected over USB with `adb reverse`, and loads the app from `127.0.0.1`, which is a secure context, so `getUserMedia` works there. Wi-Fi that isolates devices no longer blocks it. `--host` keeps the network path.
- `dev ios` loads your pages from your network address over plain `http://`, so `getUserMedia` is unavailable there. Release builds are unaffected.
- `doctor` shows the size of `target/mobile-build`, warns above 10 GB, and `doctor --fix` empties it.
- `sync` adds `'**/apps/mobile/**'` to the `server.watch.ignored` list in your Vite config, which keeps Vite's watcher out of the native build tree. `init` and `dev` run `sync` too.

## laravel-mobile-cli 0.1.0

- Published `laravel-mobile-cli` 0.1.0 and `laravel-mobile-config` 0.1.0 to crates.io. Install the CLI with `cargo install laravel-mobile-cli`.

## Before 0.1.0

- M3: the `@laravel-rust-mobile/core` JavaScript adapter, with haptics, biometrics, share, notifications, and `invoke()`. See [JavaScript Adapter](https://docs.lairport.app/js-adapter/).
- `doctor` finds the Android SDK in Android Studio's default location when `ANDROID_HOME` isn't set.
- `init` declares `shared` in `[workspace.dependencies]`; your server opts in with `shared.workspace = true`.
- New guides: [Running Your App](https://docs.lairport.app/running/).
- `laravel-mobile build ios|android` builds on your machine, with `--simulator`, `--debug`, `--apk`, `--aab` and `--dry-run`. New guide: [Building Your App](https://docs.lairport.app/building/).
- `ios.minimum_version` now defaults to `15.0`.
- Console output follows Laravel Rust's style: `◆` success, `◇` step, `●` info, `▲` warning, `■` error.
- `init` adds a `building-mobile-apps` agent skill to your app.
- M1: the `laravel-mobile` CLI with `init`, `doctor`, `dev`, `sync` and `config`, and the `mobile.toml` schema.
- The CLI and configuration reference pages are generated from the CLI's help and JSON Schema.
- Documentation site launched.
