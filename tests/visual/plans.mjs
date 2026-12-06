// The screens each starter kit's check takes, in order. A step can switch the device to dark mode,
// visit a page, fill and submit the page's form, run SQL against the app's database, and take a
// screenshot named `screen`, whose page must match `expect`.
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
        { fill: { name: user.name, email: user.email, password: user.password, password_confirmation: user.password } },
        // Registering sends a verification link; the check marks the email verified instead.
        { sql: `update users set email_verified_at = now() where email = '${user.email}'` },
        { visit: '/dashboard', screen: 'dashboard', label: 'Dashboard, with the native header and tab bar', expect: '^/dashboard$' },
        { visit: '/settings/profile', screen: 'settings', label: 'Settings', expect: '^/settings/profile$' },
        { dark: true },
        { visit: '/dashboard', screen: 'dashboard-dark', label: 'Dashboard in dark mode', expect: '^/dashboard$' },
        { visit: '/settings/appearance', screen: 'appearance-dark', label: 'Appearance settings in dark mode', expect: '^/settings/appearance$' },
        { dark: false },
    ],
};
