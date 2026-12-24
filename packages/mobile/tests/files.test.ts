import { afterEach, describe, expect, it, vi } from 'vitest';

import { native, NativeError, TransferError, UnsupportedError } from '../src/index';
import { fakePage, globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

type Reply = (command: string, args?: Record<string, unknown>) => unknown;

/** An app whose commands can send progress: `send` gives the page a message on the channel of the last transfer. */
function inTransferApp(userAgent: string, reply: Reply) {
    const channels: ((raw: unknown) => void)[] = [];
    const invoke = inApp(userAgent, reply);
    (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = {
        invoke,
        transformCallback: (callback: (raw: unknown) => void) => channels.push(callback),
    };
    let index = 0;
    const send = (message: unknown) => channels[channels.length - 1]({ index: index++, message });
    const calls = (command: string) => invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

    return { invoke, send, calls };
}

/** An app from before 0.14, which has only Tauri's upload plugin. */
const inOlderApp = (userAgent: string, reply: Reply) =>
    inTransferApp(userAgent, (command, args) => {
        if (command.startsWith('plugin:lairport-transfer|')) {
            throw `Command ${command} not allowed by ACL`;
        }

        return reply(command, args);
    });

afterEach(() => {
    vi.useRealTimers();
    delete globals.window;
    delete globals.navigator;
    delete globals.document;
});

describe('transfers, and moving files', () => {
    it('says when there is no file to upload, as after the user cancels the camera', async () => {
        const nothing = 'There is no file to upload. The camera and the photo library resolve null when your user cancels.';
        const invoke = inApp();

        await expect(native.files.upload('/x', null as unknown as File)).rejects.toThrow(nothing);
        await expect(native.files.upload('/x', undefined as unknown as File)).rejects.toThrow(nothing);
        expect(invoke).not.toHaveBeenCalled();
    });

    it('downloads into the documents folder, reporting progress as the older plugin sends it', async () => {
        const app = inOlderApp(android, (command, args) => {
            if (command === 'plugin:path|resolve_directory') {
                return `/data/user/0/app.acme/files/Documents/${args?.path}`;
            }
            if (command === 'plugin:upload|download') {
                app.send({ progress: 6, progressTotal: 10, total: 10, transferSpeed: 0 });
                app.send({ progress: 4, progressTotal: 4, total: 10, transferSpeed: 0 });
            }
        });
        globals.location = new URL('https://acme.com/reports');
        const progress: unknown[] = [];

        const file = await native.files.download('/reports/march%202026.pdf?signature=abc', { onProgress: (p) => progress.push(p) });
        delete globals.location;

        expect(app.invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:lairport-transfer|download',
            'plugin:path|resolve_directory',
            'plugin:upload|download',
        ]);
        expect(app.calls('plugin:path|resolve_directory')).toEqual([{ directory: 6, path: 'march 2026.pdf' }]);
        expect(app.calls('plugin:upload|download')).toEqual([
            {
                url: 'https://acme.com/reports/march%202026.pdf?signature=abc',
                filePath: '/data/user/0/app.acme/files/Documents/march 2026.pdf',
                headers: {},
                onProgress: '__CHANNEL__:2',
            },
        ]);
        // The late, smaller message doesn't move progress backwards.
        expect(progress).toEqual([{ loaded: 10, total: 10 }]);
        expect(file).toEqual({ path: '/data/user/0/app.acme/files/Documents/march 2026.pdf', name: 'march 2026.pdf', size: 10 });
    });

    it('keeps a download inside its folder, whatever the URL or name says', async () => {
        const app = inTransferApp(android, (_, args) => ({ path: `/docs/${args?.name}`, name: args?.name, size: 1 }));

        await native.files.download('https://acme.com/files/..%2F..%2Fsecrets');
        await native.files.download('https://acme.com/', { name: '..' });
        expect(app.calls('plugin:lairport-transfer|download').map((args) => args?.name)).toEqual(['..-..-secrets', 'download']);
    });

    it.each([
        ['a phone', android, 6, '/docs/a.txt'],
        ['a Mac', mac, 7, '/Users/ada/Downloads/a.txt'],
        ['Windows', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36', 7, 'C:\\Users\\ada\\Downloads\\a.txt'],
    ])('finds the folder itself in an app from before 0.14 on %s', async (_, userAgent, directory, path) => {
        const app = inOlderApp(userAgent, (command) => (command === 'plugin:path|resolve_directory' ? path : undefined));

        expect(await native.files.download('https://acme.com/a.txt')).toMatchObject({ path, name: 'a.txt' });
        expect(app.invoke.mock.calls.slice(1)).toEqual([
            ['plugin:path|resolve_directory', { directory, path: 'a.txt' }],
            ['plugin:upload|download', expect.objectContaining({ filePath: path })],
        ]);
    });

    it('passes on why the older app refused the download', async () => {
        const refusal = "/etc/a.txt is outside the app's own folders, so the app can't reach it.";
        inOlderApp(mac, (command) => {
            if (command === 'plugin:path|resolve_directory') {
                return '/etc/a.txt';
            }
            throw refusal;
        });

        await expect(native.files.download('https://acme.com/a.txt')).rejects.toThrow(refusal);
    });

    it('turns a refused transfer of the older plugin into a TransferError with the status and answer', async () => {
        inOlderApp(android, (command) => {
            if (command === 'plugin:path|resolve_directory') {
                return '/docs/a.txt';
            }
            throw 'request failed with status code 403: {"message":"Invalid signature."}';
        });
        const refused = { name: 'TransferError', status: 403, body: '{"message":"Invalid signature."}' };

        expect(await rejection(native.files.download('https://acme.com/a.txt'))).toMatchObject(refused);
        expect(await rejection(native.files.upload('https://acme.com/up', '/docs/a.txt'))).toMatchObject(refused);
    });

    it('says how to turn transfers on in an app with neither plugin', async () => {
        inTransferApp(android, notInApp);

        const refused = { feature: 'transfer', message: expect.stringContaining('`transfer = true` under [plugins]') };

        const error = await rejection(native.files.upload('https://acme.com/up', '/docs/a.txt'));
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error).toMatchObject(refused);

        // An app from 0.14 on finds the folder, but has nothing to download with.
        const app = inTransferApp(mac, (command) => (command === 'plugin:path|resolve_directory' ? '/docs/a.txt' : notInApp(command)));
        expect(await rejection(native.files.download('https://acme.com/a.txt'))).toMatchObject(refused);
        expect(app.invoke.mock.calls.filter(([command]) => command.startsWith('plugin:lairport-files|'))).toEqual([]);
    });

    it('moves, copies, lists, and deletes the app’s own files, refusing to replace one unless asked', async () => {
        const invoke = inApp(undefined, (command, args) => (command === 'plugin:lairport-files|list' ? [] : `/docs/${args?.to}`));

        expect(await native.files.move('a.pdf', 'b.pdf')).toBe('/docs/b.pdf');
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|move_file', { from: 'a.pdf', to: 'b.pdf', overwrite: false });
        await native.files.copy('/docs/b.pdf', 'c.pdf', { overwrite: true });
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|copy_file', { from: '/docs/b.pdf', to: 'c.pdf', overwrite: true });
        await native.files.list();
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|list', {});
        await native.files.delete('c.pdf');
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|delete_file', { path: 'c.pdf' });

        // An app synced before these commands is too old, and has no plugin to turn on.
        invoke.mockRejectedValueOnce('plugin lairport-files not found');
        await expect(native.files.list('/docs')).rejects.toThrow('This app is too old for `native.files.list`.');
        invoke.mockRejectedValueOnce('Command plugin:lairport-files|delete_file not allowed by ACL');
        await expect(native.files.delete('c.pdf')).rejects.toThrow('This app is too old for `native.files.delete`.');

        delete (globals.window as Record<string, unknown>).__TAURI_INTERNALS__;
        expect(await native.files.list()).toEqual([]);
        await expect(native.files.move('a.pdf', 'b.pdf')).rejects.toThrow('Only the app has files of its own');
        await expect(native.files.delete('a.pdf')).rejects.toThrow('Only the app has files of its own');
    });

    it('uploads a File as a Laravel form, with the CSRF token and progress', async () => {
        const sent: { url?: string; method?: string; headers: Record<string, string>; body?: FormData } = { headers: {} };
        class FakeRequest {
            status = 0;
            responseText = '';
            upload: { onprogress?: (event: unknown) => void } = {};
            onload?: () => void;
            open(method: string, url: string) {
                Object.assign(sent, { method, url });
            }
            setRequestHeader(name: string, value: string) {
                sent.headers[name] = value;
            }
            send(body: FormData) {
                sent.body = body;
                this.upload.onprogress?.({ loaded: 5, total: 12, lengthComputable: true });
                this.upload.onprogress?.({ loaded: 12, total: 12, lengthComputable: true });
                Object.assign(this, { status: 201, responseText: '{"path":"photos/a.jpg"}' });
                this.onload?.();
            }
        }
        globals.XMLHttpRequest = FakeRequest;
        globals.location = new URL('https://acme.com/albums/4');
        globals.document = { cookie: 'XSRF-TOKEN=t%3D1; other=2' };
        const progress: unknown[] = [];

        const answer = await native.files.upload('/albums/4/photos', new File(['hello world!'], 'a.jpg', { type: 'image/jpeg' }), {
            method: 'PUT',
            field: 'photo',
            data: { caption: 'Lunch' },
            onProgress: (p) => progress.push(p),
        });

        expect(answer).toBe('{"path":"photos/a.jpg"}');
        expect(sent).toMatchObject({ method: 'POST', url: '/albums/4/photos', headers: { 'X-XSRF-TOKEN': 't=1', Accept: 'application/json' } });
        expect(sent.body?.get('_method')).toBe('PUT');
        expect(sent.body?.get('caption')).toBe('Lunch');
        expect((sent.body?.get('photo') as File).name).toBe('a.jpg');
        expect(progress).toEqual([
            { loaded: 5, total: 12 },
            { loaded: 12, total: 12 },
        ]);
        await expect(native.files.upload('/albums/4/photos', '/docs/a.jpg')).rejects.toThrow('In a browser, pass a File instead.');
        delete globals.XMLHttpRequest;
        delete globals.location;
        delete globals.document;
    });
});

describe('transfers with lairport-transfer', () => {
    const saved = { path: '/docs/report (1).pdf', name: 'report (1).pdf', size: 10 };

    it('downloads with a name, and gives the path, name and size that the plugin chose', async () => {
        const app = inTransferApp(mac, (command) => {
            if (command === 'plugin:lairport-transfer|download') {
                app.send({ loaded: 4, total: 10 });
                app.send({ loaded: 10, total: 10 });

                return saved;
            }
        });
        const progress: unknown[] = [];

        const file = await native.files.download('https://acme.com/report.pdf', {
            headers: { Accept: 'application/pdf' },
            overwrite: false,
            resume: true,
            onProgress: (p) => progress.push(p),
        });

        expect(file).toEqual(saved);
        expect(app.invoke.mock.calls).toEqual([
            [
                'plugin:lairport-transfer|download',
                {
                    id: expect.stringMatching(/^[\da-f-]{36}$/),
                    url: 'https://acme.com/report.pdf',
                    name: 'report.pdf',
                    headers: { Accept: 'application/pdf' },
                    overwrite: false,
                    resume: true,
                    onProgress: '__CHANNEL__:1',
                },
            ],
        ]);
        expect(progress).toEqual([
            { loaded: 4, total: 10 },
            { loaded: 10, total: 10 },
        ]);
    });

    it('takes the size from the answer, and reports it when the last message is late', async () => {
        const app = inTransferApp(android, () => {
            app.send({ loaded: 4, total: 10 });

            return saved;
        });
        const progress: unknown[] = [];

        expect((await native.files.download('https://acme.com/report.pdf', { onProgress: (p) => progress.push(p) })).size).toBe(10);
        const whole = [
            { loaded: 4, total: 10 },
            { loaded: 10, total: 10 },
        ];
        expect(progress).toEqual(whole);
        app.send({ loaded: 10, total: 10 });
        expect(progress).toEqual(whole);
    });

    it('uploads a bare name for the plugin to find, and ignores the end of the channel', async () => {
        const app = inTransferApp(android, () => {
            app.send(undefined);

            return 'stored';
        });

        expect(await native.files.upload('https://acme.com/up', 'report.pdf', { method: 'PUT' })).toBe('stored');
        expect(app.invoke.mock.calls).toEqual([
            [
                'plugin:lairport-transfer|upload',
                { id: expect.any(String), url: 'https://acme.com/up', path: 'report.pdf', method: 'PUT', headers: {}, onProgress: '__CHANNEL__:1' },
            ],
        ]);
    });

    it('gives each transfer its own id, also on a page without crypto.randomUUID', async () => {
        const app = inTransferApp(android, () => 'ok');
        Object.defineProperty(globalThis.crypto, 'randomUUID', { value: undefined, configurable: true });

        try {
            await native.files.upload('https://acme.com/up', 'a.pdf');
            await native.files.upload('https://acme.com/up', 'a.pdf');
        } finally {
            delete (globalThis.crypto as { randomUUID?: unknown }).randomUUID;
        }

        const [first, second] = app.calls('plugin:lairport-transfer|upload').map((args) => args?.id);
        expect(first).toMatch(/^[\da-f-]{36}$/);
        expect(second).not.toBe(first);
    });

    it('throws a TransferError only for an answer of the server', async () => {
        const refusals: unknown[] = [
            { code: 'http', message: 'The server answered with 422 Unprocessable Entity.', status: 422, body: '{"errors":{}}' },
            { code: 'network', message: 'The connection to the server failed: reset. Check the network and try again.' },
            { message: '`a.pdf` could not be saved: no space left. Check the free space and try again.' },
        ];
        inTransferApp(android, () => {
            throw refusals.shift();
        });
        const refused = () => rejection(native.files.download('https://acme.com/a.pdf'));

        const http = await refused();
        expect(http).toBeInstanceOf(TransferError);
        expect(http).toMatchObject({ code: 'refused', status: 422, body: '{"errors":{}}', plugin: 'transfer' });
        const network = await refused();
        expect(network).toBeInstanceOf(NativeError);
        expect(network).not.toBeInstanceOf(TransferError);
        expect(network).toMatchObject({ code: 'network', plugin: 'transfer', message: expect.stringContaining('Check the network') });
        expect(await refused()).toMatchObject({ code: 'failed', message: expect.stringContaining('no space left') });
    });

    it('keeps each plugin to its own command after the other has answered', async () => {
        let isOlder = false;
        const app = inTransferApp(android, (command) => {
            if (command.startsWith('plugin:lairport-transfer|') === isOlder) {
                throw `Command ${command} not allowed by ACL`;
            }

            return 'ok';
        });

        await native.files.upload('https://acme.com/up', '/docs/a.pdf');
        isOlder = true;
        await native.files.upload('https://acme.com/up', '/docs/a.pdf');
        expect(app.invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:lairport-transfer|upload',
            'plugin:lairport-transfer|upload',
            'plugin:upload|upload',
        ]);
    });
});

describe('uploading a bare name in an older app', () => {
    it.each([
        ['the documents folder on a phone', android, { directory: 6, path: 'report.pdf' }],
        ['the lairport-files folder on the desktop', mac, { directory: 14, path: 'lairport-files/report.pdf' }],
    ])('finds it in %s', async (_, userAgent, folder) => {
        const app = inOlderApp(userAgent, (command, args) => (command === 'plugin:path|resolve_directory' ? `/app/${args?.path}` : 'stored'));

        expect(await native.files.upload('https://acme.com/up', 'report.pdf')).toBe('stored');
        expect(app.calls('plugin:path|resolve_directory')).toEqual([folder]);
        expect(app.calls('plugin:upload|upload')).toEqual([expect.objectContaining({ filePath: `/app/${folder.path}`, method: 'POST' })]);
    });
});

describe('progress', () => {
    it('is told at most every 100 ms by the older plugin, and always to the end', async () => {
        vi.useFakeTimers();
        const app = inOlderApp(android, async (command) => {
            if (command !== 'plugin:upload|upload') {
                return;
            }
            for (let sent = 1; sent <= 1000; sent++) {
                app.send({ progress: 1, progressTotal: sent, total: 1000, transferSpeed: 0 });
                vi.advanceTimersByTime(1);
            }
        });
        const progress: { loaded: number; total: number | null }[] = [];

        await native.files.upload('https://acme.com/up', '/docs/a.pdf', { onProgress: (p) => progress.push(p) });
        expect(progress.length).toBeGreaterThan(5);
        expect(progress.length).toBeLessThanOrEqual(12);
        expect(progress.at(-1)).toEqual({ loaded: 1000, total: 1000 });
    });

    it('is told at most every 100 ms in a browser, with the last value when the server gives no length', async () => {
        vi.useFakeTimers();
        globals.window = {};
        fakePage();
        const { fetch } = globals;
        let sent = 0;
        const body = new ReadableStream({
            pull(controller) {
                vi.advanceTimersByTime(1);
                sent++ < 1000 ? controller.enqueue(new Uint8Array(1)) : controller.close();
            },
        });
        globals.fetch = async () => new Response(body);
        const progress: unknown[] = [];

        try {
            const file = await native.files.download('https://acme.com/a.pdf', { onProgress: (p) => progress.push(p) });
            expect(file).toEqual({ path: null, name: 'a.pdf', size: 1000 });
        } finally {
            globals.fetch = fetch;
        }
        expect(progress.length).toBeLessThanOrEqual(12);
        expect(progress.at(-1)).toEqual({ loaded: 1000, total: null });
    });

    it('does not fail a transfer that worked when the page throws', async () => {
        const failure = new TypeError('The progress bar is gone.');
        const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
        const onProgress = () => {
            throw failure;
        };

        const app = inTransferApp(android, (command) => {
            app.send({ loaded: 5, total: 10 });

            return command.endsWith('|upload') ? 'stored' : { path: '/docs/a.pdf', name: 'a.pdf', size: 10 };
        });
        expect((await native.files.download('https://acme.com/a.pdf', { onProgress })).path).toBe('/docs/a.pdf');
        expect(await native.files.upload('https://acme.com/up', 'a.pdf', { onProgress })).toBe('stored');

        const older = inOlderApp(android, (command) => {
            if (command === 'plugin:path|resolve_directory') {
                return '/docs/a.pdf';
            }
            older.send({ progress: 5, progressTotal: 5, total: 0, transferSpeed: 0 });
            older.send({ progress: 5, progressTotal: 10, total: 0, transferSpeed: 0 });
        });
        logged.mockClear();
        expect((await native.files.download('https://acme.com/a.pdf', { onProgress })).size).toBe(10);
        expect(logged.mock.calls).toEqual([[failure], [failure]]);
        logged.mockRestore();
    });
});

describe('cancelling a transfer', () => {
    const cancelled = { message: 'The transfer was cancelled.', code: 'cancelled' };

    /** A promise that the test settles. */
    function held() {
        let refuse: (error: unknown) => void = () => {};
        const answer = new Promise((_, reject) => (refuse = reject));

        return { answer, refuse };
    }

    it('starts nothing when the signal is already aborted', async () => {
        const app = inTransferApp(android, () => 'ok');
        const signal = AbortSignal.abort();

        expect(await rejection(native.files.download('https://acme.com/a.pdf', { signal }))).toMatchObject({ name: 'AbortError' });
        expect(await rejection(native.files.upload('https://acme.com/up', 'a.pdf', { signal }))).toMatchObject({ name: 'AbortError' });
        expect(await rejection(native.files.upload('/up', new File(['a'], 'a.txt'), { signal }))).toMatchObject({ name: 'AbortError' });
        expect(app.invoke).not.toHaveBeenCalled();
    });

    it('cancels in the app, and rejects with an AbortError', async () => {
        const { answer, refuse } = held();
        const app = inTransferApp(android, (command) => (command === 'plugin:lairport-transfer|cancel' ? refuse(cancelled) : answer));
        const controller = new AbortController();
        const download = rejection(native.files.download('https://acme.com/a.pdf', { signal: controller.signal }));

        controller.abort();
        expect(await download).toMatchObject({ name: 'AbortError' });
        const [{ id }] = app.calls('plugin:lairport-transfer|download') as { id: string }[];
        expect(app.calls('plugin:lairport-transfer|cancel')).toEqual([{ id }]);
    });

    it('resolves when the cancel came too late, as the file is already there', async () => {
        const saved = { path: '/docs/a.pdf', name: 'a.pdf', size: 10 };
        const controller = new AbortController();
        const { signal } = controller;
        const app = inTransferApp(android, (command) => {
            if (command === 'plugin:lairport-transfer|cancel') {
                return;
            }
            controller.abort();

            return saved;
        });

        expect(await native.files.download('https://acme.com/a.pdf', { signal })).toEqual(saved);
        expect(app.calls('plugin:lairport-transfer|cancel')).toHaveLength(1);

        const second = new AbortController();
        inTransferApp(android, (command) => {
            second.abort();

            return command.endsWith('|upload') ? 'stored' : undefined;
        });
        expect(await native.files.upload('https://acme.com/up', 'a.pdf', { signal: second.signal })).toBe('stored');
    });

    it('cancels again when progress shows that the first came too early', async () => {
        const { answer, refuse } = held();
        let asked = 0;
        const app = inTransferApp(android, (command) => {
            if (command !== 'plugin:lairport-transfer|cancel') {
                return answer;
            }
            if (++asked === 2) {
                refuse(cancelled);
            }
        });
        const controller = new AbortController();
        const progress: unknown[] = [];
        const upload = rejection(
            native.files.upload('https://acme.com/up', 'a.pdf', { signal: controller.signal, onProgress: (p) => progress.push(p) }),
        );

        controller.abort();
        await Promise.resolve();
        expect(asked).toBe(1);
        app.send({ loaded: 1, total: 10 });
        expect(await upload).toMatchObject({ name: 'AbortError' });
        expect(asked).toBe(2);
        expect(progress).toEqual([]);
    });

    it('rejects at once in an older app, which goes on', async () => {
        const app = inOlderApp(android, (command) =>
            command === 'plugin:path|resolve_directory' ? '/docs/a.pdf' : new Promise(() => {}),
        );
        const controller = new AbortController();
        const progress: unknown[] = [];
        const download = rejection(
            native.files.download('https://acme.com/a.pdf', { signal: controller.signal, onProgress: (p) => progress.push(p) }),
        );

        await vi.waitFor(() => expect(app.calls('plugin:upload|download')).toHaveLength(1));
        controller.abort();
        expect(await download).toMatchObject({ name: 'AbortError' });
        app.send({ progress: 5, progressTotal: 5, total: 5, transferSpeed: 0 });
        expect(progress).toEqual([]);
    });

    it('does not start the older plugin after an abort', async () => {
        const app = inOlderApp(android, () => '/docs/a.pdf');
        const controller = new AbortController();
        const download = rejection(native.files.download('https://acme.com/a.pdf', { signal: controller.signal }));

        controller.abort();
        expect(await download).toMatchObject({ name: 'AbortError' });
        expect(app.calls('plugin:upload|download')).toEqual([]);
    });

    it('stops the request in a browser', async () => {
        globals.window = {};
        const { fetch } = globals;
        globals.fetch = (_: string, { signal }: RequestInit) =>
            new Promise((_resolve, reject) => signal?.addEventListener('abort', () => reject(signal.reason)));
        const abort = vi.fn();
        globals.document = { cookie: '' };
        globals.XMLHttpRequest = class {
            upload = {};
            abort = abort;
            open() {}
            setRequestHeader() {}
            send() {}
        };
        const controller = new AbortController();
        const { signal } = controller;

        const download = rejection(native.files.download('https://acme.com/a.pdf', { signal }));
        const upload = rejection(native.files.upload('https://acme.com/up', new File(['a'], 'a.txt'), { signal }));
        controller.abort();
        expect(await download).toMatchObject({ name: 'AbortError' });
        expect(await upload).toMatchObject({ name: 'AbortError' });
        expect(abort).toHaveBeenCalledOnce();
        globals.fetch = fetch;
        delete globals.XMLHttpRequest;
    });
});

describe('reading and writing files', () => {
    const inFolder = { baseDir: 14 };
    const onDisk: Reply = (command, args) => (command === 'plugin:path|resolve_directory' ? `/data/${args?.path}` : undefined);

    it.each([
        ['an ArrayBuffer', new Uint8Array([72, 105, 0, 255]).buffer],
        ['a list of numbers, as on Android', [72, 105, 0, 255]],
    ])('reads bytes from %s', async (_, answer) => {
        const invoke = inApp(android, () => answer);

        expect(await native.files.read('photo.jpg')).toEqual(new Uint8Array([72, 105, 0, 255]));
        expect(invoke.mock.calls).toEqual([['plugin:fs|read_file', { path: 'lairport-files/photo.jpg', options: inFolder }]]);
    });

    it('reads text as UTF-8', async () => {
        const invoke = inApp(android, () => [...new TextEncoder().encode('Café ☕')]);

        expect(await native.files.readText('notes.txt')).toBe('Café ☕');
        expect(invoke.mock.calls).toEqual([['plugin:fs|read_text_file', { path: 'lairport-files/notes.txt', options: inFolder }]]);
    });

    it('writes raw bytes, with the path and options in headers', async () => {
        const invoke = inApp(android, onDisk);
        const bytes = new Uint8Array([0, 128, 255]);

        expect(await native.files.write('Café 1.bin', bytes)).toBe('/data/lairport-files/Café 1.bin');
        expect(invoke.mock.calls).toEqual([
            ['plugin:fs|write_file', bytes, { headers: { path: 'lairport-files%2FCaf%C3%A9%201.bin', options: '{"baseDir":14}' } }],
            ['plugin:path|resolve_directory', { directory: 14, path: 'lairport-files/Café 1.bin' }],
        ]);
        expect(invoke.mock.calls[0][1]).toBe(bytes);
    });

    it('writes text as raw UTF-8', async () => {
        const invoke = inApp(android, onDisk);

        expect(await native.files.writeText('drafts/42.txt', 'Café')).toBe('/data/lairport-files/drafts/42.txt');
        expect(invoke.mock.calls).toEqual([
            [
                'plugin:fs|write_text_file',
                new Uint8Array([67, 97, 102, 195, 169]),
                { headers: { path: 'lairport-files%2Fdrafts%2F42.txt', options: '{"baseDir":14}' } },
            ],
            ['plugin:path|resolve_directory', { directory: 14, path: 'lairport-files/drafts/42.txt' }],
        ]);
    });

    it('resolves a path that upload and delete take unchanged', async () => {
        const app = inTransferApp(android, onDisk);

        const path = await native.files.write('notes.txt', new Uint8Array([72]));
        await native.files.upload('https://acme.com/up', path);
        await native.files.delete(path);
        expect(path).toBe('/data/lairport-files/notes.txt');
        expect(app.calls('plugin:lairport-transfer|upload')).toEqual([expect.objectContaining({ path })]);
        expect(app.calls('plugin:lairport-files|delete_file')).toEqual([{ path }]);
    });

    it('asks whether a file exists, and makes a folder with its parents', async () => {
        const invoke = inApp(android, (command) => (command === 'plugin:fs|exists' ? false : undefined));

        expect(await native.files.exists('notes.txt')).toBe(false);
        await native.files.makeFolder('drafts/2026');
        expect(invoke.mock.calls).toEqual([
            ['plugin:fs|exists', { path: 'lairport-files/notes.txt', options: inFolder }],
            ['plugin:fs|mkdir', { path: 'lairport-files/drafts/2026', options: { baseDir: 14, recursive: true } }],
        ]);
    });

    it.each(['/data/user/0/app.acme/files/Documents/a.txt', 'C:\\Users\\ada\\a.txt', 'C:/Users/ada/a.txt', '\\\\server\\share\\a.txt'])(
        'passes the full path %s as it is',
        async (path) => {
            const invoke = inApp(mac, (command) => (command === 'plugin:fs|read_file' ? [] : undefined));

            await native.files.read(path);
            expect(await native.files.write(path, new Uint8Array())).toBe(path);
            await native.files.makeFolder(path);
            expect(invoke.mock.calls).toEqual([
                ['plugin:fs|read_file', { path, options: {} }],
                ['plugin:fs|write_file', new Uint8Array(), { headers: { path: encodeURIComponent(path), options: '{}' } }],
                ['plugin:fs|mkdir', { path, options: { recursive: true } }],
            ]);
        },
    );

    it('takes a name with a colon for a name', async () => {
        const invoke = inApp(android, () => true);

        await native.files.exists('notes:2026.txt');
        expect(invoke.mock.calls[0][1]).toMatchObject({ path: 'lairport-files/notes:2026.txt' });
    });

    /** Every method, called with `path`. */
    const calls = (path: string) => ({
        read: () => native.files.read(path),
        readText: () => native.files.readText(path),
        write: () => native.files.write(path, new Uint8Array()),
        writeText: () => native.files.writeText(path, ''),
        exists: () => native.files.exists(path),
        makeFolder: () => native.files.makeFolder(path),
    });

    it.each(['file:///x', 'FILE:/x', 'content://media/1', 'https://acme.com/a.txt', 'blob:https://acme.com/1', 'data:text/plain,Hi'])(
        'refuses the URL %s without a call',
        async (url) => {
            const invoke = inApp(android);

            for (const [method, run] of Object.entries(calls(url))) {
                expect((await rejection(run())).message).toContain(`\`native.files.${method}\` takes a path, not a URL.`);
            }
            expect(invoke).not.toHaveBeenCalled();
        },
    );

    it.each([null, undefined, ''])('refuses the path %j, as from a picker the user cancelled', async (path) => {
        const invoke = inApp(mac);

        for (const [method, run] of Object.entries(calls(path as string))) {
            expect((await rejection(run())).message).toBe(
                `\`native.files.${method}\` needs a path. The file pickers resolve null when your user cancels.`,
            );
        }
        expect(invoke).not.toHaveBeenCalled();
    });

    it('throws an UnsupportedError in a browser, and in an app without the plugin', async () => {
        for (const [method, run] of Object.entries(calls('a.txt'))) {
            globals.window = {};
            const inBrowser = await rejection(run());
            expect(inBrowser).toBeInstanceOf(UnsupportedError);
            expect(inBrowser).toMatchObject({ feature: 'fs', message: expect.stringContaining(`\`native.files.${method}\` needs the app.`) });

            inApp(android, notInApp);
            const inOldApp = await rejection(run());
            expect(inOldApp).toBeInstanceOf(UnsupportedError);
            expect(inOldApp.message).toContain('set `fs = true` under [plugins]');
        }
    });
});

describe('the file pickers', () => {
    const filters = [{ name: 'Images', extensions: ['png', 'jpg'] }];

    it('resolves the path of the file the user picked, or null', async () => {
        const invoke = inApp(mac, () => '/Users/ada/a.png');
        expect(await native.dialog.pickFile({ filters })).toBe('/Users/ada/a.png');
        expect(invoke.mock.calls).toEqual([['plugin:dialog|open', { options: { multiple: false, filters } }]]);

        inApp(mac, () => null);
        expect(await native.dialog.pickFile()).toBeNull();
    });

    it('resolves the paths of several files, or an empty list', async () => {
        const invoke = inApp(mac, () => ['/Users/ada/a.png', '/Users/ada/b.png']);
        expect(await native.dialog.pickFiles({ filters })).toEqual(['/Users/ada/a.png', '/Users/ada/b.png']);
        expect(invoke.mock.calls).toEqual([['plugin:dialog|open', { options: { multiple: true, filters } }]]);

        inApp(mac, () => null);
        expect(await native.dialog.pickFiles()).toEqual([]);
    });

    it('resolves where to save a file, or null', async () => {
        const invoke = inApp(mac, () => '/Users/ada/report.csv');
        expect(await native.dialog.saveFile({ name: 'report.csv' })).toBe('/Users/ada/report.csv');
        expect(invoke.mock.calls).toEqual([['plugin:dialog|save', { options: { defaultPath: 'report.csv', filters: [] } }]]);

        inApp(mac, () => null);
        expect(await native.dialog.saveFile()).toBeNull();
    });

    it.each([
        ['pickFile', '<input type="file">'],
        ['pickFiles', '<input type="file">'],
        ['saveFile', '`native.share`'],
    ] as const)('says what to use instead of %s on a phone and in a browser', async (method, instead) => {
        const invoke = inApp(android);
        const onPhone = await rejection(native.dialog[method]());
        expect(onPhone).toBeInstanceOf(UnsupportedError);
        expect(onPhone).toMatchObject({ feature: `dialog.${method}`, plugin: 'dialog', message: expect.stringContaining(instead) });
        expect(invoke).not.toHaveBeenCalled();

        globals.window = {};
        expect(await rejection(native.dialog[method]())).toBeInstanceOf(UnsupportedError);
    });
});
