/// <reference types="vite/client" />
import { beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ invoke: vi.fn(), addPluginListener: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => core);

import * as browser from '../browser/guest-js';
import * as camera from '../camera/guest-js';
import cameraReadme from '../camera/README.md?raw';
import * as device from '../device/guest-js';
import * as keyboard from '../keyboard/guest-js';
import * as media from '../media/guest-js';
import * as microphone from '../microphone/guest-js';
import * as review from '../review/guest-js';
import * as share from '../share/guest-js';

beforeEach(() => {
    core.invoke.mockReset();
    core.addPluginListener.mockReset();
});

describe('the plugin packages send the commands the native code takes', () => {
    it('opens a page in the browser', async () => {
        await browser.open('https://acme.com/terms');
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-browser|open', { url: 'https://acme.com/terms' });
    });

    it('opens a page in the browser in your colors, and closes it', async () => {
        core.invoke.mockResolvedValue(true);
        const options = { toolbarColor: '#0f172a', colorScheme: 'dark' } as const;

        await browser.open('https://acme.com/terms', options);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-browser|open', { url: 'https://acme.com/terms', options });
        expect(await browser.close()).toBe(true);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-browser|close', undefined);
    });

    it('reads each photo the camera saved as a File, once', async () => {
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:lairport-camera|pick'
                ? [
                      { id: '1', name: 'a.jpg', type: 'image/jpeg' },
                      { id: '2', name: 'b.png', type: 'image/png' },
                  ]
                : [104, 105],
        );

        const files = await camera.pick({ limit: 2 });

        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { limit: 2, multiple: true, failures: true } });
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|read', { id: '2' });
        expect(files.map((file) => [file.name, file.type, file.size])).toEqual([
            ['a.jpg', 'image/jpeg', 2],
            ['b.png', 'image/png', 2],
        ]);
    });

    it('gives the photos that were saved, and names the ones that failed', async () => {
        const error = '"b.jpg" could not be saved: the photo could not be decoded.';
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:lairport-camera|pick' ? [{ id: '1', name: 'a.jpg', type: 'image/jpeg' }, { name: 'b.jpg', error }] : [104, 105],
        );
        const onFailed = vi.fn();

        const files = await camera.pick({ keepLocation: true, onFailed });

        expect(files.map((file) => file.name)).toEqual(['a.jpg']);
        expect(onFailed).toHaveBeenCalledExactlyOnceWith([{ name: 'b.jpg', message: error }]);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { keepLocation: true, multiple: true, failures: true } });
        expect(await camera.pick()).toHaveLength(1);
    });

    it('reads photos one at a time, so only one is copied into memory at once', async () => {
        let reading = 0;
        let most = 0;
        const read: string[] = [];
        core.invoke.mockImplementation(async (command: string, args: { id: string }) => {
            if (command === 'plugin:lairport-camera|pick') {
                return ['1', '2', '3'].map((id) => ({ id, name: `${id}.jpg`, type: 'image/jpeg' }));
            }
            most = Math.max(most, ++reading);
            await new Promise((resolve) => setTimeout(resolve));
            reading--;
            read.push(args.id);
            return [104, 105];
        });

        expect((await camera.pick()).map((file) => file.name)).toEqual(['1.jpg', '2.jpg', '3.jpg']);
        expect(read).toEqual(['1', '2', '3']);
        expect(most).toBe(1);
    });

    describe('when a picked file cannot be read', () => {
        const refusal = { message: 'The file could not be read: No such file.', code: 'unreadable' };
        const picking = (broken: string[]) =>
            core.invoke.mockImplementation(async (command: string, args: { id: string }) => {
                if (command === 'plugin:lairport-camera|pick') {
                    const saved = ['1', '2', '3'].map((id) => ({ id, name: `${id}.jpg`, type: 'image/jpeg' }));

                    return [...saved, { name: '4.jpg', error: '"4.jpg" could not be saved.' }];
                }
                if (broken.includes(args.id)) {
                    throw refusal;
                }

                return command === 'plugin:lairport-camera|keep' ? { name: `${args.id}.jpg` } : [104, 105];
            });

        it.each(['file', 'path'] as const)('gives the others, and tells onFailed once, as a %s', async (as) => {
            picking(['2']);
            const onFailed = vi.fn();
            const files: { name: string }[] = await (as === 'path' ? camera.pick({ as, onFailed }) : camera.pick({ as, onFailed }));

            expect(files.map((file) => file.name)).toEqual(['1.jpg', '3.jpg']);
            expect(onFailed).toHaveBeenCalledExactlyOnceWith([
                { name: '4.jpg', message: '"4.jpg" could not be saved.' },
                { name: '2.jpg', message: `"2.jpg" could not be opened. ${refusal.message}` },
            ]);
        });

        it('throws when none can be read, without onFailed', async () => {
            picking(['1', '2', '3']);
            const onFailed = vi.fn();
            const error = await camera.pick({ onFailed }).catch((error: unknown) => error);

            expect(error).toBeInstanceOf(camera.CameraError);
            expect(error).toMatchObject(refusal);
            expect(onFailed).not.toHaveBeenCalled();
        });
    });

    it('keeps a photo or video on the phone and gives its path, without reading it', async () => {
        const kept = { path: '/data/cache/lairport-files/camera/1-a.mp4', name: 'a.mp4', type: 'video/mp4', size: 9 };
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:lairport-camera|keep' ? kept : [{ id: '1', name: 'a.mp4', type: 'video/mp4' }],
        );

        const video: camera.MediaFile | null = await camera.recordVideo({ maxDuration: 60, as: 'path' });
        expect(video).toEqual(kept);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|record_video', { options: { maxDuration: 60, failures: true } });
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|keep', { id: '1' });

        expect(await camera.takePhoto({ as: 'path' })).toEqual(kept);
        expect(await camera.pickOne({ as: 'path' })).toEqual(kept);
        expect(await camera.pick({ as: 'path' })).toEqual([kept]);
        const restored: camera.MediaFile | null = await camera.restored({ as: 'path' });
        expect(restored).toEqual(kept);
        expect(core.invoke).not.toHaveBeenCalledWith('plugin:lairport-camera|read', expect.anything());
    });

    it('saves a photo to the library as base64, or a file by its path', async () => {
        core.invoke.mockResolvedValue({ id: 'content://media/external/images/media/7', name: 'a.png' });

        await camera.save(new File(['hi'], 'a.png', { type: 'image/png' }));
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|save', { file: { name: 'a.png', type: 'image/png', data: 'aGk=' } });

        await camera.save('/data/files/tour.mp4');
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-camera|save', { file: { path: '/data/files/tour.mp4' } });

        // The kept file's name on disk is not its own.
        const path = '/data/cache/lairport-files/camera/1-a.mp4';
        await camera.save({ path, name: 'tour.mp4', type: 'video/mp4', size: 9 });
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-camera|save', { file: { path, name: 'tour.mp4' } });
    });

    it('resolves null when the user cancels the camera', async () => {
        core.invoke.mockResolvedValue([]);

        expect(await camera.takePhoto({ camera: 'front' })).toBeNull();
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|take_photo', { options: { camera: 'front', failures: true } });
    });

    it('gives back the photo the camera took while the app was closed', async () => {
        const saved = [[{ id: '1', name: 'photo.jpg', type: 'image/jpeg' }], []];
        core.invoke.mockImplementation(async (command: string) => (command === 'plugin:lairport-camera|restored' ? saved.shift() : [104, 105]));

        const photo = await camera.restored();

        expect(photo).toBeInstanceOf(File);
        expect(photo).toMatchObject({ name: 'photo.jpg', size: 2 });
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|read', { id: '1' });
        expect(await camera.restored()).toBeNull();
    });

    it("turns the camera's refusals into a CameraError with their code", async () => {
        core.invoke.mockRejectedValue({ message: "The camera isn't allowed.", code: 'permissionDenied' });

        for (const refused of [camera.takePhoto(), camera.save('/data/files/tour.mp4'), camera.requestPermissions()]) {
            const error = await refused.catch((error: unknown) => error);
            expect(error).toBeInstanceOf(camera.CameraError);
            expect(error).toMatchObject({ code: 'permissionDenied', message: "The camera isn't allowed." });
        }

        // Tauri's own refusals are strings, and stay as they are.
        core.invoke.mockRejectedValue('lairport-camera.take_photo not allowed. Plugin not found');
        await expect(camera.takePhoto()).rejects.toBe('lairport-camera.take_photo not allowed. Plugin not found');
    });

    it('checks and asks for the camera', async () => {
        core.invoke.mockImplementation(async (command: string) => ({
            camera: command === 'plugin:lairport-camera|request_permissions' ? 'granted' : 'prompt',
        }));

        expect(await camera.checkPermissions()).toEqual({ camera: 'prompt' });
        expect(await camera.requestPermissions()).toEqual({ camera: 'granted' });
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-camera|check_permissions', undefined);
    });

    // Android's `denied` may come from a prompt the user closed without an answer.
    it.each(['prompt', 'denied'])("asks for the camera after '%s' in the README's example", async (before) => {
        const [example] = [...cameraReadme.matchAll(/```js\n(.+?)```/gs)].map((match) => match[1]).filter((code) => code.includes('checkPermissions()'));
        const checkPermissions = vi.fn(async () => ({ camera: before }));
        const requestPermissions = vi.fn(async () => ({ camera: 'granted' }));
        const run = new Function('checkPermissions', 'requestPermissions', `return (async () => {${example.replace(/^import .+$/m, '')}\nreturn camera; })()`);

        expect(await run(checkPermissions, requestPermissions)).toBe('granted');
        expect(requestPermissions).toHaveBeenCalledOnce();
    });

    it("turns the in-app browser's refusals into a BrowserError with their code", async () => {
        core.invoke.mockRejectedValue({ message: 'The in-app browser is already open.', code: 'busy' });

        const error = await browser.open('https://acme.com').catch((error: unknown) => error);

        expect(error).toBeInstanceOf(browser.BrowserError);
        expect(error).toMatchObject({ code: 'busy', message: 'The in-app browser is already open.' });
        core.invoke.mockRejectedValue('plugin lairport-browser not found');
        await expect(browser.open('https://acme.com')).rejects.toBe('plugin lairport-browser not found');
    });

    it('hides the keyboard, sets its accessory bar, and listens for changes', async () => {
        const listener = { unregister: vi.fn() };
        core.addPluginListener.mockResolvedValue(listener);
        const callback = vi.fn();

        await keyboard.hide();
        await keyboard.accessoryBar(false);
        expect(await keyboard.onChange(callback)).toBe(listener);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-keyboard|hide');
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-keyboard|accessory_bar', { visible: false });
        expect(core.addPluginListener).toHaveBeenCalledWith('lairport-keyboard', 'change', callback);
    });

    it('records, reads the recording it stopped by its path, and listens for its level', async () => {
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:lairport-microphone|stop'
                ? { path: '/data/cache/recording-1.m4a', name: 'recording-1.m4a', type: 'audio/mp4', duration: 2.5, size: 3 }
                : command === 'plugin:lairport-microphone|read'
                  ? [1, 2, 3]
                  : null,
        );
        core.addPluginListener.mockImplementation(async (_plugin: string, _event: string, handler: (payload: unknown) => void) => {
            handler({ level: 0.4 });
            return { unregister: vi.fn() };
        });
        const levels: number[] = [];

        await microphone.onLevel((level) => levels.push(level));
        await microphone.start();
        const recording = await microphone.stop();
        const file = await recording.file();

        expect(levels).toEqual([0.4]);
        expect(core.addPluginListener).toHaveBeenCalledWith('lairport-microphone', 'level', expect.any(Function));
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-microphone|start', undefined);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-microphone|read', { path: '/data/cache/recording-1.m4a' });
        expect(recording.duration).toBe(2.5);
        expect([file.name, file.type, file.size]).toEqual(['recording-1.m4a', 'audio/mp4', 3]);
    });

    it('lists the recordings the phone still has, and deletes one by its path', async () => {
        const path = '/data/lairport-files/recordings/1766400000000-a.m4a';
        const saved = { path, name: 'recording-20261222-101112.m4a', type: 'audio/mp4', duration: 5, size: 3 };
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:lairport-microphone|recordings' ? [saved] : command === 'plugin:lairport-microphone|read' ? [1, 2, 3] : null,
        );

        const [recording, ...others] = await microphone.recordings();

        expect(others).toEqual([]);
        expect(recording).toMatchObject(saved);
        expect(await recording.file()).toMatchObject({ name: saved.name, type: 'audio/mp4', size: 3 });
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-microphone|read', { path });
        await microphone.remove(recording.path);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-microphone|delete', { path });
    });

    it("turns the microphone's refusals into a MicrophoneError with their code", async () => {
        core.invoke.mockRejectedValue({ message: 'The recording was too short to save.', code: 'tooShort' });

        const error = await microphone.stop().catch((error: unknown) => error);

        expect(error).toBeInstanceOf(microphone.MicrophoneError);
        expect(error).toMatchObject({ code: 'tooShort', message: 'The recording was too short to save.' });
    });

    it('plays, seeks, and reads the player, turning its refusals into a MediaError', async () => {
        const playing = { playing: true, position: 12, duration: 1800, url: 'https://cdn.acme.com/1.mp3' };
        core.invoke.mockImplementation(async (command: string) => (command === 'plugin:lairport-media|state' ? playing : null));
        const listener = { unregister: vi.fn() };
        core.addPluginListener.mockResolvedValue(listener);
        const callback = vi.fn();

        expect(await media.onChange(callback)).toBe(listener);
        await media.play({ url: 'https://cdn.acme.com/1.mp3', title: 'Episode 1', artist: 'Acme' });
        await media.seek(90);
        expect(await media.state()).toEqual(playing);
        expect(core.addPluginListener).toHaveBeenCalledWith('lairport-media', 'change', callback);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-media|play', {
            item: { url: 'https://cdn.acme.com/1.mp3', title: 'Episode 1', artist: 'Acme' },
        });
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-media|seek', { seconds: 90 });

        core.invoke.mockRejectedValue({ message: 'Nothing is playing.', code: 'notPlaying' });
        const error = await media.pause().catch((error: unknown) => error);
        expect(error).toBeInstanceOf(media.MediaError);
        expect(error).toMatchObject({ code: 'notPlaying', message: 'Nothing is playing.' });
    });

    it("asks for the store's review prompt", async () => {
        await review.request();
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-review|request');
    });

    it('sends a file to share in pieces, in order and one at a time', async () => {
        const pieces: { id: string; name: string; data: string }[] = [];
        let writing = 0;
        core.invoke.mockImplementation(async (command: string, args: (typeof pieces)[number]) => {
            if (command === 'plugin:lairport-share|write') {
                expect(++writing).toBe(1);
                await new Promise((resolve) => setTimeout(resolve));
                writing--;
                pieces.push(args);
                return null;
            }
            return { shared: true };
        });
        const mebibyte = 1024 * 1024;
        const bytes = new Uint8Array(2 * mebibyte + 2).map((_, at) => at / mebibyte + 1);
        const tour = new File([bytes], 'tour.mp4', { type: 'video/mp4' });

        expect(await share.share({ title: 'Tour', files: [tour, new File([], 'empty.txt')] })).toBe(true);

        expect(pieces.map(({ name, data }) => [name, atob(data).length, data && atob(data).charCodeAt(0)])).toEqual([
            ['tour.mp4', mebibyte, 1],
            ['tour.mp4', mebibyte, 2],
            ['tour.mp4', 2, 3],
            ['empty.txt', 0, ''],
        ]);
        const [tourId, , , emptyId] = pieces.map((piece) => piece.id);
        expect(new Set(pieces.map((piece) => piece.id)).size).toBe(2);
        expect(tourId).toMatch(/^[a-z0-9-]{1,64}$/);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-share|share', {
            share: {
                title: 'Tour',
                text: undefined,
                url: undefined,
                files: [
                    { id: tourId, name: 'tour.mp4', type: 'video/mp4' },
                    { id: emptyId, name: 'empty.txt', type: '' },
                ],
            },
        });
    });

    it('shares a file on the phone by its path, without reading it', async () => {
        core.invoke.mockResolvedValue({ shared: false });
        const kept: camera.MediaFile = { path: '/data/cache/lairport-files/camera/1-a.mp4', name: 'a.mp4', type: 'video/mp4', size: 9 };

        expect(await share.share({ files: ['report.pdf', kept] })).toBe(false);

        expect(core.invoke).toHaveBeenCalledExactlyOnceWith('plugin:lairport-share|share', {
            share: { files: [{ path: 'report.pdf' }, { path: kept.path, name: 'a.mp4', type: 'video/mp4' }] },
        });
    });

    it('refuses to share more than 100 MB of files before it reads any', async () => {
        const file = new File(['hi'], 'tour.mp4');
        Object.defineProperty(file, 'size', { value: 60 * 1024 * 1024 });
        const read = vi.spyOn(file, 'slice');

        const error = await share.share({ files: [file, file] }).catch((error: unknown) => error);

        expect(error).toBeInstanceOf(share.ShareError);
        expect(error).toMatchObject({ code: 'notAllowed', message: expect.stringContaining('share its path') });
        expect(read).not.toHaveBeenCalled();
        expect(core.invoke).not.toHaveBeenCalled();
    });

    it("turns the share sheet's refusals into a ShareError with their code", async () => {
        core.invoke.mockRejectedValue({ message: 'Pass text, a url, or files to share.', code: 'nothingToShare' });

        const error = await share.share({ title: 'Receipt' }).catch((error: unknown) => error);

        expect(error).toBeInstanceOf(share.ShareError);
        expect(error).toMatchObject({ code: 'nothingToShare', message: 'Pass text, a url, or files to share.' });
        core.invoke.mockRejectedValue('plugin lairport-share not found');
        await expect(share.share({ text: 'Hi' })).rejects.toBe('plugin lairport-share not found');
    });
});

describe('the device package', () => {
    it('gives the install ID on its own', async () => {
        core.invoke.mockResolvedValue({ id: '2f1c6a52-0d1e-4c1b-9a55-6f0c5a8f3b21' });

        expect(await device.installId()).toBe('2f1c6a52-0d1e-4c1b-9a55-6f0c5a8f3b21');
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-device|install_id');
    });

    it("reads the phone's maker and model", async () => {
        const pixel: device.DeviceModel = { manufacturer: 'Google', model: 'Pixel 8', simulator: false };
        core.invoke.mockResolvedValue(pixel);

        expect(await device.model()).toEqual(pixel);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-device|model');
    });

    it('reads the battery, whose level the simulator leaves out', async () => {
        const simulator: device.BatteryState = { level: null, charging: false };
        core.invoke.mockResolvedValue(simulator);

        expect(await device.battery()).toEqual(simulator);
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-device|battery');
    });

    it('turns the flashlight on and off, and says whether there is one', async () => {
        core.invoke.mockResolvedValueOnce({ available: true }).mockResolvedValueOnce({ available: false });

        expect(await device.flashlight(true)).toBe(true);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-device|flashlight', { on: true });
        expect(await device.flashlight(false)).toBe(false);
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:lairport-device|flashlight', { on: false });
    });

    it("opens the app's page in Settings", async () => {
        await device.openSettings();
        expect(core.invoke).toHaveBeenCalledWith('plugin:lairport-device|open_settings');
    });
});

describe('the error types list the codes the native code gives', () => {
    const sources = import.meta.glob<string>(
        [
            '../{browser,camera,microphone,share}/src/*.rs',
            '../{browser,camera,microphone,share}/ios/Sources/*.swift',
            '../{browser,camera,microphone,share}/android/src/main/java/*.kt',
        ],
        { query: '?raw', import: 'default', eager: true },
    );
    const packages = import.meta.glob<string>('../{browser,camera,microphone,share}/guest-js/index.ts', { query: '?raw', import: 'default', eager: true });
    const all = (text: string, pattern: RegExp) => [...text.matchAll(pattern)].map((match) => match[1]);

    it.each([
        ['browser', 'BrowserErrorCode'],
        ['camera', 'CameraErrorCode'],
        ['microphone', 'MicrophoneErrorCode'],
        ['share', 'ShareErrorCode'],
    ])('for the %s, both ways round', (plugin, type) => {
        const [, union] = packages[`../${plugin}/guest-js/index.ts`].match(new RegExp(`type ${type} =([^;]+);`)) ?? [];
        const files = Object.entries(sources).filter(([file]) => file.startsWith(`../${plugin}/`));
        const given = files.flatMap(([file, source]) =>
            // `refusal("busy", ...)` in Rust, `code = "busy"` in Kotlin and `code: "busy"` in Swift.
            file.endsWith('.rs') ? all(source.split('mod tests {')[0], /\brefusal\(\s*"(\w+)"/g) : all(source, /\bcode[:=\s]+"(\w+)"/g),
        );

        expect(files.map(([file]) => file.split('.').pop())).toEqual(expect.arrayContaining(['rs', 'kt', 'swift']));
        expect([...new Set(given)].sort()).toEqual(all(union, /'(\w+)'/g).sort());
    });

    it('gives each native refusal a code', () => {
        for (const [file, source] of Object.entries(sources).filter(([file]) => !file.endsWith('.rs'))) {
            const refusals = source.match(/\breject\(/g) ?? [];
            expect(all(source, /\bcode[:=\s]+"(\w+)"/g), file).toHaveLength(refusals.length);
        }
    });
});

describe('the plugins that take a path share one check', () => {
    it('has the same folders.rs in each', () => {
        const copies = import.meta.glob<string>('../*/src/folders.rs', { query: '?raw', import: 'default', eager: true });

        expect(Object.keys(copies)).toEqual(expect.arrayContaining(['../camera/src/folders.rs', '../microphone/src/folders.rs', '../share/src/folders.rs', '../transfer/src/folders.rs']));
        expect(new Set(Object.values(copies)).size).toBe(1);
    });
});

describe('every plugin has a device check', () => {
    const folders = Object.keys(import.meta.glob('../*/Cargo.toml', { query: '?raw' })).map((file) => file.split('/')[1]);
    const makeApps = Object.keys(import.meta.glob('../*/tests/make-app', { query: '?raw' })).map((file) => file.split('/')[1]);
    const [check] = Object.values(import.meta.glob<string>('./app/page/check.js', { query: '?raw', import: 'default', eager: true }));

    it.each(folders)('for %s', (plugin) => {
        expect(check.includes(`await step('${plugin}',`), `Add a "${plugin}" step to plugins/tests/app/page/check.js.`).toBe(true);
        // The check of transfer is tests/transfer, in the root of the repository.
        if (plugin !== 'transfer') {
            expect(makeApps.includes(plugin), `Add plugins/${plugin}/tests/make-app, which makes its check app.`).toBe(true);
        }
    });
});

describe('every plugin goes by one name, and one version', () => {
    const files = import.meta.glob<string>(
        ['../*/{Cargo.toml,package.json,README.md}', '../*/src/lib.rs', '../*/guest-js/index.ts', '../*/permissions/autogenerated/reference.md', '../*/ios/Sources/*Plugin.swift'],
        { query: '?raw', import: 'default', eager: true },
    );
    const folders = Object.keys(files).filter((file) => file.endsWith('/Cargo.toml')).map((file) => file.split('/')[1]);
    const read = (plugin: string, file: string) => files[`../${plugin}/${file}`];
    // A new plugin's folder may not have the file yet. Its own tests fail then, not the whole file.
    const names = (text: string | undefined, pattern: RegExp) => [...new Set([...(text ?? '').matchAll(pattern)].map((match) => match[1]))];

    // Tauri names the permissions after `links`, and a page's calls after the builder. A community
    // plugin may have the short name, such as tauri-plugin-camera, so ours all start with `lairport-`.
    it.each(folders)('names %s the same everywhere', (plugin) => {
        const name = `lairport-${plugin}`;

        expect(names(read(plugin, 'Cargo.toml'), /^links = "(.+)"$/gm)).toEqual([`tauri-plugin-${name}`]);
        expect(names(read(plugin, 'src/lib.rs'), /\bBuilder::new\("(.+?)"\)/g)).toEqual([name]);
        expect(names(read(plugin, 'permissions/autogenerated/reference.md'), /^`(.+):(?:allow|deny)-/gm)).toEqual([name]);
        expect(names(read(plugin, 'README.md'), /`([\w-]+):default`/g)).toEqual([name]);

        const guest = read(plugin, 'guest-js/index.ts');
        if (guest) {
            expect(names(guest, /plugin:([\w-]+)\|/g)).toEqual([name]);
            expect(names(guest, /addPluginListener(?:<.+?>)?\('(.+?)'/g).filter((listened) => listened !== name)).toEqual([]);
            expect(names(guest, /`([\w-]+):default`/g)).toEqual([name]);
        }
    });

    // Two libraries with the same C name don't link into one iOS app.
    it.each(folders.filter((plugin) => read(plugin, 'src/lib.rs')?.includes('ios_plugin_binding!')))('gives %s its own name on iOS', (plugin) => {
        const [swift] = Object.entries(files).filter(([file]) => file.startsWith(`../${plugin}/ios/`)).map(([, source]) => source);

        expect(names(read(plugin, 'src/lib.rs'), /\b(init_plugin_\w+)/g)).toEqual([`init_plugin_lairport_${plugin}`]);
        expect(names(swift, /@_cdecl\("(.+?)"\)/g)).toEqual([`init_plugin_lairport_${plugin}`]);
    });

    it.each(folders)('gives %s one version', (plugin) => {
        const [version] = names(read(plugin, 'Cargo.toml'), /^version = "(.+)"$/gm);
        const manifest = read(plugin, 'package.json');

        expect(names(read(plugin, 'README.md'), /^cargo add lairport-[\w-]+@(\S+)$/gm)).toEqual([version]);
        if (manifest) {
            expect(JSON.parse(manifest).version).toBe(version);
        }
    });

    // Lairport 0.13 asks for `lairport-camera = "0.1.0-alpha.3"`, which also takes every later 0.1,
    // and grants `camera:default`, which the renamed plugins don't have.
    it.each(['browser', 'camera', 'device', 'keyboard', 'media', 'microphone', 'review', 'share'])('keeps the renamed %s out of apps made by Lairport 0.13', (plugin) => {
        const [version] = names(read(plugin, 'Cargo.toml'), /^version = "(.+)"$/gm);

        expect(version).toMatch(/^\d+\.\d+\.\d+/);
        expect(version).not.toMatch(/^0\.[01]\./);
    });
});

describe('the Tauri version each plugin needs', () => {
    const manifests = import.meta.glob<string>('../*/Cargo.toml', { query: '?raw', import: 'default', eager: true });
    const readmes = import.meta.glob<string>('../*/README.md', { query: '?raw', import: 'default', eager: true });
    const kotlin = import.meta.glob<string>('../*/android/src/main/java/*.kt', { query: '?raw', import: 'default', eager: true });
    const plugins = Object.entries(manifests).map(([path, manifest]) => ({
        name: path.split('/')[1],
        tauri: manifest.match(/^tauri = \{ version = "2\.(\d+)"/m)?.[1],
    }));

    it.each(plugins)('the README of $name names it', ({ name, tauri }) => {
        expect(readmes[`../${name}/README.md`]).toContain(`any app on Tauri 2.${tauri} or later`);
    });

    // Tauri 2.12 is the first with all of these methods, so on an older one the Kotlin doesn't compile.
    it.each(plugins)('$name has the Android methods it overrides', ({ name, tauri }) => {
        const code = Object.entries(kotlin).filter(([path]) => path.startsWith(`../${name}/`)).map(([, code]) => code);
        const overrides = /override fun on(Pause|Resume|Restart|Stop|Destroy)\(activity: AppCompatActivity\)/;

        if (code.some((code) => overrides.test(code))) {
            expect(Number(tauri)).toBeGreaterThanOrEqual(12);
        }
    });
});
