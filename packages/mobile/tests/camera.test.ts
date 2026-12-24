/// <reference types="vite/client" />
import { afterEach, describe, expect, expectTypeOf, it, vi } from 'vitest';

import browserPlugin from '../../../plugins/browser/guest-js/index.ts?raw';
import cameraPlugin from '../../../plugins/camera/guest-js/index.ts?raw';
import sharePlugin from '../../../plugins/share/guest-js/index.ts?raw';
import { BrowserError, CameraError, type MediaFile, native, NativeError, UnsupportedError } from '../src/index';
import core from '../src/index.ts?raw';
import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 14; Pixel 8)';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** The commands the page sent, without the name of the plugin. */
const sent = (invoke: ReturnType<typeof inApp>) => invoke.mock.calls.map(([command]) => command.split('|')[1]);

/** The app on a phone, built with `lairport`, or before 0.14 without one. */
function appOf(lairport: string | undefined, reply: (command: string, args?: Record<string, unknown>) => unknown) {
    const invoke = inApp(android, reply);
    (globals.window as Record<string, unknown>).__LAIRPORT__ = lairport
        ? { platform: 'android', lairport, plugins: ['camera', 'browser'] }
        : { platform: 'android' };

    return invoke;
}

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.document;
    vi.restoreAllMocks();
});

describe('the camera and the photo library', () => {
    /** The plugin's replies: the files each command saved, and the bytes of each by id. */
    function withCamera(saved: Record<string, object[]>) {
        const bytes: Record<string, number[]> = { '1': [1, 2, 3], '2': [4, 5] };

        return inApp(android, (command, args) =>
            command === 'plugin:lairport-camera|read' ? new Uint8Array(bytes[args?.id as string]).buffer : saved[command],
        );
    }

    /** A browser page whose file chooser picks `files`, or cancels when there are none. */
    function inBrowser(files: File[]) {
        const inputs: Array<Record<string, unknown>> = [];
        globals.document = {
            body: { append: () => {} },
            createElement: () => {
                const listeners: Record<string, () => void> = {};
                const attributes: Record<string, string> = {};
                const input = {
                    attributes,
                    files,
                    setAttribute: (name: string, value: string) => (attributes[name] = value),
                    addEventListener: (event: string, listener: () => void) => (listeners[event] = listener),
                    remove: () => {},
                    click: () => (files.length ? listeners.change() : listeners.cancel()),
                };
                inputs.push(input);

                return input;
            },
        };

        return inputs;
    }

    afterEach(() => delete globals.document);

    it('hands the page the photo the camera took as a File to upload', async () => {
        const invoke = withCamera({ 'plugin:lairport-camera|take_photo': [{ id: '1', name: 'photo-1.jpg', type: 'image/jpeg' }] });

        const photo = await native.camera.takePhoto({ maxSize: 1600, camera: 'front' });

        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|take_photo', {
            options: { maxSize: 1600, camera: 'front', failures: true },
        });
        expect(photo).toBeInstanceOf(File);
        expect([photo?.name, photo?.type, photo?.size]).toEqual(['photo-1.jpg', 'image/jpeg', 3]);
        expect([...new Uint8Array(await photo!.arrayBuffer())]).toEqual([1, 2, 3]);
    });

    it('resolves null when the user cancels', async () => {
        const invoke = withCamera({ 'plugin:lairport-camera|record_video': [] });

        expect(await native.camera.recordVideo({ maxDuration: 30 })).toBeNull();
        expect(invoke).not.toHaveBeenCalledWith('plugin:lairport-camera|read', expect.anything());
    });

    it('keeps the order the user picked from the library in', async () => {
        const invoke = withCamera({
            'plugin:lairport-camera|pick': [
                { id: '2', name: 'Beach.mov', type: 'video/quicktime' },
                { id: '1', name: 'IMG_0001.jpg', type: 'image/jpeg' },
            ],
        });

        const files = await native.gallery.pick({ type: 'any', limit: 2 });

        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', {
            options: { type: 'any', limit: 2, multiple: true, failures: true },
        });
        expect(files.map((file) => [file.name, file.size])).toEqual([
            ['Beach.mov', 2],
            ['IMG_0001.jpg', 3],
        ]);
    });

    it('picks a single item with pickOne', async () => {
        const invoke = withCamera({ 'plugin:lairport-camera|pick': [] });

        expect(await native.gallery.pickOne()).toBeNull();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { multiple: false, failures: true } });
    });

    it('says how to enable the plugin when the app does not have it', async () => {
        inApp(android, notInApp);

        await expect(native.camera.takePhoto()).rejects.toThrow('`camera = true` under [plugins] in lairport.toml');
    });

    it("opens the browser's file chooser outside the phone app, with the camera when taking a photo", async () => {
        const photo = new File(['x'], 'selfie.jpg', { type: 'image/jpeg' });
        const inputs = inBrowser([photo]);

        expect(await native.camera.takePhoto({ camera: 'front' })).toBe(photo);
        expect(inputs[0]).toMatchObject({ type: 'file', accept: 'image/*', multiple: false });
        expect(inputs[0].attributes).toEqual({ capture: 'user' });
    });

    it('picks from the browser without the camera, up to the limit', async () => {
        const files = ['a', 'b', 'c'].map((name) => new File([name], `${name}.png`, { type: 'image/png' }));
        const inputs = inBrowser(files);

        expect(await native.gallery.pick({ limit: 2 })).toEqual(files.slice(0, 2));
        expect(inputs[0]).toMatchObject({ accept: 'image/*', multiple: true });
        expect(inputs[0].attributes).toEqual({});

        inBrowser([]);
        expect(await native.gallery.pickOne({ type: 'video' })).toBeNull();
    });

    it('uses the file chooser in the desktop app, which has no camera plugin', async () => {
        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'macos' };
        const photo = new File(['x'], 'desk.jpg', { type: 'image/jpeg' });
        inBrowser([photo]);

        expect(await native.gallery.pickOne()).toBe(photo);
        expect(invoke).not.toHaveBeenCalled();
    });

    it('refuses a maxSize or limit below 1 before opening anything', async () => {
        const invoke = withCamera({});

        await expect(native.camera.takePhoto({ maxSize: 0 })).rejects.toThrow('The maxSize option must be at least 1, but it was 0.');
        await expect(native.gallery.pick({ limit: -2 })).rejects.toThrow('The limit option must be at least 1');
        expect(invoke).not.toHaveBeenCalled();
    });

    it('gives the same code for a wrong option as the app does', async () => {
        withCamera({});
        const error = await rejection(native.camera.recordVideo({ maxDuration: 0 }));
        expect(error).toBeInstanceOf(CameraError);
        expect(error).toMatchObject({ code: 'invalidOption' });
    });

    it('saves a File, a Blob, or a downloaded path to the photo library', async () => {
        const answers = [
            { id: 'content://media/external/images/media/7', name: 'receipt.jpg' },
            null,
            { id: 'ABC/L0/001', name: 'tour.mp4' },
        ];
        const invoke = inApp(android, () => answers.shift());

        const photo = new File([new Uint8Array([255, 216, 255])], 'receipt.jpg', { type: 'image/jpeg' });
        expect(await native.gallery.save(photo)).toEqual({ id: 'content://media/external/images/media/7', name: 'receipt.jpg' });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|save', { file: { name: 'receipt.jpg', type: 'image/jpeg', data: '/9j/' } });

        // How an app from before 0.14 says the photo library was refused. A Blob has no name, so the plugin names it.
        expect(await native.gallery.save(new Blob(['x'], { type: 'image/png' }))).toBeNull();
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-camera|save', { file: { name: '', type: 'image/png', data: 'eA==' } });

        expect(await native.gallery.save('/data/user/0/app/files/tour.mp4')).toEqual({ id: 'ABC/L0/001', name: 'tour.mp4' });
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-camera|save', { file: { path: '/data/user/0/app/files/tour.mp4' } });
    });

    it('downloads the file instead in a browser', async () => {
        const links: Array<Record<string, unknown>> = [];
        globals.document = { createElement: () => (links.push({ click: vi.fn() }), links.at(-1)) };

        expect(await native.gallery.save(new Blob(['x'], { type: 'video/quicktime' }))).toEqual({ id: null, name: 'video.mov' });
        expect(links[0]).toMatchObject({ download: 'video.mov' });
        expect(links[0].click).toHaveBeenCalled();
    });

    it('does nothing during server-side rendering', async () => {
        expect(await native.camera.takePhoto()).toBeNull();
        expect(await native.gallery.pick()).toEqual([]);
    });
});

describe("a photo or video by its path, with as: 'path'", () => {
    const video: MediaFile = { path: '/cache/lairport-files/camera/1-a.mp4', name: 'tour.mp4', type: 'video/mp4', size: 90_000_000 };
    const keeps = (command: string) => (command.endsWith('|keep') ? video : [{ id: '1', name: 'tour.mp4', type: 'video/mp4' }]);

    it('leaves the file on the phone, and never reads it into the page', async () => {
        const invoke = appOf('0.14.0', keeps);

        expect(await native.camera.recordVideo({ maxDuration: 60, as: 'path' })).toEqual(video);
        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport-camera|record_video', { options: { maxDuration: 60, failures: true } }],
            ['plugin:lairport-camera|keep', { id: '1' }],
        ]);

        expect(await native.camera.takePhoto({ as: 'path' })).toEqual(video);
        expect(await native.gallery.pickOne({ type: 'video', as: 'path' })).toEqual(video);
        expect(await native.gallery.pick({ type: 'video', as: 'path' })).toEqual([video]);
        expect(sent(invoke)).not.toContain('read');
    });

    it('saves it to the photo library under its own name', async () => {
        const invoke = appOf('0.14.0', () => ({ id: 'ABC/L0/001', name: 'tour.mp4' }));

        expect(await native.gallery.save(video)).toEqual({ id: 'ABC/L0/001', name: 'tour.mp4' });
        expect(invoke.mock.calls).toEqual([['plugin:lairport-camera|save', { file: { path: video.path, name: 'tour.mp4' } }]]);
    });

    it('keeps its name off the phone, where there is nothing to save', async () => {
        const createElement = vi.fn();
        globals.document = { createElement };

        expect(await native.gallery.save(video)).toEqual({ id: null, name: 'tour.mp4' });
        expect(createElement).not.toHaveBeenCalled();
    });

    it('needs the app, and says so before the file chooser opens', async () => {
        const createElement = vi.fn();
        globals.document = { createElement };
        const calls = () => [
            native.camera.takePhoto({ as: 'path' }),
            native.camera.recordVideo({ as: 'path' }),
            native.gallery.pickOne({ as: 'path' }),
            native.gallery.pick({ as: 'path' }),
        ];

        for (const error of await Promise.all(calls().map(rejection))) {
            expect(error).toBeInstanceOf(UnsupportedError);
        }

        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        for (const error of await Promise.all(calls().map(rejection))) {
            expect(error).toBeInstanceOf(UnsupportedError);
        }
        expect(createElement).not.toHaveBeenCalled();
        expect(invoke).not.toHaveBeenCalled();
    });

    it('refuses in an app from before 0.14 before the user records a video it could not keep', async () => {
        const invoke = appOf(undefined, keeps);

        const error = await rejection(native.camera.recordVideo({ as: 'path' }));
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error.message).toContain('too old');
        expect(invoke).not.toHaveBeenCalled();
    });

    it('types a File unless you ask for the path', () => {
        // Never called: only the types matter.
        const types = () => {
            expectTypeOf(native.camera.takePhoto()).resolves.toEqualTypeOf<File | null>();
            expectTypeOf(native.camera.takePhoto({ maxSize: 100, as: 'file' })).resolves.toEqualTypeOf<File | null>();
            expectTypeOf(native.camera.takePhoto({ as: 'path' })).resolves.toEqualTypeOf<MediaFile | null>();
            expectTypeOf(native.gallery.pick({ limit: 2 })).resolves.toEqualTypeOf<File[]>();
            expectTypeOf(native.gallery.pick({ as: 'path' })).resolves.toEqualTypeOf<MediaFile[]>();
        };
        expect(types).toBeTypeOf('function');
    });
});

it('reads picked files one at a time', async () => {
    let reading = 0;
    let most = 0;
    const invoke = appOf('0.14.0', async (command, args) => {
        if (!command.endsWith('|read')) {
            return ['1', '2', '3'].map((id) => ({ id, name: `${id}.jpg`, type: 'image/jpeg' }));
        }

        most = Math.max(most, ++reading);
        await new Promise((resolve) => setTimeout(resolve));
        reading--;

        return new Uint8Array(Number(args?.id)).buffer;
    });

    expect((await native.gallery.pick()).map((file) => file.size)).toEqual([1, 2, 3]);
    expect(sent(invoke)).toEqual(['pick', 'read', 'read', 'read']);
    expect(most).toBe(1);
});

it('gives the photos that were saved, and tells onFailed of the others', async () => {
    const invoke = appOf('0.14.0', (command) =>
        command.endsWith('|read')
            ? new Uint8Array(3).buffer
            : [
                  { id: '1', name: 'good.jpg', type: 'image/jpeg' },
                  { name: 'broken.jpg', error: '"broken.jpg" could not be saved: it is not a photo.' },
              ],
    );
    const onFailed = vi.fn();

    expect((await native.gallery.pick({ onFailed })).map((file) => file.name)).toEqual(['good.jpg']);
    expect(onFailed.mock.calls).toEqual([[[{ name: 'broken.jpg', message: '"broken.jpg" could not be saved: it is not a photo.' }]]]);
    expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { multiple: true, failures: true } });

    // Without onFailed, the others still come.
    expect(await native.gallery.pick()).toHaveLength(1);
});

describe('a picked file that the page cannot read', () => {
    const refusal = { message: 'The file could not be read: No such file.', code: 'unreadable' };
    const picked = ['1', '2', '3'].map((id) => ({ id, name: `${id}.jpg`, type: 'image/jpeg' }));

    /** An app that picks three files, and one it could not save, and refuses to read or keep those in `broken`. */
    const picking = (broken: string[], list: object[] = [...picked, { name: '4.jpg', error: '"4.jpg" could not be saved.' }]) =>
        appOf('0.14.0', (command, args) => {
            if (command.endsWith('|pick')) {
                return list;
            }
            if (broken.includes(args?.id as string)) {
                throw refusal;
            }

            return command.endsWith('|keep') ? { name: `${args?.id}.jpg` } : new Uint8Array(3).buffer;
        });

    it.each(['file', 'path'] as const)('gives the others, and tells onFailed once, as a %s', async (as) => {
        const invoke = picking(['2']);
        const onFailed = vi.fn();
        const files: { name: string }[] = await (as === 'path'
            ? native.gallery.pick({ as, onFailed })
            : native.gallery.pick({ as, onFailed }));

        expect(files.map((file) => file.name)).toEqual(['1.jpg', '3.jpg']);
        expect(onFailed.mock.calls).toEqual([
            [
                [
                    { name: '4.jpg', message: '"4.jpg" could not be saved.' },
                    { name: '2.jpg', message: `"2.jpg" could not be opened. ${refusal.message}` },
                ],
            ],
        ]);
        expect(sent(invoke)).toHaveLength(4);
    });

    it('throws when none can be read, without onFailed', async () => {
        picking(['1', '2', '3']);
        const onFailed = vi.fn();

        const error = await rejection(native.gallery.pick({ onFailed }));
        expect(error).toBeInstanceOf(CameraError);
        expect(error).toMatchObject(refusal);
        expect(onFailed).not.toHaveBeenCalled();

        picking(['1'], picked.slice(0, 1));
        expect(await rejection(native.gallery.pickOne())).toMatchObject(refusal);
    });
});

it('passes keepLocation on', async () => {
    const invoke = appOf('0.14.0', () => []);

    await native.camera.takePhoto({ keepLocation: true });
    expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|take_photo', { options: { keepLocation: true, failures: true } });
});

describe('a camera or photo library that refuses', () => {
    it('throws a CameraError with the reason, and gives null only when the user cancels', async () => {
        const refusal = { message: 'The user does not allow the camera.', code: 'permissionDenied' };
        appOf('0.14.0', () => {
            throw refusal;
        });

        for (const call of [native.camera.takePhoto(), native.gallery.pick(), native.gallery.save('/data/a.jpg')]) {
            const error = await rejection(call);
            expect(error).toBeInstanceOf(CameraError);
            expect(error).toBeInstanceOf(NativeError);
            expect(error).toMatchObject({ name: 'CameraError', plugin: 'camera', cause: refusal, ...refusal });
        }

        appOf('0.14.0', () => []);
        expect(await native.camera.takePhoto()).toBeNull();
    });

    it('keeps the text of an older app, which has no codes', async () => {
        appOf(undefined, () => {
            throw 'The camera is already open.';
        });

        const error = await rejection(native.camera.takePhoto());
        expect(error).not.toBeInstanceOf(CameraError);
        expect(error).toMatchObject({ name: 'NativeError', code: 'failed', message: 'The camera is already open.' });
    });
});

describe('the camera permission', () => {
    it('checks and asks in the app', async () => {
        const invoke = appOf('0.14.0', (command) => ({ camera: command.endsWith('|check_permissions') ? 'prompt' : 'denied' }));

        expect(await native.camera.checkPermissions()).toEqual({ camera: 'prompt' });
        expect(await native.camera.requestPermissions()).toEqual({ camera: 'denied' });
        expect(sent(invoke)).toEqual(['check_permissions', 'request_permissions']);
    });

    it('is prompt in a browser and the desktop app, which ask by themselves', async () => {
        expect(await native.camera.checkPermissions()).toEqual({ camera: 'prompt' });

        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        expect(await native.camera.requestPermissions()).toEqual({ camera: 'prompt' });
        expect(invoke).not.toHaveBeenCalled();
    });
});

describe('native.camera.restored', () => {
    it('gives the photo the camera took while the app was closed, once', async () => {
        const waiting = [[{ id: '1', name: 'photo.jpg', type: 'image/jpeg' }], []];
        const invoke = appOf('0.14.0', (command) => (command.endsWith('|read') ? new Uint8Array(3).buffer : waiting.shift()));

        const photo = await native.camera.restored();
        expect([photo?.name, photo?.size]).toEqual(['photo.jpg', 3]);
        expect(await native.camera.restored()).toBeNull();
        expect(invoke.mock.calls[0]).toEqual(['plugin:lairport-camera|restored', undefined]);
    });

    it('gives the path of a video', async () => {
        const kept = { path: '/cache/lairport-files/camera/1-a.mp4', name: 'a.mp4', type: 'video/mp4', size: 9 };
        const invoke = appOf('0.14.0', (command) => (command.endsWith('|keep') ? kept : [{ id: '1', name: 'a.mp4', type: 'video/mp4' }]));

        expect(await native.camera.restored({ as: 'path' })).toEqual(kept);
        expect(sent(invoke)).toEqual(['restored', 'keep']);
    });

    it('is null in a browser and in an app without the command, as every page load may call it', async () => {
        expect(await native.camera.restored({ as: 'path' })).toBeNull();

        appOf(undefined, notInApp);
        expect(await native.camera.restored()).toBeNull();
        expect(await native.camera.restored({ as: 'path' })).toBeNull();
    });
});

describe('the in-app browser', () => {
    it('opens a page in the colors the app gives', async () => {
        const invoke = appOf('0.14.0', () => undefined);
        const options = { toolbarColor: '#0f172a', colorScheme: 'dark' } as const;

        await native.browser.open('https://acme.com/terms', options);
        expect(invoke.mock.calls).toEqual([['plugin:lairport-browser|open', { url: 'https://acme.com/terms', options }]]);
    });

    it('answers whether close() closed the page', async () => {
        const answers = [true, false];
        const invoke = appOf('0.14.0', () => answers.shift());

        expect([await native.browser.close(), await native.browser.close()]).toEqual([true, false]);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-browser|close', undefined);
    });

    it('closes nothing in an older app, a browser, and the desktop app', async () => {
        appOf(undefined, notInApp);
        expect(await native.browser.close()).toBe(false);

        const desktop = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        expect(await native.browser.close()).toBe(false);
        expect(desktop).not.toHaveBeenCalled();

        delete globals.window;
        expect(await native.browser.close()).toBe(false);
    });
});

describe('the in-app browser that refuses', () => {
    it('throws a BrowserError with the reason', async () => {
        const refusal = { message: 'A page is already open.', code: 'busy' };
        appOf('0.14.0', () => {
            throw refusal;
        });

        const error = await rejection(native.browser.open('https://acme.com/terms'));
        expect(error).toBeInstanceOf(BrowserError);
        expect(error).toBeInstanceOf(NativeError);
        expect(error).toMatchObject({ name: 'BrowserError', plugin: 'browser', cause: refusal, ...refusal });
    });

    it('keeps the text of an older app, and gives a wrong address the code the app does', async () => {
        appOf(undefined, () => {
            throw 'A page is already open.';
        });

        const error = await rejection(native.browser.open('https://acme.com/terms'));
        expect(error).not.toBeInstanceOf(BrowserError);
        expect(error).toMatchObject({ code: 'failed', message: 'A page is already open.' });
        expect(await rejection(native.browser.open('mailto:help@acme.com'))).toMatchObject({ name: 'BrowserError', code: 'notAllowed' });
    });
});

it.each([
    ['CameraErrorCode', cameraPlugin],
    ['BrowserErrorCode', browserPlugin],
    ['ShareErrorCode', sharePlugin],
])('lists in %s every code of the plugin', (type, plugin) => {
    const codes = (source: string) => {
        const listed = source.match(new RegExp(`export type ${type} =([^;]+);`))?.[1] ?? '';

        return [...listed.matchAll(/'(\w+)'/g)].map(([, code]) => code).sort();
    };

    expect(codes(core)).toEqual(codes(plugin));
    expect(codes(core)).toContain('busy');
});
