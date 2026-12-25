import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** Names that the app's guards refuse. */
const badNames = ['', '/tmp/x', '../x', 'a/b', 'a\\b', 'C:x', 'notes.db', 'x?mode=ro', 'x y', undefined];

/** A fresh copy of the package, as a page load gives. */
let native: typeof import('../src/index').native;

beforeEach(async () => {
    vi.resetModules();
    ({ native } = await import('../src/index'));
});

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
});

describe('native.sql', () => {
    const answers: Record<string, unknown> = {
        'plugin:sql|load': 'sqlite:notes.db',
        'plugin:sql|select': [{ id: 1, title: 'Lunch' }],
        'plugin:sql|execute': [2, 7],
        'plugin:sql|close': true,
    };

    it.each([
        ['a phone', android],
        ['the desktop', mac],
    ])('opens, reads, writes, and closes a database on %s', async (_, agent) => {
        const invoke = inApp(agent, (command) => answers[command]);
        const notes = await native.sql.open('notes');

        expect(await notes.select('SELECT * FROM notes WHERE id = ?', [1])).toEqual([{ id: 1, title: 'Lunch' }]);
        expect(await notes.execute('DELETE FROM notes')).toEqual({ rowsAffected: 2, lastInsertId: 7 });
        await notes.close();

        const db = 'sqlite:notes.db';
        expect(invoke.mock.calls).toEqual([
            ['plugin:sql|load', { db }],
            ['plugin:sql|select', { db, query: 'SELECT * FROM notes WHERE id = ?', values: [1] }],
            ['plugin:sql|execute', { db, query: 'DELETE FROM notes', values: [] }],
            // Without a name, the plugin would close every database.
            ['plugin:sql|close', { db }],
        ]);
    });

    it('sends true and false as SQLite keeps them', async () => {
        const invoke = inApp(android, (command) => answers[command]);
        const notes = await native.sql.open('notes');

        await notes.execute('INSERT INTO notes VALUES (?, ?, ?, ?)', [true, false, null, 'true']);
        await notes.select('SELECT * FROM notes WHERE done = ?', [true]);
        expect(invoke.mock.calls.slice(1).map(([, args]) => args?.values)).toEqual([[1, 0, null, 'true'], [1]]);
    });

    it.each(badNames)('refuses the name %j', async (name) => {
        const invoke = inApp(android);

        expect((await rejection(native.sql.open(name as string))).message).toBe(
            `A database name may have letters, digits, dashes, and underscores, not \`${name}\`.`,
        );
        expect(invoke).not.toHaveBeenCalled();
    });

    it("passes on the database's own errors", async () => {
        inApp(android, (command) => {
            if (command === 'plugin:sql|select') {
                throw 'no such table: notes';
            }
        });
        const notes = await native.sql.open('notes');

        expect(await rejection(notes.select('SELECT * FROM notes'))).toMatchObject({
            name: 'NativeError',
            message: 'no such table: notes',
            plugin: 'sql',
        });
    });
});

describe('native.vault', () => {
    const snapshotPath = '/data/local/secrets.hold';
    const at = { snapshotPath, client: 'lairport' };
    const bytes = (text: string) => [...new TextEncoder().encode(text)];

    /** An app with a vault, whose commands answer with `replies`. */
    function appWithVault(replies: Record<string, (args?: Record<string, unknown>) => unknown> = {}) {
        return inApp(android, (command, args) =>
            command === 'plugin:path|resolve_directory' ? `/data/local/${args?.path}` : replies[command.split('|')[1]]?.(args),
        );
    }

    const sent = (invoke: ReturnType<typeof inApp>) => invoke.mock.calls.map(([command]) => command.split('|')[1]);

    it("opens a vault in the app's local data folder", async () => {
        const invoke = appWithVault();

        await native.vault.open('secrets', 'hunter2');
        expect(invoke.mock.calls).toEqual([
            ['plugin:path|resolve_directory', { directory: 15, path: 'secrets.hold' }],
            ['plugin:stronghold|initialize', { snapshotPath, password: 'hunter2' }],
            ['plugin:stronghold|load_client', at],
        ]);
    });

    it('starts a new vault when the file has none', async () => {
        const invoke = appWithVault({
            load_client: () => {
                throw 'error loading client data; no data present';
            },
        });

        await native.vault.open('secrets', 'hunter2');
        expect(invoke.mock.lastCall).toEqual(['plugin:stronghold|create_client', at]);
    });

    it('never starts a new vault over one it could not read', async () => {
        const invoke = appWithVault({
            load_client: () => {
                throw 'inner error occurred(corrupted)';
            },
        });

        expect(await rejection(native.vault.open('secrets', 'hunter2'))).toMatchObject({ name: 'NativeError', plugin: 'stronghold' });
        expect(sent(invoke)).not.toContain('create_client');
    });

    // The plugin's own texts, the first one as a phone gave it.
    it.each([
        'inner error occurred(invalid file failed to decode/decrypt age content BadFileKey)',
        'inner error occurred(invalid file failed to decode/decrypt age content BadHeaderMac)',
        'inner error occurred(failed to decode/decrypt age content BadFileKey)',
    ])('says that the password is wrong for %j', async (refusal) => {
        const invoke = appWithVault({
            initialize: () => {
                throw refusal;
            },
        });

        expect(await rejection(native.vault.open('secrets', 'wrong'))).toMatchObject({
            name: 'NativeError',
            code: 'wrongPassword',
            plugin: 'stronghold',
            message: 'Wrong password for the vault `secrets`. Check the password and try again.',
            cause: refusal,
        });
        expect(sent(invoke)).toEqual(['resolve_directory', 'initialize']);
    });

    it.each(['inner error occurred(failed to decode/decrypt age content BadChunk)', 'illegal key size, should be (32)'])('keeps the text of another failure: %s', async (refusal) => {
        appWithVault({
            initialize: () => {
                throw refusal;
            },
        });

        expect(await rejection(native.vault.open('secrets', 'hunter2'))).toMatchObject({ code: 'failed', message: refusal });
    });

    it('opens one at a time, and goes on after a wrong password', async () => {
        const invoke = appWithVault({
            initialize: (args) => {
                if (args?.password === 'wrong') {
                    throw 'inner error occurred(bad key)';
                }
            },
        });

        const opened = await Promise.allSettled(['wrong', 'hunter2', 'hunter2'].map((password) => native.vault.open('secrets', password)));
        expect(opened.map(({ status }) => status)).toEqual(['rejected', 'fulfilled', 'fulfilled']);
        expect(sent(invoke).filter((command) => command !== 'resolve_directory')).toEqual(['initialize', 'initialize', 'load_client']);
    });

    /** An app that keeps one vault for a file, and replaces it at `initialize`, as the plugin does. */
    function appThatKeepsVaults() {
        type Values = Map<unknown, unknown>;
        const files = new Map<unknown, Values>();
        const open = new Map<unknown, { saved?: Values; values?: Values }>();
        const valuesOf = (path: unknown) => {
            const values = open.get(path)?.values;

            if (!values) {
                throw 'error loading client data; no data present';
            }

            return values;
        };

        appWithVault({
            initialize: (args) => void open.set(args?.snapshotPath, { saved: files.get(args?.snapshotPath) }),
            load_client: (args) => {
                const vault = open.get(args?.snapshotPath)!;
                vault.values = vault.saved && new Map(vault.saved);
                valuesOf(args?.snapshotPath);
            },
            create_client: (args) => void (open.get(args?.snapshotPath)!.values = new Map()),
            get_store_record: (args) => valuesOf(args?.snapshotPath).get(args?.key) ?? null,
            save_store_record: (args) => void valuesOf(args?.snapshotPath).set(args?.key, args?.value),
            save: (args) => void files.set(args?.snapshotPath, new Map(valuesOf(args?.snapshotPath))),
        });

        return files;
    }

    it('keeps the values of everyone on the page who opens the same vault', async () => {
        const files = appThatKeepsVaults();
        const keep = async (key: string) => {
            const vault = await native.vault.open('secrets', 'hunter2');
            await vault.put(key, key);
            await vault.save();
        };

        await Promise.all([keep('a'), keep('b')]);
        expect([...files.get(snapshotPath)!.keys()].sort()).toEqual(['a', 'b']);
    });

    it('keeps unsaved values when the vault is opened again', async () => {
        const files = appThatKeepsVaults();
        const first = await native.vault.open('secrets', 'hunter2');
        await first.put('a', 1);

        expect(await (await native.vault.open('secrets', 'hunter2')).get('a')).toBe(1);
        await first.save();
        expect([...files.get(snapshotPath)!.keys()]).toEqual(['a']);
    });

    it('refuses another password for an open vault, even one with no file yet', async () => {
        appThatKeepsVaults();
        const first = await native.vault.open('secrets', 'hunter2');
        await first.put('a', 1);

        expect(await rejection(native.vault.open('secrets', 'wrong'))).toMatchObject({
            name: 'NativeError',
            code: 'wrongPassword',
            plugin: 'stronghold',
            message: 'The vault `secrets` is already open on this page with another password.',
        });
        expect(await first.get('a')).toBe(1);
        await expect(native.vault.open('other', 'wrong')).resolves.toBeDefined();
    });

    it('keeps JSON values', async () => {
        const invoke = appWithVault({ get_store_record: () => bytes('{"token":"é"}') });
        const vault = await native.vault.open('secrets', 'hunter2');
        invoke.mockClear();

        await vault.put('api', { token: 'é' });
        expect(await vault.get('api')).toEqual({ token: 'é' });
        await vault.forget('api');
        await vault.save();
        expect(invoke.mock.calls).toEqual([
            ['plugin:stronghold|save_store_record', { ...at, key: 'api', value: bytes('{"token":"é"}') }],
            ['plugin:stronghold|get_store_record', { ...at, key: 'api' }],
            ['plugin:stronghold|remove_store_record', { ...at, key: 'api' }],
            ['plugin:stronghold|save', { snapshotPath }],
        ]);
    });

    it.each([
        ['no value', null],
        ['a value that is not JSON', bytes('{"token')],
    ])('reads %s as missing', async (_, stored) => {
        appWithVault({ get_store_record: () => stored });

        expect(await (await native.vault.open('secrets', 'hunter2')).get('api')).toBeUndefined();
    });

    it.each(badNames)('refuses the name %j', async (name) => {
        const invoke = appWithVault();

        expect((await rejection(native.vault.open(name as string, 'hunter2'))).message).toBe(
            `A vault name may have letters, digits, dashes, and underscores, not \`${name}\`.`,
        );
        expect(invoke).not.toHaveBeenCalled();
    });
});

describe('native.updates', () => {
    const update = { rid: 4, currentVersion: '1.0.0', version: '1.1.0', date: null, body: 'Faster search.', rawJson: {} };

    it('sends only a timeout, and gives null without an update', async () => {
        const invoke = inApp(mac, () => null);

        expect(await native.updates.check()).toBeNull();
        expect(invoke.mock.calls).toEqual([['plugin:updater|check', { timeout: 30_000 }]]);
    });

    it('gives the new version and its notes', async () => {
        inApp(mac, () => update);
        expect(await native.updates.check()).toMatchObject({ version: '1.1.0', notes: 'Faster search.' });

        inApp(mac, () => ({ ...update, body: null }));
        expect(await native.updates.check()).toMatchObject({ version: '1.1.0', notes: null });
    });

    /** Installs an update for which the app sends `messages`, resolving the progress the page heard. */
    async function progressOf(messages: unknown[]) {
        let hear: (raw: unknown) => void = () => {};
        const invoke = inApp(mac, (command) => {
            if (command === 'plugin:updater|check') {
                return update;
            }

            messages.forEach((message, index) => hear({ index, message }));
            hear({ index: messages.length, end: true });
        });
        Object.assign((globals.window as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__, {
            transformCallback: (callback: typeof hear) => {
                hear = callback;

                return 9;
            },
        });
        const heard: unknown[] = [];

        await (await native.updates.check())?.install((progress) => heard.push(progress));
        expect(invoke.mock.lastCall).toEqual(['plugin:updater|download_and_install', { rid: 4, onEvent: '__CHANNEL__:9' }]);

        return heard;
    }

    const chunk = (chunkLength: number) => ({ event: 'Progress', data: { chunkLength } });

    it('adds up the chunks as it installs', async () => {
        const started = { event: 'Started', data: { contentLength: 100 } };

        expect(await progressOf([started, chunk(40), chunk(60), { event: 'Finished' }])).toEqual([
            { loaded: 40, total: 100 },
            { loaded: 100, total: 100 },
        ]);
    });

    it('has no total when the server does not say', async () => {
        expect(await progressOf([{ event: 'Started', data: { contentLength: null } }, chunk(40)])).toEqual([{ loaded: 40, total: null }]);
    });

    it('is not for phones', async () => {
        const invoke = inApp(android);

        expect(await rejection(native.updates.check())).toMatchObject({
            name: 'UnsupportedError',
            feature: 'updater',
            message: "`native.updates.check` needs the desktop app. Check `native.supports('updater')` before you call it.",
        });
        expect(invoke).not.toHaveBeenCalled();
    });
});

describe.each([
    ['sql', () => native.sql.open('notes')],
    ['stronghold', () => native.vault.open('secrets', 'hunter2')],
    ['updater', () => native.updates.check()],
])('without the plugin %s', (plugin, run) => {
    it('says how to add it', async () => {
        inApp(mac, (command) => (command.startsWith('plugin:path|') ? '/data/secrets.hold' : notInApp(command)));

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: plugin, plugin });
        expect(error.message).toContain(`\`${plugin} = true\``);
    });

    it.each(['a browser', 'server-side rendering'])('throws in %s', async (place) => {
        if (place === 'a browser') {
            globals.window = {};
        }

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: plugin, plugin });
        expect(error.message).toContain(`Check \`native.supports('${plugin}')\` before you call it.`);
    });
});
