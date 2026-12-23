/**
 * The phone a Tauri app runs on: an ID for this install, the model, the battery, the flashlight,
 * and the app's page in Settings. Register `lairport_device::init()` and grant
 * `lairport-device:default`.
 *
 * ```ts
 * import { battery, installId } from '@lairport/plugin-device';
 *
 * const id = await installId();
 * const { level, charging } = await battery();
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

/** The phone's maker and model, as `model()` reports them. */
export interface DeviceModel {
    /** Such as `'Google'`, `'Samsung'`, or `'Apple'`. */
    manufacturer: string;
    /** Such as `'Pixel 8'` on Android, or the model identifier `'iPhone16,1'` on iOS. */
    model: string;
    /** Whether the app runs in the iOS simulator or an Android emulator. */
    simulator: boolean;
}

/** The battery, as `battery()` reports it. */
export interface BatteryState {
    /** How full it is, from 0 to 1, or `null` when the phone can't say, as in the iOS simulator. */
    level: number | null;
    /** Whether it's plugged in and charging, or full. */
    charging: boolean;
}

/**
 * A random ID for this install of the app, the same on every launch. Reinstalling the app, or
 * restoring a backup onto a new phone, gives a new one, so it names an install, not a person.
 */
export async function installId(): Promise<string> {
    return (await invoke<{ id: string }>('plugin:lairport-device|install_id')).id;
}

/** The phone's maker and model. */
export async function model(): Promise<DeviceModel> {
    return await invoke<DeviceModel>('plugin:lairport-device|model');
}

/** The battery's level and whether it's charging. */
export async function battery(): Promise<BatteryState> {
    return await invoke<BatteryState>('plugin:lairport-device|battery');
}

/**
 * Turns the flashlight on or off, resolving whether the phone has one. It needs no permission.
 * Rejects when another app, or your app's own camera, is using it.
 */
export async function flashlight(on: boolean): Promise<boolean> {
    return (await invoke<{ available: boolean }>('plugin:lairport-device|flashlight', { on })).available;
}

/**
 * Opens the app's own page in the phone's Settings, where your user turns a permission back on
 * after refusing it.
 */
export async function openSettings(): Promise<void> {
    await invoke('plugin:lairport-device|open_settings');
}
