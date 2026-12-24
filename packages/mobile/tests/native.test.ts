import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { type DesktopDownload, MediaError, MicrophoneError, native, NativeError, nativeChrome, PushError } from '../src/index';
import { useNative as useReactNative } from '../src/react';
import { useNative as useVueNative } from '../src/vue';
import { fakePage, globals, inApp, notInApp } from './helpers';

const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';
const PHONES = [
    ['iOS', 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)'],
    ['Android', 'Mozilla/5.0 (Linux; Android 14)'],
];

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.Notification;
    delete globals.document;
});

describe('outside the app, including server-side rendering', () => {
    it('reports the web and does nothing', async () => {
        expect(native.isNative()).toBe(false);
        expect(native.platform()).toBe('web');

        await native.haptics.success();
        await native.haptics.impact('heavy');
        expect(await native.biometrics.available()).toBe(false);
        expect(await native.biometrics.method()).toBeNull();
        expect(await native.biometrics.authenticate('Unlock')).toBe(false);
        expect(await native.share({ url: 'https://acme.com' })).toBe(false);
        expect(await native.notifications.requestPermission()).toBe(false);
        expect(native.notifications.granted()).toBe(false);
        native.notifications.send('Hello');
        expect(await native.location.current()).toBeNull();
        expect(await native.scanner.scan()).toBeNull();
        expect(await native.clipboard.read()).toBeNull();
        expect(await native.storage.get('tab', 'home')).toBe('home');
        expect(native.network.online()).toBe(true);
        expect(native.network.onChange(() => {})).toBeTypeOf('function');
        expect(native.deepLink.onOpen(() => {})).toBeTypeOf('function');
        expect(native.location.watch(() => {})).toBeTypeOf('function');
    });

    it('says the browser cannot record where getUserMedia is missing, such as over plain http', async () => {
        globals.navigator = { userAgent: 'Mozilla/5.0 (iPhone)', mediaDevices: undefined };

        const error = await native.microphone.start().catch((error) => error);
        expect(error).toBeInstanceOf(MicrophoneError);
        expect(error.code).toBe('unsupported');
        await expect(native.microphone.stop()).rejects.toThrow('Start one with native.microphone.start() first.');
    });

    it('plays audio with an <audio> element and the Media Session API', async () => {
        await expect(native.media.play({ url: 'https://cdn.acme.com/1.mp3', title: 'One' })).rejects.toMatchObject({
            code: 'unsupported',
        });
        await expect(native.media.pause()).rejects.toThrow('Start something with native.media.play() first.');

        class FakeAudio extends EventTarget {
            src = '';
            preload = '';
            paused = true;
            ended = false;
            currentTime = 0;
            duration = 120;
            error = null;
            async play() {
                this.paused = false;
                this.dispatchEvent(new Event('playing'));
            }
            pause() {
                if (!this.paused) {
                    this.paused = true;
                    this.dispatchEvent(new Event('pause'));
                }
            }
            removeAttribute() {
                this.src = '';
            }
            load() {}
        }
        const handlers: Record<string, (details: Record<string, number>) => void> = {};
        const session = {
            metadata: null as unknown,
            setActionHandler: (action: string, handler: (details: Record<string, number>) => void) => (handlers[action] = handler),
            setPositionState: vi.fn(),
        };
        globals.Audio = FakeAudio;
        globals.MediaMetadata = class {
            constructor(init: object) {
                Object.assign(this, init);
            }
        };
        globals.navigator = { userAgent: 'Mozilla/5.0 (Macintosh)', mediaSession: session };
        const events: string[] = [];
        const stop = native.media.onChange((change) => events.push(change.event));

        const refused = await native.media.play({ url: 'http://cdn.acme.com/1.mp3', title: 'One' }).catch((error) => error);
        expect(refused).toBeInstanceOf(MediaError);
        expect(refused.code).toBe('notAllowed');

        await native.media.play({ url: 'https://cdn.acme.com/1.mp3', title: 'One', artist: 'Acme', artwork: 'https://cdn.acme.com/1.jpg' });
        expect(session.metadata).toEqual({ title: 'One', artist: 'Acme', album: '', artwork: [{ src: 'https://cdn.acme.com/1.jpg' }] });
        expect(await native.media.state()).toEqual({ playing: true, position: 0, duration: 120, url: 'https://cdn.acme.com/1.mp3' });

        handlers.seekforward({});
        expect((await native.media.state()).position).toBe(15);
        handlers.pause({});
        await native.media.seek(500);
        expect(await native.media.state()).toMatchObject({ playing: false, position: 120 });
        await native.media.stop();
        expect(session.metadata).toBeNull();
        expect(await native.media.state()).toEqual({ playing: false, position: 0, duration: null, url: null });
        expect(events).toEqual(['playing', 'paused', 'stopped']);

        stop();
        delete globals.Audio;
        delete globals.MediaMetadata;
    });

    it('refuses to invoke an app command, saying how to check', async () => {
        await expect(native.invoke('save_draft')).rejects.toThrow(
            'Cannot invoke "save_draft" outside the native app. Check native.isNative() first.',
        );
    });
});

describe('inside the app', () => {
    it('detects the platform from the WebView', () => {
        inApp();
        expect(native.isNative()).toBe(true);
        expect(native.platform()).toBe('ios');

        inApp('Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 wv');
        expect(native.platform()).toBe('android');
    });

    it('calls the haptics plugin commands with their argument names', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)');

        await native.haptics.impact();
        await native.haptics.impact('rigid');
        await native.haptics.success();
        await native.haptics.warning();
        await native.haptics.error();
        await native.haptics.selection();
        await native.haptics.vibrate(300);

        expect(invoke.mock.calls).toEqual([
            ['plugin:haptics|impact_feedback', { style: 'medium' }],
            ['plugin:haptics|impact_feedback', { style: 'rigid' }],
            ['plugin:haptics|notification_feedback', { type: 'success' }],
            ['plugin:haptics|notification_feedback', { type: 'warning' }],
            ['plugin:haptics|notification_feedback', { type: 'error' }],
            ['plugin:haptics|selection_feedback', undefined],
            ['plugin:haptics|vibrate', { duration: 300 }],
        ]);
    });

    it('opens the system share sheet on Android, whose WebView has no Web Share API', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv');

        expect(await native.share({ title: 'Receipt', url: 'https://acme.com/receipts/42' })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|share', {
            title: 'Receipt',
            url: 'https://acme.com/receipts/42',
        });

        // An app without the share plugin, whose own share command is refused too.
        invoke.mockImplementation(notInApp);
        expect(await native.share({ url: 'https://acme.com' })).toBe(false);
    });

    it('shares text and files through the share plugin, resolving whether the user shared', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv', (command) =>
            command === 'plugin:lairport-share|share' ? { shared: true } : undefined,
        );
        const receipt = new File([new Uint8Array([0, 255, 37, 80])], 'Receipt 42.pdf', { type: 'application/pdf' });

        expect(await native.share({ title: 'Receipt', url: 'https://acme.com/receipts/42', files: [receipt] })).toBe(true);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-share|write', {
            id: expect.any(String),
            name: 'Receipt 42.pdf',
            data: 'AP8lUA==',
        });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-share|share', {
            share: {
                title: 'Receipt',
                text: undefined,
                url: 'https://acme.com/receipts/42',
                files: [{ id: expect.any(String), name: 'Receipt 42.pdf', type: 'application/pdf' }],
            },
        });
        expect(invoke).not.toHaveBeenCalledWith('plugin:lairport|share', expect.anything());
    });

    it('resolves false when the user closes the sheet without sharing', async () => {
        inApp(undefined, () => ({ shared: false }));

        expect(await native.share({ text: 'Hello' })).toBe(false);
    });

    it('shares links as before in apps without the share plugin, and says how to share files', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv', (command) => {
            if (command !== 'plugin:lairport|share') {
                return notInApp(command);
            }
        });

        expect(await native.share({ url: 'https://acme.com' })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|share', { url: 'https://acme.com' });

        const photo = new File(['x'], 'photo.jpg', { type: 'image/jpeg' });
        await expect(native.share({ files: [photo] })).rejects.toThrow('`share = true` under [plugins] in lairport.toml');
    });

    it('explains how to add a plugin the app was built without', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('clipboard-manager.write_text not allowed. Plugin not found');

        await expect(native.clipboard.copy('ACME-42')).rejects.toThrow(
            "This app has no `clipboard-manager`. Check `native.supports('clipboard-manager')` before you call it. To add it, set `clipboard-manager = true` under [plugins] in lairport.toml, run `lairport sync`, and release a new build.",
        );
    });

    it('says how to install a plugin the app does not have', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('plugin store not found');

        await expect(native.storage.put('draft', 'Hi')).rejects.toThrow(
            'set `store = true` under [plugins] in lairport.toml',
        );
    });

    it('keeps values in the native store, loading it once', async () => {
        const values = new Map<string, unknown>();
        const invoke = inApp(undefined, (command, args) => {
            const { key, value } = (args ?? {}) as { key: string; value: unknown };
            switch (command) {
                case 'plugin:store|load':
                    return 7;
                case 'plugin:store|get':
                    return [values.get(key) ?? null, values.has(key)];
                case 'plugin:store|set':
                    values.set(key, value);
                    return;
                case 'plugin:store|delete':
                    return values.delete(key);
            }
        });

        expect(await native.storage.get('tab', 'home')).toBe('home');
        await native.storage.put('tab', 'settings');
        expect(await native.storage.get('tab')).toBe('settings');
        expect(await native.storage.has('tab')).toBe(true);
        await native.storage.forget('tab');
        expect(await native.storage.has('tab')).toBe(false);

        expect(invoke.mock.calls.filter(([command]) => command === 'plugin:store|load')).toEqual([
            ['plugin:store|load', { path: 'lairport.json', options: {} }],
        ]);
        expect(invoke).toHaveBeenCalledWith('plugin:store|set', {
            rid: 7,
            key: 'tab',
            value: 'settings',
        });
    });

    it('returns null for a location the user will not share, and the coordinates when they do', async () => {
        let granted = 'denied';
        const invoke = inApp(undefined, (command) => {
            switch (command) {
                case 'plugin:geolocation|check_permissions':
                    return { location: 'prompt' };
                case 'plugin:geolocation|request_permissions':
                    return { location: granted };
                case 'plugin:geolocation|get_current_position':
                    return {
                        timestamp: 1,
                        coords: {
                            latitude: 51.5,
                            longitude: -0.12,
                            accuracy: 8,
                            altitude: null,
                        },
                    };
            }
        });

        expect(await native.location.current()).toBeNull();
        expect(invoke).not.toHaveBeenCalledWith('plugin:geolocation|get_current_position', expect.anything());

        granted = 'granted';
        expect(await native.location.current()).toEqual({
            latitude: 51.5,
            longitude: -0.12,
            accuracy: 8,
        });
    });

    it('hands each link that opens the app to onOpen, except the plugins\' own, until stopped', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) => (command === 'plugin:event|listen' ? 3 : undefined));
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) - 1;
        const links: string[] = [];

        const stop = native.deepLink.onOpen((url) => links.push(url));
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(invoke).toHaveBeenCalledWith('plugin:event|listen', { event: 'deep-link://new-url', target: { kind: 'Any' }, handler: 0 });

        const open = callbacks[0];
        open({ event: 'deep-link://new-url', id: 3, payload: ['acme://receipts/42'] });
        open({ event: 'deep-link://new-url', id: 3, payload: ['acme://lairport/oauth?code=secret', 'https://acme.com/receipts/43'] });
        open({ event: 'deep-link://new-url', id: 3, payload: ['acme://lairportal/1'] });
        expect(links).toEqual(['acme://receipts/42', 'https://acme.com/receipts/43', 'acme://lairportal/1']);

        stop();
        expect(invoke).toHaveBeenLastCalledWith('plugin:event|unlisten', { event: 'deep-link://new-url', eventId: 3 });
        open({ event: 'deep-link://new-url', id: 3, payload: ['acme://receipts/44'] });
        expect(links).toHaveLength(3);
    });

    it('watches the location until stopped, skipping errors, and clears the same watch', async () => {
        let granted = 'prompt';
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            command.endsWith('permissions') ? { location: granted } : undefined,
        );
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) + 6;
        const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

        // Refused: it never starts the plugin's watch.
        native.location.watch(() => {});
        await tick();
        expect(invoke).not.toHaveBeenCalledWith('plugin:geolocation|watch_position', expect.anything());

        granted = 'granted';
        const seen: unknown[] = [];
        const stop = native.location.watch((here) => seen.push(here));
        await tick();
        expect(invoke).toHaveBeenCalledWith('plugin:geolocation|watch_position', expect.objectContaining({ channel: '__CHANNEL__:7' }));

        const send = callbacks[0];
        send({ message: { timestamp: 1, coords: { latitude: 51.5, longitude: -0.12, accuracy: 8, altitude: 11 } }, index: 0 });
        send({ message: 'Location is off', index: 1 });
        send({ message: { timestamp: 2, coords: { latitude: 51.6, longitude: -0.13, accuracy: 5, altitude: null } }, index: 2 });
        expect(seen).toEqual([
            { latitude: 51.5, longitude: -0.12, accuracy: 8 },
            { latitude: 51.6, longitude: -0.13, accuracy: 5 },
        ]);

        stop();
        expect(invoke).toHaveBeenLastCalledWith('plugin:geolocation|clear_watch', { channelId: 7 });
        send({ message: { timestamp: 3, coords: { latitude: 0, longitude: 0, accuracy: 1 } }, index: 3 });
        expect(seen).toHaveLength(2);

        // Stopped before the plugin's watch started: it never starts.
        invoke.mockClear();
        native.location.watch(() => {})();
        await tick();
        expect(invoke.mock.calls.map(([command]) => command)).toEqual(['plugin:geolocation|check_permissions']);
    });

    it('stops a watch that the plugin has not answered, and once more when it does', async () => {
        let answer = () => {};
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            command.endsWith('|watch_position') ? new Promise<void>((resolve) => (answer = resolve)) : { location: 'granted' },
        );
        (globals.window as Record<string, Record<string, unknown>>).__TAURI_INTERNALS__.transformCallback = () => 7;
        const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
        const cleared = () => invoke.mock.calls.filter(([command]) => command === 'plugin:geolocation|clear_watch');

        const stop = native.location.watch(() => {});
        await tick();
        expect(cleared()).toEqual([]);

        stop();
        expect(cleared()).toEqual([['plugin:geolocation|clear_watch', { channelId: 7 }]]);

        answer();
        await tick();
        expect(cleared()).toHaveLength(2);
    });

    it('opens pages in the in-app browser, and says how to enable it', async () => {
        const invoke = inApp();

        await native.browser.open('https://acme.com/terms');
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-browser|open', { url: 'https://acme.com/terms' });

        invoke.mockImplementation(notInApp);
        await expect(native.browser.open('https://acme.com/terms')).rejects.toThrow(
            '`browser = true` under [plugins] in lairport.toml',
        );
    });

    it('opens a path on the server by its full address', async () => {
        const invoke = inApp();
        globals.location = new URL('https://acme.com/orders/42?tab=items');

        await native.browser.open('/terms');
        await native.browser.open('https://laravel.com/a b');
        delete globals.location;

        expect(invoke.mock.calls.map(([, args]) => args)).toEqual([
            { url: 'https://acme.com/terms' },
            { url: 'https://laravel.com/a%20b' },
        ]);
    });

    it('says when there is nothing to share, and leaves empty text and links out', async () => {
        const invoke = inApp(undefined, () => ({ shared: true }));
        const nothing = 'Pass text, a url, or files to share.';

        await expect(native.share({ title: 'x' })).rejects.toThrow(nothing);
        await expect(native.share({ title: 'x', text: '', url: '', files: [] })).rejects.toThrow(nothing);
        expect(invoke).not.toHaveBeenCalled();

        expect(await native.share({ title: '', text: 'Hello', url: '' })).toBe(true);
        expect(invoke.mock.calls).toEqual([['plugin:lairport-share|share', { share: { text: 'Hello', files: [] } }]]);
    });

    it('hears the keyboard open and close until the page stops listening', async () => {
        const invoke = inApp();
        const handler = vi.fn();
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = {
            invoke,
            transformCallback: (callback: (raw: unknown) => void) => {
                handler.mockImplementation(callback);
                return 7;
            },
        };
        const changes: unknown[] = [];

        const stop = native.keyboard.onChange((keyboard) => changes.push(keyboard));
        await Promise.resolve();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-keyboard|register_listener', { event: 'change', handler: '__CHANNEL__:7' });

        handler({ index: 0, message: { open: true, height: 291 } });
        stop();
        handler({ index: 1, message: { open: false, height: 0 } });
        expect(changes).toEqual([{ open: true, height: 291 }]);
    });

    it('reads the device from the device plugin', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv', (command) => {
            switch (command) {
                case 'plugin:lairport-device|install_id':
                    return { id: 'b2c1' };
                case 'plugin:lairport-device|model':
                    return { manufacturer: 'Google', model: 'Pixel 8', simulator: false };
                case 'plugin:lairport-device|battery':
                    return { level: 0.42, charging: true };
                case 'plugin:lairport-device|flashlight':
                    return { available: true };
            }
        });

        expect(await native.device.installId()).toBe('b2c1');
        expect(await native.device.model()).toEqual({ manufacturer: 'Google', model: 'Pixel 8', simulator: false });
        expect(await native.device.battery()).toEqual({ level: 0.42, charging: true });
        expect(await native.device.flashlight(true)).toBe(true);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-device|flashlight', { on: true });
        await native.device.openSettings();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-device|open_settings', undefined);
    });

    it('records with the microphone plugin and reads the recording as a File', async () => {
        const saved = { path: '/data/cache/lairport-microphone/a1.m4a', name: 'recording-20261216-142501.m4a', type: 'audio/mp4', duration: 12.5, size: 4 };
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv', (command) => {
            switch (command) {
                case 'plugin:lairport-microphone|stop':
                    return saved;
                case 'plugin:lairport-microphone|read':
                    return [1, 2, 3, 4];
            }
        });

        await native.microphone.start();
        await native.microphone.pause();
        await native.microphone.resume();
        const recording = await native.microphone.stop();

        expect(invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:lairport-microphone|start',
            'plugin:lairport-microphone|pause',
            'plugin:lairport-microphone|resume',
            'plugin:lairport-microphone|stop',
        ]);
        expect({ ...recording, file: undefined }).toEqual({ ...saved, file: undefined });

        const file = await recording.file();
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-microphone|read', { path: saved.path });
        expect([file.name, file.type, file.size]).toEqual([saved.name, 'audio/mp4', 4]);
    });

    it('throws the microphone plugin refusal as a MicrophoneError with its code', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce({ message: "The microphone isn't allowed.", code: 'permissionDenied' });

        const error = await native.microphone.start().catch((error) => error);
        expect(error).toBeInstanceOf(MicrophoneError);
        expect([error.code, error.message]).toEqual(['permissionDenied', "The microphone isn't allowed."]);

        invoke.mockImplementation(notInApp);
        await expect(native.microphone.start()).rejects.toThrow('`microphone = true` under [plugins] in lairport.toml');
    });

    it('hears the microphone level and interruptions until the page stops listening', async () => {
        const invoke = inApp();
        const handlers: ((raw: unknown) => void)[] = [];
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = {
            invoke,
            transformCallback: (callback: (raw: unknown) => void) => handlers.push(callback) - 1,
        };
        const levels: number[] = [];
        const interrupted = vi.fn();

        const stop = native.microphone.onLevel((level) => levels.push(level));
        native.microphone.onInterrupt(interrupted);
        await Promise.resolve();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-microphone|register_listener', { event: 'level', handler: '__CHANNEL__:0' });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-microphone|register_listener', { event: 'interrupted', handler: '__CHANNEL__:1' });

        handlers[0]({ index: 0, message: { level: 0.25 } });
        handlers[1]({ index: 0, message: {} });
        stop();
        handlers[0]({ index: 1, message: { level: 0.75 } });
        expect(levels).toEqual([0.25]);
        expect(interrupted).toHaveBeenCalledOnce();
    });

    it('plays with the media plugin, sending each command its arguments', async () => {
        const playing = { playing: true, position: 12.5, duration: 1800, url: 'https://cdn.acme.com/42.mp3' };
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv', (command) =>
            command === 'plugin:lairport-media|state' ? playing : undefined,
        );
        const item = { url: 'https://cdn.acme.com/42.mp3', title: 'Episode 42', artist: 'The Acme Show', artwork: '/covers/acme.jpg' };

        await native.media.play(item);
        await native.media.pause();
        await native.media.resume();
        await native.media.seek(90);
        expect(await native.media.state()).toEqual(playing);
        await native.media.stop();

        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport-media|play', { item }],
            ['plugin:lairport-media|pause', undefined],
            ['plugin:lairport-media|resume', undefined],
            ['plugin:lairport-media|seek', { seconds: 90 }],
            ['plugin:lairport-media|state', undefined],
            ['plugin:lairport-media|stop', undefined],
        ]);
    });

    it('throws the media plugin refusal as a MediaError, and hears its changes until the page stops listening', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce({ message: '"http://cdn.acme.com/1.mp3" can\'t be played over http://.', code: 'notAllowed' });

        const error = await native.media.play({ url: 'http://cdn.acme.com/1.mp3', title: 'One' }).catch((error) => error);
        expect(error).toBeInstanceOf(MediaError);
        expect(error.code).toBe('notAllowed');

        invoke.mockImplementation(notInApp);
        await expect(native.media.pause()).rejects.toThrow('`media = true` under [plugins] in lairport.toml');
        invoke.mockImplementation(async () => undefined);

        const handlers: ((raw: unknown) => void)[] = [];
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = {
            invoke,
            transformCallback: (callback: (raw: unknown) => void) => handlers.push(callback) - 1,
        };
        const events: string[] = [];
        const stop = native.media.onChange((change) => events.push(`${change.event} ${change.position}`));
        await Promise.resolve();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-media|register_listener', { event: 'change', handler: '__CHANNEL__:0' });

        handlers[0]({ index: 0, message: { event: 'playing', playing: true, position: 0, duration: 60, url: 'a' } });
        handlers[0]({ index: 1, message: { event: 'interrupted', playing: false, position: 3, duration: 60, url: 'a' } });
        stop();
        handlers[0]({ index: 2, message: { event: 'position', playing: true, position: 4, duration: 60, url: 'a' } });
        expect(events).toEqual(['playing 0', 'interrupted 3']);
    });

    it('says how to enable the device plugin when the app lacks it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.device.installId()).rejects.toThrow('`device = true` under [plugins] in lairport.toml');
    });

    it('asks the review plugin for the store prompt, and says how to enable it when the app lacks it', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv');

        await native.review.request();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-review|request', undefined);

        invoke.mockImplementation(notInApp);
        await expect(native.review.request()).rejects.toThrow('`review = true` under [plugins] in lairport.toml');
    });

    it('hides the keyboard, and its accessory bar only on iOS', async () => {
        const invoke = inApp();

        await native.keyboard.hide();
        await native.keyboard.accessoryBar(false);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-keyboard|hide', undefined);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-keyboard|accessory_bar', { visible: false });

        const android = inApp('Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv');
        await native.keyboard.accessoryBar(false);
        expect(android).not.toHaveBeenCalled();
    });

    it("shows the plugin's alert and confirm on the desktop, reading custom labels back as OK or not", async () => {
        const answers = ['Ok', 'Cancel', 'Delete', 'Keep'];
        const invoke = inApp(MAC, (command) => (command === 'plugin:dialog|message' ? answers.shift() : undefined));

        await native.dialog.alert('Saved.', { title: 'Receipts' });
        expect(invoke).toHaveBeenLastCalledWith('plugin:dialog|message', { message: 'Saved.', title: 'Receipts', kind: undefined, buttons: 'Ok' });

        expect(await native.dialog.confirm('Sign out?')).toBe(false);
        expect(invoke).toHaveBeenLastCalledWith('plugin:dialog|message', { message: 'Sign out?', title: undefined, kind: undefined, buttons: 'OkCancel' });

        // The pressed button's own label comes back when the labels are custom.
        expect(await native.dialog.confirm('Delete receipt 42?', { okLabel: 'Delete', cancelLabel: 'Keep', kind: 'warning' })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:dialog|message', {
            message: 'Delete receipt 42?',
            title: undefined,
            kind: 'warning',
            buttons: { OkCancelCustom: ['Delete', 'Keep'] },
        });
        expect(await native.dialog.confirm('Delete receipt 43?', { okLabel: 'Delete', cancelLabel: 'Keep' })).toBe(false);
        expect(invoke.mock.calls.every(([command]) => command === 'plugin:dialog|message')).toBe(true);
    });

    it.each([
        [{ cancelLabel: 'Not yet' }, ['OK', 'Not yet']],
        [{ okLabel: 'Send' }, ['Send', 'Cancel']],
        [{ cancelLabel: 'Yes' }, ['OK', 'Yes']],
        [{ cancelLabel: 'Ok' }, ['OK', 'Ok']],
    ])('confirms with %o only when the user presses the first button', async (options, labels) => {
        let pressed = labels[0];
        const invoke = inApp(MAC, () => pressed);

        expect(await native.dialog.confirm('Send now?', options)).toBe(true);
        expect(invoke.mock.lastCall?.[1]).toMatchObject({ buttons: { OkCancelCustom: labels } });

        pressed = labels[1];
        expect(await native.dialog.confirm('Send now?', options)).toBe(false);
    });

    it.each(PHONES)("shows the app's own dialog on %s", async (_, userAgent) => {
        let ok = true;
        const invoke = inApp(userAgent, () => ({ ok }));

        await native.dialog.alert('Saved.', { title: 'Receipts', kind: 'warning' });
        expect(await native.dialog.confirm('Sign out?')).toBe(true);
        ok = false;
        expect(await native.dialog.confirm('Send now?', { okLabel: 'Send', cancelLabel: 'Not yet' })).toBe(false);

        // Without a `cancelLabel` the dialog has only OK.
        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport|message_dialog', { title: 'Receipts', message: 'Saved.', okLabel: undefined, cancelLabel: undefined }],
            ['plugin:lairport|message_dialog', { title: undefined, message: 'Sign out?', okLabel: undefined, cancelLabel: 'Cancel' }],
            ['plugin:lairport|message_dialog', { title: undefined, message: 'Send now?', okLabel: 'Send', cancelLabel: 'Not yet' }],
        ]);
    });

    it.each(PHONES)("shows the plugin's dialog in an app on %s without its own", async (_, userAgent) => {
        const invoke = inApp(userAgent, (command) => {
            if (command.startsWith('plugin:lairport|')) {
                throw 'lairport.message_dialog not allowed. Command not found';
            }

            return 'Ok';
        });

        await native.dialog.alert('Saved.');
        expect(await native.dialog.confirm('Sign out?')).toBe(true);
        expect(invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:lairport|message_dialog',
            'plugin:dialog|message',
            'plugin:lairport|message_dialog',
            'plugin:dialog|message',
        ]);
    });

    it.each(PHONES)('shows no second dialog on %s when the first one fails', async (_, userAgent) => {
        const invoke = inApp(userAgent, () => {
            throw 'The app has no window to show the dialog in.';
        });

        await expect(native.dialog.confirm('Sign out?')).rejects.toThrow('no window');
        await expect(native.dialog.alert('Saved.')).rejects.toThrow('no window');
        expect(invoke).toHaveBeenCalledTimes(2);
        expect(invoke).not.toHaveBeenCalledWith('plugin:dialog|message', expect.anything());
    });

    it("plays haptics through the app's own command on iOS, all but `vibrate`", async () => {
        const invoke = inApp();

        await native.haptics.impact();
        await native.haptics.impact('rigid');
        await native.haptics.success();
        await native.haptics.warning();
        await native.haptics.error();
        await native.haptics.selection();
        await native.haptics.vibrate(300);

        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport|haptic', { kind: 'impact', style: 'medium' }],
            ['plugin:lairport|haptic', { kind: 'impact', style: 'rigid' }],
            ['plugin:lairport|haptic', { kind: 'notification', style: 'success' }],
            ['plugin:lairport|haptic', { kind: 'notification', style: 'warning' }],
            ['plugin:lairport|haptic', { kind: 'notification', style: 'error' }],
            ['plugin:lairport|haptic', { kind: 'selection' }],
            ['plugin:haptics|vibrate', { duration: 300 }],
        ]);
    });

    it('plays haptics through the plugin in an older iOS app', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command.startsWith('plugin:lairport|')) {
                throw 'Command plugin:lairport|haptic not allowed by ACL';
            }
        });

        await native.haptics.impact('heavy');
        await native.haptics.success();
        await native.haptics.selection();
        expect(invoke.mock.calls.filter(([command]) => command.startsWith('plugin:haptics|'))).toEqual([
            ['plugin:haptics|impact_feedback', { style: 'heavy' }],
            ['plugin:haptics|notification_feedback', { type: 'success' }],
            ['plugin:haptics|selection_feedback', undefined],
        ]);
    });

    it('does nothing on iOS with haptics off, naming only the plugin in a debug build', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        inApp(undefined, (command) => {
            throw command === 'plugin:lairport|haptic'
                ? 'Command haptic not found. Set `haptics = true` under [plugins] in lairport.toml.'
                : 'plugin haptics not found';
        });
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'ios', debug: true };

        await native.haptics.success();
        await native.haptics.selection();
        expect(warn.mock.calls).toEqual([[expect.stringContaining('This app has no `haptics`.')]]);
        warn.mockRestore();
    });

    it('says how to enable dialogs, and opens links through the opener every app has', async () => {
        // A fresh module, which no dialog has answered yet.
        vi.resetModules();
        const { native } = await import('../src/index');
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)');
        invoke.mockRejectedValueOnce('lairport.message_dialog not allowed. Command not found');
        invoke.mockRejectedValueOnce('Command plugin:dialog|message not allowed by ACL');
        await expect(native.dialog.confirm('Sure?')).rejects.toThrow('`dialog = true` under [plugins] in lairport.toml');

        await native.opener.open('mailto:help@acme.com');
        expect(invoke).toHaveBeenLastCalledWith('plugin:opener|open_url', { url: 'mailto:help@acme.com' });
    });

    it('reads the operating system the os plugin reports', async () => {
        const invoke = inApp(undefined, (command) => (command === 'plugin:os|locale' ? 'fr-CA' : undefined));
        expect(native.os.version()).toBeNull();

        (globals.window as Record<string, unknown>).__TAURI_OS_PLUGIN_INTERNALS__ = { version: '18.2.0', arch: 'aarch64' };
        expect([native.os.version(), native.os.arch()]).toEqual(['18.2.0', 'aarch64']);
        expect(await native.os.locale()).toBe('fr-CA');
        expect(invoke).toHaveBeenCalledWith('plugin:os|locale', undefined);
    });

    it('copies and reads text on the native clipboard', async () => {
        const invoke = inApp(undefined, (command) =>
            command === 'plugin:clipboard-manager|read_text' ? 'ACME-42' : undefined,
        );

        expect(await native.clipboard.copy('ACME-42')).toBe(true);
        expect(invoke).toHaveBeenCalledWith('plugin:clipboard-manager|write_text', {
            text: 'ACME-42',
        });
        expect(await native.clipboard.read()).toBe('ACME-42');
    });

    it('invokes your own commands and returns their result', async () => {
        const invoke = inApp(undefined, () => ({ saved: true }));

        expect(await native.invoke<{ saved: boolean }>('save_draft', { id: 7 })).toEqual({ saved: true });
        expect(invoke).toHaveBeenCalledWith('save_draft', { id: 7 });
    });
});

describe('secure storage, a paid plugin', () => {
    it('keeps JSON secrets in the native plugin', async () => {
        const secrets = new Map<string, string>();
        const invoke = inApp(undefined, (command, args) => {
            const key = args?.key as string;

            if (command === 'plugin:lairport-secure-storage|put') {
                secrets.set(key, args?.value as string);
            } else if (command === 'plugin:lairport-secure-storage|forget') {
                secrets.delete(key);
            } else if (command === 'plugin:lairport-secure-storage|get') {
                return secrets.has(key) ? { value: secrets.get(key) } : {};
            }
        });

        expect(await native.secureStorage.get('token', 'none')).toBe('none');
        expect(await native.secureStorage.put('token', { value: 'abc', expires: 3 })).toBe(true);
        expect(await native.secureStorage.get('token')).toEqual({ value: 'abc', expires: 3 });
        expect(await native.secureStorage.has('token')).toBe(true);
        await native.secureStorage.put('empty', '');
        expect(await native.secureStorage.get('empty', 'fallback')).toBe('');
        secrets.set('broken', '{"value":');
        expect(await native.secureStorage.get('broken', 'fallback')).toBe('fallback');
        await native.secureStorage.forget('token');
        expect(await native.secureStorage.has('token')).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-secure-storage|put', { key: 'token', value: '{"value":"abc","expires":3}' });
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.secureStorage.get('token')).rejects.toThrow(
            'Secure storage is a paid plugin. Add `secure-storage = true` under [plugins] in lairport.toml and run `lairport sync`.',
        );
    });

    it('stores nothing outside the phone app, never falling back to localStorage', async () => {
        const setItem = vi.fn();
        globals.localStorage = { setItem, getItem: () => '"leaked"' };

        expect(await native.secureStorage.put('token', 'abc')).toBe(false);
        expect(await native.secureStorage.get('token', 'none')).toBe('none');
        expect(await native.secureStorage.has('token')).toBe(false);
        await native.secureStorage.forget('token');
        expect(setItem).not.toHaveBeenCalled();
        delete globals.localStorage;
    });
});

describe('inside the desktop app', () => {
    it('types the event of a download that ended', () => {
        const window = new EventTarget() as Window & typeof globalThis;
        const paths: Array<string | null> = [];
        window.addEventListener('lairport:download', (event) => paths.push(event.detail.path));

        const url = 'https://acme.com/invoices/7.pdf';
        const ended: DesktopDownload[] = [
            { url, path: '/home/ada/Downloads/7.pdf', success: true },
            { url, path: null, success: false },
        ];
        ended.forEach((detail) => window.dispatchEvent(new CustomEvent('lairport:download', { detail })));

        expect(paths).toEqual(['/home/ada/Downloads/7.pdf', null]);
    });

    /** Runs the page in the desktop app, which names its platform, recording every native call. */
    function onDesktop(platform: string, reply?: (command: string) => unknown) {
        const invoke = inApp('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15', reply);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform };

        return invoke;
    }

    it('opens pages in the default browser, which the opener plugin every app has can do', async () => {
        const invoke = onDesktop('macos');

        await native.browser.open('https://acme.com/terms');
        expect(invoke).toHaveBeenCalledWith('plugin:opener|open_url', { url: 'https://acme.com/terms' });
        expect(invoke).not.toHaveBeenCalledWith('plugin:lairport-browser|open', expect.anything());
    });

    it('takes the platform the app names over its user agent', () => {
        onDesktop('macos');
        expect(native.platform()).toBe('macos');
        expect(native.isDesktop()).toBe(true);

        onDesktop('ios');
        expect(native.isDesktop()).toBe(false);
    });

    it('tells the desktops apart by user agent in apps synced before they named it', () => {
        inApp('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Edg/131.0');
        expect(native.platform()).toBe('windows');

        inApp('Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        expect(native.platform()).toBe('linux');

        inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        expect(native.platform()).toBe('macos');

        // iPadOS says Macintosh as well, but has a touch screen.
        inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        (globals.navigator as Record<string, unknown>).maxTouchPoints = 5;
        expect(native.platform()).toBe('ios');
    });

    it('skips the phone-only plugins, which the desktop app leaves out', async () => {
        const invoke = onDesktop('windows');

        await native.haptics.success();
        await native.haptics.vibrate(200);
        expect(await native.biometrics.method()).toBeNull();
        expect(await native.biometrics.available()).toBe(false);
        expect(await native.biometrics.authenticate('Delete the receipt')).toBe(false);
        expect(await native.scanner.scan()).toBeNull();
        await native.scanner.cancel();

        expect(invoke).not.toHaveBeenCalled();
    });

    it('watches the location with the WebView until stopped', () => {
        onDesktop('linux');
        const clearWatch = vi.fn();
        let moved: (position: unknown) => void = () => {};
        (globals.navigator as Record<string, unknown>).geolocation = {
            watchPosition: (found: (position: unknown) => void) => ((moved = found), 4),
            clearWatch,
        };
        const seen: unknown[] = [];

        const stop = native.location.watch((here) => seen.push(here));
        moved({ coords: { latitude: 51.5, longitude: -0.12, accuracy: 20, altitude: null } });
        stop();

        expect(seen).toEqual([{ latitude: 51.5, longitude: -0.12, accuracy: 20 }]);
        expect(clearWatch).toHaveBeenCalledWith(4);
    });

    it('finds the location with the WebView, and keeps storage in the native store', async () => {
        const invoke = onDesktop('linux', (command) => (command === 'plugin:store|load' ? 3 : ['dark', true]));
        (globals.navigator as Record<string, unknown>).geolocation = {
            getCurrentPosition: (found: (position: unknown) => void) =>
                found({ coords: { latitude: 51.5, longitude: -0.12, accuracy: 20, altitude: null } }),
        };

        expect(await native.location.current()).toEqual({ latitude: 51.5, longitude: -0.12, accuracy: 20 });
        expect(await native.storage.get('theme')).toBe('dark');
        expect(invoke).toHaveBeenCalledWith('plugin:store|get', expect.objectContaining({ key: 'theme' }));
    });
});

describe('web APIs the app and browsers share', () => {
    it("uses the browser's alert and confirm, and opens links where a browser would", async () => {
        const open = vi.fn();
        const location = { href: '' };
        globals.window = { alert: vi.fn(), confirm: vi.fn(() => true), open, location };
        globals.navigator = { userAgent: '', language: 'en-GB' };

        await native.dialog.alert('Saved.');
        expect((globals.window as { alert: unknown }).alert).toHaveBeenCalledWith('Saved.');
        expect(await native.dialog.confirm('Sign out?', { okLabel: 'Sign out' })).toBe(true);

        await native.opener.open('https://acme.com/help');
        expect(open).toHaveBeenCalledWith('https://acme.com/help', '_blank', 'noopener');
        // A mail link goes to the mail app rather than an empty tab.
        await native.opener.open('mailto:help@acme.com');
        expect(location.href).toBe('mailto:help@acme.com');
        expect(open).toHaveBeenCalledTimes(1);

        expect([native.os.version(), native.os.arch(), await native.os.locale()]).toEqual([null, null, 'en-GB']);
    });

    it('confirms nothing during server-side rendering', async () => {
        expect(await native.dialog.confirm('Sure?')).toBe(false);
        await native.dialog.alert('Hi');
        await native.opener.open('https://acme.com');
        expect(await native.os.locale()).toBeNull();
    });

    it('opens in-app browser pages in a new tab in a browser', async () => {
        const open = vi.fn();
        globals.window = { open };

        await native.browser.open('https://acme.com/terms');
        expect(open).toHaveBeenCalledWith('https://acme.com/terms', '_blank', 'noopener');
    });

    it.each([
        ['on a phone', 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)'],
        ['on the desktop', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15'],
        ['in a browser', null],
    ])('opens only http and https pages %s', async (_, userAgent) => {
        const open = vi.fn();
        const invoke = userAgent === null ? undefined : inApp(userAgent);
        globals.window = { ...(globals.window as object), open };
        globals.location = new URL('https://acme.com/orders');

        for (const url of ['javascript:alert(1)', ' JavaScript:alert(1)', 'file:///etc/hosts', 'mailto:help@acme.com', 'https://']) {
            await expect(native.browser.open(url)).rejects.toThrow(`opens http and https pages, not "${url}".`);
        }
        delete globals.location;

        expect(open).not.toHaveBeenCalled();
        expect(invoke?.mock.calls ?? []).toEqual([]);
    });

    it('keeps one install ID in a browser, and has no model or flashlight', async () => {
        const items = new Map<string, string>();
        globals.localStorage = { getItem: (key: string) => items.get(key) ?? null, setItem: (key: string, value: string) => items.set(key, value) };

        const id = await native.device.installId();
        expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
        expect(await native.device.installId()).toBe(id);
        expect(await native.device.model()).toBeNull();
        expect(await native.device.battery()).toBeNull();
        expect(await native.device.flashlight(true)).toBe(false);
        delete globals.localStorage;
    });

    it('resolves a review request without asking anything in a browser or the desktop app', async () => {
        await expect(native.review.request()).resolves.toBeUndefined();

        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15');
        await expect(native.review.request()).resolves.toBeUndefined();
        expect(invoke).not.toHaveBeenCalled();
    });

    it('hides the keyboard in a browser by taking the focus off the field', async () => {
        const blur = vi.fn();
        globals.document = { activeElement: { blur } };

        await native.keyboard.hide();
        expect(blur).toHaveBeenCalled();
        expect(native.keyboard.onChange(() => {})).toBeTypeOf('function');
        delete globals.document;
    });

    it('keeps storage in localStorage in a browser', async () => {
        const items = new Map<string, string>();
        globals.localStorage = {
            getItem: (key: string) => items.get(key) ?? null,
            setItem: (key: string, value: string) => items.set(key, value),
            removeItem: (key: string) => items.delete(key),
        };

        await native.storage.put('draft', { body: 'Hi' });
        expect(items.get('draft')).toBe('{"body":"Hi"}');
        expect(await native.storage.get('draft')).toEqual({ body: 'Hi' });
        await native.storage.forget('draft');
        expect(await native.storage.has('draft')).toBe(false);
        // A value another script stored isn't JSON, and reads as missing.
        items.set('theme', 'dark');
        expect(await native.storage.get('theme', 'light')).toBe('light');
        delete globals.localStorage;
    });

    it('reports the connection and each change to it', () => {
        const listeners = new Map<string, () => void>();
        globals.window = {
            addEventListener: (event: string, listener: () => void) => listeners.set(event, listener),
            removeEventListener: (event: string) => listeners.delete(event),
        };
        globals.navigator = { userAgent: '', onLine: false };

        expect(native.network.online()).toBe(false);
        const changes: boolean[] = [];
        const stop = native.network.onChange((online) => changes.push(online));
        listeners.get('online')?.();
        listeners.get('offline')?.();
        expect(changes).toEqual([true, false]);
        stop();
        expect(listeners.size).toBe(0);
    });

    it('shares through the share sheet, resolving false when the user cancels', async () => {
        const share = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('AbortError'));
        globals.navigator = { userAgent: '', share };

        expect(await native.share({ title: 'Acme', url: 'https://acme.com' })).toBe(true);
        expect(share).toHaveBeenCalledWith({
            title: 'Acme',
            url: 'https://acme.com',
        });
        expect(await native.share({ url: 'https://acme.com' })).toBe(false);
    });

    it('shares files only where the browser can, so the whole share is not refused', async () => {
        const share = vi.fn().mockResolvedValue(undefined);
        const photo = new File(['x'], 'photo.jpg', { type: 'image/jpeg' });
        globals.navigator = { userAgent: '', share, canShare: () => false };

        expect(await native.share({ files: [photo] })).toBe(false);
        expect(share).not.toHaveBeenCalled();

        globals.navigator = { userAgent: '', share, canShare: () => true };
        expect(await native.share({ files: [photo] })).toBe(true);
        expect(share).toHaveBeenCalledWith({ files: [photo] });
    });

    it('sends notifications only once the user allows them', async () => {
        const shown: unknown[] = [];
        class FakeNotification {
            static permission = 'default';
            static requestPermission = vi.fn(async () => {
                FakeNotification.permission = 'granted';
                return 'granted';
            });
            constructor(title: string, options: unknown) {
                shown.push([title, options]);
            }
        }
        globals.Notification = FakeNotification;

        native.notifications.send('Too early');
        expect(shown).toEqual([]);

        expect(await native.notifications.requestPermission()).toBe(true);
        native.notifications.send('Order shipped', { body: 'Arrives Friday.' });
        expect(shown).toEqual([['Order shipped', { body: 'Arrives Friday.' }]]);
    });
});

it('gives React and Vue components the same API', () => {
    expect(useReactNative()).toBe(native);
    expect(useVueNative()).toBe(native);
});

describe('push notifications', () => {
    it('shows local notifications through the push plugin, which has no web Notification', async () => {
        let allowed: boolean | null = null;
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            ({
                'plugin:notifications|is_permission_granted': allowed,
                'plugin:notifications|request_permission': 'granted',
            })[command],
        );
        const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

        native.notifications.send('Too early');
        await settle();
        expect(invoke).not.toHaveBeenCalledWith('plugin:notifications|notify', expect.anything());

        // The user allowed them on an earlier launch: sending works without asking first.
        allowed = true;
        native.notifications.send('Order shipped', { body: 'Arrives Friday.' });
        await settle();
        expect(invoke).toHaveBeenCalledWith('plugin:notifications|notify', {
            options: { title: 'Order shipped', body: 'Arrives Friday.', icon: 'ic_notification' },
        });
        expect(native.notifications.granted()).toBe(true);
    });

    it('hands taps and pushes that arrive in the open app to their callbacks', async () => {
        // A fresh module, as on a fresh launch, which hasn't listened for taps yet.
        vi.resetModules();
        const { native } = await import('../src/index');
        inApp('Mozilla/5.0 (Linux; Android 14)');
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) - 1;
        const invoke = window.__TAURI_INTERNALS__.invoke as ReturnType<typeof vi.fn>;
        const assign = vi.fn();
        globals.location = { href: 'https://acme.com/dashboard', origin: 'https://acme.com', assign };

        const tapped: unknown[] = [];
        const received: unknown[] = [];
        const stopTaps = native.push.onTap((notification) => tapped.push(notification));
        native.push.onReceive((notification) => received.push(notification));
        await new Promise((resolve) => setTimeout(resolve, 0));
        const events = invoke.mock.calls
            .filter(([command]) => command === 'plugin:notifications|register_listener')
            .map(([, args]) => (args as { event: string }).event);
        expect(events).toEqual(['notificationClicked', 'push-message']);

        const [tap, push] = [callbacks[events.indexOf('notificationClicked')], callbacks[events.indexOf('push-message')]];
        tap({ message: { id: 1, data: { url: '/orders/42' } }, index: 0 });
        push({ message: { title: 'Shipped', body: 'Arrives Friday.', data: { order: '42' } }, index: 0 });
        expect(tapped).toEqual([{ title: undefined, body: undefined, data: { url: '/orders/42' } }]);
        expect(received).toEqual([{ title: 'Shipped', body: 'Arrives Friday.', data: { order: '42' } }]);
        expect(assign).not.toHaveBeenCalled();

        // With no tap callbacks left, a tap opens its page again.
        stopTaps();
        tap({ message: { id: 2, data: { url: '/orders/43' } }, index: 1 });
        expect(assign.mock.calls).toEqual([['/orders/43']]);
        delete globals.location;
    });

    it('returns the token once the user allows them, and a tapped notification opens its page', async () => {
        expect(await native.push.register()).toBeNull();

        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            ({
                'plugin:notifications|is_permission_granted': null,
                'plugin:notifications|request_permission': 'granted',
                'plugin:notifications|register_for_push_notifications': 'fcm-token',
            })[command],
        );
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) - 1;
        const assign = vi.fn();
        globals.location = { href: 'https://acme.com/dashboard', origin: 'https://acme.com', assign };

        expect(await native.push.register()).toEqual({ token: 'fcm-token', platform: 'android' });
        expect(invoke).toHaveBeenCalledWith('plugin:notifications|register_listener', {
            event: 'notificationClicked',
            handler: '__CHANNEL__:0',
        });
        expect(invoke).toHaveBeenCalledWith('plugin:notifications|set_click_listener_active', { active: true });

        callbacks[0]({ message: { id: 1, data: { url: '/orders/42' } }, index: 0 });
        callbacks[0]({ message: { id: 2, data: { url: 'https://evil.example/phish' } }, index: 1 });
        callbacks[0]({ message: { id: 3 }, index: 2 });
        expect(assign.mock.calls).toEqual([['/orders/42']]);

        // Registering again, as on the next launch, doesn't ask again (Android never answers a
        // request for a granted permission) and doesn't open a page twice per tap.
        invoke.mockImplementation(async (command: string) =>
            command === 'plugin:notifications|is_permission_granted' ? true : 'fcm-token',
        );
        invoke.mockClear();
        expect(await native.push.register()).toEqual({ token: 'fcm-token', platform: 'android' });
        expect(invoke).not.toHaveBeenCalledWith('plugin:notifications|request_permission', undefined);
        expect(callbacks).toHaveLength(1);
        delete globals.location;
    });

    describe('without an answer from the push service', () => {
        /** A promise that the test settles. */
        function settling() {
            let resolve!: (value: string) => void;
            let reject!: (error: unknown) => void;
            const promise = new Promise<string>((...settle) => ([resolve, reject] = settle));

            return { promise, resolve, reject };
        }

        /** An app whose registrations answer when the test settles them. */
        function registering(allow: () => unknown = () => 'granted') {
            const registrations: ReturnType<typeof settling>[] = [];
            const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) => {
                if (command.endsWith('|request_permission')) {
                    return allow();
                }

                if (command.endsWith('|register_for_push_notifications')) {
                    registrations.push(settling());

                    return registrations.at(-1)!.promise;
                }
            });
            (globals.window as Record<string, Record<string, unknown>>).__TAURI_INTERNALS__.transformCallback = () => 0;

            return { invoke, registrations };
        }

        beforeEach(() => void vi.useFakeTimers());
        afterEach(() => void vi.useRealTimers());

        it('rejects after 15 seconds, ignores a late answer, and can register again', async () => {
            const { registrations } = registering();
            const failed = vi.fn();
            native.push.register().catch(failed);

            await vi.advanceTimersByTimeAsync(14_999);
            expect(failed).not.toHaveBeenCalled();
            await vi.advanceTimersByTimeAsync(1);
            expect(failed).toHaveBeenCalledOnce();
            const error = failed.mock.calls[0][0];
            expect(error).toBeInstanceOf(PushError);
            expect(error).toBeInstanceOf(NativeError);
            expect(error).toMatchObject({ name: 'PushError', code: 'timeout', plugin: 'push-notifications' });

            const again = native.push.register();
            await vi.advanceTimersByTimeAsync(0);
            registrations[0].reject('Timeout waiting for device token');
            registrations[1].resolve('fcm-token');
            expect(await again).toEqual({ token: 'fcm-token', platform: 'android' });
            expect(vi.getTimerCount()).toBe(0);
        });

        it('waits as long as the user takes to allow notifications', async () => {
            const permission = settling();
            const { registrations } = registering(() => permission.promise);
            const settled = vi.fn();
            const token = native.push.register();
            token.then(settled, settled);

            await vi.advanceTimersByTimeAsync(60_000);
            expect(settled).not.toHaveBeenCalled();

            permission.resolve('granted');
            await vi.advanceTimersByTimeAsync(0);
            registrations[0].resolve('fcm-token');
            expect(await token).toEqual({ token: 'fcm-token', platform: 'android' });
        });
    });

    it('returns null when the user says no', async () => {
        inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            command === 'plugin:notifications|request_permission' ? 'denied' : command.endsWith('is_permission_granted') ? false : 'unexpected',
        );
        expect(await native.push.register()).toBeNull();
    });

    describe('sent to the server with registerWith', () => {
        const headers = (init: RequestInit) => init.headers as Record<string, string>;

        /** An Android app that may show notifications, on a page of acme.com whose server answers with `reply`. */
        function registering(reply: (init: RequestInit) => Response, allowed = true) {
            inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
                ({
                    'plugin:notifications|is_permission_granted': allowed,
                    'plugin:notifications|request_permission': 'denied',
                    'plugin:notifications|register_for_push_notifications': 'fcm-token',
                })[command],
            );
            (globals.window as Record<string, Record<string, unknown>>).__TAURI_INTERNALS__.transformCallback = () => 0;
            const cookies = { cookie: 'theme=dark; XSRF-TOKEN=old%3D' };
            globals.document = cookies;
            globals.location = new URL('https://acme.com/dashboard');
            const fetch = vi.fn(async (_url: string, init: RequestInit) => reply(init));
            vi.stubGlobal('fetch', fetch);

            return { cookies, fetch };
        }

        afterEach(() => {
            vi.unstubAllGlobals();
            delete globals.location;
        });

        it('posts the token with the session and the CSRF token', async () => {
            const { fetch } = registering(() => new Response(null, { status: 204 }));

            expect(await native.push.registerWith('/devices')).toEqual({ token: 'fcm-token', platform: 'android' });

            expect(fetch).toHaveBeenCalledTimes(1);
            const [url, init] = fetch.mock.calls[0];
            expect(url).toBe('/devices');
            expect(init).toMatchObject({ method: 'POST', credentials: 'same-origin' });
            expect(JSON.parse(init.body as string)).toEqual({ token: 'fcm-token', platform: 'android' });
            // The headers of the offline requests stay out.
            expect(headers(init)).toEqual({
                Accept: 'application/json',
                'Content-Type': 'application/json',
                'X-Requested-With': 'XMLHttpRequest',
                'X-XSRF-TOKEN': 'old=',
            });
        });

        it('fetches a new CSRF token after a mismatch and posts once more', async () => {
            const mismatch = () => new Response('{}', { status: 403, headers: { 'X-CSRF-Error': 'token-mismatch' } });
            const { cookies, fetch } = registering((init) => {
                if (init.method === 'GET') {
                    cookies.cookie = 'XSRF-TOKEN=new';

                    return new Response('<html>');
                }

                return headers(init)['X-XSRF-TOKEN'] === 'new' ? new Response(null, { status: 204 }) : mismatch();
            });

            expect(await native.push.registerWith('/devices')).toMatchObject({ token: 'fcm-token' });
            expect(fetch.mock.calls.map(([url, init]) => `${init.method} ${url}`)).toEqual([
                'POST /devices',
                'GET https://acme.com/',
                'POST /devices',
            ]);

            fetch.mockClear();
            fetch.mockImplementation(async () => mismatch());
            await expect(native.push.registerWith('/devices')).rejects.toMatchObject({ code: 'refused' });
            expect(fetch).toHaveBeenCalledTimes(3);
        });

        it('rejects with the status when the server refuses the token', async () => {
            const { fetch } = registering(() => new Response('{"errors":{}}', { status: 422 }));

            const error = await native.push.registerWith('/devices').catch((error) => error);

            expect(error).toBeInstanceOf(NativeError);
            expect(error).toMatchObject({ code: 'refused', plugin: 'push-notifications' });
            expect(error.message).toContain('answered POST /devices with 422');
            expect(fetch).toHaveBeenCalledTimes(1);
        });

        it('rejects a redirect, which may lead to the login page', async () => {
            // What `fetch` gives for a redirect it may not follow.
            registering(() => ({ type: 'opaqueredirect', status: 0, ok: false, headers: new Headers() }) as Response);

            await expect(native.push.registerWith('/devices')).rejects.toThrow('answered POST /devices with a redirect');
        });

        it('sends nothing when the user says no, or in a browser', async () => {
            const { fetch } = registering(() => new Response(), false);
            expect(await native.push.registerWith('/devices')).toBeNull();

            delete globals.window;
            expect(await native.push.registerWith('/devices')).toBeNull();
            expect(fetch).not.toHaveBeenCalled();
        });
    });
});

describe('native chrome, from the native prop', () => {
    it('is none in a browser', () => {
        expect(nativeChrome({ is_app: false })).toEqual({ header: false, tabs: false, actions: false });
        expect(nativeChrome(undefined)).toEqual({ header: false, tabs: false, actions: false });
    });

    it('is the tab bar alone in apps that do not report their chrome', () => {
        expect(nativeChrome({ is_app: true, platform: 'android' })).toEqual({ header: false, tabs: true, actions: false });
    });

    it('is what the app reports when it does', () => {
        expect(nativeChrome({ is_app: true, chrome: { header: true, tabs: true, actions: true } }).actions).toBe(true);
        expect(nativeChrome({ is_app: true, chrome: { header: true, tabs: false } })).toEqual({ header: true, tabs: false, actions: false });
    });
});

describe('native.privacyScreen', () => {
    it('does nothing outside the app, where nothing is locked', async () => {
        expect(await native.privacyScreen.status()).toEqual({ enabled: false, lockAfter: 0, lockAfterIdle: 0, locked: false });
        expect(await native.privacyScreen.unlock()).toBe(true);
        await native.privacyScreen.enable();
    });

    it('sends whole seconds to the plugin and hears when the app locks', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            command === 'plugin:lairport-privacy-screen|unlock' ? { unlocked: false } : undefined,
        );
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) - 1;

        await native.privacyScreen.enable();
        await native.privacyScreen.lockAfter(90.4);
        await native.privacyScreen.lockAfter(-5);
        await native.privacyScreen.lockAfter(null);
        await native.privacyScreen.lockAfterIdle(299.6);
        await native.privacyScreen.lockAfterIdle(null);
        expect(invoke.mock.calls.filter(([command]) => command === 'plugin:lairport-privacy-screen|configure').map(([, args]) => args)).toEqual([
            { enabled: true },
            { lockAfter: 90 },
            { lockAfter: 0 },
            { lockAfter: 0 },
            { lockAfterIdle: 300 },
            { lockAfterIdle: 0 },
        ]);

        // A cancelled prompt leaves the app locked.
        expect(await native.privacyScreen.unlock('Unlock Acme')).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-privacy-screen|unlock', { reason: 'Unlock Acme' });

        const locked = vi.fn();
        const alsoLocked = vi.fn();
        const stop = native.privacyScreen.onLock(locked);
        native.privacyScreen.onLock(alsoLocked);
        const registered = invoke.mock.calls.filter(([command]) => command === 'plugin:lairport-privacy-screen|register_listener');
        expect(registered.map(([, args]) => args)).toEqual([{ event: 'lock', handler: '__CHANNEL__:0' }]);
        callbacks[0]({ message: { enabled: true, lockAfter: 90, locked: true }, index: 0 });
        expect(locked).toHaveBeenCalledWith({ enabled: true, lockAfter: 90, locked: true });

        // After stopping, only the other callback hears the next lock.
        stop();
        callbacks[0]({ message: { enabled: true, lockAfter: 90, locked: true }, index: 1 });
        expect(locked).toHaveBeenCalledTimes(1);
        expect(alsoLocked).toHaveBeenCalledTimes(2);
    });
});

describe('native.app', () => {
    it('asks the Back handlers last added first, until one takes the Back', () => {
        inApp('Mozilla/5.0 (Linux; Android 14)');
        const back = () => (globals.window as { __lairportBack: () => boolean }).__lairportBack();
        const taken: string[] = [];
        let menuOpen = true;

        const stopPage = native.app.onBack(() => {
            taken.push('page');
        });
        const stopMenu = native.app.onBack(() => {
            taken.push('menu');
            if (menuOpen) {
                menuOpen = false;

                return true;
            }
        });
        native.app.onBack(() => {
            throw new Error('broken handler');
        });
        const error = vi.spyOn(console, 'error').mockImplementation(() => {});

        // The menu closes and the app stays; then, with it closed, the app goes back.
        expect(back()).toBe(true);
        expect(back()).toBe(false);
        expect(taken).toEqual(['menu', 'menu', 'page']);
        expect(error).toHaveBeenCalledTimes(2);

        stopMenu();
        stopPage();
        menuOpen = true;
        expect(back()).toBe(false);
        expect(taken).toEqual(['menu', 'menu', 'page']);
        error.mockRestore();
    });

    it('hears the app leave and come back from the app\'s own plugin', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)');
        const callbacks: Array<(raw: unknown) => void> = [];
        const window = globals.window as Record<string, Record<string, unknown>>;
        window.__TAURI_INTERNALS__.transformCallback = (callback: (raw: unknown) => void) => callbacks.push(callback) - 1;

        const paused = vi.fn();
        const resumed = vi.fn();
        native.app.onPause(paused);
        const stop = native.app.onResume(resumed);
        await Promise.resolve();
        expect(invoke.mock.calls.map(([, args]) => args)).toEqual([
            { event: 'pause', handler: '__CHANNEL__:0' },
            { event: 'resume', handler: '__CHANNEL__:1' },
        ]);
        expect(invoke.mock.calls.every(([command]) => command === 'plugin:lairport|register_listener')).toBe(true);

        callbacks[0]({ message: {}, index: 0 });
        expect(paused).toHaveBeenCalledTimes(1);
        expect(resumed).not.toHaveBeenCalled();
        stop();
        callbacks[1]({ message: {}, index: 0 });
        expect(resumed).not.toHaveBeenCalled();
    });
});

describe('toasts, action sheets, and the screen lock', () => {
    it('shows the native toast, sheet, and lock on phones', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command, args) => {
            if (command === 'plugin:lairport|action_sheet') {
                return (args?.title as string) === 'Cancelled' ? {} : { index: 2 };
            }
        });

        await native.toast('Receipt saved');
        await native.toast('Uploaded', { duration: 'long' });
        const actions = ['Share', 'Duplicate', { label: 'Delete', destructive: true }];
        expect(await native.dialog.actionSheet({ title: 'Receipt', actions })).toBe('Delete');
        expect(await native.dialog.actionSheet({ title: 'Cancelled', actions })).toBeNull();
        await native.screen.lock('landscape');
        await native.screen.unlock();

        expect(invoke.mock.calls.slice(0, 3)).toEqual([
            ['plugin:lairport|toast', { message: 'Receipt saved', duration: 'short' }],
            ['plugin:lairport|toast', { message: 'Uploaded', duration: 'long' }],
            [
                'plugin:lairport|action_sheet',
                {
                    title: 'Receipt',
                    message: undefined,
                    actions: [
                        { label: 'Share', destructive: false },
                        { label: 'Duplicate', destructive: false },
                        { label: 'Delete', destructive: true },
                    ],
                    cancelLabel: undefined,
                },
            ],
        ]);
        expect(invoke.mock.calls.slice(4)).toEqual([
            ['plugin:lairport|lock_orientation', { orientation: 'landscape' }],
            ['plugin:lairport|lock_orientation', {}],
        ]);
    });

    it('shows the toast in the page in an app older than the page', async () => {
        const body = fakePage();
        inApp('Mozilla/5.0 (Linux; Android 14)', () => {
            throw 'lairport.toast not allowed. Command not found';
        });

        await native.toast('Saved');
        expect(body.map((element) => [element.attributes, element.textContent])).toEqual([
            [{ role: 'status', 'data-lairport-toast': '' }, 'Saved'],
        ]);
    });

    it('does nothing native in the desktop app or outside the app', async () => {
        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)');

        await native.screen.lock('portrait');
        await native.screen.unlock();
        expect(invoke).not.toHaveBeenCalled();

        delete globals.window;
        expect(await native.dialog.actionSheet({ actions: ['Share'] })).toBeNull();
        await native.toast('Saved');
    });
});

describe('native.screen.keepAwake', () => {
    /** Stands in for the WebView's or browser's own wake lock, listing the locks it gave out. */
    function withWakeLock(request?: () => Promise<unknown>) {
        const locks: { released: boolean }[] = [];
        const listeners = new Set<() => void>();
        const give = async () => {
            const lock = { released: false, release: async () => void (lock.released = true) };
            locks.push(lock);

            return lock;
        };
        const asked = vi.fn(request ?? give);
        (globals.navigator as Record<string, unknown>).wakeLock = { request: asked };
        const document = {
            visibilityState: 'visible',
            addEventListener: (_: string, listener: () => void) => listeners.add(listener),
            removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
        };
        globals.document = document;
        const turn = async (state: string) => {
            document.visibilityState = state;
            listeners.forEach((listener) => listener());
            await new Promise((resolve) => setTimeout(resolve, 0));
        };

        return { locks, asked, turn, held: () => locks.filter((lock) => !lock.released).length };
    }

    afterEach(async () => {
        await native.screen.allowSleep();
    });

    it.each(['Mozilla/5.0 (Linux; Android 14)', undefined])('asks the phone app', async (agent) => {
        const invoke = inApp(agent);
        const { asked } = withWakeLock();

        await native.screen.keepAwake();
        await native.screen.allowSleep();
        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport|keep_awake', { on: true }],
            ['plugin:lairport|keep_awake', { on: false }],
        ]);
        expect(asked).not.toHaveBeenCalled();
    });

    it('asks the phone app again when WebKit takes the page back from its cache, until `allowSleep`', async () => {
        const invoke = inApp('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)');
        const page = new EventTarget();
        Object.assign(globals.window as object, {
            addEventListener: page.addEventListener.bind(page),
            removeEventListener: page.removeEventListener.bind(page),
        });
        const show = (persisted: boolean) => page.dispatchEvent(Object.assign(new Event('pageshow'), { persisted }));
        const asked = () => invoke.mock.calls.map(([, args]) => (args as unknown as { on: boolean }).on);

        await native.screen.keepAwake();
        await native.screen.keepAwake();
        show(false);
        expect(asked()).toEqual([true, true]);
        show(true);
        expect(asked()).toEqual([true, true, true]);

        await native.screen.allowSleep();
        show(true);
        expect(asked()).toEqual([true, true, true, false]);
    });

    it('does nothing in an app older than the command', async () => {
        inApp('Mozilla/5.0 (Linux; Android 14)').mockImplementation(async () => {
            throw 'lairport.keep_awake not allowed. Command not found';
        });

        await native.screen.keepAwake();
        await native.screen.allowSleep();
    });

    it.each(['a browser', 'the desktop app'])("uses the page's wake lock in %s", async (where) => {
        const invoke = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)');
        if (where === 'a browser') {
            globals.window = {};
        }
        const { asked, held } = withWakeLock();

        await native.screen.keepAwake();
        await native.screen.keepAwake();
        expect(asked).toHaveBeenCalledWith('screen');
        expect(held()).toBe(1);

        await native.screen.allowSleep();
        expect(held()).toBe(0);
        expect(invoke).not.toHaveBeenCalled();
    });

    it('takes the lock again when the user comes back to the page, until `allowSleep`', async () => {
        globals.navigator = {};
        const { locks, turn, held } = withWakeLock();
        await native.screen.keepAwake();

        // The browser lets go of the lock when the page is hidden.
        locks[0].released = true;
        await turn('hidden');
        expect(held()).toBe(0);
        await turn('visible');
        expect(held()).toBe(1);

        await native.screen.allowSleep();
        await turn('visible');
        expect(held()).toBe(0);
    });

    it('lets go of a lock that arrives after `allowSleep`', async () => {
        globals.navigator = {};
        const { held, locks } = withWakeLock();

        const awake = native.screen.keepAwake();
        await native.screen.allowSleep();
        await awake;
        expect(locks).toHaveLength(1);
        expect(held()).toBe(0);
    });

    it('does nothing where the page has no wake lock, or may not take it', async () => {
        await native.screen.keepAwake();
        await native.screen.allowSleep();

        globals.navigator = {};
        const { asked } = withWakeLock(() => Promise.reject(new Error('The battery is low.')));
        await native.screen.keepAwake();
        expect(asked).toHaveBeenCalledOnce();
    });
});

it('tells phones from the desktop app', () => {
    expect(native.isMobile()).toBe(false);
    inApp('Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android)');
    expect(native.isMobile()).toBe(true);
    expect(native.isDesktop()).toBe(false);
});

describe('setTheme', () => {
    it('hands the app the Appearance setting on phones, and does nothing on the desktop or the web', async () => {
        const invoke = inApp();
        await native.setTheme('dark');
        expect(invoke).toHaveBeenCalledWith('plugin:lairport|set_theme', { theme: 'dark' });

        const desktop = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'macos' };
        await native.setTheme('light');
        expect(desktop).not.toHaveBeenCalled();

        delete globals.window;
        await expect(native.setTheme('system')).resolves.toBeUndefined();
    });
});

describe('Vue layout helpers', () => {
    it('show AppOnly and WebOnly from the page prop, and follow the chrome as the page changes', async () => {
        const { reactive, createSSRApp, h, nextTick } = await import('vue');
        const { renderToString } = await import('vue/server-renderer');
        const page = reactive({ props: {} as Record<string, unknown> });
        vi.resetModules();
        vi.doMock('@inertiajs/vue3', () => ({ router: { visit: vi.fn() }, usePage: () => page }));
        const { AppOnly, WebOnly, useNativeChrome } = await import('../src/vue');

        const render = async (app: ReturnType<typeof createSSRApp>) => (await renderToString(app)).replace(/<!--.*?-->/g, '');
        let chrome: ReturnType<typeof useNativeChrome> | undefined;
        const layout = () =>
            createSSRApp({
                setup() {
                    chrome = useNativeChrome();

                    return () => [h(AppOnly, () => 'Log out'), h(WebOnly, () => 'Sidebar')];
                },
            });

        expect(await render(layout())).toBe('Sidebar');
        expect(chrome?.value).toEqual({ header: false, tabs: false, actions: false });

        page.props = { native: { is_app: true, chrome: { header: true, tabs: false } } };
        expect(await render(layout())).toBe('Log out');
        expect(chrome?.value).toEqual({ header: true, tabs: false, actions: false });

        // The 0.4 name, `mobile`, is no longer read.
        page.props = { mobile: { is_app: true } };
        await nextTick();
        expect(chrome?.value).toEqual({ header: false, tabs: false, actions: false });
        expect(await render(layout())).toBe('Sidebar');
        vi.doUnmock('@inertiajs/vue3');
    });
});
