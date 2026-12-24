# Checking the app with `lairport verify`

- `lairport verify` (Alpha) builds the assets, starts the server, opens the app on the running simulator, emulator, or phone, and visits `server.start_path` and every tab and menu page, or the pages you pass with `--path /receipts --path /receipts/new`. A tab path with a route parameter takes its value from a page visited before it, so pass such a page first.

## What it reports

- A page fails when the server answers with a 5xx or a 404 or panics, the page throws a JavaScript error, or a dialog, drawer, or menu runs off the screen. Verify opens up to eight of those a page, from `aria-haspopup`, `popovertarget`, and `commandfor` buttons and `<details>` menus.
- It warns when a page redirects, scrolls sideways, lacks the `native` prop, is served by a service worker, or draws its own header, bottom bar, or Back under the native ones, when a dialog cuts off its buttons, and when every page has the same title.

## Options and results

- `--login <email>` with the password in the `LAIRPORT_VERIFY_PASSWORD` environment variable logs in on `/login` first, or on the page in `--login-path /auth/sign-in`. `--dark` checks every page in dark mode too, on a phone or in Chrome, and warns when a page stays light. The desktop app follows the system's appearance.
- Don't pass `--password`: it shows in the process list and the shell history.
- Screenshots, the server log, the device log, and `results.json` go to `target/lairport/verify/<target>`. Read the screenshots to see the page as the user would. With `--json`, the pages and their problems come back on stdout.

## Without a phone

- `lairport verify desktop` screenshots the app's window alone. On Linux it brings that window to the front for each screenshot, takes none when it can't confirm that, then gives focus back. Tell the user it will take focus while it runs, and that a notification shown at that moment can appear in a screenshot.
- With no device, as in CI and containers, `lairport verify browser` checks the same pages in Chrome at a phone's size, with touch and the app's user agent. Each page gets the height the Android header and tab bar leave it, following `[header]`, `[[tabs]]`, and `[[rules]]`, and its screenshot shows a stand-in for both; `--bare` screenshots the page alone. It can't call plugins: for those, ask the user to run `lairport verify` with a device, or use `lairport screenshot` while `lairport dev android` runs.
