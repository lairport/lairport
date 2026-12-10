/**
 * The system share sheet for Tauri apps, for text, links, and files. Files keep their names, so
 * the app they're shared to sees `receipt.pdf`. Register `lairport_share::init()` and grant
 * `share:default`.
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

export interface ShareData {
    title?: string;
    text?: string;
    url?: string;
    /** Files to share, such as a `File` from an `<input type="file">` or a PDF you made. */
    files?: File[];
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

/** Opens the share sheet, resolving `true` once the user shares and `false` when they cancel. */
export async function share(data: ShareData): Promise<boolean> {
    const files = await Promise.all(
        (data.files ?? []).map(async (file) => ({ name: file.name, type: file.type, data: await base64(file) })),
    );
    const result = await invoke<{ shared: boolean }>('plugin:share|share', {
        share: { title: data.title, text: data.text, url: data.url, files },
    });

    return result.shared;
}
