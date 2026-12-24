import { describe, expect, it, vi } from 'vitest';

import { argumentProblems, describeArguments, methodsOf, PLATFORMS, runIn, samples, UNFINISHED, type Outcome, type Platform, type Release } from './compat/app';
import { native } from '../src/index';

type Page = typeof import('../src/index');

/** What the apps of each released minor take. They stay as they are, and every deploy brings them a new page. */
const releases = Object.values(import.meta.glob<Release>('./compat/*.json', { import: 'default', eager: true }));

/**
 * What a release's app takes besides what its own page sent, read in its Rust source: the commands
 * that the page never sent, and other types for an argument.
 */
const alsoTakes: Record<string, Record<string, Record<string, string>>> = {
    '0.13.1': {
        // `Option<Value>`.
        'plugin:offline|record': { response: 'null | object' },
        // `RemoveListenerArgs` of Tauri.
        'plugin:keyboard|remove_listener': { event: 'string', channelId: 'number' },
        'plugin:media|remove_listener': { event: 'string', channelId: 'number' },
        'plugin:microphone|remove_listener': { event: 'string', channelId: 'number' },
        // `OpenDialogOptions` and `SaveDialogOptions` of tauri-plugin-dialog.
        'plugin:dialog|open': { options: 'object', 'options.filters?': 'array', 'options.multiple?': 'boolean' },
        'plugin:dialog|save': { options: 'object', 'options.filters?': 'array', 'options.defaultPath?': 'string' },
    },
};

/** What a method gives, as its own docs say, in an app that has none of its commands. Any other throws an `UnsupportedError`. */
const fallbacks: Record<string, unknown> = {
    forgetPages: undefined,
    'navigation.reset': undefined,
    'screen.keepAwake': undefined,
    'screen.allowSleep': undefined,
    // On a Mac without Touch ID in the app.
    'biometrics.method': null,
    'biometrics.available': false,
    'biometrics.authenticate': false,
    'biometrics.verify': { verified: false, reason: 'unavailable' },
    'browser.close': false,
    'camera.restored': null,
    'microphone.recordings': [],
    'microphone.delete': undefined,
    'oauth.pendingResult': null,
    'log.trace': undefined,
    'log.debug': undefined,
    'log.info': undefined,
    'log.warn': undefined,
    'log.error': undefined,
    'nfc.available': false,
    // On iOS without the plugin, the web's share sheet. This page has none.
    share: false,
    headerButtons: undefined,
};

/** A fresh copy of today's package, as a page load gives. */
async function load(): Promise<unknown> {
    vi.resetModules();

    return import('../src/index');
}

/**
 * What is wrong with how one call of `method` went in an app of `release`. `worked` says that the
 * same call worked with the release's own page.
 */
function problemsOf(release: Release, method: string, { accepted, refused, value, error }: Outcome, worked = false): string[] {
    const problems = accepted.flatMap(({ command, args }) => {
        const recorded = release.commands[command].arguments;
        const more = alsoTakes[release.version]?.[command];

        return recorded || more
            ? argumentProblems(args, { ...recorded, ...more }).map((problem) => `${command} ${problem}`)
            : [`${command} is in the app, but its own page never sent it. Read its arguments in the Rust source, and add them to \`alsoTakes\`.`];
    });

    const lacking = refused.length > 0 && accepted.length === 0;

    if (error) {
        const sent = accepted.length + refused.length > 0;
        // With nothing sent, the page may also say that the call needs a phone or an earlier call.
        const expected = error.name === 'UnsupportedError' ? !(lacking && method in fallbacks) : !sent && !isMistake(error);

        return expected && !worked ? problems : [...problems, `ends in ${error}`];
    }

    if (lacking && !(method in fallbacks)) {
        problems.push(
            `the app refused ${refused.join(' and ')}. Keep the name of a released command. If the method is new, add its fallback to \`fallbacks\`.`,
        );
    } else if (lacking) {
        expect(value).toEqual(fallbacks[method]);
    }

    return problems;
}

/** Whether the page broke, or never finished, instead of saying what is wrong. */
function isMistake(error: unknown): boolean {
    return !(error instanceof Error) || error instanceof TypeError || error instanceof ReferenceError || error.message === UNFINISHED;
}

it('has a call of every method', () => {
    const missing = methodsOf(native).filter((method) => !(method in samples));

    expect(missing, 'Add a call of each to `samples` in tests/compat/app.ts.').toEqual([]);
});

describe.each(releases)("today's page in an app from $version", (release) => {
    describe.each(PLATFORMS)('on %s', (platform) => {
        it.each(Object.keys(samples))('%s', async (method) => {
            const accepted = new Set<string>();
            const problems: string[] = [];

            for (const [index, sample] of samples[method].entries()) {
                const outcome = await runIn(release, platform, load, sample);
                outcome.accepted.forEach(({ command }) => accepted.add(command));
                // The first call has no options, which a later page may add.
                const worked = index === 0 && release.methods[method]?.[platform] !== undefined;
                problems.push(...problemsOf(release, method, outcome, worked));
            }

            expect(problems).toEqual([]);

            // What worked with the release's own page still reaches the app.
            const lost = (release.methods[method]?.[platform] ?? []).filter((command) => !accepted.has(command));
            expect(lost, `The app has these commands for \`${method}\`, and the page no longer sends them.`).toEqual([]);
        });
    });
});

describe.each(['android', 'ios'] as Platform[])("today's page in an app from 0.13 on %s", (platform) => {
    const release = releases.find(({ version }) => version.startsWith('0.13.'))!;
    const run = (call: (page: Page) => unknown) => runIn(release, platform, load, call);
    const onThePhone = { path: '/data/a.mp4', name: 'a.mp4', type: 'video/mp4', size: 3 };

    it.each<[string, (page: Page) => unknown]>([
        ['takePhoto', ({ native }) => native.camera.takePhoto({ as: 'path' })],
        ['recordVideo', ({ native }) => native.camera.recordVideo({ as: 'path' })],
        ['pickOne', ({ native }) => native.gallery.pickOne({ as: 'path' })],
        ['pick', ({ native }) => native.gallery.pick({ as: 'path' })],
        ['share with a MediaFile', ({ native }) => native.share({ files: [onThePhone] })],
        ['share with a path', ({ native }) => native.share({ files: ['/data/a.mp4'] })],
    ])('refuses a file by its path before it sends anything: %s', async (_, call) => {
        const { error, accepted, refused } = await run(call);

        expect(error?.name).toBe('UnsupportedError');
        expect([...accepted, ...refused]).toEqual([]);
    });

    it.each(['checkPermissions', 'requestPermissions'] as const)('says that camera.%s() is not supported', async (method) => {
        const { error, accepted } = await run(({ native }) => native.camera[method]());

        expect(error?.name).toBe('UnsupportedError');
        expect(accepted).toEqual([]);
    });

    it('has no saved recordings, and deletes none', async () => {
        expect(await run(({ native }) => native.microphone.recordings())).toMatchObject({ value: [], accepted: [] });

        const deleted = await run(({ native }) => native.microphone.delete('/data/a.m4a'));
        expect(deleted.error).toBeUndefined();
        expect(deleted.accepted).toEqual([]);
    });

    it('shares a File in one call, with its bytes in base64', async () => {
        const { value, accepted } = await run(({ native }) => native.share({ files: [new File(['abc'], 'a.txt', { type: 'text/plain' })] }));

        expect(value).toBe(true);
        expect(accepted).toEqual([
            { command: 'plugin:share|share', args: { share: { files: [{ name: 'a.txt', type: 'text/plain', data: 'YWJj' }] } } },
        ]);
    });

    it('opens the in-app browser, which ignores the colors', async () => {
        const { error, accepted } = await run(({ native }) => native.browser.open('https://acme.com/terms', { toolbarColor: '#111827' }));

        expect(error).toBeUndefined();
        expect(accepted).toMatchObject([{ command: 'plugin:browser|open', args: { url: 'https://acme.com/terms' } }]);
    });
});

describe('what counts as a problem', () => {
    const release = releases.find(({ version }) => version.startsWith('0.13.'))!;
    const unsupported = Object.assign(new Error('Too old.'), { name: 'UnsupportedError' });
    const sent = [{ command: 'plugin:device|model', args: {} }];

    it('is a call that worked with the own page of the release, and now ends in an error', () => {
        const outcome = { accepted: sent, refused: ['plugin:device|new'], error: unsupported };

        expect(problemsOf(release, 'device.model', outcome, true)).toEqual(['ends in UnsupportedError: Too old.']);
        expect(problemsOf(release, 'device.model', outcome)).toEqual([]);
    });

    it('is a page that breaks or hangs before it sends anything', () => {
        const ending = (error: Error) => problemsOf(release, 'offline.as', { accepted: [], refused: [], error });

        expect(ending(new TypeError('x is undefined'))).toEqual(['ends in TypeError: x is undefined']);
        expect(ending(new Error(UNFINISHED))).toEqual([`ends in Error: ${UNFINISHED}`]);
        expect(ending(new Error('native.db needs the phone app.'))).toEqual([]);
    });
});

describe.each(releases)('the record of $version', ({ plugins, commands }) => {
    it('has the commands of a plugin only where the app has the plugin', () => {
        const wrong = Object.entries(commands).filter(([command, { platforms }]) => {
            const name = command.replace(/^plugin:/, '').split('|')[0];
            const having = plugins[name] ?? plugins[name.replace(/^lairport-/, '')];

            return having && platforms.some((platform) => !having.includes(platform));
        });

        expect(wrong.map(([command]) => command)).toEqual([]);
    });
});

describe('the record of the arguments', () => {
    const known = describeArguments([
        { id: 1, options: { title: 'Hi' }, files: [{ name: 'a', data: 'b' }] },
        { id: 1, options: {}, files: [{ name: 'a' }], note: undefined },
    ]);

    it('has the type of each, and marks those that a call left out', () => {
        expect(known).toEqual({
            files: 'array',
            'files[]': 'object',
            'files[].data?': 'string',
            'files[].name': 'string',
            id: 'number',
            options: 'object',
            'options.title?': 'string',
        });
    });

    it('finds a missing argument and another type, and allows a new one', () => {
        expect(argumentProblems({ id: 1, options: { title: null }, files: [], more: true }, known)).toEqual([]);
        expect(argumentProblems({ id: '1', files: [{ data: 'b' }] }, known)).toEqual([
            'lacks `options`',
            'sends `id` as string, not number',
            'lacks `files[].name`',
        ]);
    });
});
