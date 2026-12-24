# Reviewing an app for mobile

[device-apis.md](device-apis.md) has the details of each device API named here.

When asked to review the app for mobile, read its routes, layouts, and pages, then suggest features as a short list: what each gives this app, and the command that adds it. Run a command only once the developer agrees, and never add a feature by hand.

- Tabs: when the app has a main navigation, such as a sidebar, suggest `lairport install tabs`, then set `[[tabs]]` to its top destinations (2 to 5) and hide the web navigation when the app draws the tab bar. Move anything only that navigation reached, such as Log out, onto a page a tab opens.
- Header: suggest `lairport install header` for a native title bar and back button, with `header = false` in `[[rules]]` for the login and registration pages. In React, `useNativeChrome()` from `@lairport/core/react` says whether the app draws the tab bar (`tabs`) and header (`header`), and `<AppOnly>` and `<WebOnly>` show their children in one place only, all read from the `native` prop so nothing flashes.
- Offline page: suggest `lairport install offline-page`, then restyle `resources/native/offline.html` with the app's name and dark mode. Take its colors from the CSS variables `sync` adds from `[splash]`: `--lairport-background`, `--lairport-text`, `--lairport-dark-background`, and `--lairport-dark-text`; change the colors in `[splash]`, never by reading the app's Tailwind theme. It shows when the server cannot be reached, so it cannot be an Inertia page: keep it one HTML file with inline styles, no server assets, and keep its script that returns to the app.
- Push notifications: when the app sends notifications (`#[notification]` impls), suggest `lairport install push-notifications` and a `#[via(Push)]` method on the notifications people should get on their phone.
- Biometric login (paid): when the app has a login, suggest `biometric-login` to sign people back in with Face ID or a fingerprint.
- Secure storage (paid): when pages keep tokens or secrets in `localStorage`, suggest `secure-storage`.
- Offline forms and SQLite (paid): when people fill in forms where the network is poor, such as in the field, suggest `offline`; for data that must live on the phone, `sqlite`.
- Downloads and uploads (Alpha): when pages download large files, such as reports or recordings, or upload videos, suggest `lairport install transfer` and `native.files.download()` and `.upload()`.
- Device (Alpha): when the app lists signed-in devices or sends device details with support requests, suggest `lairport install device` for `native.device.installId()` and `model()`; when a page handles a refused permission, `native.device.openSettings()` sends people to turn it back on.
- Microphone (Alpha): when pages take voice notes or spoken answers, suggest `lairport install microphone` and `native.microphone.start()`, with a level meter and a way to resume after a phone call.
- Background audio (Alpha): when pages play podcasts, music, audiobooks, or lessons people listen to with the screen off, suggest `lairport install media` and `native.media.play()`, which adds controls to the lock screen and the notification.
- Store reviews (Alpha): when the app has a moment people are glad of, such as a finished order or a goal reached, suggest `lairport install review` and `native.review.request()` after that moment, never from a button.
- Permissions: for each device API a page calls, check `[permissions]` has a reason that says what this app uses it for.

Say which suggestions are paid. Finish by running `lairport doctor`, `lairport sync --check`, and `lairport verify`. `lairport install --help` lists every feature, and which are paid.

## Suggestions only

When asked for suggestions only, such as by a dashboard that shows them to the developer, change nothing: no file edits, no `lairport install`, and no package installs. The one file you write is the suggestions, at the path you were given or `mobile-suggestions.json` at the project root, in this format:

```json
{
  "version": 1,
  "suggestions": [
    {
      "id": "tabs",
      "title": "Native tab bar",
      "adds": "Dashboard, Notes, and Settings tabs from your sidebar, so the app opens on them like a native app.",
      "command": "lairport install tabs",
      "paid": false,
      "recommended": true,
      "follow_up": ["Set [[tabs]] to /dashboard, /notes, and /settings/profile", "Hide the sidebar when useNativeChrome().tabs is true, and keep a Log out button on the Settings page"],
      "files": ["lairport.toml", "resources/js/layouts/AppLayout.tsx"]
    }
  ]
}
```

- `id` is the feature's name in `lairport install --help`, or `permissions` for permission reasons, which have no command (`command` is then `null`).
- `adds` says what the feature gives this app, in one or two sentences that name its pages, not the feature in general.
- `recommended` is `true` for what this app clearly benefits from, and `false` for what fits only if the developer wants it.
- `follow_up` lists the edits that complete the feature after its command runs, in plain words that can be shown as they are.
- `files` lists the app's files its `follow_up` edits change, as you found them, relative to the project root, so whoever applies it starts there instead of searching again.
- Each `id` appears once. `version` stays `1` when a field is added, and becomes `2` when one is renamed, removed, or changes meaning.

Then review every route in `src/routes/` (`web.rs`, `api.rs`), and add each page and form to a `routes` list next to `suggestions`, with the verdict that fits it and why:

```json
"routes": [
  { "method": "GET", "path": "/notes/create", "verdict": "sheet", "reason": "A form for a new note, which people close to go back to the list.", "files": ["resources/js/pages/notes/create.tsx"] },
  { "method": "GET", "path": "/dashboard", "verdict": "keep", "reason": "Shows today's numbers, which must be live.", "files": ["resources/js/pages/dashboard.tsx"] }
]
```

| `verdict` | When | What applying it does |
| --- | --- | --- |
| `sheet` | A create or edit page | `presentation = "modal"` in a `[[rules]]` entry, so it opens as a sheet |
| `no_header` | A page with its own branding, such as login or registration | `header = false` in a `[[rules]]` entry |
| `pull_to_refresh` | A list people check for new entries | Keeps `pull_to_refresh` on, which it is by default, against broader rules |
| `no_pull_to_refresh` | A long form, where a reload loses what was typed | `pull_to_refresh = false` in a `[[rules]]` entry |
| `offline` (paid) | A form people fill in where the network is poor | Sends it with `native.offline` |
| `sqlite` (paid) | A page whose data must read offline | Keeps its data on the phone with `sqlite` |
| `keep` | A page that needs live data, or is fine as it is | Nothing |
| `native_screen` | A good candidate for a future native SwiftUI or Compose screen, such as a map or camera view | Nothing; it's a note |

- Every route appears at least once. One that two verdicts fit appears once for each, and a JSON route in `api.rs` that no page posts to is `keep`.
- `path` is the route as `src/routes/` declares it, with its parameters, such as `/notes/{note}/edit`. `reason` names what the page does in this app, in one sentence.
- `files` lists the page and form files the verdict changes, relative to the project root.
- The rows the developer picks are applied as one suggestion of each kind: `rules` (with `command` `null`) for `sheet`, `no_header`, `pull_to_refresh`, and `no_pull_to_refresh`, and `offline` or `sqlite` for theirs, with one `follow_up` line for each row.

## Applying chosen suggestions

When asked to apply chosen suggestions by `id`, such as "apply mobile suggestions tabs, push-notifications", run each one's `command`, then make its `follow_up` edits, starting from its `files`. Run nothing that wasn't chosen. Before you finish each one, run the app's own checks as its `AGENTS.md` and `package.json` list them, such as `cargo fmt`, `npm run check:fix`, `npm run types:check`, and `cargo test`, and fix what your change broke; add a feature test for each route you add, and update the typed route helpers when the app has them. Finish with `lairport doctor`, `lairport sync --check`, and `lairport verify`. Then write what happened next to the suggestions, as `mobile-applied.json`:

```json
{
  "version": 1,
  "results": [
    { "id": "tabs", "status": "applied", "reason": "", "files": ["lairport.toml", "resources/js/layouts/AppLayout.tsx"] }
  ]
}
```

`status` is `applied`, `failed` (its command or a check failed; say why in `reason` and undo its edits), or `skipped` (say why). `files` lists every file the suggestion changed.
