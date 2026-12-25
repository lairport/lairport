import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { globals, inApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';

/** Runs the page in an app with Tauri's callbacks, where `send` is the native side of a listener. */
function listeningApp(reply?: (command: string, args?: Record<string, unknown>) => unknown) {
    const invoke = inApp(android, reply);
    const callbacks = new Map<number, (raw: unknown) => void>();
    let ids = 0;
    Object.assign((globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, {
        transformCallback: (callback: (raw: unknown) => void) => {
            callbacks.set(++ids, callback);

            return ids;
        },
        unregisterCallback: (id: number) => void callbacks.delete(id),
    });
    const sent = (command: string) => invoke.mock.calls.filter(([name]) => name.endsWith(`|${command}`)).map(([, args]) => args!);

    return {
        invoke,
        callbacks,
        send: (id: number, message: unknown, index = 0) => callbacks.get(id)?.({ index, message }),
        /** The IDs of the registered and removed listeners, in order. */
        registered: () => sent('register_listener').map(({ handler }) => Number(String(handler).replace('__CHANNEL__:', ''))),
        removed: () => sent('remove_listener').map(({ channelId }) => channelId),
    };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

/** A fresh copy of the package, as a page load gives. */
let native: typeof import('../src/index').native;
let connectRouter: typeof import('../src/index').connectRouter;
let warn: ReturnType<typeof vi.spyOn>;
const unhandled = vi.fn();
const process = globals.process as Record<'on' | 'off', (event: string, listener: () => void) => void>;

beforeEach(async () => {
    vi.resetModules();
    ({ native, connectRouter } = await import('../src/index'));
    warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    unhandled.mockClear();
    process.on('unhandledRejection', unhandled);
});

afterEach(async () => {
    await settle();
    process.off('unhandledRejection', unhandled);
    delete globals.window;
    delete globals.navigator;
    delete globals.document;
    vi.restoreAllMocks();
    expect(unhandled).not.toHaveBeenCalled();
});

describe.each([
    ['keyboard.onChange', 'keyboard', 'change', (callback: () => void) => native.keyboard.onChange(callback)],
    ['media.onChange', 'media', 'change', (callback: () => void) => native.media.onChange(callback)],
    ['microphone.onLevel', 'microphone', 'level', (callback: () => void) => native.microphone.onLevel(callback)],
    ['microphone.onInterrupt', 'microphone', 'interrupted', (callback: () => void) => native.microphone.onInterrupt(callback)],
])('%s', (_, plugin, event, listen) => {
    it('removes its native listener each time the page stops', async () => {
        const app = listeningApp();

        for (let round = 0; round < 20; round++) {
            const stop = listen(() => {});
            await settle();
            stop();
            await settle();
        }

        expect(app.registered()).toHaveLength(20);
        expect(app.removed()).toEqual(app.registered());
        expect(app.invoke).toHaveBeenLastCalledWith(`plugin:lairport-${plugin}|remove_listener`, { event, channelId: 20 });
        expect(app.callbacks.size).toBe(0);
    });

    it('waits for the registration before it removes the listener', async () => {
        const waiting: (() => void)[] = [];
        const app = listeningApp((command) =>
            command.endsWith('|register_listener') ? new Promise<void>((resolve) => waiting.push(resolve)) : undefined,
        );

        for (let round = 0; round < 20; round++) {
            listen(() => {})();
        }

        await settle();
        expect(app.registered()).toHaveLength(20);
        expect(app.removed()).toEqual([]);

        waiting.forEach((resolve) => resolve());
        await settle();
        expect(app.removed()).toEqual(app.registered());
        expect(app.callbacks.size).toBe(0);
    });

    it('shares one native listener, until the last callback leaves', async () => {
        const app = listeningApp();
        const heard = [vi.fn(), vi.fn(), vi.fn()];
        const stops = heard.map((callback) => listen(callback));
        await settle();
        expect(app.registered()).toEqual([1]);

        app.send(1, {});
        stops[0]();
        stops[0]();
        app.send(1, {}, 1);
        expect(heard.map((callback) => callback.mock.calls.length)).toEqual([1, 2, 2]);

        await settle();
        expect(app.removed()).toEqual([]);
        stops[1]();
        stops[2]();
        await settle();
        expect(app.removed()).toEqual([1]);
    });

    it('ignores an app that refuses to remove the listener', async () => {
        const app = listeningApp((command) => {
            if (command.endsWith('|remove_listener')) {
                throw `Command ${command} not allowed by ACL`;
            }
        });
        const heard = vi.fn();
        const stop = listen(heard);
        await settle();
        stop();
        await settle();

        // The app still sends the event, which must reach nobody.
        app.send(1, {});
        expect(heard).not.toHaveBeenCalled();
        expect(warn).not.toHaveBeenCalled();
    });

    it('says once that the app lacks the plugin, and tries again on a later call', async () => {
        let refuse = true;
        const app = listeningApp((command) => {
            if (refuse) {
                throw `Command ${command} not allowed by ACL`;
            }
        });
        const [early, late] = [vi.fn(), vi.fn()];
        listen(early);
        listen(() => {});
        await settle();
        listen(() => {});
        await settle();
        expect(warn.mock.calls).toEqual([[expect.stringContaining(`\`${plugin} = true\` under [plugins]`)]]);
        expect(app.callbacks.size).toBe(0);

        refuse = false;
        listen(late);
        await settle();
        app.send(app.registered().at(-1)!, {});
        expect(early).toHaveBeenCalledOnce();
        expect(late).toHaveBeenCalledOnce();
    });
});

it('calls the other callbacks when one throws', async () => {
    const app = listeningApp();
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const heard = vi.fn();
    native.keyboard.onChange(() => {
        throw new Error('broken callback');
    });
    native.keyboard.onChange(heard);
    await settle();

    app.send(1, { open: true, height: 291 });
    expect(heard).toHaveBeenCalledWith({ open: true, height: 291 });
    expect(error).toHaveBeenCalledOnce();
});

it('skips a callback that an earlier one stopped', async () => {
    const app = listeningApp();
    const heard = vi.fn();
    native.keyboard.onChange(() => stop());
    const stop = native.keyboard.onChange(heard);
    await settle();

    app.send(1, { open: true, height: 291 });
    expect(heard).not.toHaveBeenCalled();
});

it('keeps the listeners of plugins that have no way to remove one', async () => {
    const app = listeningApp();
    const heard = vi.fn();

    for (let round = 0; round < 3; round++) {
        const stops = [
            native.app.onPause(heard),
            native.app.onResume(heard),
            native.push.onTap(heard),
            native.push.onReceive(heard),
            native.privacyScreen.onLock(heard),
            native.privacyScreen.onUnlock(heard),
        ];
        await settle();
        stops.forEach((stop) => stop());
        await settle();
    }

    expect(app.registered()).toEqual([1, 2, 3, 4, 5, 6]);
    expect(app.removed()).toEqual([]);
    app.registered().forEach((id) => app.send(id, {}));
    expect(heard).not.toHaveBeenCalled();
});

it("follows the page's visibility in a browser until the page stops", () => {
    const listeners = new Set<() => void>();
    const document = {
        visibilityState: 'visible',
        addEventListener: (_: string, listener: () => void) => listeners.add(listener),
        removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
    };
    globals.document = document;
    const turn = (state: string) => {
        document.visibilityState = state;
        listeners.forEach((listener) => listener());
    };
    const [paused, resumed] = [vi.fn(), vi.fn()];
    const stops = [native.app.onPause(paused), native.app.onResume(resumed)];

    turn('hidden');
    expect([paused.mock.calls.length, resumed.mock.calls.length]).toEqual([1, 0]);
    turn('visible');
    expect([paused.mock.calls.length, resumed.mock.calls.length]).toEqual([1, 1]);
    stops.forEach((stop) => stop());
    expect(listeners.size).toBe(0);
});

describe('native.push', () => {
    it('waits for the tap listener before it asks for the token', async () => {
        let listening = () => {};
        const { invoke } = listeningApp((command) => {
            if (command === 'plugin:notifications|register_listener') {
                return new Promise<void>((resolve) => (listening = resolve));
            }

            return command === 'plugin:notifications|is_permission_granted' ? true : 'fcm-token';
        });
        const commands = () => invoke.mock.calls.map(([command]) => command.split('|')[1]);

        // A tap callback that came first is still registering its listener.
        native.push.onTap(() => {});
        const token = native.push.register();
        await settle();
        expect(commands()).toEqual(['register_listener', 'is_permission_granted']);

        listening();
        expect(await token).toEqual({ token: 'fcm-token', platform: 'android' });
        expect(commands().slice(2)).toEqual(['set_click_listener_active', 'register_for_push_notifications']);
    });

    it('sets the tap listener up again after a failure, without a second native listener', async () => {
        let refuse = true;
        const app = listeningApp((command) => {
            if (command === 'plugin:notifications|set_click_listener_active' && refuse) {
                throw 'The app is closing.';
            }
        });
        const tapped = vi.fn();
        native.push.onTap(tapped);
        await settle();
        expect(warn.mock.calls).toEqual([['The app is closing.']]);

        refuse = false;
        native.push.onTap(() => {});
        await settle();
        expect(app.registered()).toEqual([1]);
        app.send(1, { data: { url: '/orders/42' } });
        expect(tapped).toHaveBeenCalledOnce();
    });

    it('calls the other tap callbacks when one throws', async () => {
        const app = listeningApp();
        const error = vi.spyOn(console, 'error').mockImplementation(() => {});
        const tapped = vi.fn();
        native.push.onTap(() => {
            throw new Error('broken callback');
        });
        native.push.onTap(tapped);
        await settle();

        app.send(1, { data: { url: '/orders/42' } });
        expect(tapped).toHaveBeenCalledWith({ data: { url: '/orders/42' } });
        expect(error).toHaveBeenCalledOnce();
    });
});

it('warns when the app refuses a notification', async () => {
    listeningApp((command) => {
        if (command === 'plugin:notifications|notify') {
            throw 'The notification has no channel.';
        }

        return true;
    });

    native.notifications.send('Order shipped');
    await settle();
    expect(warn.mock.calls).toEqual([['The notification has no channel.']]);
});

describe('an app that refuses every call', () => {
    const refused = (command: string) => {
        throw `Command ${command} not allowed by ACL`;
    };

    it('names each lifecycle method that the page uses', async () => {
        listeningApp(refused);
        const tooOld = (method: string) => [
            `This app is too old for \`native.${method}\`. Check \`native.supports('${method}')\` before you call it.`,
        ];

        native.app.onResume(() => {});
        await settle();
        expect(warn.mock.calls).toEqual([tooOld('app.onResume')]);

        native.app.onPause(() => {});
        await settle();
        expect(warn.mock.calls).toEqual([tooOld('app.onResume'), tooOld('app.onPause')]);
    });

    it('leaves no rejection unhandled, also as the page loads', async () => {
        listeningApp(refused);
        vi.resetModules();
        ({ native } = await import('../src/index'));

        native.push.onTap(() => {});
        native.push.onReceive(() => {});
        native.privacyScreen.onLock(() => {});
        native.app.onPause(() => {});
        native.notifications.send('Order shipped');
        await settle();
        expect(unhandled).not.toHaveBeenCalled();
    });

    /** Makes three visits, each with its page. */
    async function visitThreePages() {
        const listeners: Record<string, (event: never) => void> = {};
        const on = (name: string, callback: (event: never) => void) => {
            const earlier = listeners[name];
            listeners[name] = (event) => {
                earlier?.(event);
                callback(event);
            };
        };
        connectRouter({ visit: vi.fn(), reload: vi.fn(), remember: vi.fn(), restore: vi.fn(), on } as unknown as Parameters<typeof connectRouter>[0]);

        Object.assign(globals.window as object, { location: new URL('http://localhost/') });

        for (const url of ['/a', '/b', '/c']) {
            listeners.before({ detail: { visit: { url: new URL(url, 'http://localhost'), method: 'get' } } } as never);
            await settle();
            listeners.navigate({ detail: { page: { component: 'A', url, props: {} } } } as never);
            await settle();
        }
    }

    it('hears about the visits and pages once', async () => {
        const { invoke } = listeningApp(refused);

        await visitThreePages();
        const heard = invoke.mock.calls.map(([command]) => command).filter((command) => command.startsWith('plugin:lairport|'));
        expect(heard).toEqual(['plugin:lairport|visiting', 'plugin:lairport|page']);
        expect(warn).not.toHaveBeenCalled();
    });

    it('still hears about the next page after another error', async () => {
        const { invoke } = listeningApp(() => {
            throw 'The screen is closing.';
        });

        await visitThreePages();
        expect(invoke.mock.calls.filter(([command]) => command.startsWith('plugin:lairport|'))).toHaveLength(6);
    });
});
