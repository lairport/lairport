import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { native } from '../src/index';
import { fakePage, globals, inApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';

/** What an app from 0.14 says about itself. */
const details = {
    platform: 'android',
    version: '1.2.0',
    lairport: '0.14.0',
    plugins: ['camera', 'dialog', 'opener', 'os'],
    commands: ['check_amount'],
    debug: false,
};

/** Runs the page in an app that says `about` about itself, with `marker` in its user agent. */
function appThatSays(about?: object, marker = '') {
    const invoke = inApp(`${android}${marker && ` ${marker}`}`);
    (globals.window as Record<string, unknown>).__LAIRPORT__ = about;

    return invoke;
}

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.document;
    vi.restoreAllMocks();
});

describe('native.supports', () => {
    it('takes a plugin key', () => {
        appThatSays(details);
        expect(native.supports('camera')).toBe(true);
        expect(native.supports('offline')).toBe(false);
    });

    it('takes a plugin of your own by its key', () => {
        appThatSays({ ...details, plugins: [...details.plugins, 'receipt-printer'] });
        expect(native.supports('receipt-printer')).toBe(true);
    });

    it('takes a method, by its plugin or by the app itself', () => {
        appThatSays(details);
        expect(native.supports('gallery.save')).toBe(true);
        expect(native.supports('haptics.success')).toBe(false);
        expect(native.supports('toast')).toBe(true);
        expect(native.supports('files.list')).toBe(true);
    });

    it('takes either plugin that shows notifications', () => {
        appThatSays({ ...details, plugins: ['notification'] });
        expect(native.supports('notifications.send')).toBe(true);
        expect(native.supports('push.register')).toBe(false);

        appThatSays({ ...details, plugins: ['push-notifications'] });
        expect(native.supports('notifications.send')).toBe(true);
        expect(native.supports('push.register')).toBe(true);
    });

    it('takes one of your own commands', () => {
        appThatSays(details);
        expect(native.supports('check_amount')).toBe(true);
        expect(native.supports('save_draft')).toBe(false);
    });

    it.each([
        ['says nothing about itself', undefined],
        ['names only its platform, as 0.13.1 does', { platform: 'android' }],
        ['has plugins but no Lairport version', { ...details, lairport: undefined }],
        ['has a Lairport version but no plugin list', { ...details, plugins: undefined }],
        ['does not answer pages at this address', { ...details, plugins: [], commands: [] }],
    ])('is false in an app that %s', (_, about) => {
        appThatSays(about);
        expect(['camera', 'toast', 'gallery.save', 'check_amount'].filter((feature) => native.supports(feature))).toEqual([]);
    });

    it('is false for a method that came after the app', async () => {
        // The table is not exported. The package lists its rows once as it loads, which gives it to the test.
        const values = vi.spyOn(Object, 'values');
        vi.resetModules();
        const { native } = await import('../src/index');
        const methods = values.mock.calls.map(([table]) => table as Record<string, object>).find((table) => 'gallery.save' in table)!;
        values.mockRestore();
        methods['camera.scanDocument'] = { plugin: 'camera', since: '0.15.0' };

        appThatSays(details);
        expect(native.supports('camera.scanDocument')).toBe(false);
        appThatSays({ ...details, lairport: '0.15.0' });
        expect(native.supports('camera.scanDocument')).toBe(true);
        appThatSays({ ...details, lairport: '1.0.0', plugins: ['dialog'] });
        expect(native.supports('camera.scanDocument')).toBe(false);
    });

    it('is false in a browser and on the server', () => {
        globals.window = {};
        expect(native.supports('toast')).toBe(false);
        delete globals.window;
        expect(native.supports('toast')).toBe(false);
    });

    it('warns once about a name it does not know, in a debug build only', () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

        appThatSays(details);
        expect(native.supports('camra')).toBe(false);
        expect(warn).not.toHaveBeenCalled();

        appThatSays({ ...details, debug: true });
        expect(native.supports('camra')).toBe(false);
        expect(native.supports('camra')).toBe(false);
        expect(native.supports('constructor')).toBe(false);
        // Known, but not in this app.
        expect(native.supports('offline')).toBe(false);
        expect(native.supports('haptics.success')).toBe(false);
        expect(warn.mock.calls.map(([message]) => message)).toEqual([
            expect.stringContaining('This app has no plugin, method, or command named `camra`.'),
            expect.stringContaining('named `constructor`.'),
        ]);
    });
});

describe('the table behind supports()', () => {
    /** Methods that ask about the app itself, so there is nothing to check first. */
    const questions = ['isNative', 'platform', 'isDesktop', 'isMobile', 'supports', 'invoke', 'app.info', 'app.atLeast'];
    const methods = Object.entries(native)
        .flatMap(([name, value]) => (typeof value === 'function' ? [name] : Object.keys(value).map((method) => `${name}.${method}`)))
        .filter((method) => !questions.includes(method));

    /** Methods that need their plugin without calling it themselves. */
    const silent = ['os.version', 'os.arch', 'notifications.granted', 'offline.onSync', 'offline.as'];

    /** Arguments for the methods that read more than text from them. */
    const args: Record<string, unknown[]> = {
        share: [{ text: 'Hi' }],
        'dialog.actionSheet': [{ actions: ['Share'] }],
        'files.upload': ['/up', '/data/a.pdf'],
        'media.play': [{ url: '/a.mp3', title: 'A' }],
        'oauth.signIn': [{ authorizeUrl: 'https://a.test', tokenUrl: 'https://a.test', clientId: 'a' }],
        'oauth.refresh': [{ tokenUrl: 'https://a.test', clientId: 'a' }, 'token'],
        'oauth.signOut': [{ clientId: 'a', endSessionUrl: 'https://a.test' }],
        'db.transaction': [[]],
        'db.migrate': [{}],
        'nfc.write': [[{ text: 'Hi' }]],
        'http.fetch': ['https://a.test'],
        'window.moveTo': ['center'],
    };

    const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';

    /** Where the methods run that do nothing on Android, or that call no plugin there. */
    const agents: Record<string, string> = {
        'keyboard.accessoryBar': 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
        'updates.check': mac,
        'autostart.enable': mac,
        'autostart.disable': mac,
        'autostart.enabled': mac,
        'process.exit': mac,
        'process.restart': mac,
        'window.moveTo': mac,
        'cli.matches': mac,
        'shell.run': mac,
        'shortcuts.register': mac,
        'dialog.alert': mac,
        'dialog.confirm': mac,
        'dialog.pickFile': mac,
        'dialog.pickFiles': mac,
        'dialog.saveFile': mac,
    };

    /** What each native call answers, for the methods that ask twice. */
    const answers: Record<string, unknown> = {
        'plugin:geolocation|check_permissions': { location: 'granted' },
        'plugin:barcode-scanner|check_permissions': { camera: 'granted' },
        'plugin:notifications|is_permission_granted': true,
        'plugin:path|resolve_directory': '/docs/x',
        'plugin:lairport-oauth|redirect_uri': 'acme://lairport/oauth',
    };

    /** The keys under [plugins] that `method` calls in the app. */
    async function pluginsCalled(method: string): Promise<string[]> {
        const called = new Set<string>();
        const invoke = inApp(method in agents ? agents[method] : android, (command, sent) => {
            // Lairport's own plugins are called `lairport-<key>`, except the app's own `lairport-files`.
            const plugin = command.match(/^plugin:(?:lairport-(?!files\|))?([^|]+)\|/)?.[1] ?? command;
            const event = String(sent?.event ?? '').match(/^([a-z-]+):\/\//)?.[1];
            const key = plugin === 'event' && event ? event : plugin;
            // The app's own plugins, which have no key.
            if (!['lairport', 'lairport-files', 'path'].includes(key)) {
                called.add({ upload: 'transfer', notifications: 'push-notifications' }[key] ?? key);
            }

            return answers[command];
        });
        const page = globals.window as { __TAURI_INTERNALS__: object } & Record<string, unknown>;
        page.__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1 };
        page.location = globals.location = { href: 'https://acme.test/', origin: 'https://acme.test' };
        page.addEventListener = () => {};
        globals.fetch = async () => new Response('{}');

        // A fresh copy, since a page listens to each event only once.
        vi.resetModules();
        const fresh = (await import('../src/index')).native as unknown as Record<string, Record<string, unknown>>;
        // Loading the package reads the push permission, which isn't the method's own call.
        await new Promise((resolve) => setTimeout(resolve));
        called.clear();
        const [group, name] = method.split('.');
        const run = (name ? fresh[group][name] : fresh[group]) as (...given: unknown[]) => unknown;

        try {
            await run(...(args[method] ?? ['x', 'x']));
        } catch {
            // Only what it called matters here.
        }
        await new Promise((resolve) => setTimeout(resolve));

        return [...called];
    }

    const { fetch, location } = globals;

    beforeEach(() => {
        fakePage();
        Object.assign(globals.document as object, { addEventListener: () => {}, readyState: 'complete' });
        vi.spyOn(console, 'error').mockImplementation(() => {});
    });

    afterEach(() => {
        globals.fetch = fetch;
        globals.location = location;
    });

    it.each(methods)('has native.%s, with the plugin it calls', async (method) => {
        const called = await pluginsCalled(method);
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

        appThatSays({ ...details, plugins: ['another-plugin'], debug: true });
        // Without a plugin of its own, a method needs only the app.
        expect(native.supports(method)).toBe(called.length === 0 && !silent.includes(method));
        expect(warn).not.toHaveBeenCalled();

        if (called.length > 0) {
            appThatSays({ ...details, plugins: called, platform: agents[method] === mac ? 'macos' : 'android' });
            expect(native.supports(method)).toBe(true);
        }
    });

    it.each(['pickFile', 'pickFiles', 'saveFile'])('has no dialog.%s on a phone, whose app has the dialog plugin', (method) => {
        appThatSays(details);
        expect(native.supports(`dialog.${method}`)).toBe(false);
        appThatSays({ ...details, platform: 'windows' });
        expect(native.supports(`dialog.${method}`)).toBe(true);
    });

    it('sees the plugins the methods call', async () => {
        expect(await pluginsCalled('gallery.pick')).toEqual(['camera']);
        expect(await pluginsCalled('push.onTap')).toEqual(['push-notifications']);
        expect(await pluginsCalled('deepLink.onOpen')).toEqual(['deep-link']);
        expect(await pluginsCalled('toast')).toEqual([]);
    });
});

describe('native.app.info', () => {
    it('gives what the app says about itself', () => {
        appThatSays(details);
        expect(native.app.info()).toEqual({
            platform: 'android',
            version: '1.2.0',
            lairport: '0.14.0',
            plugins: ['camera', 'dialog', 'opener', 'os'],
        });
    });

    it('has nulls for what an older app does not say', () => {
        appThatSays({ platform: 'android' }, 'Lairport/1.1.0 (android; tabs)');
        expect(native.app.info()).toEqual({ platform: 'android', version: '1.1.0', lairport: null, plugins: null });

        appThatSays();
        expect(native.app.info()).toEqual({ platform: 'android', version: null, lairport: null, plugins: null });
    });

    it('is null in a browser and on the server', () => {
        globals.window = {};
        expect(native.app.info()).toBeNull();
        delete globals.window;
        expect(native.app.info()).toBeNull();
    });
});

describe('native.app.atLeast', () => {
    it.each([
        ['1.10.0', '1.9.0', true],
        ['1.9.0', '1.10.0', false],
        ['1.0.0', '1.0.1', false],
        ['1.0.0', '1.0.0', true],
        ['2.0.0', '1.9.9', true],
        ['1.4.0-beta.1', '1.4.0', true],
        ['1.4.0+12', '1.4.0-rc.1', true],
        ['1.4', '1.0.0', false],
        ['1.4.0', 'next', false],
    ])('reads version %s against %s as %s', (version, minimum, expected) => {
        appThatSays(undefined, `Lairport/${version} (android)`);
        expect(native.app.atLeast(minimum)).toBe(expected);
    });

    it('does not take the Lairport version for the app version', () => {
        appThatSays(undefined, 'Lairport/1.0.0 (android; header; tabs; lairport/0.14.0)');
        expect(native.app.atLeast('0.14.0')).toBe(true);
        expect(native.app.atLeast('1.0.1')).toBe(false);
    });

    it('is false in a browser, on the server, and in an app without the marker', () => {
        appThatSays();
        expect(native.app.atLeast('0.0.1')).toBe(false);
        globals.window = {};
        globals.navigator = { userAgent: 'Mozilla/5.0 (X11; Linux x86_64) Chrome/143.0.0.0' };
        expect(native.app.atLeast('0.0.1')).toBe(false);
        delete globals.window;
        delete globals.navigator;
        expect(native.app.atLeast('0.0.1')).toBe(false);
    });
});
