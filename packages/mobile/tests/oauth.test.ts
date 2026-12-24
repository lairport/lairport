import { afterEach, describe, expect, it } from 'vitest';

import { native, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
});

describe('native.oauth', () => {
    const auth0 = {
        authorizeUrl: 'https://acme.us.auth0.com/authorize',
        tokenUrl: 'https://acme.us.auth0.com/oauth/token',
        clientId: 'k3Yb',
        scopes: ['openid', 'offline_access'],
    };
    const https = 'https://acme.com/lairport/oauth';
    const endSessionUrl = 'https://acme.us.auth0.com/oidc/logout';

    /** An app whose plugin knows both redirect addresses, and answers `replies` to the other commands. */
    function withOAuth(replies: Record<string, unknown> = {}) {
        return inApp('Mozilla/5.0 (Linux; Android 14)', (command, args) => {
            const name = command.replace('plugin:lairport-oauth|', '');

            return name === 'redirect_uri' ? (args?.https ? https : 'acme://lairport/oauth') : replies[name];
        });
    }

    /** An app whose plugin is from before the https address and the newer commands. */
    function withOldOAuth() {
        return inApp('Mozilla/5.0 (Linux; Android 14)', (command) => {
            const name = command.split('|')[1];
            if (name === 'redirect_uri') return 'acme://lairport/oauth';
            if (name === 'sign_in') return { tokens: { access_token: 'at' } };
            throw `Command ${name} not found`;
        });
    }

    it('resolves null outside the app, so the page can sign in on the web', async () => {
        expect(await native.oauth.redirectUri()).toBeNull();
        expect(await native.oauth.redirectUri({ https: true })).toBeNull();
        expect(await native.oauth.signIn(auth0)).toBeNull();
        expect(await native.oauth.signIn({ ...auth0, redirectUri: https })).toBeNull();
        expect(await native.oauth.pendingResult()).toBeNull();
        expect(await native.oauth.signOut({ clientId: 'k3Yb', endSessionUrl })).toBe(false);
    });

    it('signs in at the app redirect and passes on the tokens', async () => {
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) => {
            if (command === 'plugin:lairport-oauth|redirect_uri') return 'acme://lairport/oauth';
            if (command === 'plugin:lairport-oauth|sign_in') {
                return { tokens: { access_token: 'at', token_type: 'bearer', id_token: 'id', refresh_token: 'rt', expires_in: '3600' } };
            }
        });

        expect(await native.oauth.signIn({ ...auth0, params: { audience: 'https://api.acme.com' } })).toEqual({
            accessToken: 'at',
            tokenType: 'bearer',
            idToken: 'id',
            refreshToken: 'rt',
            expiresIn: 3600,
        });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-oauth|sign_in', {
            ...auth0,
            params: { audience: 'https://api.acme.com' },
            ephemeral: false,
            redirectUri: 'acme://lairport/oauth',
        });
    });

    it('resolves null when the user closes the sheet', async () => {
        inApp(undefined, (command) => (command === 'plugin:lairport-oauth|redirect_uri' ? 'acme://lairport/oauth' : {}));

        expect(await native.oauth.signIn(auth0)).toBeNull();
    });

    it('refreshes, keeping only what the provider sends', async () => {
        const invoke = inApp(undefined, () => ({ tokens: { access_token: 'at2', expires_in: 60 } }));

        expect(await native.oauth.refresh(auth0, 'rt')).toEqual({ accessToken: 'at2', tokenType: 'Bearer', expiresIn: 60 });
        expect(invoke).toHaveBeenCalledWith('plugin:lairport-oauth|refresh', { tokenUrl: auth0.tokenUrl, clientId: 'k3Yb', refreshToken: 'rt' });
    });

    it('says how to install it when the app does not have it', async () => {
        const invoke = inApp();
        invoke.mockImplementation(notInApp);

        await expect(native.oauth.signIn(auth0)).rejects.toThrow('OAuth sign-in is a paid plugin. Add `oauth = true` under [plugins]');
    });

    it('asks for the https address, and refuses a scheme address from an older app', async () => {
        const invoke = withOAuth();
        expect(await native.oauth.redirectUri()).toBe('acme://lairport/oauth');
        expect(await native.oauth.redirectUri({ https: true })).toBe(https);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|redirect_uri', { https: true });

        withOldOAuth();
        expect(await native.oauth.redirectUri()).toBe('acme://lairport/oauth');
        const refused = native.oauth.redirectUri({ https: true });
        await expect(refused).rejects.toBeInstanceOf(UnsupportedError);
        await expect(refused).rejects.toThrow("This app has an older version of `oauth`, which can't come back to an https address.");
    });

    it('signs in at the redirect the page gives', async () => {
        const invoke = withOAuth({ sign_in: { tokens: { access_token: 'at' } } });

        for (const redirectUri of [https, 'acme-dev://lairport/oauth']) {
            expect(await native.oauth.signIn({ ...auth0, redirectUri })).toEqual({ accessToken: 'at', tokenType: 'Bearer' });
            expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|sign_in', expect.objectContaining({ redirectUri }));
        }
    });

    it('uses the redirect the page gives when the app has no address of its own', async () => {
        const onlyWildcards = 'OAuth sign-in over https needs a full host to come back to, not a wildcard such as `*.acme.com`.';
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', (command) => {
            if (command.endsWith('|redirect_uri')) throw onlyWildcards;

            return command.endsWith('|sign_in') ? { tokens: { access_token: 'at' } } : { signedOut: true };
        });
        const redirectUri = 'https://auth.acme.dev/lairport/oauth';

        expect(await native.oauth.signIn({ ...auth0, redirectUri })).toEqual({ accessToken: 'at', tokenType: 'Bearer' });
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|sign_in', expect.objectContaining({ redirectUri }));
        expect(await native.oauth.signOut({ clientId: 'k3Yb', endSessionUrl, redirectUri })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|sign_out', expect.objectContaining({ redirectUri }));

        await expect(native.oauth.redirectUri({ https: true })).rejects.toThrow(onlyWildcards);
        await expect(native.oauth.signIn(auth0)).rejects.toThrow(onlyWildcards);
    });

    it('opens no sheet for an https redirect in an older app, which would never come back', async () => {
        const invoke = withOldOAuth();

        await expect(native.oauth.signIn({ ...auth0, redirectUri: https })).rejects.toBeInstanceOf(UnsupportedError);
        expect(invoke.mock.calls.filter(([command]) => command.endsWith('|sign_in'))).toEqual([]);

        expect(await native.oauth.signIn(auth0)).toEqual({ accessToken: 'at', tokenType: 'Bearer' });
    });

    it('gives the tokens of a sign-in that outlived the app, once', async () => {
        const answers = [{ tokens: { access_token: 'at', id_token: 'id' } }, {}];
        const invoke = inApp('Mozilla/5.0 (Linux; Android 14)', () => answers.shift());

        expect(await native.oauth.pendingResult()).toEqual({ accessToken: 'at', tokenType: 'Bearer', idToken: 'id' });
        expect(await native.oauth.pendingResult()).toBeNull();
        expect(invoke.mock.calls[0][0]).toBe('plugin:lairport-oauth|pending_result');
    });

    it('has no pending sign-in in an app without the command, but passes on a failed one', async () => {
        withOldOAuth();
        expect(await native.oauth.pendingResult()).toBeNull();

        inApp().mockImplementation(async () => {
            throw { message: 'The provider sent no authorization code.', code: 'no_code' };
        });
        await expect(native.oauth.pendingResult()).rejects.toMatchObject({ code: 'no_code', plugin: 'oauth' });
    });

    it('signs out with what the page gives, and says when the user closed the sheet', async () => {
        const options = {
            clientId: 'k3Yb',
            revocationUrl: 'https://acme.us.auth0.com/oauth/revoke',
            refreshToken: 'rt',
            endSessionUrl,
            idToken: 'id',
        };
        const invoke = withOAuth({ sign_out: { signedOut: true } });
        expect(await native.oauth.signOut(options)).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|sign_out', { ...options, redirectUri: 'acme://lairport/oauth' });

        expect(await native.oauth.signOut({ ...options, redirectUri: https })).toBe(true);
        expect(invoke).toHaveBeenLastCalledWith('plugin:lairport-oauth|sign_out', { ...options, redirectUri: https });

        withOAuth({ sign_out: { signedOut: false } });
        expect(await native.oauth.signOut(options)).toBe(false);
    });

    it('rejects signOut in an app without it, so nobody stays signed in unnoticed', async () => {
        withOldOAuth();
        await expect(native.oauth.signOut({ clientId: 'k3Yb', endSessionUrl })).rejects.toBeInstanceOf(UnsupportedError);
    });
});
