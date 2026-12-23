/**
 * An in-app browser for Tauri apps: a web page over the app, such as your terms or a help
 * article, in a Custom Tab on Android and a Safari view on iOS. Register `lairport_browser::init()`
 * and grant `browser:default`. A refusal throws a `BrowserError` whose `code` says why.
 *
 * ```ts
 * import { open } from '@lairport/plugin-browser';
 *
 * await open('https://acme.com/terms');
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

export type BrowserErrorCode = 'busy' | 'closed' | 'notAllowed' | 'unavailable';

/**
 * The in-app browser refused. `code` says why: `busy` while a page, or another plugin's
 * screen, is already open, `closed` when the app's screen closed behind the page, `notAllowed` for
 * an address that isn't an http or https page, and `unavailable` when it can't open.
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

/** Opens `url`, an http or https page, resolving once the user closes it. */
export async function open(url: string): Promise<void> {
    try {
        await invoke('plugin:browser|open', { url });
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: BrowserErrorCode };

            throw new BrowserError(refusal.message, refusal.code);
        }

        throw error;
    }
}
