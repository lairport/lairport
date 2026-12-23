import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { globals, inApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';

/** Runs the page in an app whose plugins answer to `names`, refusing others as a release build does. */
function appWith(names: string[], reply?: (command: string) => unknown) {
    return inApp(android, (command) => {
        if (!names.some((name) => command.startsWith(`plugin:${name}|`))) {
            throw `Command ${command} not allowed by ACL`;
        }

        return reply?.(command);
    });
}

const commands = (invoke: ReturnType<typeof inApp>) => invoke.mock.calls.map(([command]) => command);

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** A fresh copy of the package, as a page load gives, since it remembers the names that worked. */
let native: typeof import('../src/index').native;

beforeEach(async () => {
    vi.resetModules();
    ({ native } = await import('../src/index'));
});

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    vi.restoreAllMocks();
});

describe.each([
    ['a free plugin', 'device', 'model', () => native.device.model()],
    ['a paid plugin', 'offline', 'forget', () => native.offline.forget('a')],
])('the Tauri name of %s', (_, key, command, run) => {
    it('is the new one alone in a new app', async () => {
        const invoke = appWith([`lairport-${key}`]);

        await run();
        await run();
        expect(commands(invoke)).toEqual([`plugin:lairport-${key}|${command}`, `plugin:lairport-${key}|${command}`]);
    });

    it('is tried both ways once in an old app, then only the old one', async () => {
        const invoke = appWith([key]);

        await run();
        await run();
        expect(commands(invoke)).toEqual([`plugin:lairport-${key}|${command}`, `plugin:${key}|${command}`, `plugin:${key}|${command}`]);
    });

    it('is not tried the old way after another error', async () => {
        const invoke = appWith([`lairport-${key}`], () => {
            throw { code: 'busy', message: 'Something else is running.' };
        });

        expect(await rejection(run())).toMatchObject({ name: 'NativeError', code: 'busy', plugin: key });
        expect(commands(invoke)).toEqual([`plugin:lairport-${key}|${command}`]);
    });

    it('is not tried the old way when the page may not call native code', async () => {
        const invoke = inApp(android, () => {
            throw `lairport-${key}.${command} not allowed on origin [remote: https://other.test].`;
        });

        expect(await rejection(run())).toMatchObject({ code: 'denied', plugin: key });
        expect(invoke).toHaveBeenCalledTimes(1);
    });

    it('stays out of the error when the app has neither', async () => {
        appWith([]);

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: key, plugin: key });
        expect(error.message).toContain(`\`${key} = true\``);
        expect(error.message).not.toContain(`lairport-${key}`);
    });
});

describe('the name that worked', () => {
    it('is not changed by a command that fails under both', async () => {
        const invoke = inApp(android, (command) => {
            if (command !== 'plugin:device|model') {
                throw `Command ${command} not allowed by ACL`;
            }
        });

        // Nothing has worked yet, so the next call tries both again.
        await rejection(native.device.battery());
        await native.device.model();
        expect(commands(invoke)).toEqual([
            'plugin:lairport-device|battery',
            'plugin:device|battery',
            'plugin:lairport-device|model',
            'plugin:device|model',
        ]);

        invoke.mockClear();
        await rejection(native.device.battery());
        await native.device.model();
        expect(commands(invoke)).toEqual(['plugin:device|battery', 'plugin:device|model']);
    });

    it('is kept for each plugin on its own', async () => {
        const invoke = appWith(['device', 'lairport-review']);

        await native.device.model();
        await native.review.request();
        expect(commands(invoke)).toEqual(['plugin:lairport-device|model', 'plugin:device|model', 'plugin:lairport-review|request']);
    });
});

describe('a 0.13 app that lacks only the command', () => {
    /** Answers `works` and refuses the rest as a release build does. The app lists no plugins. */
    const appWithOnly = (works: string) =>
        inApp(android, (command) => {
            if (command !== works) {
                throw `Command ${command} not allowed by ACL`;
            }
        });

    it.each([
        ['a paid plugin', 'secure-storage', 'plugin:secure-storage|get', () => native.secureStorage.get('a'), () => native.secureStorage.forget('a')],
        ['a free plugin', 'device', 'plugin:device|model', () => native.device.model(), () => native.device.battery()],
        ["one of Tauri's", 'clipboard-manager', 'plugin:clipboard-manager|write_text', () => native.clipboard.copy('a'), () => native.clipboard.read()],
    ])(
        'is told to upgrade %s that answered before',
        async (_, key, works, first, second) => {
            appWithOnly(works);
            await first();

            const error = await rejection(second());
            expect(error).toMatchObject({ name: 'UnsupportedError', feature: key });
            expect(error.message).toContain(`This app has an older version of \`${key}\``);
        },
    );
});

describe('the old name in native.invoke()', () => {
    it('is answered with the new one in an app that has the plugin', async () => {
        const invoke = appWith(['lairport-camera']);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { plugins: ['camera'] };

        const error = await rejection(native.invoke('plugin:camera|pick'));
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: 'camera', cause: 'Command plugin:camera|pick not allowed by ACL' });
        expect(error.message).toBe(
            'This app knows the `camera` plugin as `lairport-camera`. Call `plugin:lairport-camera|pick` instead of `plugin:camera|pick`.',
        );
        expect(commands(invoke)).toEqual(['plugin:camera|pick']);

        // Under the new name, only the command is missing.
        appWith([]);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { plugins: ['camera'] };
        expect((await rejection(native.invoke('plugin:lairport-camera|pick'))).message).toContain('Run `lairport upgrade`');
    });

    it('is not blamed in an app without the plugin', async () => {
        appWith([]);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { plugins: ['device'] };

        expect((await rejection(native.invoke('plugin:camera|pick'))).message).toContain('`camera = true` under [plugins]');
    });
});

it("falls back past a 0.13 app's own `lairport-offline` plugin, the offline page", async () => {
    const invoke = inApp(android, (command) => {
        // The page's plugin is there, but has no commands, as a debug build says.
        if (command.startsWith('plugin:lairport-offline|')) {
            throw 'lairport-offline.entries not allowed. Plugin not found';
        }

        return [{ id: 'a' }];
    });

    expect(await native.offline.queued()).toEqual([{ id: 'a', owner: null }]);
    expect(commands(invoke)).toEqual(['plugin:lairport-offline|entries', 'plugin:offline|entries']);
});

it('shares under either name', async () => {
    const invoke = appWith(['share'], () => ({ shared: true }));

    expect(await native.share({ text: 'Hi' })).toBe(true);
    expect(commands(invoke)).toEqual(['plugin:lairport-share|share', 'plugin:share|share']);
});

it('listens under either name', async () => {
    const invoke = appWith(['keyboard']);
    (globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__ = { invoke, transformCallback: () => 7 };

    native.keyboard.onChange(() => {});
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
    expect(invoke.mock.calls).toEqual([
        ['plugin:lairport-keyboard|register_listener', { event: 'change', handler: '__CHANNEL__:7' }],
        ['plugin:keyboard|register_listener', { event: 'change', handler: '__CHANNEL__:7' }],
    ]);
});

it("leaves Tauri's own plugins and the app's own alone", async () => {
    const invoke = appWith([]);

    await native.haptics.success();
    await rejection(native.files.list());
    expect(commands(invoke)).toEqual(['plugin:haptics|notification_feedback', 'plugin:lairport-files|list']);
});
