/**
 * Audio that keeps playing in the background for Tauri apps, such as podcasts, music, and
 * audiobooks, with play, pause, and seek on the lock screen and in the notification. Register
 * `lairport_media::init()`, grant `lairport-media:default`, and add the `audio` background mode to
 * iOS's `Info.plist`. A refusal throws a `MediaError` whose `code` says why.
 *
 * ```ts
 * import { onChange, play } from '@lairport/plugin-media';
 *
 * const listener = await onChange((change) => console.log(change.event, change.position));
 * await play({ url: 'https://cdn.acme.com/episodes/1.mp3', title: 'Episode 1', artist: 'Acme' });
 * await listener.unregister();
 * ```
 *
 * @module
 */

import { addPluginListener, invoke, type PluginListener } from '@tauri-apps/api/core';

export type MediaErrorCode = 'notAllowed' | 'notPlaying' | 'unavailable';

/**
 * The player refused. `code` says why: `notAllowed` for an address it won't play, such as plain
 * http:// to another server or a file outside the app's folders, `notPlaying` when nothing is
 * playing or paused, and `unavailable` while a phone call or another app holds the audio, or on
 * iOS during a recording with the microphone plugin.
 */
export class MediaError extends Error {
    constructor(
        message: string,
        public readonly code: MediaErrorCode,
    ) {
        super(message);
        this.name = 'MediaError';
    }
}

/** What to play, and what the lock screen and notification show while it plays. */
export interface MediaItem {
    /**
     * An https:// address, http:// on localhost, or the path of a file in the app's own folders. The
     * player sends no session cookie, so play private audio from a signed URL.
     */
    url: string;
    title: string;
    artist?: string;
    album?: string;
    /** The address of a square image, such as the show's cover. */
    artwork?: string;
}

/** Where playback is. */
export interface MediaState {
    playing: boolean;
    /** Seconds from the start. */
    position: number;
    /** Seconds long, or `null` until it is known and for a live stream. */
    duration: number | null;
    /** The address that is playing or paused, or `null` when nothing is. */
    url: string | null;
}

/** What the player did. `position` arrives about once a second while it plays, and after a seek. */
export type MediaEvent = 'playing' | 'paused' | 'ended' | 'position' | 'interrupted' | 'stopped' | 'error';

export interface MediaChange extends MediaState {
    event: MediaEvent;
    /** Why it could not play, with `error`. */
    message?: string;
}

/** Calls the plugin, turning its refusals into a `MediaError`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(`plugin:lairport-media|${command}`, args);
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: MediaErrorCode };

            throw new MediaError(refusal.message, refusal.code);
        }

        throw error;
    }
}

/** Starts playing `item`, replacing what was playing. */
export async function play(item: MediaItem): Promise<void> {
    await call('play', { item });
}

export async function pause(): Promise<void> {
    await call('pause');
}

/** Carries on from where it paused, or from the start once it ended. */
export async function resume(): Promise<void> {
    await call('resume');
}

/** Stops playing, and takes the controls off the lock screen and the notification. */
export async function stop(): Promise<void> {
    await call('stop');
}

/** Moves to `seconds` from the start. */
export async function seek(seconds: number): Promise<void> {
    await call('seek', { seconds });
}

export async function state(): Promise<MediaState> {
    return call<MediaState>('state');
}

/**
 * Calls `callback` with each thing the player does, including from the lock screen. Resolves a
 * listener whose `unregister()` stops it.
 */
export async function onChange(callback: (change: MediaChange) => void): Promise<PluginListener> {
    return addPluginListener<MediaChange>('lairport-media', 'change', callback);
}
