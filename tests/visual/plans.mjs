// The screens each starter kit's check takes, in order. A step can switch the device to dark mode,
// visit a page, click a button, fill and submit a form, run SQL against the app's database, check
// what the server stored with `query` and `equals`, and take a screenshot named `screen`, whose
// page must match `expect`. On Android, `recreate: true` makes the app's activity again. A step
// with `phone: true` runs only on the iOS and Android apps, and one with `debug: true` only on
// debug builds, not the cloud's release APK. Against a deployed server (`--upstream`), steps with
// `upstream: true` run too, SQL is skipped, and a `query` is checked with its `page` instead: a
// prop on that page, such as the signed-in user's name.
//
// These work a native screen by touch, on the iOS and Android apps. A control is named by its test
// name, such as a field's `email` or a form's `submit`, or else by its text:
//   nativeFill: { email: '...' }   types in each field, in place of what it holds
//   nativeScroll: 'Log out'        scrolls down until the control is on screen
//   nativeTap: 'submit'            taps the control
//   nativeText: '...'              the screen must show this text
//   nativeGone: '...'              the screen must no longer show it
// These break the server on purpose, at the proxy in front of it:
//   fault: { path: '/login', method: 'POST', status: 500, headers: {} }
//                                  each request to the path gets this answer. In place of `status`,
//                                  `close: true` drops the connection, `delay: 3000` waits that many
//                                  milliseconds, and `rewrite: (body) => body` changes the reply.
//                                  Without `method`, every request to the path.
//   faultClear: true               the server answers again
//   requests: { method: 'POST', path: '/login', equals: 1 }
//                                  how many requests came since the last `fault`
const user = { name: 'Ada Lovelace', email: 'ada@example.com', password: 'cleared-for-takeoff' };

const firstPage = [
    { visit: '/', screen: 'first-page', label: 'First page', expect: '.' },
    { dark: true },
    { visit: '/', screen: 'first-page-dark', label: 'First page in dark mode', expect: '.' },
    { dark: false },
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
        { nativeFill: { password: user.password }, nativeTap: 'submit', nativeText: user.name, label: 'The right password on the native login screen opens the dashboard' },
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
