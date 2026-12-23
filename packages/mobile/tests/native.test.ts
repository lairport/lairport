import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { MediaError, MicrophoneError, native, nativeChrome } from '../src/index';
import { useNative as useReactNative } from '../src/react';
import { useNative as useVueNative } from '../src/vue';
import { fakePage, globals, inApp, notInApp } from './helpers';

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
        const invoke = inApp();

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

    it('authenticates with biometrics, resolving false when the user cancels', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: true, biometryType: 2 };
            }
        });

        expect(await native.biometrics.available()).toBe(true);
        expect(await native.biometrics.method()).toBe('face');
        expect(await native.biometrics.authenticate('Unlock Acme')).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: true,
        });
        await native.biometrics.authenticate('Unlock Acme', { allowDeviceCredential: false });
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: false,
        });

        invoke.mockRejectedValueOnce({
            message: 'User canceled',
            code: 'userCancel',
        });
        expect(await native.biometrics.authenticate('Unlock Acme')).toBe(false);
    });

    it('offers the passcode on an Android phone with a PIN but no fingerprint', async () => {
        const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
        let secure = true;
        inApp(android, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode: 'biometryNotEnrolled' };
            }
            if (command === 'plugin:lairport|device_secure') {
                return { secure };
            }
        });

        expect(await native.biometrics.method()).toBe('passcode');
        expect(await native.biometrics.available()).toBe(true);

        secure = false;
        expect(await native.biometrics.method()).toBeNull();
        expect(await native.biometrics.available()).toBe(false);
    });

    it('reads a missing passcode from the iOS biometric status', async () => {
        let errorCode = 'biometryNotEnrolled';
        inApp(undefined, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode };
            }
        });

        expect(await native.biometrics.method()).toBe('passcode');
        errorCode = 'passcodeNotSet';
        expect(await native.biometrics.method()).toBeNull();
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
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-share|share', {
            share: {
                title: 'Receipt',
                text: undefined,
                url: 'https://acme.com/receipts/42',
                files: [{ name: 'Receipt 42.pdf', type: 'application/pdf', data: 'AP8lUA==' }],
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

        // Stopped before the plugin's watch started: it's cleared as soon as it starts.
        native.location.watch(() => {})();
        await tick();
        expect(invoke).toHaveBeenLastCalledWith('plugin:geolocation|clear_watch', { channelId: 8 });
    });

    it('scans in a window behind the page by default, and resolves null when cancelled', async () => {
        let camera = 'denied';
        const invoke = inApp(undefined, (command) =>
            command.endsWith('permissions') ? { camera } : { content: 'ACME-42', format: 'QR_CODE' },
        );

        // Without the camera, it asks once and gives up instead of failing inside the plugin.
        expect(await native.scanner.scan()).toBeNull();
        expect(invoke).toHaveBeenLastCalledWith('plugin:barcode-scanner|request_permissions', undefined);

        camera = 'granted';

        expect(await native.scanner.scan()).toBe('ACME-42');
        expect(invoke).toHaveBeenLastCalledWith('plugin:barcode-scanner|scan', {
            windowed: true,
            cameraDirection: 'back',
        });

        invoke.mockRejectedValueOnce('cancelled');
        expect(await native.scanner.scan({ windowed: false })).toBeNull();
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

    it('downloads into the documents folder, reporting progress as the plugin sends it', async () => {
        let channel: (raw: unknown) => void = () => {};
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 wv', (command, args) => {
            if (command === 'plugin:path|resolve_directory') {
                return `/data/user/0/app.acme/files/Documents/${args?.path}`;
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

        expect(invoke).toHaveBeenCalledWith('plugin:path|resolve_directory', { directory: 6, path: 'march 2026.pdf' });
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
        const invoke = inApp(undefined, (command, args) => (command === 'plugin:path|resolve_directory' ? `/docs/${args?.path}` : undefined));
        (globals.window as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };

        await native.files.download('https://acme.com/files/..%2F..%2Fsecrets');
        await native.files.download('https://acme.com/', { name: '..' });
        expect(invoke).toHaveBeenCalledWith('plugin:path|resolve_directory', { directory: 6, path: '..-..-secrets' });
        expect(invoke).toHaveBeenCalledWith('plugin:path|resolve_directory', { directory: 6, path: 'download' });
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

    it('shows the system alert and confirm, reading custom labels back as OK or not', async () => {
        const answers = ['Ok', 'Cancel', 'Delete', 'Keep'];
        const invoke = inApp(undefined, (command) => (command === 'plugin:dialog|message' ? answers.shift() : undefined));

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
    });

    it('says how to enable dialogs, and opens links through the opener every app has', async () => {
        const invoke = inApp();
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
            'Secure storage is a paid plugin. Add `secure-storage = true` under [plugins] in lairport.toml and the `lairport` registry to .cargo/config.toml, then run `lairport sync` and rebuild the app.',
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

describe('biometric login, a paid plugin', () => {
    it('enables, logs in with, and disables the protected login', async () => {
        let enabled = false;
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:lairport-biometric-login|status') {
                return { available: true, enabled };
            }
            if (command === 'plugin:lairport-biometric-login|enable') {
                enabled = true;

                return { ok: true };
            }
            if (command === 'plugin:lairport-biometric-login|restore') {
                return enabled ? { ok: true } : { ok: false, reason: 'notEnabled' };
            }
            if (command === 'plugin:lairport-biometric-login|disable') {
                enabled = false;
            }
        });

        expect(await native.biometricLogin.available()).toBe(true);
        expect(await native.biometricLogin.login('Log in')).toBe(false);
        expect(await native.biometricLogin.enable('Stay logged in', { title: 'Acme' })).toBe(true);
        expect(await native.biometricLogin.enabled()).toBe(true);
        expect(await native.biometricLogin.login('Log in')).toBe(true);
        await native.biometricLogin.disable();
        expect(await native.biometricLogin.enabled()).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-biometric-login|enable', { reason: 'Stay logged in', title: 'Acme' });
    });

    it('resolves false when the user cancels', async () => {
        inApp(undefined, () => ({ ok: false, reason: 'cancelled' }));

        expect(await native.biometricLogin.login('Log in')).toBe(false);
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.biometricLogin.enable('Stay logged in')).rejects.toThrow(
            'Biometric login is a paid plugin. Add `biometric-login = true` under [plugins]',
        );
    });

    it('does nothing outside the phone app', async () => {
        expect(await native.biometricLogin.available()).toBe(false);
        expect(await native.biometricLogin.enable('Stay logged in')).toBe(false);
        expect(await native.biometricLogin.login('Log in')).toBe(false);
        await native.biometricLogin.disable();
    });
});

describe('the local database, a paid plugin', () => {
    it('sends queries with their bindings and reads back what the plugin returns', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:lairport-sqlite|select') {
                return [{ id: 7, title: 'Lunch' }];
            }
            if (command === 'plugin:lairport-sqlite|execute') {
                return { changes: 3, lastInsertId: 7 };
            }
            if (command === 'plugin:lairport-sqlite|migrate') {
                return ['2026_12_04_000000_create_drafts'];
            }
        });

        expect(await native.db.migrate({ '2026_12_04_000000_create_drafts': 'CREATE TABLE drafts (title TEXT)' })).toEqual([
            '2026_12_04_000000_create_drafts',
        ]);
        expect(await native.db.insert('INSERT INTO drafts (title) VALUES (?)', ['Lunch'])).toBe(7);
        expect(await native.db.update('UPDATE drafts SET title = :title', { title: 'Taxi' })).toBe(3);
        expect(await native.db.selectOne('SELECT * FROM drafts')).toEqual({ id: 7, title: 'Lunch' });
        await native.db.transaction([['DELETE FROM drafts'], ['INSERT INTO drafts (title) VALUES (?)', ['Bus']]]);

        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport-sqlite|migrate', { migrations: [{ name: '2026_12_04_000000_create_drafts', sql: 'CREATE TABLE drafts (title TEXT)' }] }],
            ['plugin:lairport-sqlite|execute', { sql: 'INSERT INTO drafts (title) VALUES (?)', bindings: ['Lunch'] }],
            ['plugin:lairport-sqlite|execute', { sql: 'UPDATE drafts SET title = :title', bindings: { title: 'Taxi' } }],
            ['plugin:lairport-sqlite|select', { sql: 'SELECT * FROM drafts', bindings: undefined }],
            [
                'plugin:lairport-sqlite|transaction',
                {
                    queries: [
                        { sql: 'DELETE FROM drafts', bindings: undefined },
                        { sql: 'INSERT INTO drafts (title) VALUES (?)', bindings: ['Bus'] },
                    ],
                },
            ],
        ]);
    });

    it('resolves null from selectOne when there are no rows', async () => {
        inApp(undefined, () => []);

        expect(await native.db.selectOne('SELECT * FROM drafts')).toBeNull();
    });

    it('passes query errors through with their SQL', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce(new Error('no such table: drafts (SQL: SELECT * FROM drafts)'));

        await expect(native.db.select('SELECT * FROM drafts')).rejects.toThrow('no such table: drafts (SQL: SELECT * FROM drafts)');
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.db.select('SELECT 1')).rejects.toThrow('SQLite is a paid plugin. Add `sqlite = true` under [plugins]');
    });

    it('throws outside the phone app, where there is no database', async () => {
        await expect(native.db.select('SELECT 1')).rejects.toThrow(
            'native.db needs the phone app, where the database lives. Check native.isNative() first.',
        );
    });
});

describe('offline support, a paid plugin', () => {
    type Stored = Record<string, unknown> & { id: string; status: string; attempts: number; response: unknown };

    /** The app with a native outbox kept in memory, and a server answered by `server`. */
    function offlineApp(server: (url: string, init: RequestInit) => Response | Promise<Response>) {
        const outbox: Stored[] = [];
        inApp(undefined, (command, args) => {
            if (command === 'plugin:lairport-offline|queue') {
                const entry = args?.entry as Stored;
                if (!outbox.some((stored) => stored.id === entry.id)) {
                    outbox.push({ ...entry, queuedAt: 1, attempts: 0, status: 'pending', response: null });
                }
            } else if (command === 'plugin:lairport-offline|entries') {
                return outbox.map((stored) => ({ ...stored }));
            } else if (command === 'plugin:lairport-offline|record') {
                const stored = outbox.find((entry) => entry.id === args?.id)!;
                Object.assign(stored, { attempts: stored.attempts + 1, status: args?.status, response: args?.response });
            } else if (command === 'plugin:lairport-offline|forget') {
                outbox.splice(outbox.findIndex((entry) => entry.id === args?.id), 1);
            }
        });
        const fetch = vi.fn(async (url: string, init: RequestInit) => server(url, init));
        globals.fetch = fetch;

        return { outbox, fetch };
    }

    const headers = (init: RequestInit) => init.headers as Record<string, string>;
    const down = () => {
        throw new TypeError('Failed to fetch');
    };

    beforeEach(() => {
        globals.location = { href: 'https://acme.com/drafts/new', origin: 'https://acme.com' };
    });

    afterEach(() => {
        delete globals.fetch;
        delete globals.document;
        delete globals.location;
    });

    it('sends right away when online, as Inertia would', async () => {
        globals.document = { cookie: 'theme=dark; XSRF-TOKEN=eyJpdiI6%3D%3D' };
        const { outbox, fetch } = offlineApp(() => new Response('{"id":7}', { status: 201 }));

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status).toBe('sent');
        expect(result.status === 'sent' && (await result.response.json())).toEqual({ id: 7 });
        expect(outbox).toEqual([]);
        const [url, init] = fetch.mock.calls[0];
        expect([url, init.method, init.body, init.credentials]).toEqual(['/drafts', 'POST', '{"title":"Lunch"}', 'same-origin']);
        expect(headers(init)['X-XSRF-TOKEN']).toBe('eyJpdiI6==');
        expect(headers(init)['X-Requested-With']).toBe('XMLHttpRequest');
        expect(headers(init)['Idempotency-Key']).toMatch(/.{8,}/);
    });

    it('queues requests that cannot reach the server and sends them in order with the same key', async () => {
        let online = false;
        const received: string[] = [];
        const { outbox, fetch } = offlineApp((url, init) => {
            if (!online) {
                down();
            }
            received.push(`${init.method} ${url} ${init.body}`);

            return new Response('{}', { status: 201 });
        });

        const first = await native.offline.post('/drafts', { title: 'Lunch' });
        expect(first.status).toBe('queued');
        online = true;
        // One request still waits, so the next one queues behind it instead of overtaking it.
        const second = await native.offline.delete('/drafts/3');
        expect(second.status).toBe('queued');
        const summary = await native.offline.sync();

        expect(received).toEqual(['POST https://acme.com/drafts {"title":"Lunch"}', 'DELETE https://acme.com/drafts/3 undefined']);
        expect(summary).toEqual({ sent: 2, failed: 0, pending: 0 });
        expect(outbox).toEqual([]);
        const keys = fetch.mock.calls.map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toBe(first.status === 'queued' && first.id);
        expect(keys[1]).toBe(keys[0]);
        expect(keys[2]).toBe(second.status === 'queued' && second.id);
    });

    it('keeps validation failures, and waits for a login before sending the rest', async () => {
        let online = false;
        let expired = 419;
        const { outbox } = offlineApp((url) => {
            if (!online) {
                down();
            }
            if (url.endsWith('/invalid')) {
                return new Response('{"errors":{"title":["The title field is required."]}}', { status: 422 });
            }
            if (url.endsWith('/expired')) {
                return new Response('Page Expired', { status: expired });
            }

            return new Response('{}', { status: 200 });
        });
        const synced = vi.fn();
        native.offline.onSync(synced);

        await native.offline.post('/invalid', {});
        await native.offline.post('/ok', {});
        await native.offline.post('/expired', {});
        await native.offline.post('/after', {});
        online = true;

        expect(await native.offline.sync()).toEqual({ sent: 1, failed: 1, pending: 2 });
        expect(synced).toHaveBeenCalledWith({ sent: 1, failed: 1, pending: 2 });
        expect(outbox.map((entry) => [entry.url, entry.status, entry.attempts])).toEqual([
            ['https://acme.com/invalid', 'failed', 1],
            ['https://acme.com/expired', 'pending', 1],
            ['https://acme.com/after', 'pending', 0],
        ]);
        expect(outbox[0].response).toEqual({ status: 422, body: { errors: { title: ['The title field is required.'] } } });
        expect(outbox[1].response).toEqual({ status: 419, body: 'Page Expired' });

        // A failed request stays until the page forgets it, and later syncs skip it.
        await native.offline.forget(outbox[0].id);
        expect((await native.offline.queued()).map((request) => request.url)).toEqual([
            'https://acme.com/expired',
            'https://acme.com/after',
        ]);

        // The server still running the first attempt (409, from lairport::idempotent) waits too.
        expired = 409;
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 2 });
        expect(outbox.map((entry) => [entry.url, entry.status, entry.attempts])).toEqual([
            ['https://acme.com/expired', 'pending', 2],
            ['https://acme.com/after', 'pending', 0],
        ]);
    });

    it('never counts a redirect as sent, so a lost session keeps the data', async () => {
        let loggedIn = false;
        const { outbox } = offlineApp(() =>
            loggedIn ? new Response('{}', { status: 201 }) : new Response(null, { status: 302, headers: { Location: '/login' } }),
        );

        const result = await native.offline.post('/drafts', { title: 'Lunch' });
        expect(result.status).toBe('queued');
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 1 });
        expect(outbox.map((entry) => [entry.status, (entry.response as { status: number }).status])).toEqual([['pending', 302]]);

        loggedIn = true;
        expect(await native.offline.sync()).toEqual({ sent: 1, failed: 0, pending: 0 });
    });

    // laravel-rust 0.2 answers a stale token with 419; 0.3 with 403 and an X-CSRF-Error header.
    it.each([
        ['a 419', () => new Response('Page Expired', { status: 419 })],
        ['a 403 token mismatch', () => new Response('{}', { status: 403, headers: { 'X-CSRF-Error': 'token-mismatch' } })],
    ])('fetches a new CSRF token after %s and sends the request once more', async (_, expired) => {
        const cookies = { cookie: 'XSRF-TOKEN=old' };
        globals.document = cookies;
        const { fetch } = offlineApp((url, init) => {
            if (init.method === 'GET') {
                cookies.cookie = 'XSRF-TOKEN=new';

                return new Response('<html>', { status: 200 });
            }

            return headers(init)['X-XSRF-TOKEN'] === 'new' ? new Response('{}', { status: 201 }) : expired();
        });

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status === 'sent' && result.response.status).toBe(201);
        expect(fetch.mock.calls.map(([url, init]) => `${init.method} ${url}`)).toEqual([
            'POST /drafts',
            'GET https://acme.com/',
            'POST /drafts',
        ]);
        const keys = fetch.mock.calls.filter(([, init]) => init.method === 'POST').map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toBe(keys[1]);
    });

    it('fails a 403 that is not a token mismatch without fetching a new token', async () => {
        const { fetch, outbox } = offlineApp(() => new Response('{"message":"This action is unauthorized."}', { status: 403 }));

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status === 'sent' && result.response.status).toBe(403);
        expect(fetch).toHaveBeenCalledTimes(1);
        expect(outbox).toEqual([]);
    });

    it('sends the CSRF token only to the app itself', async () => {
        globals.document = { cookie: 'XSRF-TOKEN=secret' };
        const { fetch } = offlineApp(() => new Response('{}', { status: 201 }));

        await native.offline.post('https://api.other.com/drafts', {});
        await native.offline.post('https://acme.com/drafts', {});

        expect(fetch.mock.calls.map(([, init]) => headers(init)['X-XSRF-TOKEN'])).toEqual([undefined, 'secret']);
    });

    it('makes random UUID keys even where randomUUID is missing, such as plain http in dev', async () => {
        const { fetch } = offlineApp(() => new Response('{}', { status: 201 }));
        const randomUUID = vi.spyOn(globalThis.crypto, 'randomUUID').mockImplementation(undefined as never);
        Object.defineProperty(globalThis.crypto, 'randomUUID', { value: undefined, configurable: true });

        try {
            await native.offline.post('/drafts', {});
            await native.offline.post('/drafts', {});
        } finally {
            randomUUID.mockRestore();
        }

        const keys = fetch.mock.calls.map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
        expect(keys[1]).not.toBe(keys[0]);
    });

    it('rethrows errors that are not about the connection instead of queueing', async () => {
        const { outbox } = offlineApp(() => {
            throw new SyntaxError('bad URL');
        });

        await expect(native.offline.post('/drafts', {})).rejects.toThrow('bad URL');
        expect(outbox).toEqual([]);
    });

    it('says how to install it when the app does not have it', async () => {
        globals.fetch = vi.fn(down);
        const invoke = inApp(undefined, () => []);
        invoke.mockImplementation(async (command: string) => {
            if (command === 'plugin:lairport-offline|entries') {
                return [];
            }
            return notInApp(command);
        });

        await expect(native.offline.post('/drafts', {})).rejects.toThrow(
            'Offline support is a paid plugin. Add `offline = true` under [plugins]',
        );
    });

    it('sends right away in a browser and never queues', async () => {
        const fetch = vi.fn(async () => new Response('{}', { status: 200 }));
        globals.fetch = fetch;

        expect((await native.offline.patch('/drafts/3', { title: 'Taxi' })).status).toBe('sent');
        expect(fetch).toHaveBeenCalledOnce();
        expect(await native.offline.queued()).toEqual([]);
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0 });
    });
});

describe('inside the desktop app', () => {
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

    it('returns null when the user says no', async () => {
        inApp('Mozilla/5.0 (Linux; Android 14)', (command) =>
            command === 'plugin:notifications|request_permission' ? 'denied' : command.endsWith('is_permission_granted') ? false : 'unexpected',
        );
        expect(await native.push.register()).toBeNull();
    });
});

describe('native chrome, from the native prop', () => {
    it('is none in a browser', () => {
        expect(nativeChrome({ is_app: false })).toEqual({ header: false, tabs: false });
        expect(nativeChrome(undefined)).toEqual({ header: false, tabs: false });
    });

    it('is the tab bar alone in apps that do not report their chrome', () => {
        expect(nativeChrome({ is_app: true, platform: 'android' })).toEqual({ header: false, tabs: true });
    });

    it('is what the app reports when it does', () => {
        expect(nativeChrome({ is_app: true, chrome: { header: true, tabs: false } })).toEqual({ header: true, tabs: false });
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

describe('native.oauth', () => {
    const auth0 = {
        authorizeUrl: 'https://acme.us.auth0.com/authorize',
        tokenUrl: 'https://acme.us.auth0.com/oauth/token',
        clientId: 'k3Yb',
        scopes: ['openid', 'offline_access'],
    };

    it('resolves null outside the app, so the page can sign in on the web', async () => {
        expect(await native.oauth.redirectUri()).toBeNull();
        expect(await native.oauth.signIn(auth0)).toBeNull();
    });

    it('signs in at the app redirect and passes on the tokens', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) => {
            if (command === 'plugin:lairport-oauth|redirect_uri') return 'acme://lairport/oauth';
            if (command === 'plugin:lairport-oauth|sign_in') {
                return { tokens: { access_token: 'at', token_type: 'bearer', id_token: 'id', refresh_token: 'rt', expires_in: '3600' } };
            }
        });

        expect(await native.oauth.signIn({ ...auth0, params: { audience: 'https://api.acme.com' } })).toEqual({
            accessToken: 'at',
            tokenType: 'bearer',
            idToken: 'id',
            refreshToken: 'rt',
            expiresIn: 3600,
        });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-oauth|sign_in', {
            ...auth0,
            params: { audience: 'https://api.acme.com' },
            ephemeral: false,
            redirectUri: 'acme://lairport/oauth',
        });
    });

    it('resolves null when the user closes the sheet', async () => {
        inApp(undefined, (command) => (command === 'plugin:lairport-oauth|redirect_uri' ? 'acme://lairport/oauth' : {}));

        expect(await native.oauth.signIn(auth0)).toBeNull();
    });

    it('refreshes, keeping only what the provider sends', async () => {
        const invoke = inApp(undefined, () => ({ tokens: { access_token: 'at2', expires_in: 60 } }));

        expect(await native.oauth.refresh(auth0, 'rt')).toEqual({ accessToken: 'at2', tokenType: 'Bearer', expiresIn: 60 });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-oauth|refresh', { tokenUrl: auth0.tokenUrl, clientId: 'k3Yb', refreshToken: 'rt' });
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.oauth.signIn(auth0)).rejects.toThrow('OAuth sign-in is a paid plugin. Add `oauth = true` under [plugins]');
    });
});

describe('the camera and the photo library', () => {
    /** The plugin's replies: the files each command saved, and the bytes of each by id. */
    function withCamera(saved: Record<string, Array<{ id: string; name: string; type: string }>>) {
        const bytes: Record<string, number[]> = { '1': [1, 2, 3], '2': [4, 5] };

        return inApp('Mozilla/5.0 (Linux; Android 14; Pixel 8)', (command, args) =>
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

        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|take_photo', { options: { maxSize: 1600, camera: 'front' } });
        expect(photo).toBeInstanceOf(File);
        expect([photo?.name, photo?.type, photo?.size]).toEqual(['photo-1.jpg', 'image/jpeg', 3]);
        expect([...new Uint8Array(await photo!.arrayBuffer())]).toEqual([1, 2, 3]);
    });

    it('resolves null when the user cancels or does not allow the camera', async () => {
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

        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { type: 'any', limit: 2, multiple: true } });
        expect(files.map((file) => [file.name, file.size])).toEqual([
            ['Beach.mov', 2],
            ['IMG_0001.jpg', 3],
        ]);
    });

    it('picks a single item with pickOne', async () => {
        const invoke = withCamera({ 'plugin:lairport-camera|pick': [] });

        expect(await native.gallery.pickOne()).toBeNull();
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|pick', { options: { multiple: false } });
    });

    it('says how to enable the plugin when the app does not have it', async () => {
        inApp('Mozilla/5.0 (Linux; Android 14; Pixel 8)', notInApp);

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

    it('saves a File, a Blob, or a downloaded path to the photo library', async () => {
        const answers = [
            { id: 'content://media/external/images/media/7', name: 'receipt.jpg' },
            null,
            { id: 'ABC/L0/001', name: 'tour.mp4' },
        ];
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14; Pixel 8)', () => answers.shift());

        const photo = new File([new Uint8Array([255, 216, 255])], 'receipt.jpg', { type: 'image/jpeg' });
        expect(await native.gallery.save(photo)).toEqual({ id: 'content://media/external/images/media/7', name: 'receipt.jpg' });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-camera|save', { file: { name: 'receipt.jpg', type: 'image/jpeg', data: '/9j/' } });

        // The user didn't allow the photo library. A Blob has no name, so the plugin names it.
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

describe('the Inertia router', () => {
    it('carries tab taps and says where each visit goes, once the React or Vue entry is loaded', async () => {
        for (const [entry, inertia] of [
            ['../src/react', '@inertiajs/react'],
            ['../src/vue', '@inertiajs/vue3'],
        ] as const) {
            const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g)');
            vi.resetModules();
            const visit = vi.fn();
            const listeners: Record<string, (event: unknown) => void> = {};
            const on = (name: string, callback: (event: unknown) => void) => (listeners[name] = callback);
            vi.doMock(inertia, () => ({ router: { visit, on }, usePage: vi.fn() }));
            await import(entry);
            const shell = globals.window as {
                __lairportVisit: (url: string) => void;
                __lairportPost: (url: string, data: Record<string, unknown>) => void;
                __lairportPage?: unknown;
            };

            shell.__lairportVisit('http://localhost/receipts?page=2');
            expect(visit).toHaveBeenCalledWith('http://localhost/receipts?page=2');

            listeners.before({ detail: { visit: { url: new URL('http://localhost/receipts/new') } } });
            expect(invoke).toHaveBeenCalledWith('plugin:lairport|visiting', { url: 'http://localhost/receipts/new' });

            // A native screen's form goes through the router, with the method its `_method` names,
            // such as a profile's PATCH, and the page that comes back, even to the same URL with errors,
            // is kept for the screen.
            shell.__lairportPost('/login', { email: 'a@b.c' });
            expect(visit).toHaveBeenCalledWith('/login', { method: 'post', data: { email: 'a@b.c' } });
            shell.__lairportPost('/settings/profile', { _method: 'PATCH', name: 'Ada' });
            expect(visit).toHaveBeenCalledWith('/settings/profile', { method: 'patch', data: { name: 'Ada' } });
            const page = { component: 'auth/Login', url: '/login', props: { status: 'Welcome', errors: {} } };
            listeners.navigate({ detail: { page } });
            expect(shell.__lairportPage).toBe(page);
            expect(invoke).toHaveBeenCalledWith('plugin:lairport|page', { signedOut: false });
            // A guest's page, as after logging out, has the app forget the pages it kept.
            listeners.navigate({ detail: { page: { ...page, props: { auth: { user: null } } } } });
            expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|page', { signedOut: true });
            listeners.navigate({ detail: { page: { ...page, props: { auth: { user: { name: 'Ada' } } } } } });
            expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|page', { signedOut: false });
            listeners.navigate({ detail: { page } });
            // Inertia 3 sends the page that came back with errors; Inertia 2 sends only the errors,
            // which replace the last page's.
            const failed = { ...page, props: { status: 'Welcome', errors: { email: 'Wrong' } } };
            listeners.error({ detail: { errors: failed.props.errors, page: failed } });
            expect(shell.__lairportPage).toBe(failed);
            listeners.error({ detail: { errors: { password: 'Too short' } } });
            expect(shell.__lairportPage).toEqual({ ...page, props: { status: 'Welcome', errors: { password: 'Too short' } } });
            vi.doUnmock(inertia);
        }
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
        expect(chrome?.value).toEqual({ header: false, tabs: false });

        page.props = { native: { is_app: true, chrome: { header: true, tabs: false } } };
        expect(await render(layout())).toBe('Log out');
        expect(chrome?.value).toEqual({ header: true, tabs: false });

        // The 0.4 name, `mobile`, is no longer read.
        page.props = { mobile: { is_app: true } };
        await nextTick();
        expect(chrome?.value).toEqual({ header: false, tabs: false });
        expect(await render(layout())).toBe('Sidebar');
        vi.doUnmock('@inertiajs/vue3');
    });
});
