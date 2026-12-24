import { router, usePage } from '@inertiajs/react';
import { useEffect, useState, type ReactNode } from 'react';

import {
    connectRouter,
    headerButtons,
    native,
    nativeChrome,
    type HeaderItems,
    type Native,
    type NativeChrome,
    type NativeProp,
} from './index.js';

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
 * The chrome the app draws natively on the current page, so a layout hides its own header or
 * sidebar only where the app replaces it. In a browser, all are false.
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

/**
 * Puts the page's buttons in the app's native header. Its children show where the app doesn't draw
 * the buttons: in a browser, on the desktop, in an older app, and on a page without a native header.
 * Use one on a page.
 *
 * ```tsx
 * <NativeHeader
 *     actions={[{ label: 'Save', icon: 'check', onClick: save, disabled: processing }]}
 *     menu={[{ label: 'Edit', href: `/notes/${note.id}/edit` }]}
 * >
 *     <button onClick={save}>Save</button>
 * </NativeHeader>
 * ```
 */
export function NativeHeader({ actions, menu, children }: HeaderItems & { children?: ReactNode }): ReactNode {
    const drawn = useNativeChrome().actions;
    const { url } = usePage();
    const [header] = useState(headerButtons);

    // After every render, because `onClick` is often a new function. The app hears only of changes.
    useEffect(() => {
        if (drawn) {
            header.show({ actions, menu }, url);
        } else {
            header.remove();
        }
    });
    useEffect(() => header.remove, [header]);

    return drawn ? null : children;
}

/** The `native` prop the server shares. */
function useNativeProp(): NativeProp | undefined {
    return (usePage().props as { native?: NativeProp }).native;
}
