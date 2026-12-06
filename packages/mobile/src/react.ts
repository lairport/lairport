import { router, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { native, nativeChrome, visitWith, warnRenamed, type Native, type NativeChrome, type NativeProp } from './index';

visitWith((url) => router.visit(url));

export * from './index';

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

/** @deprecated Renamed to `useNative()`. Lairport 0.6 removes this name. */
export function useMobile(): Native {
    warnRenamed('useMobile()', 'useNative()');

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

/** The `native` prop, or the `mobile` prop a server shares until it moves to Lairport 0.5's name. */
function useNativeProp(): NativeProp | undefined {
    const props = usePage().props as { native?: NativeProp; mobile?: NativeProp };

    return props.native ?? props.mobile;
}
