// The screens each starter kit's check takes, in order. A step can switch the device to dark mode,
// visit a page, click a button, fill and submit a form, run SQL against the app's database, check
// what the server stored with `query` and `equals`, and take a screenshot named `screen`, whose
// page must match `expect`. On Android, `recreate: true` makes the app's activity again. A step
// with `phone: true` runs only on the iOS and Android apps, and one with `debug: true` only on
// debug builds, not the cloud's release APK. Against a deployed server (`--upstream`), steps with
// `upstream: true` run too, those with `local: true` don't, SQL is skipped, and a `query` is checked
// with its `page` instead: a prop on that page, such as the signed-in user's name.
//
// These work a native screen by touch, on the iOS and Android apps. A control is named by its test
// name, such as a field's `email` or a form's `submit`, or else by its text:
//   nativeFill: { email: '...' }   types in each field, in place of what it holds
//   nativeScroll: 'Log out'        scrolls down until the control is on screen
//   nativeTap: 'submit'            taps the control
//   nativeText: '...'              the screen must show this text
//   nativeGone: '...'              the screen must no longer show it
//   nativeMenu: 'About'            taps an item of the header's menu, or its button in the header
//   nativeBack: true               Android's Back button, or the header's Back on iOS
//   nativePull: true               pulls the page down, to refresh it
//   nativeSwipeDown: true          swipes an open sheet down, on iOS only
//   nativeEdgeSwipe: 'left'        swipes from that edge of the screen, on iOS only
// These check where the step left the app, all in one check with the step's label. Desktops skip the
// native ones:
//   at: '/notes/7?show=open'       the path and query of the page on screen, or null when it is no
//                                  page of the server's, such as the offline page
//   typed: { title: '...' }        what the page's fields hold
//   pageText: '...'                the page showed this text, if only for a moment of the step
//   scrolled: true                 the page is not at its top
//   loads: 1                       how many pages the step loaded in full. An Inertia visit is none
//   nativeSelected: 'Notes'        the tab bar's selected tab, or null for a page without a tab bar
//   nativeHidden: ['Close']        a screen reader finds no native control or text with this name
// A step with `only: 'ios'`, `only: 'android'` or `only: 'desktop'` runs there alone. `restart: true`
// closes the app and starts it again. `upgrade: true` installs the new app over the older one that
// android-upgrade starts in, and opens it. One with `needs: '<file>'` runs only in an app that has
// that file, as an app from an earlier release keeps the pages its kit had then.
// `rejections: true` checks that no page so far left a promise rejected.
// These break the server on purpose, at the proxy in front of it:
//   fault: { path: '/login', method: 'POST', status: 500, headers: {} }
//                                  each request to the path gets this answer. In place of `status`,
//                                  `close: true` drops the connection, `delay: 3000` waits that many
//                                  milliseconds, and `rewrite: (body) => body` changes the reply.
//                                  Without `method`, every request to the path. A pattern as the
//                                  path, such as /^\/build\/assets\/Profile-/, matches a built script
//   faultClear: true               the server answers again
//   server: 'stopped'              from this step on, before anything else in it, the whole server is
//                                  away: `stopped` refuses connections, `hang` never answers, and
//                                  `502` answers as a proxy does. `up` brings it back
//   requests: { method: 'POST', path: '/login', equals: 1 }
//                                  how many requests came since the last `fault`
const user = { name: 'Ada Lovelace', email: 'ada@example.com', password: 'cleared-for-takeoff' };

// The hybrid kit's screen for a page that breaks, new in Lairport 0.14.
const ERROR_SCREEN = 'resources/js/components/error-boundary.tsx';

const firstPage = [
    { visit: '/', screen: 'first-page', label: 'First page', expect: '.' },
    { dark: true },
    { visit: '/', screen: 'first-page-dark', label: 'First page in dark mode', expect: '.' },
    { dark: false },
];

// tests/visual/chrome, a small app for what the app draws around a page. It takes no
// screenshots: it reads the selected tab and the page's address after each step. A tap on a
// native control goes through the app, and `click` is a link on the page itself.
const shell = [
    // Tabs, as a guest: every page a guest sees says that no one is signed in, which must not
    // make the app forget its tabs.
    { visit: '/home', at: '/home', nativeSelected: 'Home', nativeHidden: ['Back'], label: 'The first tab opens, without a Back' },
    { nativeTap: 'Notes', at: '/notes', nativeSelected: 'Notes', loads: 0, label: 'A tab opens its page as an Inertia visit' },
    { click: 'Note 7', at: '/notes/7', nativeSelected: 'Notes', label: "A page below a tab's own keeps the tab selected" },
    { nativeTap: 'Home', at: '/home', nativeSelected: 'Home', label: 'Another tab opens its own page' },
    { nativeTap: 'Notes', at: '/notes/7', nativeSelected: 'Notes', label: 'A tab returns to the page it last showed, for a guest too' },
    { nativeTap: 'Notes', at: '/notes', nativeSelected: 'Notes', label: 'The selected tab goes back to its own page' },
    { nativeTap: 'Notes', at: '/notes', nativeSelected: 'Notes', loads: 1, label: 'The selected tab reloads its own page' },

    // Back stays in its tab, whatever other tabs were open in between.
    { click: 'Note 7' },
    { click: 'Next note', at: '/notes/8', nativeSelected: 'Notes', label: 'A second page opens in the tab' },
    { nativeTap: 'Home', at: '/home', nativeSelected: 'Home', label: 'Another tab opens over two pages' },
    { nativeTap: 'Notes', at: '/notes/8', nativeSelected: 'Notes', label: 'The tab returns to its second page' },
    { nativeBack: true, at: '/notes/7', nativeSelected: 'Notes', label: 'Back stays in the tab after a tab switch' },
    { nativeBack: true, at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Back'], label: "Back ends at the tab's own page, which has no Back" },
    { only: 'android', click: 'Note 7' },
    { only: 'android', nativeTap: 'Back', at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Back'], label: "The header's Back returns to the list" },
    { only: 'android', nativeBack: true, at: '/home', nativeSelected: 'Home', label: "Android's Back on another tab's own page opens the first tab" },

    // Back finds the list where the user left it.
    { visit: '/notes' },
    { click: 'Go to the last note' },
    { click: 'Note 40', at: '/notes/40', nativeSelected: 'Notes', label: 'The last note of the list opens' },
    { nativeBack: true, at: '/notes', scrolled: true, nativeSelected: 'Notes', label: 'Back returns to the list at its scroll position' },

    // A filter replaces its history entry, so one Back leaves the page.
    { visit: '/notes' },
    { click: 'Note 7' },
    { click: 'Show open' },
    { click: 'Show done' },
    { click: 'Show all', at: '/notes/7?show=all', nativeSelected: 'Notes', label: 'Three filter values replace each other' },
    { nativeBack: true, at: '/notes', nativeSelected: 'Notes', label: 'One Back after three filter values returns to the list' },

    // A sheet of two pages closes at once.
    { visit: '/notes' },
    { click: 'New note' },
    {
        only: 'android', at: '/notes/create', nativeHidden: ['Home', 'Notes', 'Account', 'About', 'More options', 'All notes'],
        label: 'An open sheet hides the header and tab bar from screen readers',
    },
    { click: 'Add tags', at: '/notes/create/tags', label: 'A second page opens in the sheet' },
    { nativeTap: 'Close', at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Close'], label: 'Close leaves a sheet of two pages for the page under it' },
    { only: 'android', click: 'New note' },
    { only: 'android', click: 'Add tags' },
    { only: 'android', nativeBack: true, at: '/notes/create', label: "Android's Back in a sheet goes one page back" },
    { only: 'android', nativeBack: true, at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Close'], label: "Android's Back on a sheet's first page closes it" },
    { only: 'ios', click: 'New note' },
    { only: 'ios', click: 'Add tags' },
    { only: 'ios', nativeSwipeDown: true, at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Close'], label: 'A swipe down closes a sheet of two pages' },

    // A form in the sheet redirects to a page that isn't a sheet's.
    { visit: '/notes' },
    { click: 'New note' },
    { fill: { title: 'Buy milk' }, at: '/notes/41', nativeSelected: 'Notes', nativeHidden: ['Close'], label: "A form's redirect closes the sheet and opens under it" },
    { nativeBack: true, at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Close'], label: 'Back from there returns to the list, not to the sheet' },
    { click: 'New note' },
    { nativeTap: 'Save', at: '/notes/41', nativeSelected: 'Notes', nativeHidden: ['Close', 'Save'], label: "The page's Save button in the sheet's bar sends the form, and goes with the sheet" },

    // Pull to refresh.
    { visit: '/home' },
    { nativePull: true, at: '/home', nativeSelected: 'Home', loads: 1, label: 'Pulling down reloads the page' },

    // A page under no tab, from the header's menu.
    { nativeMenu: 'About', at: '/about', nativeSelected: null, label: 'A page under no tab hides the tab bar' },
    { nativePull: true, at: '/about', loads: 0, label: 'Pulling down does nothing where a rule turns it off' },
    { nativeBack: true, at: '/home', nativeSelected: 'Home', label: 'Back returns from it to the tab' },

    // The page's own buttons in the header.
    { click: 'Header buttons' },
    { nativeTap: 'Star', at: '/home/buttons?pressed=star', nativeSelected: 'Home', label: "The header's first button acts" },
    { nativeTap: 'Share', at: '/home/buttons?pressed=share', nativeSelected: 'Home', label: "The header's second button, with an icon, acts" },
    { nativeMenu: 'Print', at: '/home/buttons?pressed=print', nativeSelected: 'Home', label: 'The third button acts from the menu' },
    { nativeMenu: 'Archive', at: '/home/buttons?pressed=archive', nativeSelected: 'Home', label: "The page's own menu item acts" },
    { nativeMenu: 'About', at: '/about', nativeSelected: null, nativeHidden: ['Star', 'Share'], label: "The app's own menu item follows the page's, and the next page drops the buttons" },
    { visit: '/notes/7' },
    { nativeTap: 'Next filter', at: '/notes/7?show=open', nativeSelected: 'Notes', label: 'A filter button in the header acts' },
    { nativeTap: 'Next filter', at: '/notes/7?show=done', nativeSelected: 'Notes', label: 'The filter button stays after the query changes' },
    { nativeTap: 'Notes', at: '/notes', nativeSelected: 'Notes', nativeHidden: ['Next filter'], label: 'The next page drops the filter button' },

    // A page that takes Back itself, with `native.app.onBack`.
    { visit: '/home' },
    { click: 'Unsaved changes' },
    { nativeBack: true, at: '/home/unsaved?asked=1', nativeSelected: 'Home', label: 'Back asks a page with an onBack handler, and stays' },
    { only: 'ios', nativeEdgeSwipe: 'left', at: '/home/unsaved?asked=2', nativeSelected: 'Home', label: 'A swipe back asks it too, and stays' },
    { nativeTap: 'Home', at: '/home', nativeSelected: 'Home', label: 'The tab leaves that page' },

    // The swipe back on iOS, where the header has a Back and nowhere else.
    { only: 'ios', visit: '/home' },
    { only: 'ios', nativeTap: 'Notes', at: '/notes', nativeSelected: 'Notes', label: 'The list opens for the swipe' },
    { only: 'ios', click: 'Go to the last note' },
    { only: 'ios', click: 'Note 40' },
    { only: 'ios', nativeEdgeSwipe: 'left', at: '/notes', scrolled: true, nativeSelected: 'Notes', label: 'A swipe back returns to the list at its scroll position' },
    { only: 'ios', nativeEdgeSwipe: 'left', at: '/notes', nativeSelected: 'Notes', label: "A swipe on a tab's own page does nothing" },
    { only: 'ios', click: 'New note' },
    { only: 'ios', nativeEdgeSwipe: 'left', at: '/notes/create', label: 'A swipe in a sheet does nothing' },
    { only: 'ios', nativeTap: 'Close', at: '/notes', nativeSelected: 'Notes', label: 'Close leaves the sheet after the swipe' },
    { only: 'ios', rtl: true },
    { only: 'ios', visit: '/notes' },
    { only: 'ios', click: 'Note 7' },
    { only: 'ios', nativeEdgeSwipe: 'left', at: '/notes/7', nativeSelected: 'Notes', label: 'Right to left, a swipe from the left edge does nothing' },
    { only: 'ios', nativeEdgeSwipe: 'right', at: '/notes', nativeSelected: 'Notes', label: 'Right to left, a swipe from the right edge goes back' },
    { only: 'ios', rtl: false },

    // The next user starts with each tab's own page.
    { visit: '/login', at: '/login', nativeSelected: null, label: 'The login page is under no tab' },
    { fill: { name: 'ada' }, at: '/home', nativeSelected: 'Home', label: 'Ada signs in' },
    { nativeTap: 'Account', at: '/account', nativeSelected: 'Account', label: 'Ada opens her Account tab' },
    { click: 'Details', at: '/account/details', nativeSelected: 'Account', label: "Ada opens a page below the Account tab's own" },
    { click: 'Log out', at: '/login', nativeSelected: null, label: 'Ada logs out' },
    { fill: { name: 'grace' }, at: '/home', nativeSelected: 'Home', label: 'Grace signs in' },
    { nativeTap: 'Account', at: '/account', nativeSelected: 'Account', label: "A tab opens its own page for the next user, not the last user's" },
    { secrets: true, label: 'No session cookie in the device log' },
];

// The same app while its server is away, on desktops too. A page that leaves for the offline page
// has no address of the server's, and opens again by itself once the server answers.
const serverAway = [
    { server: 'stopped', restart: true, at: null, label: 'Without its server, the app opens on the offline page' },
    { only: 'desktop', server: 'up', at: '/home', loads: 1, label: 'The first page opens once the server answers' },
    { phone: true, nativeTap: 'Notes' },
    { phone: true, server: 'up', at: '/notes', loads: 1, nativeSelected: 'Notes', label: 'A tab tapped on the offline page opens once the server answers' },

    // A link, and then a tab, which must not lead back to the offline page.
    { visit: '/notes', at: '/notes', nativeSelected: 'Notes', label: 'The list opens' },
    { server: 'stopped', click: 'Note 7', at: null, nativeSelected: 'Notes', label: 'A link without a server opens the offline page, and keeps the tab' },
    { server: 'up', at: '/notes/7', loads: 1, nativeSelected: 'Notes', label: "The link's page opens once the server answers" },
    { phone: true, nativeTap: 'Home', at: '/home', nativeSelected: 'Home', label: 'The first tab opens its own page after that' },

    // Only a page that the user asked for leaves. What was typed stays.
    { visit: '/home/draft' },
    { fill: { title: 'Buy milk' }, stay: true },
    { server: 'stopped', click: 'Refresh', at: '/home/draft', typed: { title: 'Buy milk' }, nativeSelected: 'Home', label: 'A refresh without a server keeps the page and its text' },
    { click: 'Send', at: '/home/draft', typed: { title: 'Buy milk' }, pageText: 'Not sent: 0.', label: 'A form without a server keeps the page and its text' },
    { only: 'desktop', click: 'Send', at: '/home/draft', pageText: "Couldn't reach the server. Your changes are still here, so try again.", label: 'A form without a server says so' },

    // A server that takes the request and never answers. The page counts each failure.
    { server: 'up' },
    { visit: '/home/draft' },
    { fill: { title: 'Buy bread' }, stay: true },
    { only: 'desktop', server: 'hang', click: 'Send', at: '/home/draft', pageText: 'Still sending. Keep this page open.', label: 'A form that gets no answer says that it is still sending' },
    { phone: true, server: 'hang', click: 'Send' },
    { at: '/home/draft', typed: { title: 'Buy bread' }, pageText: 'Not sent: .', label: 'A form that gets no answer keeps the page and its text' },
    // Not `up`: Chromium sends a form again when its connection ends without an answer.
    { server: 'stopped', at: '/home/draft', typed: { title: 'Buy bread' }, pageText: 'Not sent: 0.', label: 'The form fails when the server goes away' },

    // A proxy that answers in the server's place, as during a deploy.
    { server: '502', click: 'Send', at: '/home/draft', typed: { title: 'Buy bread' }, pageText: 'Not sent: 0, 502.', label: 'A form that gets a 502 keeps the page and its text' },
    { only: 'desktop', click: 'Send', at: '/home/draft', pageText: 'Something went wrong on the server. Your changes are still here, so try again.', label: 'A form that gets a 502 says so' },
    { server: 'up', click: 'Send', at: '/notes/41', nativeSelected: 'Notes', label: 'The form goes through once the server answers' },
    { visit: '/notes' },
    { server: '502', click: 'Note 8', at: null, nativeSelected: 'Notes', label: 'A link that gets a 502 opens the offline page' },
    { server: 'up', at: '/notes/8', loads: 1, nativeSelected: 'Notes', label: "That link's page opens once the server answers" },
    { phone: true, server: '502', visit: '/about', at: null, label: 'A full load that gets a 502 opens the offline page' },
    { phone: true, server: 'up', at: '/about', loads: 1, nativeSelected: null, label: 'That page opens once the server answers' },
];

export const plans = {
    default: firstPage,

    hybrid: [
        // A deployed server keeps its users: delete one an earlier run left behind, if any.
        { upstream: true, visit: '/login' },
        { upstream: true, fill: { email: user.email, password: user.password } },
        { upstream: true, visit: '/settings/profile' },
        { upstream: true, click: 'Delete account' },
        { upstream: true, fill: { password: user.password }, submit: 'Delete account' },
        { visit: '/login', screen: 'login', label: 'Log in', expect: '^/login$' },
        { visit: '/register' },
        // Create: registering makes the user on the server.
        { fill: { name: user.name, email: user.email, password: user.password, password_confirmation: user.password } },
        {
            query: `select count(*) from users where email = '${user.email}'`, equals: '1', label: 'Registering creates the user on the server',
            page: { visit: '/settings/profile', prop: 'auth.user.email', equals: user.email },
        },
        // Registering sends a verification link; the check marks the email verified instead.
        { sql: `update users set email_verified_at = now() where email = '${user.email}'` },
        // Until here android-upgrade ran the older app.
        { only: 'android-upgrade', upgrade: true, at: '/dashboard', label: 'The new app, installed over the old one, opens still signed in' },
        { only: 'android-upgrade', visit: '/__lairport/native', at: '/__lairport/native', pageText: 'upgrade_check: in this app.', label: 'The new app says it has the command the upgrade added' },
        { only: 'android-previous', visit: '/__lairport/native', at: '/__lairport/native', pageText: 'upgrade_check: not in this app.', label: 'An older app says it lacks a command added since' },
        { only: 'android-previous', at: '/__lairport/native', pageText: 'Haptics: played by the app.', label: 'An older app plays haptics for new pages' },
        { only: 'android-previous', at: '/__lairport/native', pageText: 'Toast: shown by the app.', label: 'An older app shows toasts for new pages' },
        { visit: '/dashboard', screen: 'dashboard', label: 'Dashboard, with the native header and tab bar', expect: '^/dashboard$' },
        { visit: '/settings/profile', screen: 'settings', label: 'Settings', expect: '^/settings/profile$' },
        // Update: the profile form saves to the server.
        { fill: { name: 'Ada King' }, stay: true },
        {
            query: `select name from users where email = '${user.email}'`, equals: 'Ada King', label: 'Saving the profile updates the user on the server',
            page: { visit: '/settings/profile', prop: 'auth.user.name', equals: 'Ada King' },
        },
        // Log out: on phones, Settings has the button the tab bar hides from the sidebar (desktops keep
        // the sidebar's user menu). After it, a signed-in page sends the app back to log in; then
        // sign in again for the rest of the plan.
        { phone: true, visit: '/settings/profile' },
        { phone: true, click: 'Log out' },
        { phone: true, visit: '/dashboard', expectPath: '/login', label: "Settings' Log out signs the app out" },
        { phone: true, visit: '/login' },
        { phone: true, fill: { email: user.email, password: user.password } },
        // After a deploy, an open page can ask for a script that is gone. This is the first step that
        // opens Appearance, whose script the WebView keeps once it has it. A deployed
        // server can have an older kit, and so can an upgraded app.
        { local: true, needs: ERROR_SCREEN, visit: '/settings/profile' },
        { local: true, needs: ERROR_SCREEN, fault: { path: /^\/build\/assets\/Appearance-.*\.js$/, status: 404 } },
        { local: true, needs: ERROR_SCREEN, click: 'Appearance', at: '/settings/profile', loads: 1, pageText: 'Update your name and email address', label: 'A page whose script is gone loads the app again' },
        { local: true, needs: ERROR_SCREEN, click: 'Appearance', at: '/settings/profile', loads: 0, pageText: 'Something went wrong', label: 'The second time, the app shows its error screen' },
        { local: true, needs: ERROR_SCREEN, phone: true, nativeTap: 'Settings', at: '/settings/profile', loads: 1, pageText: 'Update your name and email address', label: 'The tab of the page before it opens that page again' },
        { local: true, needs: ERROR_SCREEN, only: 'desktop', click: 'Try again', at: '/settings/profile', loads: 1, pageText: 'Update your name and email address', label: 'Try again opens the page before it again' },
        { local: true, faultClear: true },
        { dark: true },
        { visit: '/dashboard', screen: 'dashboard-dark', label: 'Dashboard in dark mode', expect: '^/dashboard$' },
        { visit: '/settings/appearance', screen: 'appearance-dark', label: 'Appearance settings in dark mode', expect: '^/settings/appearance$', tolerance: 0.015 },
        { dark: false },
        // Native code answers the app's own pages, and nothing on another origin.
        { visit: '/dashboard' },
        { invoke: 'plugin:os|locale', allowed: true, label: "The app's own pages can call native code" },
        // A debug build loads the other origin in the app; a release build sends an http page on
        // another host to the browser instead, so there's nothing to check in the app.
        { debug: true, visit: '{other}/__lairport/insets', expect: '^/__lairport/insets$' },
        { debug: true, invoke: 'plugin:os|locale', allowed: false, label: 'A page on another origin cannot call native code' },
        // Safe areas and the keyboard: the page clears the system bars, 100vh is the window, and a
        // focused field at the bottom stays above the keyboard. Back on the app's own origin first,
        // where its session cookie is.
        { visit: '{app}/__lairport/insets', screen: 'insets', label: 'Safe areas', expect: '^/__lairport/insets$' },
        { measure: 'page', label: '100vh is the window height, not 0' },
        { keyboard: true },
        // The keyboard's keys redraw a pixel or so apart from run to run.
        { measure: 'keyboard', screen: 'insets-keyboard', label: 'A focused field stays above the keyboard', tolerance: 0.02 },
        { keyboard: false },
        // Deep links keep their path and query, whether the app is running or not, and open once.
        { link: 'dashboard?tab=links', expectPath: '/dashboard', expectSearch: '?tab=links', label: 'A deep link opens its page with its query, once' },
        { link: 'settings/profile?from=link', cold: true, expectPath: '/settings/profile', expectSearch: '?from=link', label: 'A deep link that starts the app opens its page with its query, once' },
        // Larger text and right to left, as people set their phones.
        { textSize: true },
        { visit: '/settings/profile', screen: 'settings-large-text', label: 'Settings with a larger text size', expect: '^/settings/profile$' },
        { textSize: false },
        { rtl: true },
        { visit: '/dashboard', screen: 'dashboard-rtl', label: 'Dashboard, right to left', expect: '^/dashboard$' },
        { rtl: false },
        { secrets: true, label: 'No session or CSRF cookie in the device log' },
        // Delete: the account goes, and the app returns to its first page.
        { visit: '/settings/profile' },
        { click: 'Delete account' },
        { fill: { password: user.password }, submit: 'Delete account' },
        { query: `select count(*) from users where email = '${user.email}'`, equals: '0', label: 'Deleting the account removes the user on the server' },
        // Against a deployed server: the deleted account can't sign in any more.
        { upstream: true, visit: '/login' },
        { upstream: true, fill: { email: user.email, password: user.password } },
        { upstream: true, visit: '/dashboard', expectPath: '/login', label: 'Deleting the account removes the user on the server' },
        { only: 'android-previous', rejections: true, label: 'No page raised an unhandled rejection in an older app' },
    ],

    // The hybrid kit's pages, with login, register, the dashboard, and the settings pages drawn as
    // the kit's SwiftUI and Compose screens. The check registers and moves between pages on the page
    // under each screen, which still makes every visit, and logs out and in by touch.
    native: [
        { visit: '/login', screen: 'login', label: 'Log in, a native screen', expect: '^/login$' },
        { visit: '/register', screen: 'register', label: 'Register, a native screen without the header', expect: '^/register$' },
        { fill: { name: user.name, email: user.email, password: user.password, password_confirmation: user.password } },
        { query: `select count(*) from users where email = '${user.email}'`, equals: '1', label: 'Registering creates the user on the server' },
        { sql: `update users set email_verified_at = now() where email = '${user.email}'` },
        { visit: '/dashboard', screen: 'dashboard', label: "Dashboard, a native screen with the user's name from its props", expect: '^/dashboard$' },
        // By touch: each tap and typed letter goes to the native screen, not to the page under it.
        { nativeScroll: 'Log out', nativeTap: 'Log out', nativeGone: user.name, label: 'Log out on the native dashboard leaves it' },
        { visit: '/dashboard', expectPath: '/login', label: 'Log out on the native dashboard signs the app out' },
        {
            nativeFill: { email: user.email, password: 'wrong-password' }, nativeTap: 'submit',
            nativeText: 'These credentials do not match our records.', label: 'A wrong password on the native login screen shows the error',
        },
        // Both fields again: if the app closed and the step runs once more, the form is empty.
        { nativeFill: { email: user.email, password: user.password }, nativeTap: 'submit', nativeText: user.name, label: 'The right password on the native login screen opens the dashboard' },
        { visit: '/settings/profile', screen: 'settings', label: "Profile settings, a native screen with the user's email", expect: '^/settings/profile$', nativeText: user.email },
        { visit: '/settings/password', screen: 'password', label: 'Password settings, a native screen', expect: '^/settings/password$' },
        { visit: '/settings/appearance', screen: 'appearance', label: 'Appearance settings, a native screen', expect: '^/settings/appearance$', nativeText: 'System' },
        { dark: true },
        { visit: '/dashboard', screen: 'dashboard-dark', label: 'Dashboard in dark mode', expect: '^/dashboard$' },
        { dark: false },
        // Android makes the activity again after a change such as a theme overlay. The plugin must
        // move to the new activity, or no screen shows over the new WebView.
        { recreate: true, visit: '/dashboard', nativeText: user.name, label: 'The native dashboard shows again after Android makes the activity again' },
        { secrets: true, label: 'No session or CSRF cookie in the device log' },
    ],

    chrome: [...shell.map((step) => ({ phone: true, ...step })), ...serverAway],

    // An open source app we did not write, as `lairport init` leaves it: tests/starter-kits/seed gives it
    // the seeder's user and a household, and the plan signs in and adds a shopping list item.
    huis: [
        { visit: '/login', screen: 'login', label: 'Log in', expect: '^/login$' },
        { fill: { email: 'test@example.com', password: 'password' } },
        { visit: '/sunny-house/lists', screen: 'shopping-list', label: 'Shopping list', expect: '^/sunny-house/lists$' },
        // Create: adding an item saves it to the server.
        { fill: { name: 'Apples', amount: '3' }, submit: 'Add', stay: true },
        { query: "select count(*) from items where name = 'Apples'", equals: '1', label: 'Adding an item saves it on the server' },
        { visit: '/sunny-house/lists', screen: 'shopping-list-item', label: 'Shopping list with an item', expect: '^/sunny-house/lists$' },
        { visit: '/sunny-house/notes', screen: 'notes', label: 'Notes', expect: '^/sunny-house/notes$' },
        { visit: '/sunny-house/expenses', screen: 'expenses', label: 'Expenses', expect: '^/sunny-house/expenses$' },
        { secrets: true, label: 'No session or CSRF cookie in the device log' },
    ],

    // A game by another developer, as `lairport init` leaves it. It has no database and no login, so
    // the plan picks three red flags and checks the page that answers. It hands out no cookies, so it has no
    // cookie check.
    'dont-text-them': [
        { visit: '/', screen: 'first-page', label: 'Pick three red flags', expect: '^/$', tolerance: 0.02 },
        { click: '"That never happened"' },
        { click: '"You\'re the one who\'s angry"' },
        { click: 'Brings up 2019 mid-argument', screen: 'three-flags', label: 'Three red flags picked, and the monster they make', expect: '^/m/', tolerance: 0.05 },
    ],
};
