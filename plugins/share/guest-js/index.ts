/**
 * The system share sheet for Tauri apps, for text, links, and files. Files keep their names, so
 * the app they're shared to sees `receipt.pdf`. Register `lairport_share::init()` and grant
 * `lairport-share:default`. A refusal throws a `ShareError` whose `code` says why.
 *
 * ```ts
 * import { share } from '@lairport/plugin-share';
 *
 * const shared = await share({ title: 'Receipt', files: [receipt] });
 * ```
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core';

export type ShareErrorCode = 'busy' | 'closed' | 'nothingToShare' | 'notAllowed' | 'unavailable';

/**
 * The share sheet refused. `code` says why: `busy` while the sheet, or another plugin's screen, is
 * already open, `closed` when the app's screen closed behind it, `nothingToShare` without text, a
 * url, or files, `notAllowed` for a file that is too large or that the app may not share, and
 * `unavailable` when the sheet can't open or a file can't be copied.
 */
export class ShareError extends Error {
    constructor(
        message: string,
        public readonly code: ShareErrorCode,
    ) {
        super(message);
        this.name = 'ShareError';
    }
}

/** A file on the phone, such as one the camera kept with `as: 'path'`. */
export interface FileOnPhone {
    /** Its full path in the app's own folders, or its name in the documents folder. */
    path: string;
    /** The name the other app sees. The file's own by default, and its extension is added to a name without one. */
    name?: string;
    /** Its MIME type. Found from the name by default. */
    type?: string;
}

export interface ShareData {
    title?: string;
    text?: string;
    url?: string;
    /**
     * Files to share: a `File`, such as one from an `<input type="file">` or a PDF you made, or a
     * file on the phone, by its path. A path has no size limit, as the page never reads the file.
     */
    files?: (File | string | FileOnPhone)[];
}

/** The most the `File`s of one share may hold together, and how much the page reads at a time. */
const MOST = 100 * 1024 * 1024;
const PIECE = 1024 * 1024;

/** The bytes in base64, in chunks so a large piece doesn't overflow the call stack. */
async function base64(piece: Blob): Promise<string> {
    const bytes = new Uint8Array(await piece.arrayBuffer());
    let binary = '';

    for (let at = 0; at < bytes.length; at += 0x8000) {
        binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
    }

    return btoa(binary);
}

/** Copies the file to the app piece by piece, so the page never holds it whole. */
async function write(file: File): Promise<{ id: string; name: string; type: string }> {
    // Not crypto.randomUUID(), which a page served over plain http doesn't have.
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
    let at = 0;

    // An empty file is one empty piece.
    do {
        await call('write', { id, name: file.name, data: await base64(file.slice(at, at + PIECE)) });
        at += PIECE;
    } while (at < file.size);

    return { id, name: file.name, type: file.type };
}

/** Whether the app reads the file by its path. A `File` can have a `path` too, which react-dropzone adds. */
function isOnPhone(file: File | FileOnPhone): file is FileOnPhone {
    return 'path' in file && !(file instanceof Blob);
}

/** Opens the share sheet, resolving `true` once the user shares and `false` when they cancel. */
export async function share(data: ShareData): Promise<boolean> {
    const given = (data.files ?? []).map((file) => (typeof file === 'string' ? { path: file } : file));
    const size = given.reduce((total, file) => total + (isOnPhone(file) ? 0 : file.size), 0);

    if (size > MOST) {
        throw new ShareError(
            'The files are over 100 MB together. Download a large file to the phone, then share its path.',
            'notAllowed',
        );
    }

    const files = [];

    // One after another, so only one piece is in memory at a time.
    for (const file of given) {
        files.push(isOnPhone(file) ? { path: file.path, name: file.name, type: file.type } : await write(file));
    }

    const result = await call<{ shared: boolean }>('share', {
        share: { title: data.title, text: data.text, url: data.url, files },
    });

    return result.shared;
}

/** Calls the plugin, turning its refusals into a `ShareError`. */
async function call<T>(command: string, args: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(`plugin:lairport-share|${command}`, args);
    } catch (error) {
        if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
            const refusal = error as { message: string; code: ShareErrorCode };

            throw new ShareError(refusal.message, refusal.code);
        }

        throw error;
    }
}
