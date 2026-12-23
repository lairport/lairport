import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const iphone = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)';
const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** A fresh copy of the package, as a page load gives. */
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

describe('native.log', () => {
    const levels = [
        ['trace', 1, 'debug'],
        ['debug', 2, 'debug'],
        ['info', 3, 'info'],
        ['warn', 4, 'warn'],
        ['error', 5, 'error'],
    ] as const;

    it.each(levels)('sends %s to the app as level %i', async (name, level, method) => {
        const print = vi.spyOn(console, method).mockImplementation(() => {});
        const invoke = inApp(android);

        await native.log[name]('Saved.');
        expect(invoke.mock.calls).toEqual([['plugin:log|log', { level, message: 'Saved.' }]]);
        expect(print).not.toHaveBeenCalled();
    });

    it.each(levels)('prints %s in a browser, and in an app that refuses it', async (name, _, method) => {
        const print = vi.spyOn(console, method).mockImplementation(() => {});

        globals.window = {};
        await native.log[name]('One');
        inApp(android, notInApp);
        await native.log[name]('Two');
        inApp(android, () => {
            throw 'log.log not allowed on origin';
        });
        await native.log[name]('Three');
        expect(print.mock.calls).toEqual([['One'], ['Two'], ['Three']]);
    });
});

describe('native.nfc', () => {
    const text = (value: string) => [...new TextEncoder().encode(value)];
    /** The bytes as Android sends them, from -128 to 127. */
    const signed = (bytes: number[]) => [...Int8Array.from(bytes)];

    it('asks whether the phone can use NFC', async () => {
        const invoke = inApp(android, () => ({ available: true }));
        expect(await native.nfc.available()).toBe(true);
        expect(invoke.mock.calls).toEqual([['plugin:nfc|is_available', undefined]]);

        inApp(android, () => ({ available: false }));
        expect(await native.nfc.available()).toBe(false);
    });

    it('is not available in a browser, on the desktop, or when the app refuses', async () => {
        globals.window = {};
        expect(await native.nfc.available()).toBe(false);

        const invoke = inApp(mac, () => ({ available: true }));
        expect(await native.nfc.available()).toBe(false);
        expect(invoke).not.toHaveBeenCalled();

        inApp(android, notInApp);
        expect(await native.nfc.available()).toBe(false);
    });

    it.each([
        ['Android', android, { tag: {} }],
        ['iOS', iphone, { ndef: {} }],
    ])('scans on %s for the tags it can find there', async (_, agent, kind) => {
        const invoke = inApp(agent, () => ({ id: signed([0x04, 0xa2, 0xff]), kind: ['NfcA'], records: [] }));

        expect(await native.nfc.scan({ message: 'Hold it here.' })).toEqual({ id: '04a2ff', kind: ['NfcA'], records: [] });
        expect(invoke.mock.calls).toEqual([['plugin:nfc|scan', { kind, message: 'Hold it here.' }]]);
    });

    it('has no ID for a tag that does not give one', async () => {
        inApp(iphone, () => ({ kind: ['FeliCa'], records: [] }));
        expect((await native.nfc.scan()).id).toBeNull();
    });

    it('writes on iOS in one session', async () => {
        const invoke = inApp(iphone);

        await native.nfc.write([{ text: 'Hi' }, { url: 'https://www.acme.test/1' }]);
        expect(invoke.mock.calls).toEqual([
            [
                'plugin:nfc|write',
                {
                    records: [
                        { format: 1, kind: [0x54], id: [], payload: [2, ...text('enHi')] },
                        { format: 1, kind: [0x55], id: [], payload: [2, ...text('acme.test/1')] },
                    ],
                },
            ],
        ]);
    });

    it('scans first on Android, so each write goes to the tag at the phone', async () => {
        const invoke = inApp(android, () => ({ id: [1], kind: [], records: [] }));

        await native.nfc.write([{ text: 'One' }]);
        await native.nfc.write([{ text: 'Two' }]);
        expect(invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:nfc|scan',
            'plugin:nfc|write',
            'plugin:nfc|scan',
            'plugin:nfc|write',
        ]);
        expect(invoke.mock.calls[0][1]).toEqual({ kind: { tag: {} }, keepSessionAlive: true });
    });

    it.each([android, iphone])('reads back the records it wrote (%s)', async (agent) => {
        let onTag: { format: number; kind: number[]; id: number[]; payload: number[] }[] = [];
        inApp(agent, (command, args) => {
            if (command === 'plugin:nfc|write') {
                onTag = args?.records as typeof onTag;
            }

            return {
                id: [1],
                kind: [],
                records: onTag.map(({ format, payload, ...record }) => ({ ...record, tnf: format, payload: signed(payload) })),
            };
        });
        const records = [
            { text: 'Pompe à chaleur 暖房' },
            { text: '' },
            { url: 'https://acme.test/équipement?id=7' },
            { url: 'http://www.acme.test' },
            { url: 'tel:+15551234' },
            { url: 'urn:epc:id:sgtin:1.2.3' },
            { url: 'urn:isbn:123' },
            { url: 'acme://pumps/7' },
        ];

        await native.nfc.write(records);
        const read = (await native.nfc.scan()).records;
        expect(read.map(({ bytes, ...record }) => record)).toEqual(records);
        expect(read[0].bytes).toEqual(Uint8Array.from(onTag[0].payload));
    });

    it('reads UTF-16 text and whole addresses, and leaves other records as bytes', async () => {
        inApp(android, () => ({
            id: [1],
            kind: [],
            records: [
                { tnf: 1, kind: [0x54], id: [], payload: [0x82, ...text('en'), 0, 0x48, 0, 0x69] },
                { tnf: 1, kind: [0x54], id: [], payload: [0x82, ...text('en'), 0xff, 0xfe, 0x48, 0, 0x69, 0] },
                { tnf: 3, kind: text('https://acme.test'), id: [], payload: [] },
                { tnf: 2, kind: text('text/plain'), id: [], payload: [-1, 1] },
            ],
        }));

        expect((await native.nfc.scan()).records).toEqual([
            { text: 'Hi', bytes: expect.any(Uint8Array) },
            { text: 'Hi', bytes: expect.any(Uint8Array) },
            { url: 'https://acme.test', bytes: new Uint8Array() },
            { bytes: Uint8Array.of(255, 1) },
        ]);
    });

    it.each([[[]], [[{ title: 'Hi' }]]])('refuses to write %j', async (records) => {
        const invoke = inApp(android);

        expect((await rejection(native.nfc.write(records as unknown as { text: string }[]))).message).toBe(
            "Pass at least one record to write, each like `{ text: 'Pump 7' }` or `{ url: 'https://acme.com/pumps/7' }`.",
        );
        expect(invoke).not.toHaveBeenCalled();
    });

    it('is not for the desktop', async () => {
        const invoke = inApp(mac);

        for (const call of [native.nfc.scan(), native.nfc.write([{ text: 'Hi' }])]) {
            expect(await rejection(call)).toMatchObject({ name: 'UnsupportedError', feature: 'nfc' });
        }
        expect(invoke).not.toHaveBeenCalled();
    });
});

describe('native.autostart', () => {
    it('turns opening at login on and off', async () => {
        const invoke = inApp(mac, (command) => (command.endsWith('is_enabled') ? true : undefined));

        await native.autostart.enable();
        await native.autostart.disable();
        expect(await native.autostart.enabled()).toBe(true);
        expect(invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:autostart|enable',
            'plugin:autostart|disable',
            'plugin:autostart|is_enabled',
        ]);
    });
});

describe('native.process', () => {
    it('quits and restarts the app', async () => {
        const invoke = inApp(mac);

        await native.process.exit();
        await native.process.restart();
        expect(invoke.mock.calls).toEqual([
            ['plugin:process|exit', { code: 0 }],
            ['plugin:process|restart', undefined],
        ]);
    });
});

describe('native.window', () => {
    it.each([
        ['top-left', 0],
        ['top-right', 1],
        ['bottom-left', 2],
        ['bottom-right', 3],
        ['top-center', 4],
        ['bottom-center', 5],
        ['left-center', 6],
        ['right-center', 7],
        ['center', 8],
    ] as const)('moves the window to %s', async (name, position) => {
        const invoke = inApp(mac);

        await native.window.moveTo(name);
        expect(invoke.mock.calls).toEqual([['plugin:positioner|move_window', { position }]]);
    });

    it('names the places when it does not know one', async () => {
        const invoke = inApp(mac);

        expect((await rejection(native.window.moveTo('middle' as 'center'))).message).toBe(
            'The window has no place `middle`. Use `top-left`, `top-right`, `bottom-left`, `bottom-right`, `top-center`, `bottom-center`, `left-center`, `right-center`, or `center`.',
        );
        expect(invoke).not.toHaveBeenCalled();
    });
});

describe('native.cli', () => {
    it('gives the arguments the app was opened with', async () => {
        const invoke = inApp(mac, () => ({
            args: {
                open: { value: '/reports', occurrences: 1 },
                tag: { value: ['a', 'b'], occurrences: 2 },
                quiet: { value: false, occurrences: 0 },
                export: { value: null, occurrences: 0 },
                // Sync adds this one for the links that open the app.
                'deep-link': { value: 'acme://reports/7', occurrences: 1 },
            },
            subcommand: null,
        }));

        expect(await native.cli.matches()).toEqual({ open: '/reports', tag: ['a', 'b'], quiet: false });
        expect(invoke.mock.calls).toEqual([['plugin:cli|cli_matches', undefined]]);
    });
});

describe('native.shell', () => {
    it('runs a named command, without an environment or a folder', async () => {
        const invoke = inApp(mac, () => ({ code: 1, signal: null, stdout: 'out', stderr: 'err' }));

        expect(await native.shell.run('convert', ['-i', 'a.mov'])).toEqual({ code: 1, stdout: 'out', stderr: 'err' });
        await native.shell.run('version');
        expect(invoke.mock.calls).toEqual([
            ['plugin:shell|execute', { program: 'convert', args: ['-i', 'a.mov'], options: { encoding: 'utf-8' } }],
            ['plugin:shell|execute', { program: 'version', args: [], options: { encoding: 'utf-8' } }],
        ]);
    });
});

describe('native.shortcuts', () => {
    const shortcut = 'CommandOrControl+Shift+K';

    /** What the app makes of the spellings these tests use. */
    const parsed = (name: string) =>
        name
            .toLowerCase()
            .split('+')
            .map((part) => part.trim())
            .map((part) => ({ commandorcontrol: 'super', cmdorctrl: 'super', cmd: 'super', ctrl: 'control', option: 'alt' })[part] ?? part)
            .map((part) => ({ keyk: 'k', digit1: '1', slash: '/', arrowup: 'up', num1: 'numpad1', numplus: 'numpadadd', numpadplus: 'numpadadd', esc: 'escape' })[part] ?? part)
            .sort()
            .join('+');

    /** A desktop app that keeps its shortcuts when the page loads again, and `press`es one. */
    function appWithShortcuts(registered = new Map<string, string>()) {
        const channels = new Map<string, (raw: unknown) => void>();
        const invoke = inApp(mac, (command, args) => {
            const name = parsed((args?.shortcut ?? (args?.shortcuts as string[])[0]) as string);

            if (command.endsWith('|is_registered')) {
                return registered.has(name);
            }

            if (command.endsWith('|unregister')) {
                registered.delete(name);
            } else if (registered.has(name)) {
                throw 'HotKey already registered';
            } else {
                registered.set(name, args?.handler as string);
            }
        });
        Object.assign((globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, {
            transformCallback: (callback: (raw: unknown) => void) => {
                channels.set(`__CHANNEL__:${channels.size}`, callback);

                return channels.size - 1;
            },
        });
        const press = (name = shortcut) =>
            ['Pressed', 'Released'].forEach((state, index) =>
                channels.get(registered.get(parsed(name)) ?? '')?.({ index, message: { shortcut: name, id: 1, state } }),
            );

        return { invoke, press, registered };
    }

    const settled = () => new Promise((resolve) => setTimeout(resolve));

    it('calls back once for each press, until the returned function removes it', async () => {
        const { invoke, press, registered } = appWithShortcuts();
        const callback = vi.fn();

        const stop = await native.shortcuts.register(shortcut, callback);
        press();
        expect(callback.mock.calls).toEqual([[]]);

        stop();
        stop();
        await settled();
        expect(registered.size).toBe(0);
        expect(invoke.mock.calls).toEqual([
            ['plugin:global-shortcut|is_registered', { shortcut }],
            ['plugin:global-shortcut|register', { shortcuts: [shortcut], handler: '__CHANNEL__:0' }],
            ['plugin:global-shortcut|unregister', { shortcuts: [shortcut] }],
        ]);
    });

    it('takes over a shortcut from the page that was open before', async () => {
        const { press } = appWithShortcuts(new Map([[parsed(shortcut), 'gone']]));
        const callback = vi.fn();

        await native.shortcuts.register(shortcut, callback);
        press();
        expect(callback).toHaveBeenCalledOnce();
    });

    it('shares one shortcut between callbacks, as when a component mounts twice', async () => {
        const { press, registered } = appWithShortcuts();
        const [first, second] = [vi.fn(), vi.fn()];

        const mounted = native.shortcuts.register(shortcut, first).then((stop) => stop());
        const stop = await native.shortcuts.register(shortcut, second);
        await mounted;
        press();
        expect(first).not.toHaveBeenCalled();
        expect(second).toHaveBeenCalledOnce();

        stop();
        await native.shortcuts.register(shortcut, first);
        press();
        expect(first).toHaveBeenCalledOnce();
        expect(registered.size).toBe(1);
    });

    it.each([
        ['CommandOrControl+Shift+K', 'shift + Cmd+KeyK'],
        ['CmdOrCtrl+K', 'Super+k'],
        ['Ctrl+Option+1', 'Alt+Control+Digit1'],
        ['Ctrl+/', 'Control+Slash'],
        ['Alt+Up', 'Option+ArrowUp'],
        ['Alt+Num1', 'Alt+Numpad1'],
        ['Alt+NumPlus', 'Alt+NumpadAdd'],
        ['Alt+Esc', 'Alt+Escape'],
    ])('shares %s with %s, the same shortcut in other words', async (one, other) => {
        const { press, registered } = appWithShortcuts();
        const [first, second] = [vi.fn(), vi.fn()];

        const stop = await native.shortcuts.register(one, first);
        const stopOther = await native.shortcuts.register(other, second);
        press(one);
        expect(first).toHaveBeenCalledOnce();
        expect(second).toHaveBeenCalledOnce();

        stop();
        await settled();
        press(one);
        expect(second).toHaveBeenCalledTimes(2);

        stopOther();
        await settled();
        expect(registered.size).toBe(0);
    });

    it('keeps different shortcuts apart', async () => {
        const { press, registered } = appWithShortcuts();
        const callback = vi.fn();
        const others = ['Ctrl+K', 'Cmd+Shift+K', 'Alt+1', 'Alt+Num1', 'Alt+NumLock'];

        await native.shortcuts.register('Cmd+K', callback);
        for (const other of others) {
            await native.shortcuts.register(other, () => {});
        }
        others.forEach(press);
        expect(callback).not.toHaveBeenCalled();
        expect(registered.size).toBe(others.length + 1);
    });

    it('gives its shortcuts back when the page goes away, and takes them again when it returns', async () => {
        const { press, registered } = appWithShortcuts();
        const page = new EventTarget();
        Object.assign(globals.window as object, { addEventListener: page.addEventListener.bind(page) });
        const callback = vi.fn();
        await native.shortcuts.register(shortcut, callback);
        await native.shortcuts.register('Alt+1', () => {});

        page.dispatchEvent(new Event('pagehide'));
        await settled();
        expect(registered.size).toBe(0);

        page.dispatchEvent(Object.assign(new Event('pageshow'), { persisted: false }));
        await settled();
        expect(registered.size).toBe(0);

        page.dispatchEvent(Object.assign(new Event('pageshow'), { persisted: true }));
        await settled();
        press();
        expect(callback).toHaveBeenCalledOnce();
        expect(registered.size).toBe(2);
    });

    it('calls the other callbacks when one throws', async () => {
        const { press } = appWithShortcuts();
        const error = vi.spyOn(console, 'error').mockImplementation(() => {});
        const callback = vi.fn();
        const stops = [
            await native.shortcuts.register(shortcut, () => {
                throw new Error('broken callback');
            }),
            await native.shortcuts.register(shortcut, callback),
        ];

        try {
            press();
            expect(callback).toHaveBeenCalledOnce();
            expect(error).toHaveBeenCalledOnce();
        } finally {
            stops.forEach((stop) => stop());
            await settled();
            error.mockRestore();
        }
    });

    it("passes on the app's refusal, and can try again", async () => {
        inApp(mac, () => {
            throw 'A shortcut needs Ctrl, Alt, Cmd, or Super, or a function key.';
        });
        Object.assign((globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, { transformCallback: () => 1 });
        expect(await rejection(native.shortcuts.register('K', () => {}))).toMatchObject({
            name: 'NativeError',
            message: 'A shortcut needs Ctrl, Alt, Cmd, or Super, or a function key.',
            plugin: 'global-shortcut',
        });

        const { registered } = appWithShortcuts();
        await native.shortcuts.register('K', () => {});
        expect(registered.size).toBe(1);
    });
});

describe.each([
    ['nfc', () => native.nfc.scan(), android],
    ['nfc', () => native.nfc.write([{ text: 'Hi' }]), android],
    ['autostart', () => native.autostart.enable(), mac],
    ['autostart', () => native.autostart.disable(), mac],
    ['autostart', () => native.autostart.enabled(), mac],
    ['process', () => native.process.exit(), mac],
    ['process', () => native.process.restart(), mac],
    ['positioner', () => native.window.moveTo('center'), mac],
    ['cli', () => native.cli.matches(), mac],
    ['shell', () => native.shell.run('convert'), mac],
    ['global-shortcut', () => native.shortcuts.register('Alt+K', () => {}), mac],
])('without the plugin %s', (plugin, run, agent) => {
    it('says how to add it', async () => {
        inApp(agent, notInApp);
        Object.assign((globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, { transformCallback: () => 1 });

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: plugin, plugin });
        expect(error.message).toContain(`\`${plugin} = true\``);
    });

    it.each(['a browser', 'server-side rendering', 'the app on another kind of device'])('throws in %s', async (place) => {
        if (place === 'a browser') {
            globals.window = {};
        } else if (place !== 'server-side rendering') {
            inApp(agent === mac ? android : mac);
        }

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: plugin, plugin });
        expect(error.message).toContain(`Check \`native.supports('${plugin}')\` before you call it.`);
    });
});
