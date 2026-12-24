import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { native, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    delete globals.location;
    vi.unstubAllGlobals();
});

describe('biometric checks', () => {
    it('authenticates with biometrics, resolving false when the user cancels', async () => {
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: true, biometryType: 2 };
            }
        });

        expect(await native.biometrics.available()).toBe(true);
        expect(await native.biometrics.method()).toBe('face');
        expect(await native.biometrics.authenticate('Unlock Acme')).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: true,
        });
        await native.biometrics.authenticate('Unlock Acme', { allowDeviceCredential: false });
        expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', {
            reason: 'Unlock Acme',
            title: "Verify it's you",
            allowDeviceCredential: false,
        });

        invoke.mockRejectedValueOnce({
            message: 'User canceled',
            code: 'userCancel',
        });
        expect(await native.biometrics.authenticate('Unlock Acme')).toBe(false);
    });

    it('offers the passcode on an Android phone with a PIN but no fingerprint', async () => {
        const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
        let secure = true;
        inApp(android, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode: 'biometryNotEnrolled' };
            }
            if (command === 'plugin:lairport|device_secure') {
                return { secure };
            }
        });

        expect(await native.biometrics.method()).toBe('passcode');
        expect(await native.biometrics.available()).toBe(true);

        secure = false;
        expect(await native.biometrics.method()).toBeNull();
        expect(await native.biometrics.available()).toBe(false);
    });

    it('reads a missing passcode from the iOS biometric status', async () => {
        let errorCode = 'biometryNotEnrolled';
        inApp(undefined, (command) => {
            if (command === 'plugin:biometric|status') {
                return { isAvailable: false, biometryType: 0, errorCode };
            }
        });

        expect(await native.biometrics.method()).toBe('passcode');
        errorCode = 'passcodeNotSet';
        expect(await native.biometrics.method()).toBeNull();
    });

    it.each([
        ['userCancel', 'cancelled'],
        ['systemCancel', 'cancelled'],
        ['appCancel', 'cancelled'],
        ['userFallback', 'cancelled'],
        ['biometryLockout', 'lockout'],
        ['biometryNotAvailable', 'unavailable'],
        ['biometryNotEnrolled', 'unavailable'],
        ['passcodeNotSet', 'unavailable'],
        ['authenticationFailed', 'failed'],
        ['invalidContext', 'failed'],
        [undefined, 'failed'],
    ])('reads the code %s as %s', async (code, reason) => {
        inApp().mockRejectedValue({ message: 'The check did not pass.', code });

        expect(await native.biometrics.verify('Unlock Acme')).toEqual({ verified: false, reason });
        expect(await native.biometrics.authenticate('Unlock Acme')).toBe(false);
    });

    it('says that the user is verified', async () => {
        inApp();

        expect(await native.biometrics.verify('Unlock Acme')).toEqual({ verified: true });
    });

    it('rejects in an app without the plugin', async () => {
        inApp().mockImplementation(notInApp);

        await expect(native.biometrics.authenticate('Unlock Acme')).rejects.toBeInstanceOf(UnsupportedError);
        await expect(native.biometrics.verify('Unlock Acme')).rejects.toBeInstanceOf(UnsupportedError);
    });

    describe('in the desktop app', () => {
        function onDesktop(platform: string, reply?: (command: string) => unknown) {
            const invoke = inApp('', reply);
            (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform };

            return invoke;
        }

        it('asks for Touch ID on a Mac', async () => {
            const invoke = onDesktop('macos', (command) =>
                command === 'plugin:biometric|status' ? { isAvailable: true, biometryType: 1 } : undefined,
            );

            expect(await native.biometrics.method()).toBe('fingerprint');
            expect(await native.biometrics.available()).toBe(true);
            expect(await native.biometrics.authenticate('Unlock Acme')).toBe(true);
            expect(invoke).toHaveBeenLastCalledWith('plugin:biometric|authenticate', expect.objectContaining({ reason: 'Unlock Acme' }));

            invoke.mockRejectedValueOnce({ message: 'User canceled', code: 'userCancel' });
            expect(await native.biometrics.verify('Unlock Acme')).toEqual({ verified: false, reason: 'cancelled' });
        });

        it("offers the password of a Mac without Touch ID, which only the plugin's status tells", async () => {
            let errorCode = 'biometryNotAvailable';
            const invoke = onDesktop('macos', () => ({ isAvailable: false, biometryType: 0, errorCode }));

            expect(await native.biometrics.method()).toBe('passcode');
            errorCode = 'passcodeNotSet';
            expect(await native.biometrics.method()).toBeNull();
            expect(invoke).not.toHaveBeenCalledWith('plugin:lairport|device_secure', undefined);
        });

        it('has none in a Mac app from before it asked for Touch ID', async () => {
            onDesktop('macos').mockImplementation(notInApp);

            expect(await native.biometrics.method()).toBeNull();
            expect(await native.biometrics.available()).toBe(false);
            expect(await native.biometrics.authenticate('Unlock Acme')).toBe(false);
            expect(await native.biometrics.verify('Unlock Acme')).toEqual({ verified: false, reason: 'unavailable' });
        });

        it.each(['windows', 'linux'])('asks nothing on %s', async (platform) => {
            const invoke = onDesktop(platform);

            expect(await native.biometrics.method()).toBeNull();
            expect(await native.biometrics.available()).toBe(false);
            expect(await native.biometrics.authenticate('Unlock Acme')).toBe(false);
            expect(invoke).not.toHaveBeenCalled();
        });
    });

    it('is unavailable in a browser', async () => {
        expect(await native.biometrics.verify('Unlock Acme')).toEqual({ verified: false, reason: 'unavailable' });
    });
});

describe('biometric login, a paid plugin', () => {
    it('enables, logs in with, and disables the protected login', async () => {
        let enabled = false;
        const invoke = inApp(undefined, (command) => {
            if (command === 'plugin:lairport-biometric-login|status') {
                return { available: true, enabled };
            }
            if (command === 'plugin:lairport-biometric-login|enable') {
                enabled = true;

                return { ok: true };
            }
            if (command === 'plugin:lairport-biometric-login|restore') {
                return enabled ? { ok: true } : { ok: false, reason: 'notEnabled' };
            }
            if (command === 'plugin:lairport-biometric-login|disable') {
                enabled = false;
            }
        });

        expect(await native.biometricLogin.available()).toBe(true);
        expect(await native.biometricLogin.login('Log in')).toBe(false);
        expect(await native.biometricLogin.enable('Stay logged in', { title: 'Acme' })).toBe(true);
        expect(await native.biometricLogin.enabled()).toBe(true);
        expect(await native.biometricLogin.login('Log in')).toBe(true);
        await native.biometricLogin.disable();
        expect(await native.biometricLogin.enabled()).toBe(false);
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-biometric-login|enable', { reason: 'Stay logged in', title: 'Acme' });
    });

    it('resolves false when the user cancels', async () => {
        inApp(undefined, () => ({ ok: false, reason: 'cancelled' }));

        expect(await native.biometricLogin.login('Log in')).toBe(false);
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.biometricLogin.enable('Stay logged in')).rejects.toThrow(
            'Biometric login is a paid plugin. Add `biometric-login = true` under [plugins]',
        );
    });

    it('does nothing outside the phone app', async () => {
        expect(await native.biometricLogin.available()).toBe(false);
        expect(await native.biometricLogin.enable('Stay logged in')).toBe(false);
        expect(await native.biometricLogin.login('Log in')).toBe(false);
        await native.biometricLogin.disable();
    });

    it.each(['cancelled', 'notEnabled', 'notAvailable', 'lockedOut', 'failed'])('passes on the reason %s', async (reason) => {
        inApp(undefined, () => ({ ok: false, reason, message: 'The text of the phone.' }));
        const result = { ok: false, reason, message: 'The text of the phone.' };

        expect(await native.biometricLogin.enableResult('Stay logged in')).toEqual(result);
        expect(await native.biometricLogin.loginResult('Log in')).toEqual(result);
        expect(await native.biometricLogin.enable('Stay logged in')).toBe(false);
        expect(await native.biometricLogin.login('Log in')).toBe(false);
    });

    it("gives an older plugin's text as the message", async () => {
        inApp(undefined, () => ({ ok: false, reason: 'Zu viele Versuche.' }));

        expect(await native.biometricLogin.loginResult('Log in')).toEqual({ ok: false, reason: 'failed', message: 'Zu viele Versuche.' });
    });

    it('gives the reason notAvailable outside the phone app', async () => {
        expect(await native.biometricLogin.enableResult('Stay logged in')).toEqual({ ok: false, reason: 'notAvailable' });
        expect(await native.biometricLogin.loginResult('Log in')).toEqual({ ok: false, reason: 'notAvailable' });
    });

    it('says whose login it holds', async () => {
        const status: Record<string, unknown> = { available: true, enabled: true };
        const invoke = inApp(undefined, (command) => (command.endsWith('|status') ? status : { ok: true }));

        await native.biometricLogin.enable('Stay logged in', { account: 'taylor@example.com', verify: '/dashboard' });
        expect(invoke.mock.lastCall?.[1]).toStrictEqual({ reason: 'Stay logged in', title: undefined, account: 'taylor@example.com' });

        // A plugin from before 0.2 does not say.
        expect(await native.biometricLogin.account()).toBeNull();
        status.account = 'taylor@example.com';
        expect(await native.biometricLogin.account()).toBe('taylor@example.com');
    });

    it('holds no account in a browser', async () => {
        expect(await native.biometricLogin.account()).toBeNull();
    });

    describe('checked with the server', () => {
        const fetch = vi.fn();
        let invoke: ReturnType<typeof inApp>;
        let restored: Record<string, unknown>;
        const forgotten = () => invoke.mock.calls.some(([command]) => command.endsWith('|disable'));

        beforeEach(() => {
            restored = { ok: true };
            invoke = inApp(undefined, (command) => (command.endsWith('|restore') ? restored : undefined));
            globals.location = new URL('https://acme.test/login');
            fetch.mockReset();
            vi.stubGlobal('fetch', fetch);
        });

        it('forgets a login the server answers with a 401', async () => {
            fetch.mockResolvedValue(new Response('{}', { status: 401 }));

            expect(await native.biometricLogin.loginResult('Log in', { verify: '/dashboard' })).toEqual({ ok: false, reason: 'rejected' });
            expect(forgotten()).toBe(true);
            expect(await native.biometricLogin.login('Log in', { verify: '/dashboard' })).toBe(false);
            expect(fetch).toHaveBeenCalledWith(
                'https://acme.test/dashboard',
                expect.objectContaining({ headers: { Accept: 'application/json' }, redirect: 'manual', cache: 'no-store' }),
            );
        });

        it.each([
            ['a good answer', () => Promise.resolve(new Response('{}'))],
            ['a redirect', () => Promise.resolve({ type: 'opaqueredirect', status: 0 })],
            ['a 403', () => Promise.resolve(new Response('{}', { status: 403 }))],
            ['a 500', () => Promise.resolve(new Response('{}', { status: 500 }))],
            ['a network error', () => Promise.reject(new TypeError('Failed to fetch'))],
        ])('keeps the login after %s', async (_, answer) => {
            fetch.mockImplementation(answer);

            expect(await native.biometricLogin.login('Log in', { verify: '/dashboard' })).toBe(true);
            expect(fetch).toHaveBeenCalledOnce();
            expect(forgotten()).toBe(false);
        });

        it('asks the server only after a good restore, and only with `verify`', async () => {
            expect(await native.biometricLogin.login('Log in')).toBe(true);
            restored = { ok: false, reason: 'cancelled' };
            expect(await native.biometricLogin.login('Log in', { verify: '/dashboard' })).toBe(false);
            expect(fetch).not.toHaveBeenCalled();
        });
    });
});
