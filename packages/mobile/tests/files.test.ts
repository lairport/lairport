import { afterEach, describe, expect, it } from 'vitest';

import { native, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

afterEach(() => {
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

    it('downloads into the documents folder, reporting progress as the plugin sends it', async () => {
        let channel: (raw: unknown) => void = () => {};
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv', (command, args) => {
            if (command === 'plugin:lairport-files|destination') {
                return `/data/user/0/app.acme/files/Documents/${args?.name}`;
            }
            if (command === 'plugin:upload|download') {
                channel({ index: 1, message: { progress: 6, progressTotal: 10, total: 10, transferSpeed: 0 } });
                channel({ index: 0, message: { progress: 4, progressTotal: 4, total: 10, transferSpeed: 0 } });
            }
        });
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = {
            invoke,
            transformCallback: (callback: (raw: unknown) => void) => {
                channel = callback;
                return 9;
            },
        };
        globals.location = new URL('https://acme.com/reports');
        const progress: unknown[] = [];

        const file = await native.files.download('/reports/march%202026.pdf?signature=abc', { onProgress: (p) => progress.push(p) });

        expect(invoke.mock.calls.map(([command]) => command)).toEqual(['plugin:lairport-files|destination', 'plugin:upload|download']);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-files|destination', { name: 'march 2026.pdf' });
        expect(invoke).toHaveBeenCalledWith('plugin:upload|download', {
            url: 'https://acme.com/reports/march%202026.pdf?signature=abc',
            filePath: '/data/user/0/app.acme/files/Documents/march 2026.pdf',
            headers: {},
            onProgress: '__CHANNEL__:9',
        });
        // The late, smaller message doesn't move progress backwards.
        expect(progress).toEqual([{ loaded: 10, total: 10 }]);
        expect(file).toEqual({ path: '/data/user/0/app.acme/files/Documents/march 2026.pdf', name: 'march 2026.pdf', size: 10 });
        delete globals.location;
    });

    it('keeps a download inside its folder, whatever the URL or name says', async () => {
        const invoke = inApp(undefined, (command, args) => (command === 'plugin:lairport-files|destination' ? `/docs/${args?.name}` : undefined));
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };

        await native.files.download('https://acme.com/files/..%2F..%2Fsecrets');
        await native.files.download('https://acme.com/', { name: '..' });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-files|destination', { name: '..-..-secrets' });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-files|destination', { name: 'download' });
    });

    it.each([
        [mac, '/Users/ada/Downloads/report (1).pdf'],
        ['Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36', 'C:\\Users\\ada\\Downloads\\report (1).pdf'],
    ])('gives the free name the desktop app chose, in %s', async (userAgent, path) => {
        const invoke = inApp(userAgent, (command) => (command === 'plugin:lairport-files|destination' ? path : undefined));
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };

        expect(await native.files.download('https://acme.com/report.pdf')).toMatchObject({ path, name: 'report (1).pdf' });
        expect(invoke).toHaveBeenCalledWith('plugin:upload|download', expect.objectContaining({ filePath: path }));
    });

    it.each([
        ['a phone', android, 6, 'Command plugin:lairport-files|destination not allowed by ACL'],
        ['a phone, in a debug build', android, 6, 'lairport-files.destination not allowed. Command not found'],
        ['the desktop', mac, 7, 'plugin lairport-files not found'],
    ])('finds the folder itself in an app from before 0.14 on %s', async (_, userAgent, directory, refusal) => {
        const invoke = inApp(userAgent, (command, args) => {
            if (command === 'plugin:lairport-files|destination') {
                throw refusal;
            }

            return command === 'plugin:path|resolve_directory' ? `/docs/${args?.path}` : undefined;
        });
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };

        expect(await native.files.download('https://acme.com/a.txt')).toMatchObject({ path: '/docs/a.txt', name: 'a.txt' });
        expect(invoke).toHaveBeenCalledWith('plugin:path|resolve_directory', { directory, path: 'a.txt' });
        expect(invoke).toHaveBeenCalledWith('plugin:upload|download', expect.objectContaining({ filePath: '/docs/a.txt' }));
    });

    it('passes on why the app refused the place, without another call', async () => {
        const refusal = "report.pdf already exists in Downloads, and this app didn't save it. Choose another name.";
        const invoke = inApp(mac, () => {
            throw refusal;
        });

        await expect(native.files.download('https://acme.com/report.pdf')).rejects.toThrow(refusal);
        expect(invoke.mock.calls).toEqual([['plugin:lairport-files|destination', { name: 'report.pdf' }]]);
    });

    it('passes on why the app refused the download', async () => {
        const refusal = "/etc/a.txt is outside the app's own folders, so the app can't reach it.";
        const invoke = inApp(mac);
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };
        invoke.mockResolvedValueOnce('/etc/a.txt').mockRejectedValueOnce(refusal);

        await expect(native.files.download('https://acme.com/a.txt')).rejects.toThrow(refusal);
        expect(invoke).toHaveBeenCalledTimes(2);
    });

    it('turns a refused transfer into a TransferError with the status and answer', async () => {
        const invoke = inApp();
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };
        invoke.mockResolvedValueOnce('/docs/a.txt').mockRejectedValueOnce('request failed with status code 403: {"message":"Invalid signature."}');

        const error = await native.files.download('https://acme.com/a.txt').catch((error) => error);
        expect(error).toMatchObject({ name: 'TransferError', status: 403, body: '{"message":"Invalid signature."}' });

        invoke.mockRejectedValueOnce('plugin upload not found');
        await expect(native.files.upload('https://acme.com/up', '/docs/a.txt')).rejects.toThrow('`transfer = true` under [plugins]');
    });

    it('moves, copies, and lists the app’s own files, refusing to replace one unless asked', async () => {
        const invoke = inApp(undefined, (command, args) => (command === 'plugin:lairport-files|list' ? [] : `/docs/${args?.to}`));

        expect(await native.files.move('a.pdf', 'b.pdf')).toBe('/docs/b.pdf');
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|move_file', { from: 'a.pdf', to: 'b.pdf', overwrite: false });
        await native.files.copy('/docs/b.pdf', 'c.pdf', { overwrite: true });
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|copy_file', { from: '/docs/b.pdf', to: 'c.pdf', overwrite: true });
        await native.files.list();
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-files|list', {});

        // An app synced before these commands is too old, and has no plugin to turn on.
        invoke.mockRejectedValueOnce('plugin lairport-files not found');
        await expect(native.files.list('/docs')).rejects.toThrow('This app is too old for `native.files.list`.');

        delete (globals.window as Record<string, unknown>).__TAURI_INTERNALS__;
        expect(await native.files.list()).toEqual([]);
        await expect(native.files.move('a.pdf', 'b.pdf')).rejects.toThrow('Only the app has files of its own');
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
        expect(progress).toEqual([{ loaded: 5, total: 12 }]);
        await expect(native.files.upload('/albums/4/photos', '/docs/a.jpg')).rejects.toThrow('In a browser, pass a File instead.');
        delete globals.XMLHttpRequest;
        delete globals.location;
        delete globals.document;
    });
});

describe('reading and writing files', () => {
    const inFolder = { baseDir: 14 };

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
        const invoke = inApp(android);
        const bytes = new Uint8Array([0, 128, 255]);

        await native.files.write('Café 1.bin', bytes);
        expect(invoke.mock.calls).toEqual([
            ['plugin:fs|write_file', bytes, { headers: { path: 'lairport-files%2FCaf%C3%A9%201.bin', options: '{"baseDir":14}' } }],
        ]);
        expect(invoke.mock.calls[0][1]).toBe(bytes);
    });

    it('writes text as raw UTF-8', async () => {
        const invoke = inApp(android);

        await native.files.writeText('drafts/42.txt', 'Café');
        expect(invoke.mock.calls).toEqual([
            [
                'plugin:fs|write_text_file',
                new Uint8Array([67, 97, 102, 195, 169]),
                { headers: { path: 'lairport-files%2Fdrafts%2F42.txt', options: '{"baseDir":14}' } },
            ],
        ]);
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
            await native.files.write(path, new Uint8Array());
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
