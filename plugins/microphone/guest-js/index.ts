/**
 * Microphone recording for Tauri apps: start, pause, resume, and stop a recording, with the
 * sound's level for a meter, as AAC in an `.m4a` file. Register `lairport_microphone::init()`,
 * grant `lairport-microphone:default`, and give iOS and Android a reason for the microphone. A refusal
 * throws a `MicrophoneError` whose `code` says why.
 *
 * The app keeps each recording until you `remove` it. `recordings` lists them, with one that was
 * running when the app closed.
 *
 * ```ts
 * import { onLevel, remove, start, stop } from '@lairport/plugin-microphone';
 *
 * const meter = await onLevel((level) => console.log(level));
 * await start();
 * const recording = await stop();
 * const file = await recording.file();
 * await meter.unregister();
 * // Once your app has uploaded the file.
 * await remove(recording.path);
 * ```
 *
 * @module
 */

import { addPluginListener, invoke, type PluginListener } from '@tauri-apps/api/core';

export type MicrophoneErrorCode =
    | 'permissionDenied'
    | 'noReason'
    | 'busy'
    | 'notRecording'
    | 'unavailable'
    | 'tooShort'
    | 'notSaved'
    | 'notFound';

/**
 * The microphone refused. `code` says why: `permissionDenied` when the user doesn't allow it,
 * `unavailable` while a phone call or another app has it, `busy` when a recording is already
 * running, `notRecording` when there is none, `tooShort` when it stopped before any sound,
 * `notSaved` when the `.m4a` file could not be written, such as on a full phone, and the next
 * `recordings()` tries again, `notFound` when no recording has the path, and `noReason` when the
 * app gives no reason for the microphone.
 */
export class MicrophoneError extends Error {
    constructor(
        message: string,
        public readonly code: MicrophoneErrorCode,
    ) {
        super(message);
        this.name = 'MicrophoneError';
    }
}

/** A finished recording. */
export interface Recording {
    /** Where the app saved it, until you `remove` it. */
    path: string;
    /** Named by the time it started, such as `recording-20261222-093000.m4a`. */
    name: string;
    type: string;
    /** Seconds of sound, leaving out the time it was paused. */
    duration: number;
    /** Its size in bytes. */
    size: number;
    /** Reads the recording as a `File` to upload or play. */
    file(): Promise<File>;
}

/** Calls the plugin, turning its refusals into a `MicrophoneError`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(`plugin:lairport-microphone|${command}`, args);
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: MicrophoneErrorCode };

            throw new MicrophoneError(refusal.message, refusal.code);
        }

        throw error;
    }
}

/** Asks for the microphone the first time, then starts recording. */
export async function start(): Promise<void> {
    await call('start');
}

/** Pauses the recording, which `resume` carries on in the same file. */
export async function pause(): Promise<void> {
    await call('pause');
}

/** Carries on a paused recording, such as after a phone call. */
export async function resume(): Promise<void> {
    await call('resume');
}

/** Stops recording, resolving the saved recording. */
export async function stop(): Promise<Recording> {
    return recording(await call<SavedRecording>('stop'));
}

/**
 * The recordings the app has, newest first. One that was running or paused when the app closed is
 * among them, so call this when your app starts and offer it to your user. Ask again at each
 * start rather than keep a path, as iOS may move the app's files when it updates the app.
 */
export async function recordings(): Promise<Recording[]> {
    return (await call<SavedRecording[]>('recordings')).map(recording);
}

/** Deletes a recording from the phone, such as once your app has uploaded it. */
export async function remove(path: string): Promise<void> {
    await call('delete', { path });
}

type SavedRecording = Omit<Recording, 'file'>;

function recording(saved: SavedRecording): Recording {
    return {
        ...saved,
        async file() {
            // An ArrayBuffer, or a list of numbers where the WebView can't send raw bytes.
            const bytes = await call<ArrayBuffer | number[]>('read', { path: saved.path });

            return new File([new Uint8Array(bytes)], saved.name, { type: saved.type });
        },
    };
}

/**
 * Calls `callback` about ten times a second while recording, with the sound's level from 0
 * (silence) to 1, for a meter. Resolves a listener whose `unregister()` stops it.
 */
export async function onLevel(callback: (level: number) => void): Promise<PluginListener> {
    return addPluginListener<{ level: number }>('lairport-microphone', 'level', ({ level }) => callback(level));
}

/**
 * Calls `callback` when a phone call, another app, or the app leaving the screen pauses the
 * recording, which `resume()` carries on. Resolves a listener whose `unregister()` stops it.
 */
export async function onInterrupt(callback: () => void): Promise<PluginListener> {
    return addPluginListener('lairport-microphone', 'interrupted', () => callback());
}
