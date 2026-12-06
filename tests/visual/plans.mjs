// The screens each starter kit's check takes, in order. A step can switch the device to dark mode,
// visit a page, click a button, fill and submit a form, run SQL against the app's database, check
// what the server stored with `query` and `equals`, and take a screenshot named `screen`, whose
// page must match `expect`.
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
        { visit: '/login', screen: 'login', label: 'Log in', expect: '^/login$' },
        { visit: '/register' },
        // Create: registering makes the user on the server.
        { fill: { name: user.name, email: user.email, password: user.password, password_confirmation: user.password } },
        { query: `select count(*) from users where email = '${user.email}'`, equals: '1', label: 'Registering creates the user on the server' },
        // Registering sends a verification link; the check marks the email verified instead.
        { sql: `update users set email_verified_at = now() where email = '${user.email}'` },
        { visit: '/dashboard', screen: 'dashboard', label: 'Dashboard, with the native header and tab bar', expect: '^/dashboard$' },
        { visit: '/settings/profile', screen: 'settings', label: 'Settings', expect: '^/settings/profile$' },
        // Update: the profile form saves to the server.
        { fill: { name: 'Ada King' }, stay: true },
        { query: `select name from users where email = '${user.email}'`, equals: 'Ada King', label: 'Saving the profile updates the user on the server' },
        { dark: true },
        { visit: '/dashboard', screen: 'dashboard-dark', label: 'Dashboard in dark mode', expect: '^/dashboard$' },
        { visit: '/settings/appearance', screen: 'appearance-dark', label: 'Appearance settings in dark mode', expect: '^/settings/appearance$' },
        { dark: false },
        // Delete: the account goes, and the app returns to its first page.
        { visit: '/settings/profile' },
        { click: 'Delete account' },
        { fill: { password: user.password }, submit: 'Delete account' },
        { query: `select count(*) from users where email = '${user.email}'`, equals: '0', label: 'Deleting the account removes the user on the server' },
    ],
};
