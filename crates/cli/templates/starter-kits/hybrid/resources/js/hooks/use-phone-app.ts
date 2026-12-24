import { usePage } from '@inertiajs/react';

/**
 * Whether the page is in the iOS or Android app, which never shows the sidebar. The desktop app
 * keeps it, as a browser does.
 */
export function usePhoneApp(): boolean {
    const platform = usePage().props.native?.platform;

    return platform === 'ios' || platform === 'android';
}
