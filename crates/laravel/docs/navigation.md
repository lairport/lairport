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

The `icon` is one of these built-in names: `bell`, `book`, `bookmark`, `calendar`, `camera`, `cart`, `chart`, `chat`, `check`, `edit`, `filter`, `folder`, `heart`, `home`, `inbox`, `list`, `map`, `money`, `plus`, `search`, `settings`, `share`, `star`, `trash`, `user`, and `wallet`. Each one maps to an SF Symbol on iOS and a Material Symbol on Android. If one platform needs a different symbol, set `sf_symbol` or `material_icon`, which override `icon` on that platform only. On iOS, `sf_symbol` may be any SF Symbol. On Android, the app ships only the built-in icons' Material Symbols, so `material_icon` must be one of those, such as `payments` or `account_balance_wallet`; for another name, the tab shows its `icon`, and `lairport sync` warns you.

A tab bar needs two to five tabs, and each tab needs its own `path`. `lairport config check` reports either problem with the line to fix.

The tab bar shows only on pages under a tab's `path`, so a login page under no tab hides it. On Android, it also hides while the keyboard is open.

A page can sit under more than one tab. The app then selects the tab whose `path` has the most segments, so `/receipts/shared` wins over `/receipts` for `/receipts/shared/42`. Of two with as many segments, the one with fewer [route parameters](#tabs-with-route-parameters) wins, so `/settings` wins over `/{household}`. If they are still equal, the first one in `lairport.toml` wins, and `lairport config check` warns you about the two paths.

Tapping another tab returns to the page it last showed. Tapping the selected tab returns to its own page, or reloads it when already there. Each tab keeps its own history, so Back goes to the previous page in the same tab. On Android, Back on another tab's own page goes to the first tab, and on the first tab's own page it leaves the app.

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

### What a Tab Keeps

A tab keeps the addresses of its pages, not the pages themselves. When you return to a tab, the app visits its last address again, so the page comes with fresh data, at the top, and without what the user typed there. If your layout imports from `@lairport/core/react` or `@lairport/core/vue`, the app makes an Inertia visit, so a [persistent layout](https://inertiajs.com/docs/v3/the-basics/layouts#persistent-layouts) keeps its state.

Since a tab keeps the whole address, put a filter or a search in the URL. Use `replace`, so that Back doesn't go through each value:

```tsx
import { router } from '@inertiajs/react';

function search(value: string) {
    router.get('/receipts', { search: value }, { replace: true, preserveState: true });
}
```

For state that doesn't belong in the URL, such as a half-written note, use Inertia's `useRemember`. Inertia saves the state with the page's place in the history, and restores it when Back returns there:

```tsx
import { useRemember } from '@inertiajs/react';

export default function CreateNote() {
    const [note, setNote] = useRemember('', 'CreateNote');

    return <textarea value={note} onChange={(event) => setNote(event.target.value)} />;
}
```

In Vue, `useRemember` takes an object and returns a ref:

```vue
<script setup lang="ts">
import { useRemember } from '@inertiajs/vue3';

const form = useRemember({ note: '' }, 'CreateNote');
</script>

<template>
    <textarea v-model="form.note" />
</template>
```

A tap on a tab is a new visit, not a step back, so `useRemember` starts empty there. After the user has been to another tab, Back can be a new visit too. If a draft must last through that, save it yourself, as [Keeping a Draft](/app-lifecycle/#keeping-a-draft) shows.

### Logging In as Another User

When the user logs out, or another user logs in, the app forgets where each tab was, so every tab opens its own page again. It learns of the change from the `auth.user` prop, so share that with its `id` on every page, as the starter kits do.

If your pages don't share `auth.user`, call `native.navigation.reset()` once the login or logout has succeeded:

```ts
router.post('/logout', {}, {
    onSuccess: () => native.navigation.reset(),
});
```

## Going Back

On Android, the phone's own Back button or gesture goes back. On iOS, a swipe from the edge of the screen does, whether or not your app has a [native header](#adding-a-native-header). It starts at the left edge, or at the right edge when the phone's language is written from right to left. The native header's Back button does the same on both phones.

All of them stay within the current tab, and first ask the handlers your page gave to [`native.app.onBack`](/app-lifecycle/). When a handler takes the swipe, the page slides back into place.

On Android, Back first closes an open modal `<dialog>` or popover. It also closes the dialogs, menus and select lists of packages such as Radix, with the Escape key. There is one exception, on a page that belongs to no tab: when Back itself opened the page and the user hasn't touched it since, its dialog stays, and Back goes to the page before.

The swipe does nothing where the header would show no Back button, which is on a tab's own page and on the first page the app opened. It is also off in a [sheet](#opening-pages-in-a-sheet), which closes with a swipe down instead.

A visit with Inertia's `replace` option takes the place of the page before it, so Back skips that page.

### Going Back After a Form

Inertia shows the last page the way the user left it, at the same scroll position. After a form, that page can be out of date, such as a list that still has the note the user just deleted. So when any form was sent since the page came, Back in the app shows the page and asks your server for it again. A list made with `inertia::scroll` keeps the user's place and loads its rows again, with one request for each page of rows down to there. When the server can't be reached, the old page stays.

On iOS, and in Android apps built before Lairport 0.14, this differs in one case, in an app with tabs. After a form on a page of its own, such as an edit page, the form is between the list and the page the user is on. Back then opens the list as a new visit, at its top, whatever you choose below.

To save those requests on a long list, leave its page out in `app.tsx`, or `app.ts` for Vue:

```ts
import { native } from '@lairport/core';

native.navigation.refreshOnBack((page) => page.component !== 'Notes/Index');
```

The function gets the page that Back goes to, with its `component`, `url`, and `props`, and returns whether to ask for it again. A page you leave out keeps its rows and its scroll position, so it can show an old row until the user refreshes it.

To let a page's handler decide, send a prop with the page and read it in the function, such as `(page) => page.props.keep_on_back !== true`.

You have nothing to turn on, but your layout must import from `@lairport/core/react` or `@lairport/core/vue`. It works on phones and in the desktop app, and once you deploy it, also in the apps you have already released. In a browser, Back stays as Inertia has it. A form is any Inertia visit that isn't a `GET`. If you send one with `fetch`, call `router.reload()` yourself.

To keep every page as the user left it, pass `false`:

```ts
native.navigation.refreshOnBack(false);
```

### Motion Between Pages

On iOS, a new page slides in over the last one, and slides out again when the user goes back. On Android, the new page fades in as it moves a short way. You have nothing to turn on, but your layout must import from `@lairport/core/react` or `@lairport/core/vue`, which tells the app about each Inertia visit.

A page appears without motion when:

- The user taps a tab.
- The page has the same path as the last one, such as a list with another filter.
- The visit uses Inertia's `replace` or `viewTransition` option.
- The page loads in full instead of through Inertia.
- A sheet opens or closes, because the sheet itself moves.
- The phone is set to reduce motion. The swipe still goes back then.

The swipe and the motion need an app built with Lairport 0.14 or later.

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

### Adding a Page's Own Buttons

A page can put its own buttons in the native header, such as Save on a form. Wrap the page's web buttons in `<NativeHeader>`, and describe the native ones in its `actions` and `menu` props:

```tsx
import { router, useForm } from '@inertiajs/react';
import { NativeHeader } from '@lairport/core/react';

export default function EditReceipt({ receipt }: { receipt: { id: number; title: string } }) {
    const form = useForm({ title: receipt.title });
    const save = () => form.put(`/receipts/${receipt.id}`);
    const remove = () => router.delete(`/receipts/${receipt.id}`);

    return (
        <>
            <NativeHeader
                actions={[{ label: 'Save', icon: 'check', onClick: save, disabled: form.processing }]}
                menu={[
                    { label: 'History', href: `/receipts/${receipt.id}/history` },
                    { label: 'Delete', onClick: remove, destructive: true },
                ]}
            >
                <button onClick={save} disabled={form.processing}>Save</button>
                <button onClick={remove}>Delete</button>
            </NativeHeader>

            <input value={form.data.title} onChange={(event) => form.setData('title', event.target.value)} />
        </>
    );
}
```

In Vue, the web buttons go in the default slot:

```vue
<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { NativeHeader } from '@lairport/core/vue';

const props = defineProps<{ receipt: { id: number; title: string } }>();
const form = useForm({ title: props.receipt.title });
const save = () => form.put(`/receipts/${props.receipt.id}`);
</script>

<template>
    <NativeHeader :actions="[{ label: 'Save', icon: 'check', onClick: save, disabled: form.processing }]">
        <button :disabled="form.processing" @click="save">Save</button>
    </NativeHeader>

    <input v-model="form.title" />
</template>
```

The children show wherever the app doesn't draw the buttons: in a browser, in the desktop app, in an app built before Lairport 0.14, and on a page whose rule hides the header. So put everything the page needs in them, the menu's items too.

Each item has a `label`, and either an `href`, which opens a page with an Inertia visit, or an `onClick`. You may also set these keys:

- `icon` takes one of the names that `[[tabs]]` uses. A button without an icon shows its label.
- `disabled` dims the item and ignores taps.
- `destructive` draws the item in red.

The header has room for two of the `actions`. Any others go to the top of the header's menu, followed by the items in `menu`, a line, and your `[[menu]]` links. On Android, those links move from the bar into the menu on such a page.

The buttons need `[header]` in `lairport.toml`, and `lairport-laravel` 0.14 or later on your server. In a [sheet](#opening-pages-in-a-sheet), they show in the sheet's own bar, without the `[[menu]]` links. Use one `<NativeHeader>` on a page. If there are more, the app shows only the last one.

### Platform Support

The native header and menu are Stable on Android and Beta on iOS. Your server needs `lairport` 0.2.1 or newer to read `[header]` and `[[menu]]`.

## Following Your App's Dark Mode

The header, tab bar, and status bar follow the phone's light or dark setting. If your app has a setting of its own, pass the user's choice to `native.setTheme`, so the native parts match your pages:

```ts title="resources/js/theme.ts"
import { native } from '@lairport/core';

type Theme = 'light' | 'dark' | 'system';

const phone = () => window.matchMedia('(prefers-color-scheme: dark)');
const saved = () => (localStorage.getItem('theme') as Theme | null) ?? 'system';

function paint() {
    const dark = saved() === 'dark' || (saved() === 'system' && phone().matches);
    document.documentElement.classList.toggle('dark', dark);
}

export function setTheme(theme: Theme) {
    localStorage.setItem('theme', theme);
    paint();
    void native.setTheme(theme);
}

export function startTheme() {
    phone().addEventListener('change', paint);
    setTheme(saved());
}
```

Call `startTheme` in your `app.tsx` or `app.ts`, so it runs as each page loads, and `setTheme` when the user changes the setting. `'system'` follows the phone again. The app remembers the last theme for its next launch.

In dark mode, the header and tab bar take the color of `dark_background` under `[splash]`, or the system's dark colors without it. In a browser and the desktop app, `native.setTheme` does nothing.

The hybrid starter kit already does this, in `resources/js/hooks/use-appearance.tsx`. If a [native screen](/native-screens/) can change the setting too, listen for the `lairport:theme` window event, whose `detail` is the new theme.

## Setting Rules for Pages

A `[[rules]]` table changes how the app treats the pages that match it. Its `patterns` are regular expressions, matched against the URL path. They may use only the [syntax that iOS and Android share](#writing-patterns). A rule can then set these keys:

The `pull_to_refresh` key decides whether pulling down reloads a page. It defaults to `true`, so set it to `false` on a page where a reload would lose what the user typed. While a page shows a modal `<dialog>` or a popover, such as a bottom sheet from a modal package, pulling down belongs to it instead, so a swipe that closes the sheet never reloads the page beneath. On Android, a list that scrolls inside the page keeps the pull until it's back at its top, and so does an element with `touch-action: none`, such as a drawing canvas or a map.

The `header` key decides whether a page shows the native header. It defaults to `true`, so set it to `false` on a page with its own branding, such as the login page.

The `large_title` key shows a page's title large, as the top page of an iOS app does. It defaults to `false`, and it has no effect on Android.

The `presentation` key decides how a page opens. It defaults to `push`, which opens the page in place. Set it to `modal` to [open the page in a sheet](#opening-pages-in-a-sheet). Set it to `native` to show your own SwiftUI or Compose screen for the page, as [Native Screens](/native-screens/) describes. A page whose component has no screen opens as its web page.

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

### Opening Pages in a Sheet

With `presentation = "modal"`, a page opens in a sheet that slides up over the page before it, as the form for a new record does in most apps. When the sheet's form redirects to a page that isn't `modal`, such as the record it created, the sheet closes and that page opens under it.

The user can also leave a sheet in two ways:

- The Close button, a swipe down on iOS, or a tap above the sheet on Android closes the whole sheet and returns to the page under it, however many pages the sheet has shown. If the app opened on the sheet's page, such as from a link, the first tab opens instead.
- Android's Back goes one page back. It closes the sheet when that page is the one under it.

Closing a sheet doesn't call your `native.app.onBack` handlers, so a page can't keep its sheet open. Android's Back does call them.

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

Every page receives a `native` prop, which `lairport init` shares from your Inertia middleware. Its `chrome` field says which parts of the current page's navigation the installed app draws:

```json
{
    "is_app": true,
    "platform": "android",
    "version": "1.2.0",
    "chrome": { "header": true, "tabs": true, "actions": true }
}
```

The `header` and `tabs` fields follow your `[[rules]]` and `[[tabs]]`. So `header` is `false` on a page whose rule hides the header, and `tabs` is `false` on a page under no tab, such as `/login`. The `actions` field is `true` when the header shows the buttons of [`<NativeHeader>`](#adding-a-pages-own-buttons). On a page in a sheet, each field says what the app has, because the sheet has a bar of its own.

The `chrome` field is `null` in a browser, and in an app built before apps reported their chrome. Read it through the prop, never by parsing the user agent yourself.

Your server works the fields out from its own `lairport.toml`, but an installed app keeps the tabs it was built with. After you change `[[tabs]]`, an older app can draw a tab bar where the prop says it doesn't, or the other way around.

In React, the `useNativeChrome()` hook from `@lairport/core/react` reads this for you. It returns `header`, `tabs`, and `actions`, and all three are `false` in a browser and in the desktop app. A layout uses `chrome.header` to skip its own header when the app draws one. To choose between your sidebar and the app's navigation, test the platform instead, because `chrome.tabs` is `false` on a phone's page under no tab:

```tsx
import { usePage } from '@inertiajs/react';
import { useNativeChrome, type NativeProp } from '@lairport/core/react';

export default function AppLayout({ children }: { children: React.ReactNode }) {
    const platform = usePage<{ native?: NativeProp }>().props.native?.platform;
    const chrome = useNativeChrome();

    if (platform === 'ios' || platform === 'android') {
        return (
            <>
                {!chrome.header && <MobileHeader />}
                <main>{children}</main>
            </>
        );
    }

    return <SidebarLayout>{children}</SidebarLayout>;
}
```

A phone never shows the sidebar with this layout, so give every page a way in through your tabs, the header's menu, or a link.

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
