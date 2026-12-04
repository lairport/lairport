import { afterEach, describe, expect, it, vi } from 'vitest';

import { mobile } from '../src/index';
import { useMobile as useReactMobile } from '../src/react';
import { useMobile as useVueMobile } from '../src/vue';

const globals = globalThis as Record<string, unknown>;

/** Runs the page inside the native app, recording every native call. */
function inApp(
    userAgent = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
    reply?: (command: string, args?: Record<string, unknown>) => unknown,
) {
    const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => reply?.(command, args));
    globals.window = { __TAURI_INTERNALS__: { invoke } };
    globals.navigator = { userAgent };

    return invoke;
}

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.Notification;
});

describe('outside the app, including server-side rendering', () => {
    it('reports the web and does nothing', async () => {
        expect(mobile.isNative()).toBe(false);
        expect(mobile.platform()).toBe('web');

        await mobile.haptics.success();
        await mobile.haptics.impact('heavy');
        expect(await mobile.biometrics.available()).toBe(false);
        expect(await mobile.biometrics.method()).toBeNull();
        expect(await mobile.biometrics.authenticate('Unlock')).toBe(false);
        expect(await mobile.share({ url: 'https://acme.com' })).toBe(false);
        expect(await mobile.notifications.requestPermission()).toBe(false);
        expect(mobile.notifications.granted()).toBe(false);
        mobile.notifications.send('Hello');
        expect(await mobile.location.current()).toBeNull();
        expect(await mobile.scanner.scan()).toBeNull();
        expect(await mobile.clipboard.read()).toBeNull();
        expect(await mobile.storage.get('tab', 'home')).toBe('home');
        expect(mobile.network.online()).toBe(true);
        expect(mobile.network.onChange(() => {})).toBeTypeOf('function');
    });

    it('refuses to invoke an app command, saying how to check', async () => {
        await expect(mobile.invoke('save_draft')).rejects.toThrow(
            'Cannot invoke "save_draft" outside the native app. Check mobile.isNative() first.',
        );
    });
});

describe('inside the app', () => {
    it('detects the platform from the WebView', () => {
        inApp();
        expect(mobile.isNative()).toBe(true);
        expect(mobile.platform()).toBe('ios');

        inApp('Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 wv');
        expect(mobile.platform()).toBe('android');
    });

    it('calls the haptics plugin commands with their argument names', async () => {
        const invoke = inApp();

        await mobile.haptics.impact();
        await mobile.haptics.impact('rigid');
        await mobile.haptics.success();
        await mobile.haptics.warning();
        await mobile.haptics.error();
        await mobile.haptics.selection();
        await mobile.haptics.vibrate(300);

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

        expect(await mobile.biometrics.available()).toBe(true);
        expect(await mobile.biometrics.method()).toBe('face');
        expect(await mobile.biometrics.authenticate('Unlock Acme')).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: true,
        });
        await mobile.biometrics.authenticate('Unlock Acme', { allowDeviceCredential: false });
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: false,
        });

        invoke.mockRejectedValueOnce({
            message: 'User canceled',
            code: 'userCancel',
        });
        expect(await mobile.biometrics.authenticate('Unlock Acme')).toBe(false);
    });

    it('offers the passcode on an Android phone with a PIN but no fingerprint', async () => {
        const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
        let secure = true;
        inApp(android, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode: 'biometryNotEnrolled' };
            }
            if (command === 'plugin:laravel-mobile|device_secure') {
                return { secure };
            }
        });

        expect(await mobile.biometrics.method()).toBe('passcode');
        expect(await mobile.biometrics.available()).toBe(true);

        secure = false;
        expect(await mobile.biometrics.method()).toBeNull();
        expect(await mobile.biometrics.available()).toBe(false);
    });

    it('reads a missing passcode from the iOS biometric status', async () => {
        let errorCode = 'biometryNotEnrolled';
        inApp(undefined, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode };
            }
        });

        expect(await mobile.biometrics.method()).toBe('passcode');
        errorCode = 'passcodeNotSet';
        expect(await mobile.biometrics.method()).toBeNull();
    });

    it('opens the system share sheet on Android, whose WebView has no Web Share API', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv');

        expect(await mobile.share({ title: 'Receipt', url: 'https://acme.com/receipts/42' })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:laravel-mobile|share', {
            title: 'Receipt',
            url: 'https://acme.com/receipts/42',
        });

        invoke.mockRejectedValueOnce('laravel-mobile.share not allowed');
        expect(await mobile.share({ url: 'https://acme.com' })).toBe(false);
    });

    it('explains how to allow a plugin command the app was not granted', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('haptics.notification_feedback not allowed');

        await expect(mobile.haptics.success()).rejects.toThrow(
            'haptics.notification_feedback not allowed. Enable it with `haptics = true` under [plugins] in mobile.toml, then run `laravel-mobile sync` and rebuild the app.',
        );
    });

    it('says how to install a plugin the app does not have', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('plugin store not found');

        await expect(mobile.storage.put('draft', 'Hi')).rejects.toThrow(
            'plugin store not found. Enable it with `store = true` under [plugins] in mobile.toml',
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

        expect(await mobile.storage.get('tab', 'home')).toBe('home');
        await mobile.storage.put('tab', 'settings');
        expect(await mobile.storage.get('tab')).toBe('settings');
        expect(await mobile.storage.has('tab')).toBe(true);
        await mobile.storage.forget('tab');
        expect(await mobile.storage.has('tab')).toBe(false);

        expect(invoke.mock.calls.filter(([command]) => command === 'plugin:store|load')).toEqual([
            ['plugin:store|load', { path: 'laravel-mobile.json', options: {} }],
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

        expect(await mobile.location.current()).toBeNull();
        expect(invoke).not.toHaveBeenCalledWith('plugin:geolocation|get_current_position', expect.anything());

        granted = 'granted';
        expect(await mobile.location.current()).toEqual({
            latitude: 51.5,
            longitude: -0.12,
            accuracy: 8,
        });
    });

    it('scans in a window behind the page by default, and resolves null when cancelled', async () => {
        let camera = 'denied';
        const invoke = inApp(undefined, (command) =>
            command.endsWith('permissions') ? { camera } : { content: 'ACME-42', format: 'QR_CODE' },
        );

        // Without the camera, it asks once and gives up instead of failing inside the plugin.
        expect(await mobile.scanner.scan()).toBeNull();
        expect(invoke).toHaveBeenLastCalledWith('plugin:barcode-scanner|request_permissions', undefined);

        camera = 'granted';

        expect(await mobile.scanner.scan()).toBe('ACME-42');
        expect(invoke).toHaveBeenLastCalledWith('plugin:barcode-scanner|scan', {
            windowed: true,
            cameraDirection: 'back',
        });

        invoke.mockRejectedValueOnce('cancelled');
        expect(await mobile.scanner.scan({ windowed: false })).toBeNull();
    });

    it('copies and reads text on the native clipboard', async () => {
        const invoke = inApp(undefined, (command) =>
            command === 'plugin:clipboard-manager|read_text' ? 'ACME-42' : undefined,
        );

        expect(await mobile.clipboard.copy('ACME-42')).toBe(true);
        expect(invoke).toHaveBeenCalledWith('plugin:clipboard-manager|write_text', {
            text: 'ACME-42',
        });
        expect(await mobile.clipboard.read()).toBe('ACME-42');
    });

    it('invokes your own commands and returns their result', async () => {
        const invoke = inApp(undefined, () => ({ saved: true }));

        expect(await mobile.invoke<{ saved: boolean }>('save_draft', { id: 7 })).toEqual({ saved: true });
        expect(invoke).toHaveBeenCalledWith('save_draft', { id: 7 });
    });
});

describe('secure storage, a paid plugin', () => {
    it('keeps JSON secrets in the native plugin', async () => {
        const secrets = new Map<string, string>();
        const invoke = inApp(undefined, (command, args) => {
            const key = args?.key as string;

            if (command === 'plugin:secure-storage|put') {
                secrets.set(key, args?.value as string);
            } else if (command === 'plugin:secure-storage|forget') {
                secrets.delete(key);
            } else if (command === 'plugin:secure-storage|get') {
                return secrets.has(key) ? { value: secrets.get(key) } : {};
            }
        });

        expect(await mobile.secureStorage.get('token', 'none')).toBe('none');
        expect(await mobile.secureStorage.put('token', { value: 'abc', expires: 3 })).toBe(true);
        expect(await mobile.secureStorage.get('token')).toEqual({ value: 'abc', expires: 3 });
        expect(await mobile.secureStorage.has('token')).toBe(true);
        await mobile.secureStorage.put('empty', '');
        expect(await mobile.secureStorage.get('empty', 'fallback')).toBe('');
        await mobile.secureStorage.forget('token');
        expect(await mobile.secureStorage.has('token')).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:secure-storage|put', { key: 'token', value: '{"value":"abc","expires":3}' });
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('plugin secure-storage not found');

        await expect(mobile.secureStorage.get('token')).rejects.toThrow(
            'Secure storage is a paid plugin. Add `secure-storage = true` under [plugins] in mobile.toml and the `laravel-mobile` registry to .cargo/config.toml, then run `laravel-mobile sync` and rebuild the app.',
        );
    });

    it('stores nothing outside the phone app, never falling back to localStorage', async () => {
        const setItem = vi.fn();
        globals.localStorage = { setItem, getItem: () => '"leaked"' };

        expect(await mobile.secureStorage.put('token', 'abc')).toBe(false);
        expect(await mobile.secureStorage.get('token', 'none')).toBe('none');
        expect(await mobile.secureStorage.has('token')).toBe(false);
        await mobile.secureStorage.forget('token');
        expect(setItem).not.toHaveBeenCalled();
        delete globals.localStorage;
    });
});

describe('biometric login, a paid plugin', () => {
    it('enables, logs in with, and disables the protected login', async () => {
        let enabled = false;
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:biometric-login|status') {
                return { available: true, enabled };
            }
            if (command === 'plugin:biometric-login|enable') {
                enabled = true;

                return { ok: true };
            }
            if (command === 'plugin:biometric-login|restore') {
                return enabled ? { ok: true } : { ok: false, reason: 'notEnabled' };
            }
            if (command === 'plugin:biometric-login|disable') {
                enabled = false;
            }
        });

        expect(await mobile.biometricLogin.available()).toBe(true);
        expect(await mobile.biometricLogin.login('Log in')).toBe(false);
        expect(await mobile.biometricLogin.enable('Stay logged in', { title: 'Acme' })).toBe(true);
        expect(await mobile.biometricLogin.enabled()).toBe(true);
        expect(await mobile.biometricLogin.login('Log in')).toBe(true);
        await mobile.biometricLogin.disable();
        expect(await mobile.biometricLogin.enabled()).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:biometric-login|enable', { reason: 'Stay logged in', title: 'Acme' });
    });

    it('resolves false when the user cancels', async () => {
        inApp(undefined, () => ({ ok: false, reason: 'cancelled' }));

        expect(await mobile.biometricLogin.login('Log in')).toBe(false);
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('plugin biometric-login not found');

        await expect(mobile.biometricLogin.enable('Stay logged in')).rejects.toThrow(
            'Biometric login is a paid plugin. Add `biometric-login = true` under [plugins]',
        );
    });

    it('does nothing outside the phone app', async () => {
        expect(await mobile.biometricLogin.available()).toBe(false);
        expect(await mobile.biometricLogin.enable('Stay logged in')).toBe(false);
        expect(await mobile.biometricLogin.login('Log in')).toBe(false);
        await mobile.biometricLogin.disable();
    });
});

describe('the local database, a paid plugin', () => {
    it('sends queries with their bindings and reads back what the plugin returns', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:sqlite|select') {
                return [{ id: 7, title: 'Lunch' }];
            }
            if (command === 'plugin:sqlite|execute') {
                return { changes: 3, lastInsertId: 7 };
            }
            if (command === 'plugin:sqlite|migrate') {
                return ['2026_12_04_000000_create_drafts'];
            }
        });

        expect(await mobile.db.migrate({ '2026_12_04_000000_create_drafts': 'CREATE TABLE drafts (title TEXT)' })).toEqual([
            '2026_12_04_000000_create_drafts',
        ]);
        expect(await mobile.db.insert('INSERT INTO drafts (title) VALUES (?)', ['Lunch'])).toBe(7);
        expect(await mobile.db.update('UPDATE drafts SET title = :title', { title: 'Taxi' })).toBe(3);
        expect(await mobile.db.selectOne('SELECT * FROM drafts')).toEqual({ id: 7, title: 'Lunch' });
        await mobile.db.transaction([['DELETE FROM drafts'], ['INSERT INTO drafts (title) VALUES (?)', ['Bus']]]);

        expect(invoke.mock.calls).toEqual([
            ['plugin:sqlite|migrate', { migrations: [{ name: '2026_12_04_000000_create_drafts', sql: 'CREATE TABLE drafts (title TEXT)' }] }],
            ['plugin:sqlite|execute', { sql: 'INSERT INTO drafts (title) VALUES (?)', bindings: ['Lunch'] }],
            ['plugin:sqlite|execute', { sql: 'UPDATE drafts SET title = :title', bindings: { title: 'Taxi' } }],
            ['plugin:sqlite|select', { sql: 'SELECT * FROM drafts', bindings: undefined }],
            [
                'plugin:sqlite|transaction',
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

        expect(await mobile.db.selectOne('SELECT * FROM drafts')).toBeNull();
    });

    it('passes query errors through with their SQL', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce(new Error('no such table: drafts (SQL: SELECT * FROM drafts)'));

        await expect(mobile.db.select('SELECT * FROM drafts')).rejects.toThrow('no such table: drafts (SQL: SELECT * FROM drafts)');
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('plugin sqlite not found');

        await expect(mobile.db.select('SELECT 1')).rejects.toThrow('SQLite is a paid plugin. Add `sqlite = true` under [plugins]');
    });

    it('throws outside the phone app, where there is no database', async () => {
        await expect(mobile.db.select('SELECT 1')).rejects.toThrow(
            'mobile.db needs the phone app, where the database lives. Check mobile.isNative() first.',
        );
    });
});

describe('inside the desktop app', () => {
    /** Runs the page in the desktop app, which names its platform, recording every native call. */
    function onDesktop(platform: string, reply?: (command: string) => unknown) {
        const invoke = inApp('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15', reply);
        (globals.window as Record<string, unknown>).__LARAVEL_MOBILE__ = { platform };

        return invoke;
    }

    it('takes the platform the app names over its user agent', () => {
        onDesktop('macos');
        expect(mobile.platform()).toBe('macos');
        expect(mobile.isDesktop()).toBe(true);

        onDesktop('ios');
        expect(mobile.isDesktop()).toBe(false);
    });

    it('tells the desktops apart by user agent in apps synced before they named it', () => {
        inApp('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Edg/131.0');
        expect(mobile.platform()).toBe('windows');

        inApp('Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        expect(mobile.platform()).toBe('linux');

        inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        expect(mobile.platform()).toBe('macos');

        // iPadOS says Macintosh as well, but has a touch screen.
        inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)');
        (globals.navigator as Record<string, unknown>).maxTouchPoints = 5;
        expect(mobile.platform()).toBe('ios');
    });

    it('skips the phone-only plugins, which the desktop app leaves out', async () => {
        const invoke = onDesktop('windows');

        await mobile.haptics.success();
        await mobile.haptics.vibrate(200);
        expect(await mobile.biometrics.method()).toBeNull();
        expect(await mobile.biometrics.available()).toBe(false);
        expect(await mobile.biometrics.authenticate('Delete the receipt')).toBe(false);
        expect(await mobile.scanner.scan()).toBeNull();
        await mobile.scanner.cancel();

        expect(invoke).not.toHaveBeenCalled();
    });

    it('finds the location with the WebView, and keeps storage in the native store', async () => {
        const invoke = onDesktop('linux', (command) => (command === 'plugin:store|load' ? 3 : ['dark', true]));
        (globals.navigator as Record<string, unknown>).geolocation = {
            getCurrentPosition: (found: (position: unknown) => void) =>
                found({ coords: { latitude: 51.5, longitude: -0.12, accuracy: 20, altitude: null } }),
        };

        expect(await mobile.location.current()).toEqual({ latitude: 51.5, longitude: -0.12, accuracy: 20 });
        expect(await mobile.storage.get('theme')).toBe('dark');
        expect(invoke).toHaveBeenCalledWith('plugin:store|get', expect.objectContaining({ key: 'theme' }));
    });
});

describe('web APIs the app and browsers share', () => {
    it('keeps storage in localStorage in a browser', async () => {
        const items = new Map<string, string>();
        globals.localStorage = {
            getItem: (key: string) => items.get(key) ?? null,
            setItem: (key: string, value: string) => items.set(key, value),
            removeItem: (key: string) => items.delete(key),
        };

        await mobile.storage.put('draft', { body: 'Hi' });
        expect(items.get('draft')).toBe('{"body":"Hi"}');
        expect(await mobile.storage.get('draft')).toEqual({ body: 'Hi' });
        await mobile.storage.forget('draft');
        expect(await mobile.storage.has('draft')).toBe(false);
        delete globals.localStorage;
    });

    it('reports the connection and each change to it', () => {
        const listeners = new Map<string, () => void>();
        globals.window = {
            addEventListener: (event: string, listener: () => void) => listeners.set(event, listener),
            removeEventListener: (event: string) => listeners.delete(event),
        };
        globals.navigator = { userAgent: '', onLine: false };

        expect(mobile.network.online()).toBe(false);
        const changes: boolean[] = [];
        const stop = mobile.network.onChange((online) => changes.push(online));
        listeners.get('online')?.();
        listeners.get('offline')?.();
        expect(changes).toEqual([true, false]);
        stop();
        expect(listeners.size).toBe(0);
    });

    it('shares through the share sheet, resolving false when the user cancels', async () => {
        const share = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('AbortError'));
        globals.navigator = { userAgent: '', share };

        expect(await mobile.share({ title: 'Acme', url: 'https://acme.com' })).toBe(true);
        expect(share).toHaveBeenCalledWith({
            title: 'Acme',
            url: 'https://acme.com',
        });
        expect(await mobile.share({ url: 'https://acme.com' })).toBe(false);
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

        mobile.notifications.send('Too early');
        expect(shown).toEqual([]);

        expect(await mobile.notifications.requestPermission()).toBe(true);
        mobile.notifications.send('Order shipped', { body: 'Arrives Friday.' });
        expect(shown).toEqual([['Order shipped', { body: 'Arrives Friday.' }]]);
    });
});

it('gives React and Vue components the same API', () => {
    expect(useReactMobile()).toBe(mobile);
    expect(useVueMobile()).toBe(mobile);
});
