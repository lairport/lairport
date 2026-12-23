import { afterEach, describe, expect, it, vi } from 'vitest';

import { MediaError, MicrophoneError, native, NativeError, TransferError, UnsupportedError } from '../src/index';
import { fakePage, globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';

/** Runs the page in an app that refuses every call with `refusal`. */
function refusing(refusal: unknown, details?: object) {
    const invoke = inApp(android, () => {
        throw refusal;
    });
    (globals.window as Record<string, unknown>).__LAIRPORT__ = details;

    return invoke;
}

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.document;
    vi.restoreAllMocks();
});

describe('a feature the app lacks', () => {
    // Tauri 2.13.1's own texts: the first three from a debug build, the fourth from a release build.
    it.each([
        'device.model not allowed. Plugin not found',
        'device.model not allowed. Command not found',
        'device.model not allowed. Permissions associated with this command: device:allow-model, device:default',
        'Command plugin:device|model not allowed by ACL',
        'plugin device not found',
        'Command model not found',
        'No command model found for plugin app.lairport.device.DevicePlugin',
        { code: null, message: 'No command model found for plugin device' },
    ])('reads %j as unsupported', async (refusal) => {
        refusing(refusal);

        const error = await rejection(native.invoke('plugin:device|model'));
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error).toBeInstanceOf(NativeError);
        expect(error).toMatchObject({ name: 'UnsupportedError', code: 'unsupported', feature: 'device', plugin: 'device', cause: refusal });
        expect(error.message).toBe(
            "This app has no `device`. Check `native.supports('device')` before you call it. To add it, set `device = true` under [plugins] in lairport.toml, run `lairport sync`, and release a new build.",
        );
    });

    it('names the plugin by its key in lairport.toml', async () => {
        refusing('plugin notifications not found');

        const error = await rejection(native.push.unregister());
        expect(error).toMatchObject({ feature: 'push-notifications', plugin: 'push-notifications' });
        expect(error.message).toContain('`push-notifications = true` under [plugins]');
    });

    it('says the app is too old for a method that needs no plugin', async () => {
        refusing('Command plugin:lairport-files|list not allowed by ACL');

        const error = await rejection(native.files.list());
        expect(error).toMatchObject({ code: 'unsupported', feature: 'files.list' });
        expect(error.message).toBe(
            "This app is too old for `native.files.list`. Check `native.supports('files.list')` before you call it.",
        );
    });

    it.each(['Command save_draft not found', 'save_draft not allowed. Command not found', 'Command save_draft not allowed by ACL'])(
        'says where your own command goes when the app answers %j',
        async (refusal) => {
            refusing(refusal);

            const error = await rejection(native.invoke('save_draft'));
            expect(error).toMatchObject({ code: 'unsupported', feature: 'save_draft', plugin: null });
            expect(error.message).toContain('write the command in apps/native/src/lib.rs');
        },
    );

    it('says to upgrade when the app has the plugin, but an older version', async () => {
        refusing('No command battery found for plugin device', { plugins: ['device', 'sqlite'] });
        const error = await rejection(native.device.battery());
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error.message).toContain('This app has an older version of `device`');
        expect(error.message).toContain('Run `lairport upgrade`');

        refusing('No command select found for plugin sqlite', { plugins: ['device', 'sqlite'] });
        await expect(native.db.select('SELECT 1')).rejects.toThrow('Run `lairport upgrade`');
    });

    it('throws an UnsupportedError for a paid plugin too', async () => {
        inApp(android, notInApp);
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { plugins: ['device'] };

        const error = await rejection(native.db.select('SELECT 1'));
        expect(error).toMatchObject({ code: 'unsupported', feature: 'sqlite', cause: 'plugin sqlite not found' });
        expect(error.message).toContain('SQLite is a paid plugin.');
    });

    it('reaches the page from calls that resolve null for a refusal by the user', async () => {
        refusing('plugin geolocation not found');
        expect(await rejection(native.location.current())).toBeInstanceOf(UnsupportedError);
        refusing('plugin clipboard-manager not found');
        expect(await rejection(native.clipboard.read())).toBeInstanceOf(UnsupportedError);
        refusing('plugin barcode-scanner not found');
        expect(await rejection(native.scanner.scan())).toBeInstanceOf(UnsupportedError);

        refusing('The clipboard is empty.');
        expect(await native.clipboard.read()).toBeNull();
    });
});

describe('a call that fails', () => {
    it("keeps the opener's own refusal of an address", async () => {
        refusing('Not allowed to open url tel:123');

        const error = await rejection(native.opener.open('tel:123'));
        expect(error).toBeInstanceOf(NativeError);
        expect(error).not.toBeInstanceOf(UnsupportedError);
        expect(error).toMatchObject({ code: 'failed', plugin: 'opener', message: 'Not allowed to open url tel:123' });
    });

    it.each([
        'clipboard-manager.read_text not allowed on origin [remote: https://other.test]. Please create a capability that has this origin on the context field.\n\nFound matches for: - context: [local]\n\nPermissions associated with this command: clipboard-manager:allow-read-text',
        'clipboard-manager.read_text not allowed on window "main", webview "main", URL: https://other.test/\n\nallowed on: [windows: "main", URL: https://acme.com]',
    ])('says this address may not call native code', async (refusal) => {
        refusing(refusal);

        const error = await rejection(native.clipboard.read());
        expect(error).not.toBeInstanceOf(UnsupportedError);
        expect(error).toMatchObject({ name: 'NativeError', code: 'denied', plugin: 'clipboard-manager', cause: refusal });
        expect(error.message).toContain('`server.url` in lairport.toml');
    });

    it('turns what your own command rejects with into a NativeError', async () => {
        refusing('The draft is locked.');
        const text = await rejection(native.invoke('save_draft'));
        expect(text).toBeInstanceOf(NativeError);
        expect(text).toMatchObject({ message: 'The draft is locked.', code: 'failed', plugin: null, cause: 'The draft is locked.' });

        refusing({ code: 'locked', message: 'Someone else has it open.' });
        expect(await rejection(native.invoke('save_draft'))).toMatchObject({ message: 'Someone else has it open.', code: 'locked' });

        refusing({ kind: 'Locked' });
        expect(await rejection(native.invoke('save_draft'))).toMatchObject({
            message: 'The native command `save_draft` failed.',
            code: 'failed',
            cause: { kind: 'Locked' },
        });

        // An own command may talk about other commands without the app lacking this one.
        refusing('Command backup not found');
        expect(await rejection(native.invoke('save_draft'))).not.toBeInstanceOf(UnsupportedError);
    });

    it('keeps the fields of the microphone, media, and transfer errors', async () => {
        refusing({ code: 'busy', message: 'A recording is already running.' });
        const microphone = await rejection(native.microphone.start());
        expect(microphone).toBeInstanceOf(MicrophoneError);
        expect(microphone).toBeInstanceOf(NativeError);
        expect(microphone).toMatchObject({ name: 'MicrophoneError', code: 'busy', plugin: 'microphone' });

        refusing({ code: 'notPlaying', message: 'Nothing is playing.' });
        const media = await rejection(native.media.pause());
        expect(media).toBeInstanceOf(MediaError);
        expect(media).toMatchObject({ name: 'MediaError', code: 'notPlaying', plugin: 'media' });

        // Without a code of its own, it stays a NativeError.
        refusing('The audio session failed.');
        expect(await rejection(native.media.pause())).toMatchObject({ name: 'NativeError', code: 'failed' });

        const refused = new TransferError('The server answered /up with 422.', 422, '{}');
        expect(refused).toBeInstanceOf(NativeError);
        expect(refused).toMatchObject({ name: 'TransferError', code: 'refused', plugin: 'transfer', status: 422, body: '{}' });
    });
});

describe('extras in an app without them', () => {
    it('does nothing for haptics, screen locks, and the theme, after trying the app', async () => {
        const invoke = inApp(android, (command) => {
            throw `Command ${command} not allowed by ACL`;
        });

        await native.haptics.success();
        await native.haptics.impact();
        await native.haptics.selection();
        await native.haptics.vibrate(20);
        await native.screen.lock('portrait');
        await native.screen.unlock();
        await native.setTheme('dark');
        expect(invoke).toHaveBeenCalledTimes(7);
    });

    it('shows a toast in the page', async () => {
        const body = fakePage();
        refusing('Command plugin:lairport|toast not allowed by ACL');

        await native.toast('Saved');
        expect(body).toHaveLength(1);
        expect(body[0].attributes).toHaveProperty('data-lairport-toast');
        expect(body[0].textContent).toBe('Saved');
    });

    it('shows the action sheet in the page', async () => {
        const body = fakePage();
        refusing('lairport.action_sheet not allowed. Command not found');

        const choice = native.dialog.actionSheet({ actions: ['Share', 'Delete'] });
        await vi.waitFor(() => expect(body).toHaveLength(1));
        body[0].children.find((child) => child.textContent === 'Delete')?.click();
        expect(await choice).toBe('Delete');
    });

    it('still rejects when the app has the feature and it failed', async () => {
        const body = fakePage();
        refusing('The activity is gone.');

        await expect(native.toast('Saved')).rejects.toThrow('The activity is gone.');
        await expect(native.haptics.success()).rejects.toThrow('The activity is gone.');
        await expect(native.dialog.actionSheet({ actions: ['Share'] })).rejects.toThrow('The activity is gone.');
        expect(body).toEqual([]);
    });

    it('warns once for each feature in a debug build, and never in a release build', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

        refusing('plugin haptics not found', { debug: false });
        await native.haptics.success();
        expect(warn).not.toHaveBeenCalled();

        refusing('plugin haptics not found', { debug: true });
        await native.haptics.success();
        await native.haptics.error();
        refusing('Command set_theme not found', { debug: true });
        await native.setTheme('dark');
        expect(warn.mock.calls.map(([message]) => message)).toEqual([
            expect.stringContaining('This app has no `haptics`.'),
            expect.stringContaining('This app is too old for `native.setTheme`.'),
        ]);
    });
});
