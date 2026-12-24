/// <reference types="vite/client" />
import { afterEach, describe, expect, it } from 'vitest';

import microphonePlugin from '../../../plugins/microphone/guest-js/index.ts?raw';
import { MicrophoneError, native } from '../src/index';
import core from '../src/index.ts?raw';
import { globals, inApp, notInApp } from './helpers';

const saved = (name: string, size: number) => ({
    path: `/data/lairport-files/recordings/${name}`,
    name,
    type: 'audio/mp4',
    duration: 5,
    size,
});

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
});

describe('the recordings the phone has', () => {
    it('lists them in the order of the plugin, each with its file', async () => {
        const list = [saved('new.m4a', 2), saved('old.m4a', 3)];
        const invoke = inApp(undefined, (command, args) =>
            command.endsWith('|read') ? new Uint8Array(args?.path === list[0].path ? 2 : 3).buffer : list,
        );

        const recordings = await native.microphone.recordings();
        expect(invoke.mock.calls).toEqual([['plugin:lairport-microphone|recordings', undefined]]);
        expect(recordings).toEqual(list.map((recording) => ({ ...recording, file: expect.any(Function) })));

        const files = [await recordings[0].file(), await recordings[1].file()];
        expect(files.map((file) => [file.name, file.type, file.size])).toEqual([
            ['new.m4a', 'audio/mp4', 2],
            ['old.m4a', 'audio/mp4', 3],
        ]);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-microphone|read', { path: list[1].path });
    });

    it('deletes one by its path', async () => {
        const invoke = inApp();

        await native.microphone.delete('/data/lairport-files/recordings/old.m4a');
        expect(invoke.mock.calls).toEqual([
            ['plugin:lairport-microphone|delete', { path: '/data/lairport-files/recordings/old.m4a' }],
        ]);
    });

    it('throws a MicrophoneError for a path that is no recording', async () => {
        inApp(undefined, () => {
            throw { message: 'There is no such recording.', code: 'notFound' };
        });

        const error = await native.microphone.delete('/etc/hosts').catch((error) => error);
        expect(error).toBeInstanceOf(MicrophoneError);
        expect(error.code).toBe('notFound');
    });

    it('has none in a browser, the desktop app, and an app from before 0.14, as every start may ask', async () => {
        expect(await native.microphone.recordings()).toEqual([]);
        // The path of a browser's recording.
        await native.microphone.delete(null);

        const desktop = inApp('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
        expect(await native.microphone.recordings()).toEqual([]);
        await native.microphone.delete('/a.m4a');
        expect(desktop).not.toHaveBeenCalled();

        inApp(undefined, notInApp);
        expect(await native.microphone.recordings()).toEqual([]);
        await native.microphone.delete('/a.m4a');
    });
});

it('lists every code of the plugin, and `unsupported` for browsers', () => {
    const codes = (source: string) =>
        [...(source.match(/export type MicrophoneErrorCode =([^;]+);/)?.[1] ?? '').matchAll(/'(\w+)'/g)].map(([, code]) => code).sort();

    expect(codes(core)).toEqual([...codes(microphonePlugin), 'unsupported'].sort());
    expect(codes(core)).toContain('notSaved');
});
