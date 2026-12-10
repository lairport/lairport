import { router, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { connectRouter, native, nativeChrome, type Native, type NativeChrome, type NativeProp } from './index.js';

connectRouter(router);

export * from './index.js';

/**
 * The native device APIs in a React component.
 *
 * ```tsx
 * const native = useNative();
 *
 * return <button onClick={() => native.haptics.success()}>Save</button>;
 * ```
 */
export function useNative(): Native {
    return native;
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
    return nativeChrome(useNativeProp());
}

/** Shows its children only in the native app. Read from the `native` prop, so nothing flashes. */
export function AppOnly({ children }: { children?: ReactNode }): ReactNode {
    return useNativeProp()?.is_app ? children : null;
}

/** Shows its children only in a browser. Read from the `native` prop, so nothing flashes. */
export function WebOnly({ children }: { children?: ReactNode }): ReactNode {
    return useNativeProp()?.is_app ? null : children;
}

/** The `native` prop the server shares. */
function useNativeProp(): NativeProp | undefined {
    return (usePage().props as { native?: NativeProp }).native;
}
