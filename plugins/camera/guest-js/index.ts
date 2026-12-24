/**
 * Photos and videos for Tauri apps: the phone's camera, and its photo library through the system
 * picker, which needs no permission. Each function resolves `File`s you may upload or show, or
 * their paths with `as: 'path'`, and none when the user cancels, and `save` puts a photo or video
 * in the photo library. A refusal throws a `CameraError` whose `code` says why. Register
 * `lairport_camera::init()`, grant `lairport-camera:default`, and give iOS and Android a reason for
 * the camera (and the microphone, to record video on iOS, and the photo library, to save on iOS).
 *
 * ```ts
 * import { takePhoto } from '@lairport/plugin-camera';
 *
 * const photo = await takePhoto({ maxSize: 2048 });
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

export type CameraErrorCode =
    | 'busy'
    | 'closed'
    | 'invalidOption'
    | 'noReason'
    | 'permissionDenied'
    | 'unavailable'
    | 'unreadable'
    | 'unsupported';

/**
 * The camera, the picker, or the photo library refused. `code` says why: `permissionDenied` when
 * the user doesn't allow it, `noReason` when the app gives no reason for it, `busy` while the
 * camera, the picker or another plugin's screen is already open, `closed` when the app's screen
 * closed behind it, `invalidOption` for an option out of range, `unavailable`
 * when the phone has no camera or can't open it, `unreadable` for a photo or video that can't be
 * read, and `unsupported` when `save` gets a file that is neither.
 */
export class CameraError extends Error {
    constructor(
        message: string,
        public readonly code: CameraErrorCode,
    ) {
        super(message);
        this.name = 'CameraError';
    }
}

/** Calls the plugin, turning its refusals into a `CameraError`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(`plugin:lairport-camera|${command}`, args);
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: CameraErrorCode };

            throw new CameraError(refusal.message, refusal.code);
        }

        throw error;
    }
}

/**
 * Whether the user allows the camera. `prompt` means the phone asks the next time you open it.
 * Android may still ask after `denied` too, so call `requestPermissions` before you send your user
 * to Settings.
 */
export interface CameraPermissions {
    camera: 'granted' | 'denied' | 'prompt';
}

/** Whether the user allows the camera, without asking them. */
export async function checkPermissions(): Promise<CameraPermissions> {
    return call('check_permissions');
}

/** Asks for the camera without opening it. `takePhoto` and `recordVideo` ask by themselves. */
export async function requestPermissions(): Promise<CameraPermissions> {
    return call('request_permissions');
}

export interface PhotoOptions {
    /** Which camera opens first. Defaults to `'back'`. */
    camera?: 'back' | 'front';
    /** The longest side in pixels; larger photos are scaled down and saved as JPEG. Full size by default. */
    maxSize?: number;
    /**
     * The JPEG quality from 0 to 1 when the photo is saved as a new JPEG. Defaults to `0.8` with
     * `maxSize`, and `1` without it.
     */
    quality?: number;
    /**
     * Whether the photo keeps the location the camera app wrote in it. Defaults to `false`. With
     * `maxSize`, and always on iOS, the photo has no location to keep.
     */
    keepLocation?: boolean;
}

export interface VideoOptions {
    /** Which camera opens first. Defaults to `'back'`. */
    camera?: 'back' | 'front';
    /** The longest the recording may run, in seconds. */
    maxDuration?: number;
}

export interface PickOptions {
    /** What the picker shows: `'image'` (the default), `'video'`, or `'any'`. */
    type?: 'image' | 'video' | 'any';
    /** The largest number of items the user may pick. Unlimited by default. */
    limit?: number;
    /** The longest side of each photo in pixels; larger photos are scaled down and saved as JPEG. */
    maxSize?: number;
    /**
     * The JPEG quality from 0 to 1 when a photo is saved as a new JPEG. Defaults to `0.8` with
     * `maxSize`, and `1` without it.
     */
    quality?: number;
    /**
     * Whether photos keep the location they were taken at. Defaults to `false`. A photo saved as a
     * new JPEG, with `maxSize` or from HEIC, has none left to keep. Videos always keep theirs.
     */
    keepLocation?: boolean;
    /**
     * Called once with the photos and videos that could not be saved or opened, when others were.
     * When none could be, `pick` throws `unreadable` instead.
     */
    onFailed?: (failed: FailedFile[]) => void;
}

/** A photo or video the user picked that could not be saved or opened. */
export interface FailedFile {
    name: string;
    /** Why, as a sentence that names the file. */
    message: string;
}

/** A photo or video on the phone, which `as: 'path'` gives in place of a `File`. */
export interface MediaFile {
    /** Where it is, in the app's cache, until the app next starts. */
    path: string;
    name: string;
    /** Its MIME type, such as `video/mp4`. */
    type: string;
    /** Its size in bytes. */
    size: number;
}

/** Resolves a `File`, with the photo or video in memory. This is the default. */
export interface AsFile {
    as?: 'file';
}

/** Resolves a `MediaFile`, and leaves the photo or video on the phone. Best for videos. */
export interface AsPath {
    as: 'path';
}

/** A file the plugin saved, which the page may read or keep once. */
interface Saved {
    id: string;
    name: string;
    type: string;
}

/** A file the plugin could not save, which it lists only for a page that sends `failures`. */
interface Failed {
    name: string;
    error: string;
}

/**
 * The files the command saved, as `File`s, or by their paths. Those that can't be opened go to
 * `onFailed` with those that were not saved, and it throws only when none can.
 */
async function media(
    command: string,
    { as, onFailed, ...options }: { as?: 'file' | 'path' } & Pick<PickOptions, 'onFailed'> & { multiple?: boolean },
): Promise<(File | MediaFile)[]> {
    const list = await call<(Saved | Failed)[]>(command, { options: { ...options, failures: true } });
    const saved = list.filter((item): item is Saved => 'id' in item);
    const failed: FailedFile[] = list
        .filter((item): item is Failed => 'error' in item)
        .map(({ name, error }) => ({ name, message: error }));
    const files: (File | MediaFile)[] = [];
    const errors: unknown[] = [];

    // One at a time, so memory holds a second copy of one file only.
    for (const { id, name, type } of saved) {
        try {
            if (as === 'path') {
                files.push(await call<MediaFile>('keep', { id }));
            } else {
                // An ArrayBuffer, or a list of numbers where the WebView can't send raw bytes.
                const bytes = await call<ArrayBuffer | number[]>('read', { id });

                files.push(new File([new Uint8Array(bytes)], name, { type }));
            }
        } catch (error) {
            const reason = error instanceof Error ? error.message : String(error);

            errors.push(error);
            failed.push({ name, message: `"${name}" could not be opened. ${reason}` });
        }
    }

    if (errors.length > 0 && files.length === 0) {
        throw errors[0];
    }

    if (failed.length > 0) {
        onFailed?.(failed);
    }

    return files;
}

/** Opens the camera to take a photo, resolving it, or `null` when the user cancels. */
export async function takePhoto(options: PhotoOptions & AsPath): Promise<MediaFile | null>;
export async function takePhoto(options?: PhotoOptions & AsFile): Promise<File | null>;
export async function takePhoto(options = {}): Promise<File | MediaFile | null> {
    return (await media('take_photo', options))[0] ?? null;
}

/**
 * Opens the camera to record a video, resolving it, or `null` when the user cancels. Pass
 * `as: 'path'` for a long one, as a `File` holds the whole video in memory.
 */
export async function recordVideo(options: VideoOptions & AsPath): Promise<MediaFile | null>;
export async function recordVideo(options?: VideoOptions & AsFile): Promise<File | null>;
export async function recordVideo(options = {}): Promise<File | MediaFile | null> {
    return (await media('record_video', options))[0] ?? null;
}

/**
 * The photo or video the camera took while the app was closed, or `null` when there is none.
 * Android can end your app while the camera is open, so call this when your page loads. It gives
 * each one once, with the options you opened the camera with, except `as`: pass `as: 'path'` here
 * too, as a `File` holds a whole video in memory. Always `null` on iOS.
 */
export async function restored(options: AsPath): Promise<MediaFile | null>;
export async function restored(options?: AsFile): Promise<File | null>;
export async function restored(options = {}): Promise<File | MediaFile | null> {
    return (await media('restored', options))[0] ?? null;
}

/** Lets the user pick one photo or video from the library, or resolves `null` when they cancel. */
export async function pickOne(options: Omit<PickOptions, 'limit' | 'onFailed'> & AsPath): Promise<MediaFile | null>;
export async function pickOne(options?: Omit<PickOptions, 'limit' | 'onFailed'> & AsFile): Promise<File | null>;
export async function pickOne(options = {}): Promise<File | MediaFile | null> {
    return (await media('pick', { ...options, multiple: false }))[0] ?? null;
}

/** Lets the user pick several photos or videos, in the order they picked them. Resolves `[]` when they cancel. */
export async function pick(options: PickOptions & AsPath): Promise<MediaFile[]>;
export async function pick(options?: PickOptions & AsFile): Promise<File[]>;
export async function pick(options = {}): Promise<(File | MediaFile)[]> {
    return media('pick', { ...options, multiple: true });
}

/** A photo or video `save` put in the photo library. */
export interface SavedToGallery {
    /** Where it went: a `content://` URI on Android and the asset's identifier on iOS. */
    id: string;
    name: string;
}

/** A file's bytes in base64, read in chunks so a large file doesn't overflow the call stack. */
async function base64(file: Blob): Promise<string> {
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = '';

    for (let at = 0; at < bytes.length; at += 0x8000) {
        binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
    }

    return btoa(binary);
}

/**
 * Saves a photo or video to the photo library: a `File`, a `Blob`, a `MediaFile`, which keeps its
 * `name`, or the path of a file in the app's own folders. Its type comes from its first bytes, and
 * a sound file is refused. Resolves where it went.
 */
export async function save(file: Blob | MediaFile | string): Promise<SavedToGallery> {
    return call('save', { file: await toSave(file) });
}

/** What the plugin needs to save a file: its path, or its bytes. */
async function toSave(file: Blob | MediaFile | string): Promise<Record<string, string>> {
    if (typeof file === 'string') {
        return { path: file };
    }

    if (file instanceof Blob) {
        return { name: file instanceof File ? file.name : '', type: file.type, data: await base64(file) };
    }

    return { path: file.path, name: file.name };
}
