import { afterEach, describe, expect, it, vi } from 'vitest';

import { type MediaFile, native, NativeError, ShareError, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 14; Pixel 8)';
const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)';
const MiB = 1024 * 1024;

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** The app on a phone, built with Lairport 0.14, whose share plugin answers each command. */
function newApp(reply: (command: string, args?: Record<string, unknown>) => unknown = () => ({ shared: true })) {
    const invoke = inApp(android, reply);
    (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'android', lairport: '0.14.0', plugins: ['share'] };

    return invoke;
}

/** The app of a released version, whose share plugin has only `share`, under its old name. */
function olderApp() {
    return inApp(android, (command) => (command === 'plugin:share|share' ? { shared: true } : notInApp(command)));
}

/** What the page sent with `command`, call by call. */
const sentTo = (invoke: ReturnType<typeof inApp>, command: string) =>
    invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args as Record<string, string>);

/** What the page gave the share sheet. */
const shared = (invoke: ReturnType<typeof inApp>, command = 'plugin:lairport-share|share') =>
    sentTo(invoke, command).map(({ share }) => (share as unknown as { files: unknown[] }).files);

/** A file that says it holds `size` bytes, and must not be read. */
function unreadFile(size: number) {
    const file = new File(['x'], 'tour.mp4', { type: 'video/mp4' });
    Object.defineProperty(file, 'size', { value: size });
    const read = vi.spyOn(file, 'arrayBuffer');
    const slice = vi.spyOn(file, 'slice');

    return { file, wasRead: () => read.mock.calls.length + slice.mock.calls.length > 0 };
}

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    vi.restoreAllMocks();
});

describe('sharing a file by its path', () => {
    const video: MediaFile = { path: '/cache/lairport-files/camera/1-a.mp4', name: 'tour.mp4', type: 'video/mp4', size: 200 * MiB };
    const sentVideo = { path: video.path, name: 'tour.mp4', type: 'video/mp4' };

    it('sends the path or the bare name, and none of the bytes', async () => {
        const invoke = newApp();

        expect(await native.share({ title: 'Tour', files: ['/data/lairport-files/tour.mp4', 'report.pdf'] })).toBe(true);
        expect(invoke.mock.calls).toEqual([
            [
                'plugin:lairport-share|share',
                { share: { title: 'Tour', files: [{ path: '/data/lairport-files/tour.mp4' }, { path: 'report.pdf' }] } },
            ],
        ]);
    });

    it('sends a MediaFile of any size under its own name', async () => {
        const invoke = newApp();

        expect(await native.share({ files: [video] })).toBe(true);
        expect(invoke.mock.calls).toEqual([['plugin:lairport-share|share', { share: { files: [sentVideo] } }]]);
    });

    it('sends a MediaFile next to a File and a path, in the order given', async () => {
        const invoke = newApp();

        expect(await native.share({ files: [new File(['a'], 'a.txt'), video, 'report.pdf'] })).toBe(true);

        const pieces = sentTo(invoke, 'plugin:lairport-share|write');
        expect(pieces).toEqual([{ id: expect.any(String), name: 'a.txt', data: 'YQ==' }]);
        expect(shared(invoke)).toEqual([[{ id: pieces[0].id, name: 'a.txt', type: '' }, sentVideo, { path: 'report.pdf' }]]);
    });

    it.each([['a path', 'report.pdf'], ['a MediaFile', video]])('refuses %s before any call in an app from before 0.14', async (_, file) => {
        const invoke = olderApp();
        const error = await rejection(native.share({ files: [file] }));

        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error).toMatchObject({ feature: 'share', plugin: 'share' });
        expect(error.message).toContain('Pass a `File`, or run `lairport upgrade`');
        expect(invoke).not.toHaveBeenCalled();
    });

    it('says how to add the plugin to an app without it', async () => {
        newApp(notInApp);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'android', lairport: '0.14.0', plugins: [] };

        const error = await rejection(native.share({ files: ['report.pdf'] }));
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error.message).toContain('`share = true` under [plugins] in lairport.toml');
    });

    it.each([['a path', 'report.pdf'], ['a MediaFile', video]])('refuses %s in a browser and the desktop app', async (_, file) => {
        const share = vi.fn();
        globals.navigator = { userAgent: '', share };
        expect(await rejection(native.share({ text: 'Hi', files: [file] }))).toBeInstanceOf(UnsupportedError);

        inApp(mac);
        (globals.navigator as Record<string, unknown>).share = share;
        expect(await rejection(native.share({ files: [file] }))).toBeInstanceOf(UnsupportedError);
        expect(share).not.toHaveBeenCalled();
    });
});

describe('sharing a File', () => {
    it('sends the bytes of one with a `path` of its own, as react-dropzone gives', async () => {
        const dropped = () => Object.assign(new File(['a'], 'a.txt'), { path: './a.txt' });
        const invoke = newApp();

        expect(await native.share({ files: [dropped()] })).toBe(true);
        const [{ id }] = sentTo(invoke, 'plugin:lairport-share|write');
        expect(shared(invoke)).toEqual([[{ id, name: 'a.txt', type: '' }]]);

        const share = vi.fn();
        delete globals.window;
        globals.navigator = { userAgent: '', share };
        expect(await native.share({ files: [dropped()] })).toBe(true);
        expect(share).toHaveBeenCalledOnce();
    });

    // It moves 3 MiB, which takes seconds on a busy machine, so it has a longer limit.
    it('writes it in pieces of 1 MiB, one after another, then shares it by its id', async () => {
        let writing = 0;
        let most = 0;
        const invoke = newApp(async (command) => {
            if (command.endsWith('|share')) {
                return { shared: true };
            }
            most = Math.max(most, ++writing);
            await new Promise((resolve) => setTimeout(resolve));
            writing--;
        });
        // 251 is a prime, so a piece out of order or cut elsewhere doesn't match.
        const pattern = String.fromCharCode(...Array(251).keys());
        const content = pattern.repeat(Math.ceil((3 * MiB) / 251)).slice(0, 3 * MiB);
        const bytes = new Uint8Array(3 * MiB).map((_, at) => at % 251);

        expect(await native.share({ files: [new File([bytes], 'tour.mp4', { type: 'video/mp4' }), 'report.pdf'] })).toBe(true);

        const pieces = sentTo(invoke, 'plugin:lairport-share|write');
        const [{ id }] = pieces;
        expect(pieces.map((piece) => [piece.id, piece.name])).toEqual([1, 2, 3].map(() => [id, 'tour.mp4']));
        expect(id).toMatch(/^[a-z0-9-]+$/);
        const arrived = pieces.map(({ data }) => atob(data));
        expect(arrived.map(({ length }) => length)).toEqual([MiB, MiB, MiB]);
        expect(arrived.join('') === content).toBe(true);
        expect(most).toBe(1);
        expect(shared(invoke)).toEqual([[{ id, name: 'tour.mp4', type: 'video/mp4' }, { path: 'report.pdf' }]]);
    }, 30_000);

    it('writes one empty piece for an empty file, and gives each file an id of its own', async () => {
        const invoke = newApp();

        await native.share({ files: [new File([], 'empty.txt'), new File(['a'], 'a.txt')] });

        const pieces = sentTo(invoke, 'plugin:lairport-share|write');
        expect(pieces.map(({ name, data }) => [name, data])).toEqual([
            ['empty.txt', ''],
            ['a.txt', 'YQ=='],
        ]);
        expect(pieces[0].id).not.toBe(pieces[1].id);
    });

    it('goes in a single call to an app that cannot take pieces', async () => {
        // A fresh copy, since a page remembers the name its app knows a plugin by.
        vi.resetModules();
        const { native } = await import('../src/index');
        const invoke = olderApp();

        expect(await native.share({ files: [new File(['a'], 'a.txt'), new File(['b'], 'b.txt', { type: 'text/plain' })] })).toBe(true);
        expect(shared(invoke, 'plugin:share|share')).toEqual([
            [
                { name: 'a.txt', type: '', data: 'YQ==' },
                { name: 'b.txt', type: 'text/plain', data: 'Yg==' },
            ],
        ]);
    });

    it('is refused unread when the files hold over 100 MB together', async () => {
        const invoke = newApp();
        const [one, two] = [unreadFile(60 * MiB), unreadFile(40 * MiB + 1)];

        const error = await rejection(native.share({ files: [one.file, two.file] }));
        expect(error).toBeInstanceOf(ShareError);
        expect(error.code).toBe('notAllowed');
        expect(error.message).toContain('Save a large file with `native.files.download()`, then share its `name`.');
        expect([one.wasRead(), two.wasRead()]).toEqual([false, false]);
        expect(invoke).not.toHaveBeenCalled();
    });

    it('stops at a piece the app refuses', async () => {
        const refusal = { message: 'The file "a.txt" could not be saved.', code: 'unavailable' };
        const invoke = newApp(() => {
            throw refusal;
        });

        const error = await rejection(native.share({ files: [new File([new Uint8Array(2 * MiB)], 'a.txt')] }));
        expect(error).toBeInstanceOf(ShareError);
        expect(error).toMatchObject(refusal);
        expect(invoke).toHaveBeenCalledOnce();
    });
});

describe('a share sheet that refuses', () => {
    it('throws a ShareError with the reason', async () => {
        const refusal = { message: 'Another screen is already open.', code: 'busy' };
        newApp(() => {
            throw refusal;
        });

        const error = await rejection(native.share({ text: 'Hi' }));
        expect(error).toBeInstanceOf(ShareError);
        expect(error).toBeInstanceOf(NativeError);
        expect(error).toMatchObject({ name: 'ShareError', plugin: 'share', cause: refusal, ...refusal });
        expect(await rejection(native.share({ title: 'Hi' }))).toMatchObject({ name: 'ShareError', code: 'nothingToShare' });
    });
});
