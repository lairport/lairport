/**
 * Photos and videos for Tauri apps: the phone's camera, and its photo library through the system
 * picker, which needs no permission. Each function resolves `File`s you may upload or show, or
 * their paths with `as: 'path'`, and none when the user cancels, and `save` puts a photo or video in the photo library. Register
 * `lairport_camera::init()`, grant `camera:default`, and give iOS and Android a reason for the
 * camera (and the microphone, to record video on iOS, and the photo library, to save on iOS).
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

export interface PhotoOptions {
    /** Which camera opens first. Defaults to `'back'`. */
    camera?: 'back' | 'front';
    /** The longest side in pixels; larger photos are scaled down and saved as JPEG. Full size by default. */
    maxSize?: number;
    /** The JPEG quality from 0 to 1 when the photo is scaled down. Defaults to `0.8`. */
    quality?: number;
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
    /** The JPEG quality from 0 to 1 when a photo is scaled down. Defaults to `0.8`. */
    quality?: number;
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

async function media(
    command: string,
    { as, ...options }: { as?: 'file' | 'path'; multiple?: boolean },
): Promise<(File | MediaFile)[]> {
    const saved = await invoke<Saved[]>(`plugin:camera|${command}`, { options });
    const files = [];

    // One at a time, so memory holds a second copy of one file only.
    for (const { id, name, type } of saved) {
        if (as === 'path') {
            files.push(await invoke<MediaFile>('plugin:camera|keep', { id }));
        } else {
            // An ArrayBuffer, or a list of numbers where the WebView can't send raw bytes.
            const bytes = await invoke<ArrayBuffer | number[]>('plugin:camera|read', { id });

            files.push(new File([new Uint8Array(bytes)], name, { type }));
        }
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

/** Lets the user pick one photo or video from the library, or resolves `null` when they cancel. */
export async function pickOne(options: Omit<PickOptions, 'limit'> & AsPath): Promise<MediaFile | null>;
export async function pickOne(options?: Omit<PickOptions, 'limit'> & AsFile): Promise<File | null>;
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
 * Saves a photo or video, a `File`, a `Blob`, or the path of a file in the app's own folders, to
 * the photo library. Its type comes from its first bytes, whatever its name says. Resolves where it went, or `null` when the user doesn't allow the photo library.
 */
export async function save(file: Blob | string): Promise<SavedToGallery | null> {
    const args =
        typeof file === 'string'
            ? { path: file }
            : { name: file instanceof File ? file.name : '', type: file.type, data: await base64(file) };

    return invoke<SavedToGallery | null>('plugin:camera|save', { file: args });
}
