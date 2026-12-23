/**
 * An in-app browser for Tauri apps: a web page over the app, such as your terms or a help
 * article, in a Custom Tab on Android and a Safari view on iOS. Register `lairport_browser::init()`
 * and grant `lairport-browser:default`. A refusal throws a `BrowserError` whose `code` says why.
 *
 * ```ts
 * import { open } from '@lairport/plugin-browser';
 *
 * await open('https://acme.com/terms', { toolbarColor: '#0f172a' });
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

export type BrowserErrorCode = 'busy' | 'closed' | 'notAllowed' | 'unavailable';

/**
 * The in-app browser refused. `code` says why: `busy` while a page, or another plugin's
 * screen, is already open, `closed` when the app's screen closed behind the page, `notAllowed` for
 * an address that isn't an http or https page or an option it can't use, and `unavailable` when it can't open.
 */
export class BrowserError extends Error {
    constructor(
        message: string,
        public readonly code: BrowserErrorCode,
    ) {
        super(message);
        this.name = 'BrowserError';
    }
}

/** How the in-app browser looks around the page. */
export interface BrowserOptions {
    /** The toolbar's color, as `#rgb` or `#rrggbb`. The phone's own by default. */
    toolbarColor?: string;
    /** `light` or `dark` whatever the phone uses, or `system` to follow the phone. */
    colorScheme?: 'light' | 'dark' | 'system';
}

/** Opens `url`, an http or https page, resolving once the user or `close` closes it. */
export async function open(url: string, options?: BrowserOptions): Promise<void> {
    await call('open', { url, options });
}

/**
 * Closes the open page on iOS, as after a payment, and resolves `true`. Resolves `false` with no
 * page open, and always on Android, where only the user can close a Custom Tab.
 */
export function close(): Promise<boolean> {
    return call('close');
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(`plugin:lairport-browser|${command}`, args);
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: BrowserErrorCode };

            throw new BrowserError(refusal.message, refusal.code);
        }

        throw error;
    }
}
