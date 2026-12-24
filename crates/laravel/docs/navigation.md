# Navigation and Native Chrome

## Introduction

Your pages still run in the app's WebView, but the app can draw the navigation around them: a tab bar along the bottom, and a header with each page's title along the top. You describe both in `lairport.toml`, so you don't write any native code.

Your layouts need to know which of this the app draws, so they don't show the same navigation twice. This guide covers that too.

## Adding a Native Tab Bar

If you would like a tab bar, add a `[[tabs]]` table for each tab. Each tab needs a `title`, the `path` of the page it opens, and an `icon`. This example gives an app three tabs:

```toml title="lairport.toml"
[[tabs]]
title = "Home"
path = "/dashboard"
icon = "home"

[[tabs]]
title = "Receipts"
path = "/receipts"
icon = "folder"

[[tabs]]
title = "Settings"
path = "/settings"
icon = "settings"
```

The `icon` is one of these built-in names: `bell`, `book`, `bookmark`, `calendar`, `camera`, `cart`, `chart`, `chat`, `folder`, `heart`, `home`, `inbox`, `list`, `map`, `money`, `plus`, `search`, `settings`, `star`, `user`, and `wallet`. Each one maps to an SF Symbol on iOS and a Material Symbol on Android. If one platform needs a different symbol, set `sf_symbol` or `material_icon`, which override `icon` on that platform only. On iOS, `sf_symbol` may be any SF Symbol. On Android, the app ships only the built-in icons' Material Symbols, so `material_icon` must be one of those, such as `payments` or `account_balance_wallet`; for another name, the tab shows its `icon`, and `lairport sync` warns you.

A tab bar needs two to five tabs, and each tab needs its own `path`. `lairport config check` reports either problem with the line to fix.

The tab bar shows only on pages under a tab's `path`, so a login page under no tab hides it. When a page sits under more than one tab, the tab with the longest matching path is selected, so `/receipts` is selected for `/receipts/42`. Tapping another tab returns to the page it last showed, and tapping the selected tab returns to its own page, or reloads it when already there. When your layout imports from `@lairport/core/react` or `@lairport/core/vue`, each tap is an Inertia visit, so your layout keeps its state. Each tab keeps its own history, so Back goes to the previous page in the same tab. On Android, Back on another tab's own page goes to the first tab, and on the first tab's own page it leaves the app. On Android, the tab bar hides while the keyboard is open.

### Tabs With Route Parameters

If your pages live under a value from the URL, such as `/sunny-house/lists` for a household, give the tab's `path` a route parameter in braces, as you would in a route:

```toml title="lairport.toml"
[[tabs]]
title = "Lists"
path = "/{household}/lists"
icon = "list"

[[tabs]]
title = "Notes"
path = "/{household}/notes"
icon = "inbox"
```

A route parameter matches any value, so the Lists tab is selected on `/sunny-house/lists` and `/beach-house/lists/7` alike. When you tap a tab, the app fills each parameter with the value from the last page it showed that had one, so moving from `/sunny-house/lists` to the Notes tab opens `/sunny-house/notes`. Until a page has given a value, the tab opens your start page. A parameter wraps a whole segment, so `/house-{id}` isn't one, and `lairport config check` says so.

If you would like a starting point, `lairport install tabs` adds a Home tab and a Settings tab, which you may then change. The native tab bar is Stable on Android and Beta on iOS.

## Adding a Native Header

The native header is a title bar that the app draws above each page, in the colors of your splash screen. Each page sets its own title with Inertia's `<Head>` component, and the header shows that title:

```tsx
import { Head } from '@inertiajs/react';

export default function Receipts() {
    return (
        <>
            <Head title="Receipts" />

            <main>Your receipts</main>
        </>
    );
}
```

To turn the header on, add a `[header]` table to `lairport.toml`:

```toml title="lairport.toml"
[header]
```

The table has no settings yet, so an empty one is enough. The header takes its colors from `[splash]`. A back button appears on any page you reached from another page, but not on a tab's own page.

To add links to the header's menu, add a `[[menu]]` table for each link. A menu link takes the same `title`, `path`, and `icon` as a tab, and the menu needs `[header]`:

```toml title="lairport.toml"
[header]

[[menu]]
title = "Help"
path = "/help"
icon = "chat"

[[menu]]
title = "Settings"
path = "/settings"
icon = "settings"
```

On Android, the first links show as icons when they fit, and the rest open from the overflow menu. On iOS, they open from a menu button.

The native header and menu are Stable on Android and Beta on iOS. Your server needs `lairport` 0.2.1 or newer to read `[header]` and `[[menu]]`.

## Setting Rules for Pages

A `[[rules]]` table changes how the app treats the pages that match it. Its `patterns` are regular expressions, matched against the URL path. They may use only the [syntax that iOS and Android share](#writing-patterns). A rule can then set these keys:

The `pull_to_refresh` key decides whether pulling down reloads a page. It defaults to `true`, so set it to `false` on a page where a reload would lose what the user typed. While a page shows a modal `<dialog>` or a popover, such as a bottom sheet from a modal package, pulling down belongs to it instead, so a swipe that closes the sheet never reloads the page beneath.

The `header` key decides whether a page shows the native header. It defaults to `true`, so set it to `false` on a page with its own branding, such as the login page.

The `large_title` key shows a page's title large, as the top page of an iOS app does. It defaults to `false`, and it has no effect on Android.

The `presentation` key decides how a page opens. It defaults to `push`, which opens the page in place. Set it to `modal` to open the page in a sheet that slides up over the page before it, as the form for a new record does in most apps. The sheet has a Close button, and a swipe down on iOS or Back on Android closes it too, returning to the page under it. When the sheet's form redirects to a page that isn't `modal`, such as the record it created, the sheet closes and that page opens under it. Set it to `native` to show your own SwiftUI or Compose screen for the page, as [Native Screens](/native-screens/) describes. A page whose component has no screen opens as its web page.

The `save_offline` key lets a native screen [open without a connection](/native-screens/#opening-without-a-connection). It defaults to `false`.

The `minimum_version` key names the oldest version of your app that gets the rule, as [Rolling Out a Rule](#rolling-out-a-rule) describes. Without it, every version gets the rule.

Rules apply in order, the way CSS cascades: a page takes each key from the last matching rule that sets it, and a key no rule sets keeps its default. So you only write rules for the pages that differ, and a later rule changes only the keys it names. This example hides the header on the login and registration pages, and turns pull to refresh off there too:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/login$", "^/register$"]
header = false
pull_to_refresh = false

[[rules]]
patterns = ["^/dashboard$"]
large_title = true

[[rules]]
patterns = ["/create$", "/edit$"]
presentation = "modal"
```

A later rule doesn't undo an earlier one's keys. Here the chat page keeps the header hidden and also turns off pull to refresh:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/chat"]
header = false

[[rules]]
patterns = ["^/chat/\\d+$"]
pull_to_refresh = false
```

A sheet slides up over a picture of the page it leaves when your layout imports from `@lairport/core/react` or `@lairport/core/vue`, which connects the app to Inertia's router. Without that import, the page behind the sheet shows the app's background color instead.

### Writing Patterns

Lairport, iOS, and Android each read your patterns, so a pattern may use only what all three understand. Most patterns need no more than `^`, `$`, `[^/]+`, and `\d+`. In a TOML string with double quotes, write each backslash twice, as in `"^/chat/\\d+$"`. The `lairport config check` command reports a pattern that doesn't fit.

It refuses a pattern that isn't a valid regular expression, or that has any of these:

| Refused | Example |
| --- | --- |
| Look-ahead and look-behind | `^/receipts/(?!new)`, `(?<=/receipts)/new$` |
| References to an earlier group | `^/(\w+)/\1$` |
| Atomic groups | `(?>/receipts)/new$` |
| The `\Z` anchor | `/edit\Z` |

Since a later rule wins, you don't need look-ahead to leave a page out. Match every page with one rule, and set the key back in a rule after it:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/receipts/[^/]+$"]
pull_to_refresh = false

[[rules]]
patterns = ["^/receipts/new$"]
pull_to_refresh = true
```

It warns about a pattern that a phone may refuse or read in another way, and names the fix when there is one:

| Warning for | Write instead |
| --- | --- |
| A named group such as `(?P<id>\d+)` or `(?<user_id>\d+)` | `(?<id>\d+)` or `(\d+)` |
| A `}` on its own, as in `/a}` | `/a\}` |
| The word edges `\<`, `\>`, `\b{start}`, and `\b{end}` | `\b` |
| `\u{e9}` | `\x{e9}` |
| `\pL` | `\p{L}` |
| The flags `u`, `U`, and `R`, as in `(?U)` | The pattern without the flag |
| `~~` in a character class, as in `[a-g~~b-h]` | A class without `~~` |

The app skips a pattern that the phone can't read, and the rest of your rules still apply.

## Reading the Chrome in Your Pages

Every page receives a `native` prop, which `lairport init` shares from your Inertia middleware. Its `chrome` field says which parts of the page's navigation the installed app draws:

```json
{
    "is_app": true,
    "platform": "android",
    "version": "1.2.0",
    "chrome": { "header": true, "tabs": true }
}
```

The `chrome` field is `null` in a browser, and in an app built before apps reported their chrome. Read it through the prop, never by parsing the user agent yourself.

In React, the `useNativeChrome()` hook from `@lairport/core/react` reads this for you. It returns `header` and `tabs`, and both are `false` in a browser. A layout uses it to skip its own navigation when the app draws one:

```tsx
import { useNativeChrome } from '@lairport/core/react';

export default function AppLayout({ children }: { children: React.ReactNode }) {
    const chrome = useNativeChrome();

    return chrome.tabs ? <main>{children}</main> : <SidebarLayout>{children}</SidebarLayout>;
}
```

The `<AppOnly>` and `<WebOnly>` components show their children only in the app, or only in a browser. They read the same prop, so the wrong content never flashes first. The [JavaScript adapter](/js-adapter/#using-the-native-chrome) documents both in full.

In Vue, import `useNativeChrome()`, `<AppOnly>`, and `<WebOnly>` from `@lairport/core/vue` instead. `useNativeChrome()` returns a computed ref there, which follows the page as Inertia visits.

## Where the Navigation Comes From

Your tabs, header, and menu are built into the app from `lairport.toml`. A change to `[[tabs]]`, `[header]`, or `[[menu]]` reaches people in a new build, so an app they installed earlier keeps the ones it came with.

Your `[[rules]]` are built in too, but the app also asks your server for them each time it starts. So when you deploy a change to `lairport.toml`, the rules change in the apps people already have, with no new build. This works in every app built with Lairport 0.9 or later. For the other changes you may make, see [What Reaches Installed Apps](/updating-installed-apps/#what-reaches-installed-apps).

The app keeps the last rules it got from your server, so it also has them when it starts without a connection. When your server doesn't answer, the app asks again as the user opens more pages. Until it has rules from your server, it uses the ones it was built with. Apps built before Lairport 0.14 don't keep the server's rules, and ask only once each time they start.

The `lairport-laravel` crate serves the rules at `/.well-known/lairport/path-configuration.json`, so you have no route to add. To see that document, run `lairport config path-config`.

> **Note**
>
> If you answer this address without `lairport-laravel`, keep the first rule as `lairport config path-config` prints it. Its pattern is `.*` and it sets every key, and the app ignores a document whose first rule doesn't.

### Rolling Out a Rule

A rule reaches every installed app, including versions that don't have what the rule needs. A rule with `presentation = "native"`, for example, needs a build that has the screen. When a rule needs something new in the app, add `minimum_version` with the first `version` of your app that has it:

```toml title="lairport.toml"
[app]
version = "1.4.0"

[[rules]]
patterns = ["^/receipts/\\d+$"]
presentation = "native"
minimum_version = "1.4.0"
```

Then release it in this order:

1. Deploy your server. It leaves the rule out for every app older than `1.4.0`.
2. Release the build. Each person gets the rule once they have it.
3. Remove `minimum_version` when nobody uses an older version, because the rule then goes to every app.

Your server compares the versions, so this protects the apps you have already released too. Apps built with Lairport 0.13.1 or earlier don't say which version they are when they ask for the rules, so they never get a rule with `minimum_version`.

> **Caution**
>
> Version 0.13 of `lairport-laravel` refuses a `lairport.toml` file with a key it doesn't know. Deploy 0.14 before you add `minimum_version` or `save_offline` to a rule.

### Renaming a Path

An installed app keeps the paths of its tabs, its menu links, and `start_path`, and people still open the deep links and notifications you have already sent. So when you rename a route, keep the old one, and let it render the page instead of redirecting. After a redirect to a path under no tab, an old app hides its tab bar. [Keeping Old Paths Working](/updating-installed-apps/#keeping-old-paths-working) shows how.

### Pages on Other Hosts

The tab bar and the menu belong to your app's own pages, so they hide on a page of a host in `server.allowed_hosts`, such as a sign-in page. If your app has a native header, it stays, with its Back button.

Set `server.url` to the address your site ends on. If `https://acme.com` redirects to `https://www.acme.com`, use the second one, because to the app they are two different hosts. The `lairport doctor --release` command warns you about such a redirect. If your site is moving, follow [Moving to a New Domain](/updating-installed-apps/#moving-to-a-new-domain) instead.

## Next Steps

Once your navigation is in place, read [Native Plugins](/native-plugins/#the-native-header) for the header in more detail, and the [JavaScript Adapter](/js-adapter/#using-the-native-chrome) for the hooks your layouts use. The [configuration reference](/configuration/) lists every key in `[[tabs]]`, `[header]`, `[[menu]]`, and `[[rules]]`.
