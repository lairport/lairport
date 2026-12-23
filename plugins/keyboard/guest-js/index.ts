// SPDX-License-Identifier: MIT OR Apache-2.0

/**
 * The on-screen keyboard for Tauri apps: hear when it opens and closes, read its height, and
 * hide it. The plugin also sets the `--keyboard-inset` CSS variable to how much of the page the
 * keyboard covers. It runs on iOS and Android; on the desktop each call rejects. Register `lairport_keyboard::init()` and grant `lairport-keyboard:default`.
 *
 * ```ts
 * import { onChange, hide } from '@lairport/plugin-keyboard';
 *
 * const listener = await onChange(({ open, height }) => console.log(open, height));
 * await hide();
 * await listener.unregister();
 * ```
 *
 * @module
 */

import { addPluginListener, invoke, type PluginListener } from '@tauri-apps/api/core';

/** The on-screen keyboard, as `onChange` reports it. */
export interface KeyboardState {
    open: boolean;
    /** The keyboard's height in CSS pixels, or 0 when it's closed. */
    height: number;
}

/** Closes the keyboard, leaving the field as it is. */
export async function hide(): Promise<void> {
    await invoke('plugin:lairport-keyboard|hide');
}

/** Shows or hides the bar of arrows and Done above the keyboard on iOS. Android has none. */
export async function accessoryBar(visible: boolean): Promise<void> {
    await invoke('plugin:lairport-keyboard|accessory_bar', { visible });
}

/**
 * Calls `callback` each time the keyboard opens, closes, or changes height. Resolves a listener
 * whose `unregister()` stops it.
 */
export async function onChange(callback: (keyboard: KeyboardState) => void): Promise<PluginListener> {
    return addPluginListener('lairport-keyboard', 'change', callback);
}
