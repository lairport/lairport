import { afterEach, describe, expect, it, vi } from 'vitest';

import { NativeError, NewerSchemaError, native, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    vi.restoreAllMocks();
});

/** The commands the page sent, without the plugin's name. */
function commands(invoke: ReturnType<typeof inApp>): string[] {
    return invoke.mock.calls.map(([command]) => command.split('|')[1]);
}

describe('the local database, a paid plugin', () => {
    it('sends queries with their bindings and reads back what the plugin returns', async () => {
        const invoke = inApp(undefined, (command, args) => {
            if (command === 'plugin:lairport-sqlite|select') {
                if (args?.sql === 'SELECT migration FROM migrations') {
                    return [];
                }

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
            ['plugin:lairport-sqlite|select', { sql: 'SELECT migration FROM migrations', bindings: undefined }],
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

describe('a database for each person', () => {
    it('changes to a named database, and back to the default one with null', async () => {
        const invoke = inApp();

        await native.db.use('user-1_a');
        await native.db.use(null);

        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport-sqlite|use_database', { name: 'user-1_a' }],
            ['plugin:lairport-sqlite|use_database', { name: null }],
        ]);
    });

    it.each(['a/b', '../a', '', 'a b', 'a\n', 'é'])('refuses the name %j without a call', async (name) => {
        const invoke = inApp();

        await expect(native.db.use(name)).rejects.toThrow(
            `A database name may have letters, digits, dashes, and underscores, not \`${name}\`.`,
        );
        expect(invoke).not.toHaveBeenCalled();
    });

    it.each([undefined, 5])('refuses %s, so a page without a user never opens the shared database', async (name) => {
        const invoke = inApp();

        await expect(native.db.use(name as unknown as string)).rejects.toThrow(
            `A database name must be a string, such as \`user-1\`, or null for the default database, not \`${name}\`.`,
        );
        expect(invoke).not.toHaveBeenCalled();
    });

    it('wipes the current database', async () => {
        const invoke = inApp();

        await native.db.wipe();

        expect(commands(invoke)).toEqual(['wipe']);
    });

    it('rejects in an app whose plugin is older than the page', async () => {
        inApp(undefined, (command) => {
            throw `No command ${command.split('|')[1]} found for plugin ${command.match(/^plugin:([^|]+)/)?.[1]}`;
        });
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { plugins: ['sqlite'] };

        await expect(native.db.use('user-1')).rejects.toBeInstanceOf(UnsupportedError);
        await expect(native.db.wipe()).rejects.toThrow('This app has an older version of `sqlite`');
    });

    it('throws outside the phone app', async () => {
        await expect(native.db.use('user-1')).rejects.toThrow('native.db needs the phone app');
        await expect(native.db.wipe()).rejects.toThrow('native.db needs the phone app');
    });
});

describe('a database that a newer release migrated', () => {
    const migrations = { '2026_12_04_create_drafts': 'CREATE TABLE drafts (title TEXT)' };

    /** Runs the page on a phone that recorded the migrations `recorded`. */
    function recorded(...recorded: string[]) {
        return inApp(undefined, (command) =>
            command.endsWith('|select') ? recorded.map((migration) => ({ migration })) : ['2026_12_04_create_drafts'],
        );
    }

    it('rejects before it runs anything when asked to throw', async () => {
        const invoke = recorded('2026_12_04_create_drafts', '2026_12_20_add_notes', '2026_12_21_add_tags');

        const error = await native.db.migrate(migrations, { newer: 'throw' }).catch((error: unknown) => error);

        expect(error).toBeInstanceOf(NewerSchemaError);
        expect(error).toBeInstanceOf(NativeError);
        expect(error).toMatchObject({
            name: 'NewerSchemaError',
            code: 'newer_schema',
            plugin: 'sqlite',
            migrations: ['2026_12_20_add_notes', '2026_12_21_add_tags'],
        });
        expect((error as Error).message).toContain('`2026_12_20_add_notes`, `2026_12_21_add_tags`');
        expect(commands(invoke)).toEqual(['select']);
    });

    it('migrates by default, and warns once with the names', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        const invoke = recorded('2026_12_22_add_photos');

        expect(await native.db.migrate(migrations)).toEqual(['2026_12_04_create_drafts']);
        await native.db.migrate(migrations, { newer: 'ignore' });

        expect(commands(invoke)).toEqual(['select', 'migrate', 'select', 'migrate']);
        expect(warn).toHaveBeenCalledOnce();
        expect(warn).toHaveBeenCalledWith(expect.stringContaining('`2026_12_22_add_photos`'));
    });

    it('says nothing when the page has every recorded migration', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        recorded('2026_12_04_create_drafts');

        await native.db.migrate(migrations, { newer: 'throw' });

        expect(warn).not.toHaveBeenCalled();
    });

    it('migrates a new phone, which has no migrations table', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command.endsWith('|select')) {
                throw 'no such table: migrations in SELECT migration FROM migrations at offset 22 (SQL: SELECT migration FROM migrations)';
            }

            return ['2026_12_04_create_drafts'];
        });

        expect(await native.db.migrate(migrations, { newer: 'throw' })).toEqual(['2026_12_04_create_drafts']);
        expect(commands(invoke)).toEqual(['select', 'migrate']);
    });

    it('passes on any other error, without migrating', async () => {
        const invoke = inApp(undefined, () => {
            throw 'database disk image is malformed (SQL: SELECT migration FROM migrations)';
        });

        await expect(native.db.migrate(migrations)).rejects.toThrow('database disk image is malformed');
        expect(commands(invoke)).toEqual(['select']);
    });
});
