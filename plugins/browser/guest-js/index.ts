/**
 * An in-app browser for Tauri apps: a web page over the app, such as your terms or a help
 * article, in a Custom Tab on Android and a Safari view on iOS. Register `lairport_browser::init()`
 * and grant `browser:default`.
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

/** Opens `url`, an http or https page, resolving once the user closes it. */
export async function open(url: string): Promise<void> {
    await invoke('plugin:browser|open', { url });
}
