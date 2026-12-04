import { afterEach, describe, expect, it, vi } from 'vitest';

import { mobile } from '../src/index';
import { useMobile as useReactMobile } from '../src/react';
import { useMobile as useVueMobile } from '../src/vue';

const globals = globalThis as Record<string, unknown>;

/** Runs the page inside the native app, recording every native call. */
function inApp(userAgent = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)', reply?: (command: string) => unknown) {
    const invoke = vi.fn(async (command: string) => reply?.(command));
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
        expect(await mobile.biometrics.authenticate('Unlock')).toBe(false);
        expect(await mobile.share({ url: 'https://acme.com' })).toBe(false);
        expect(await mobile.notifications.requestPermission()).toBe(false);
        expect(mobile.notifications.granted()).toBe(false);
        mobile.notifications.send('Hello');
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
        expect(await mobile.biometrics.authenticate('Unlock Acme', { allowDeviceCredential: true })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: true,
        });

        invoke.mockRejectedValueOnce({ message: 'User canceled', code: 'userCancel' });
        expect(await mobile.biometrics.authenticate('Unlock Acme')).toBe(false);
    });

    it('explains how to allow a plugin command the app was not granted', async () => {
        const invoke = inApp();
        invoke.mockRejectedValueOnce('haptics.notification_feedback not allowed');

        await expect(mobile.haptics.success()).rejects.toThrow(
            'haptics.notification_feedback not allowed. Enable it with `haptics = true` under [plugins] in mobile.toml, then run `laravel-mobile sync` and rebuild the app.',
        );
    });

    it('invokes your own commands and returns their result', async () => {
        const invoke = inApp(undefined, () => ({ saved: true }));

        expect(await mobile.invoke<{ saved: boolean }>('save_draft', { id: 7 })).toEqual({ saved: true });
        expect(invoke).toHaveBeenCalledWith('save_draft', { id: 7 });
    });
});

describe('web APIs the app and browsers share', () => {
    it('shares through the share sheet, resolving false when the user cancels', async () => {
        const share = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('AbortError'));
        globals.navigator = { userAgent: '', share };

        expect(await mobile.share({ title: 'Acme', url: 'https://acme.com' })).toBe(true);
        expect(share).toHaveBeenCalledWith({ title: 'Acme', url: 'https://acme.com' });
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
