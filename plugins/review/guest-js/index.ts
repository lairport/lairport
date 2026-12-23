/**
 * The store's review prompt for Tauri apps: Google Play's in-app review card on Android, and
 * StoreKit's prompt on iOS. Register `lairport_review::init()` and grant `lairport-review:default`.
 *
 * ```ts
 * import { request } from '@lairport/plugin-review';
 *
 * await request();
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

/**
 * Asks the store to show its review prompt. Both stores limit how often it shows, and neither
 * says whether it did, so this resolves once the app has asked. Call it after a good moment, such
 * as a finished order, never from a button.
 */
export async function request(): Promise<void> {
    await invoke('plugin:lairport-review|request');
}
