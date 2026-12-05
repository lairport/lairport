import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { mobile, nativeChrome, type Mobile, type MobileProp, type NativeChrome } from './index';

export * from './index';

/**
 * The native device APIs in a React component.
 *
 * ```tsx
 * const mobile = useMobile();
 *
 * return <button onClick={() => mobile.haptics.success()}>Save</button>;
 * ```
 */
export function useMobile(): Mobile {
    return mobile;
}

/**
 * The chrome the app draws natively, so a layout hides its own header or sidebar only when the
 * app replaces it. In a browser, both are false.
 *
 * ```tsx
 * const chrome = useNativeChrome();
 *
 * return chrome.tabs ? <main>{children}</main> : <SidebarLayout>{children}</SidebarLayout>;
 * ```
 */
export function useNativeChrome(): NativeChrome {
    return nativeChrome(useMobileProp());
}

/** Shows its children only in the native app. Read from the `mobile` prop, so nothing flashes. */
export function AppOnly({ children }: { children?: ReactNode }): ReactNode {
    return useMobileProp()?.is_app ? children : null;
}

/** Shows its children only in a browser. Read from the `mobile` prop, so nothing flashes. */
export function WebOnly({ children }: { children?: ReactNode }): ReactNode {
    return useMobileProp()?.is_app ? null : children;
}

function useMobileProp(): MobileProp | undefined {
    return (usePage().props as { mobile?: MobileProp }).mobile;
}
