import type { router as inertia } from '@inertiajs/core';
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest';

import type { OfflineResult } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

let native: typeof import('../src/index').native;
let connectRouter: typeof import('../src/index').connectRouter;
let warn: MockInstance<typeof console.warn>;

describe.each([
    ['the 0.1 plugin', 'offline'],
    ['the 0.2 plugin', 'lairport-offline'],
])('offline support, with %s', (_, plugin) => {
    type Stored = Record<string, unknown> & { id: string; status: string; attempts: number; response: unknown };

    /** The app with a native outbox kept in memory, and a server answered by `server`. */
    function offlineApp(server: (url: string, init: RequestInit) => Response | Promise<Response>) {
        const outbox: Stored[] = [];
        const saved = new Map<string, string>();
        // The commands of both versions, which refuse any other name.
        const commands: Record<string, (args: Record<string, unknown>) => unknown> = {
            queue: ({ entry }) => {
                if (!outbox.some((stored) => stored.id === (entry as Stored).id)) {
                    outbox.push({ ...(entry as Stored), queuedAt: 1, attempts: 0, status: 'pending', response: null });
                }
            },
            entries: () => outbox.map((stored) => ({ ...stored })),
            record: ({ id, status, response }) => {
                const stored = outbox.find((entry) => entry.id === id);
                Object.assign(stored ?? {}, { attempts: (stored?.attempts ?? 0) + 1, status, response });
            },
            forget: ({ id }) => {
                outbox.splice(0, outbox.length, ...outbox.filter((entry) => entry.id !== id));
            },
        };
        const invoke = inApp(undefined, (command, args) => {
            if (command === 'plugin:lairport-biometric-login|restore') {
                return { ok: true };
            }

            if (/^plugin:(lairport-)?offline\|/.test(command)) {
                const [name, action] = command.slice('plugin:'.length).split('|');

                return name === plugin && commands[action] ? commands[action](args ?? {}) : notInApp(command);
            }
        });
        Object.assign(globals.window as object, {
            addEventListener: () => {},
            sessionStorage: { getItem: (key: string) => saved.get(key) ?? null, setItem: (key: string, value: string) => saved.set(key, value) },
        });
        const fetch = vi.fn(async (url: string, init: RequestInit) => server(url, init));
        globals.fetch = fetch;

        return { outbox, fetch, invoke };
    }

    const headers = (init: RequestInit) => init.headers as Record<string, string>;
    const down = () => {
        throw new TypeError('Failed to fetch');
    };

    beforeEach(async () => {
        // A fresh page: the package remembers who is signed in until the next full load.
        vi.resetModules();
        ({ native, connectRouter } = await import('../src/index'));
        warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        globals.location = { href: 'https://acme.com/drafts/new', origin: 'https://acme.com' };
    });

    afterEach(() => {
        delete globals.fetch;
        delete globals.document;
        delete globals.location;
        delete globals.window;
        delete globals.navigator;
        vi.restoreAllMocks();
    });

    it('sends right away when online, as Inertia would', async () => {
        globals.document = { readyState: 'complete', cookie: 'theme=dark; XSRF-TOKEN=eyJpdiI6%3D%3D' };
        const { outbox, fetch } = offlineApp(() => new Response('{"id":7}', { status: 201 }));

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status).toBe('sent');
        expect(result.status === 'sent' && (await result.response.json())).toEqual({ id: 7 });
        expect(outbox).toEqual([]);
        const [url, init] = fetch.mock.calls[0];
        expect([url, init.method, init.body, init.credentials]).toEqual(['/drafts', 'POST', '{"title":"Lunch"}', 'same-origin']);
        expect(headers(init)['X-XSRF-TOKEN']).toBe('eyJpdiI6==');
        expect(headers(init)['X-Requested-With']).toBe('XMLHttpRequest');
        expect(headers(init)['Idempotency-Key']).toMatch(/.{8,}/);
    });

    it('queues requests that cannot reach the server and sends them in order with the same key', async () => {
        let online = false;
        const received: string[] = [];
        const { outbox, fetch } = offlineApp((url, init) => {
            if (!online) {
                down();
            }
            received.push(`${init.method} ${url} ${init.body}`);

            return new Response('{}', { status: 201 });
        });

        const first = await native.offline.post('/drafts', { title: 'Lunch' });
        expect(first.status).toBe('queued');
        online = true;
        // One request still waits, so the next one queues behind it instead of overtaking it.
        const second = await native.offline.delete('/drafts/3');
        expect(second.status).toBe('queued');
        const summary = await native.offline.sync();

        expect(received).toEqual(['POST https://acme.com/drafts {"title":"Lunch"}', 'DELETE https://acme.com/drafts/3 undefined']);
        expect(summary).toEqual({ sent: 2, failed: 0, pending: 0 });
        expect(outbox).toEqual([]);
        const keys = fetch.mock.calls.map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toBe(first.status === 'queued' && first.id);
        expect(keys[1]).toBe(keys[0]);
        expect(keys[2]).toBe(second.status === 'queued' && second.id);
    });

    it('keeps validation failures, and waits for a login before sending the rest', async () => {
        let online = false;
        let expired = 419;
        const { outbox } = offlineApp((url) => {
            if (!online) {
                down();
            }
            if (url.endsWith('/invalid')) {
                return new Response('{"errors":{"title":["The title field is required."]}}', { status: 422 });
            }
            if (url.endsWith('/expired')) {
                return new Response('Page Expired', { status: expired });
            }

            return new Response('{}', { status: 200 });
        });
        const synced = vi.fn();
        native.offline.onSync(synced);

        await native.offline.post('/invalid', {});
        await native.offline.post('/ok', {});
        await native.offline.post('/expired', {});
        await native.offline.post('/after', {});
        online = true;

        expect(await native.offline.sync()).toEqual({ sent: 1, failed: 1, pending: 2 });
        expect(synced).toHaveBeenCalledWith({ sent: 1, failed: 1, pending: 2 });
        expect(outbox.map((entry) => [entry.url, entry.status, entry.attempts])).toEqual([
            ['https://acme.com/invalid', 'failed', 1],
            ['https://acme.com/expired', 'pending', 1],
            ['https://acme.com/after', 'pending', 0],
        ]);
        expect(outbox[0].response).toEqual({ status: 422, body: { errors: { title: ['The title field is required.'] } } });
        expect(outbox[1].response).toEqual({ status: 419, body: 'Page Expired' });

        // A failed request stays until the page forgets it, and later syncs skip it.
        await native.offline.forget(outbox[0].id);
        expect((await native.offline.queued()).map((request) => request.url)).toEqual([
            'https://acme.com/expired',
            'https://acme.com/after',
        ]);

        // The server still running the first attempt (409, from lairport::idempotent) waits too.
        expired = 409;
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 2 });
        expect(outbox.map((entry) => [entry.url, entry.status, entry.attempts])).toEqual([
            ['https://acme.com/expired', 'pending', 2],
            ['https://acme.com/after', 'pending', 0],
        ]);
    });

    it('never counts a redirect as sent, so a lost session keeps the data', async () => {
        let loggedIn = false;
        const { outbox } = offlineApp(() =>
            loggedIn ? new Response('{}', { status: 201 }) : new Response(null, { status: 302, headers: { Location: '/login' } }),
        );

        const result = await native.offline.post('/drafts', { title: 'Lunch' });
        expect(result.status).toBe('queued');
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 1 });
        expect(outbox.map((entry) => [entry.status, (entry.response as { status: number }).status])).toEqual([['pending', 302]]);

        loggedIn = true;
        expect(await native.offline.sync()).toEqual({ sent: 1, failed: 0, pending: 0 });
    });

    // laravel-rust 0.2 answers a stale token with 419; 0.3 with 403 and an X-CSRF-Error header.
    it.each([
        ['a 419', () => new Response('Page Expired', { status: 419 })],
        ['a 403 token mismatch', () => new Response('{}', { status: 403, headers: { 'X-CSRF-Error': 'token-mismatch' } })],
    ])('fetches a new CSRF token after %s and sends the request once more', async (_, expired) => {
        const cookies = { readyState: 'complete', cookie: 'XSRF-TOKEN=old' };
        globals.document = cookies;
        const { fetch } = offlineApp((url, init) => {
            if (init.method === 'GET') {
                cookies.cookie = 'XSRF-TOKEN=new';

                return new Response('<html>', { status: 200 });
            }

            return headers(init)['X-XSRF-TOKEN'] === 'new' ? new Response('{}', { status: 201 }) : expired();
        });

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status === 'sent' && result.response.status).toBe(201);
        expect(fetch.mock.calls.map(([url, init]) => `${init.method} ${url}`)).toEqual([
            'POST /drafts',
            'GET https://acme.com/',
            'POST /drafts',
        ]);
        const keys = fetch.mock.calls.filter(([, init]) => init.method === 'POST').map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toBe(keys[1]);
    });

    it('fails a 403 that is not a token mismatch without fetching a new token', async () => {
        const { fetch, outbox } = offlineApp(() => new Response('{"message":"This action is unauthorized."}', { status: 403 }));

        const result = await native.offline.post('/drafts', { title: 'Lunch' });

        expect(result.status === 'sent' && result.response.status).toBe(403);
        expect(fetch).toHaveBeenCalledTimes(1);
        expect(outbox).toEqual([]);
    });

    it('sends the CSRF token only to the app itself', async () => {
        globals.document = { readyState: 'complete', cookie: 'XSRF-TOKEN=secret' };
        const { fetch } = offlineApp(() => new Response('{}', { status: 201 }));

        await native.offline.post('https://api.other.com/drafts', {});
        await native.offline.post('https://acme.com/drafts', {});

        expect(fetch.mock.calls.map(([, init]) => headers(init)['X-XSRF-TOKEN'])).toEqual([undefined, 'secret']);
    });

    it('makes random UUID keys even where randomUUID is missing, such as plain http in dev', async () => {
        const { fetch } = offlineApp(() => new Response('{}', { status: 201 }));
        const randomUUID = vi.spyOn(globalThis.crypto, 'randomUUID').mockImplementation(undefined as never);
        Object.defineProperty(globalThis.crypto, 'randomUUID', { value: undefined, configurable: true });

        try {
            await native.offline.post('/drafts', {});
            await native.offline.post('/drafts', {});
        } finally {
            randomUUID.mockRestore();
        }

        const keys = fetch.mock.calls.map(([, init]) => headers(init)['Idempotency-Key']);
        expect(keys[0]).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
        expect(keys[1]).not.toBe(keys[0]);
    });

    it('rethrows errors that are not about the connection instead of queueing', async () => {
        const { outbox } = offlineApp(() => {
            throw new SyntaxError('bad URL');
        });

        await expect(native.offline.post('/drafts', {})).rejects.toThrow('bad URL');
        expect(outbox).toEqual([]);
    });

    it('says how to install it when the app does not have it', async () => {
        globals.fetch = vi.fn(down);
        const invoke = inApp(undefined, () => []);
        invoke.mockImplementation(async (command: string) => {
            if (command === `plugin:${plugin}|entries`) {
                return [];
            }
            return notInApp(command);
        });

        await expect(native.offline.post('/drafts', {})).rejects.toThrow(
            'Offline support is a paid plugin. Add `offline = true` under [plugins]',
        );
    });

    it('sends right away in a browser and never queues', async () => {
        const fetch = vi.fn(async () => new Response('{}', { status: 200 }));
        globals.fetch = fetch;

        expect((await native.offline.patch('/drafts/3', { title: 'Taxi' })).status).toBe('sent');
        expect(fetch).toHaveBeenCalledOnce();
        expect(await native.offline.queued()).toEqual([]);
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0 });
    });

    const uuid = '0b8f6c1e-3d52-4a7b-9c10-5e2f7a94d3b6';
    const ok = () => new Response('{}', { status: 201 });
    const settle = () => new Promise((resolve) => setTimeout(resolve));
    const row = (id: string, url: string, more: Partial<Stored> = {}): Stored => ({
        id,
        method: 'POST',
        url,
        data: null,
        queuedAt: 1,
        attempts: 0,
        status: 'pending',
        response: null,
        ...more,
    });
    const urls = (fetch: { mock: { calls: [string, RequestInit][] } }) => fetch.mock.calls.map(([url]) => url);

    /** Connects a router whose events the test fires. */
    function fakeRouter() {
        const listeners: Record<string, (event: never) => void> = {};
        const on = (name: string, callback: (event: never) => void) => (listeners[name] = callback);
        connectRouter({ visit: vi.fn(), reload: vi.fn(), on } as unknown as Parameters<typeof connectRouter>[0]);
        const fire = (name: string, detail: object) => listeners[name]({ detail } as never);
        const page = (props: object) => ({ page: { url: '/', props } });

        return {
            fire,
            /** The page the document loads with. */
            opens: (props: object, type = 'initial') => fire('navigate', { ...page(props), type }),
            /** A page a visit brings. */
            brings: (props: object) => {
                fire('navigate', { ...page(props), type: 'visit' });
                fire('success', page(props));
            },
        };
    }

    const as = (id: unknown) => ({ auth: { user: { id } } });

    describe('whose request it is', () => {
        it('puts the owner in the ID, and lists and sends only their requests', async () => {
            let online = false;
            const { outbox, fetch } = offlineApp(() => (online ? ok() : down()));
            native.offline.as(1);
            const queued = (await native.offline.post('/of-1', {})) as Extract<OfflineResult, { status: 'queued' }>;
            expect(queued.id).toMatch(/^[0-9a-f-]{36}_31$/);
            expect((await native.offline.queued()).map(({ id, owner }) => [id, owner])).toEqual([[queued.id, '1']]);

            online = true;
            fetch.mockClear();
            native.offline.as('2');
            expect(await native.offline.queued()).toEqual([]);
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0 });
            // Nor does the new user's request wait behind it.
            expect((await native.offline.post('/of-2', {})).status).toBe('sent');
            expect(urls(fetch)).toEqual(['/of-2']);
            expect(outbox).toHaveLength(1);

            native.offline.as(1);
            await native.offline.sync();
            expect(urls(fetch)).toEqual(['/of-2', 'https://acme.com/of-1']);
            expect(outbox).toEqual([]);
            expect(warn).not.toHaveBeenCalled();
        });

        it('reads back an owner with letters outside ASCII', async () => {
            offlineApp(down);
            native.offline.as('zoë_1');
            const result = await native.offline.post('/drafts', {});
            expect(result.status === 'queued' && result.id).toMatch(/^[0-9A-Za-z_-]+$/);
            expect((await native.offline.queued())[0].owner).toBe('zoë_1');
        });

        it('refuses an empty owner and one over 100 bytes', async () => {
            const { fetch } = offlineApp(ok);
            const tooLong = "The owner of an offline request can be at most 100 bytes, such as a user's ID.";
            expect(() => native.offline.as('')).toThrow("can't be empty");
            expect(() => native.offline.as('é'.repeat(51))).toThrow(tooLong);
            expect(() => native.offline.as('é'.repeat(50))).not.toThrow();

            native.offline.as(null);
            fakeRouter().opens(as('a'.repeat(101)));
            expect((await native.offline.post('/drafts', {})).status).toBe('sent');
            expect(headers(fetch.mock.calls[0][1])['Idempotency-Key']).toMatch(/^[0-9a-f-]{36}$/);
        });

        it('refuses a request from a page whose user has too long an ID', async () => {
            const { fetch } = offlineApp(ok);
            fakeRouter().opens(as('a'.repeat(101)));
            await expect(native.offline.post('/drafts', {})).rejects.toThrow('at most 100 bytes');
            expect(fetch).not.toHaveBeenCalled();
        });

        it("holds a request with no owner until the user retries it, and keeps the server's answer", async () => {
            const { outbox, fetch, invoke } = offlineApp(ok);
            outbox.push(row(uuid, '/old', { data: { title: 'Lunch' }, response: { status: 0, body: '' } }));
            native.offline.as(2);

            expect(await native.offline.queued()).toMatchObject([
                { id: uuid, owner: null, status: 'failed', response: { status: 0, body: '' } },
            ]);
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0 });
            expect(fetch).not.toHaveBeenCalled();

            invoke.mockClear();
            // A second tap must not queue it twice.
            await Promise.all([native.offline.retry(uuid), native.offline.retry(uuid)]);
            await settle();
            const changes = invoke.mock.calls.map(([command]) => command.split('|')[1]).filter((name) => name !== 'entries');
            expect(changes[0]).toBe('queue');
            expect(changes.indexOf('forget')).toBeGreaterThan(changes.indexOf('queue'));
            expect(fetch.mock.calls.map(([url, init]) => [url, init.body, headers(init)['Idempotency-Key']])).toEqual([
                ['/old', '{"title":"Lunch"}', `${uuid}_32`],
            ]);
            expect(outbox).toEqual([]);
        });

        it('sends requests with no owner while nobody is signed in', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row(uuid, '/old'));
            fakeRouter().opens({ auth: { user: null } });

            expect(await native.offline.sync()).toEqual({ sent: 1, failed: 0, pending: 0 });
            expect(urls(fetch)).toEqual(['/old']);
            expect(warn).not.toHaveBeenCalled();
        });

        it.each([404, 405])('fails a queued %i, goes on, and sends it again on retry', async (status) => {
            let there = false;
            const { outbox, fetch } = offlineApp((url) => (url === '/moved' && !there ? new Response('', { status }) : ok()));
            outbox.push(row(`${uuid}_31`, '/moved'), row('b_31', '/next'));
            native.offline.as(1);
            expect(await native.offline.sync()).toEqual({ sent: 1, failed: 1, pending: 0 });
            expect(outbox).toMatchObject([{ url: '/moved', status: 'failed', response: { status } }]);

            there = true;
            await native.offline.retry(`${uuid}_31`);
            await settle();
            expect(urls(fetch)).toEqual(['/moved', '/next', '/moved']);
            expect(outbox).toEqual([]);
        });

        it("does not retry another user's request", async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row('a_31', '/of-1', { status: 'failed' }));
            native.offline.as(2);
            await native.offline.retry('a_31');
            await settle();
            expect(outbox).toMatchObject([{ id: 'a_31', status: 'failed' }]);
            expect(fetch).not.toHaveBeenCalled();
        });

        it("clears the user's requests and those with no owner, also from a running sync", async () => {
            let respond = (_: Response) => {};
            const { outbox, fetch } = offlineApp(() => new Promise((resolve) => (respond = resolve)));
            outbox.push(row('a_31', '/of-1'), row('b_32', '/of-2'), row('c_32', '/also-of-2'), row(uuid, '/old'));
            native.offline.as(2);
            const synced = native.offline.sync();
            await settle();
            await native.offline.clear();
            expect(outbox.map(({ id }) => id)).toEqual(['a_31']);

            respond(ok());
            await synced;
            expect(urls(fetch)).toEqual(['/of-2']);
        });
    });

    describe('who the page says is signed in', () => {
        it("follows the page's shared auth.user, and keeps it on a page without one", async () => {
            const { outbox } = offlineApp(ok);
            outbox.push(row('a_31', '/of-1', { status: 'failed' }), row('b_32', '/of-2', { status: 'failed' }));
            const listed = async () => (await native.offline.queued()).map(({ id }) => id);
            const router = fakeRouter();

            router.opens(as(1));
            expect(await listed()).toEqual(['a_31']);
            router.brings({});
            expect(await listed()).toEqual(['a_31']);
            router.brings(as(2));
            expect(await listed()).toEqual(['b_32']);
            // Going back shows the page object of the user who left.
            router.fire('navigate', { page: { url: '/', props: as(1) }, type: 'history' });
            expect(await listed()).toEqual(['b_32']);
            router.brings({ auth: { user: null } });
            expect(await listed()).toEqual([]);

            native.offline.as(1);
            router.brings(as(2));
            expect(await listed()).toEqual(['a_31']);
        });

        it('remembers the user after a full load of a page without one, or of an old page', async () => {
            const { outbox } = offlineApp(ok);
            outbox.push(row('a_31', '/of-1', { status: 'failed' }), row('b_32', '/of-2', { status: 'failed' }));
            fakeRouter().opens(as(2));

            for (const [props, type] of [[{}, 'initial'], [as(1), 'history']] as const) {
                vi.resetModules();
                ({ native, connectRouter } = await import('../src/index'));
                fakeRouter().opens(props, type);
                expect((await native.offline.queued()).map(({ id }) => id)).toEqual(['b_32']);
            }
        });

        it.each([
            ['shares no user', {}],
            ['shares a user without an ID', { auth: { user: { name: 'Taylor' } } }],
        ])('warns once when the page %s', async (_, props) => {
            offlineApp(ok);
            fakeRouter().opens(props);
            await native.offline.post('/drafts', {});
            await native.offline.sync();
            expect(warn.mock.calls).toEqual([[expect.stringContaining("native.offline doesn't know who is signed in")]]);
        });

        it('waits for the page to load when no router is connected', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row(uuid, '/old'));
            globals.document = { readyState: 'interactive', cookie: '' };
            const page = Object.assign(new EventTarget(), globals.window);
            globals.window = page;
            page.addEventListener = EventTarget.prototype.addEventListener;
            const synced = native.offline.sync();
            const posted = native.offline.post('/drafts', {});
            await settle();
            expect(fetch).not.toHaveBeenCalled();

            page.dispatchEvent(new Event('load'));
            await Promise.all([synced, posted]);
            await settle();
            expect(urls(fetch)).toEqual(['/old', 'https://acme.com/drafts']);
            expect(warn).toHaveBeenCalledOnce();
        });
    });

    describe('while someone logs in', () => {
        it('stops a running sync at a form visit, and never sends the rest as the new user', async () => {
            let respond = (_: Response) => {};
            const { outbox, fetch } = offlineApp((url) => (url === '/a' ? new Promise((resolve) => (respond = resolve)) : ok()));
            outbox.push(row('a_31', '/a'), row('b_31', '/b'), row('c_32', '/c'));
            const router = fakeRouter();
            router.opens(as(1));
            const synced = native.offline.sync();
            await settle();

            router.fire('start', { visit: { method: 'post' } });
            respond(ok());
            expect(await synced).toEqual({ sent: 1, failed: 0, pending: 1 });
            router.brings(as(2));
            await settle();
            expect(urls(fetch)).toEqual(['/a']);

            router.fire('finish', { visit: { method: 'post' } });
            await settle();
            expect(urls(fetch)).toEqual(['/a', '/c']);
            expect(outbox.map(({ id }) => id)).toEqual(['b_31']);
        });

        it('does not send a request again with the CSRF token of a new login', async () => {
            const cookies = { readyState: 'complete', cookie: 'XSRF-TOKEN=old' };
            globals.document = cookies;
            const { outbox, fetch } = offlineApp((_, init) => {
                if (init.method === 'GET') {
                    cookies.cookie = 'XSRF-TOKEN=new';

                    return new Response('');
                }

                router.fire('start', { visit: { method: 'post' } });

                return new Response('', { status: 419 });
            });
            const router = fakeRouter();
            outbox.push(row('a_31', '/a'));
            router.opens(as(1));
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 1 });
            expect(urls(fetch)).toEqual(['/a']);
        });

        it('goes on after a form that keeps the user, but not during a GET visit', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            router.opens(as(1));
            router.fire('start', { visit: { method: 'patch' } });
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 1 });
            router.fire('finish', { visit: { method: 'patch' } });
            await settle();
            expect(urls(fetch)).toEqual(['/a']);

            outbox.push(row('b_31', '/b'));
            router.fire('start', { visit: { method: 'get' } });
            expect(await native.offline.sync()).toMatchObject({ sent: 1 });
        });

        it('waits for the next page after a form that was cut off', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            router.opens(as(1));
            router.fire('start', { visit: { method: 'post' } });
            router.fire('finish', { visit: { method: 'post', interrupted: true } });
            expect(await native.offline.sync()).toMatchObject({ pending: 1 });

            router.brings(as(2));
            await settle();
            expect(fetch).not.toHaveBeenCalled();
        });

        it('waits for the next page after a biometric login', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row(uuid, '/of-nobody'), row('b_32', '/of-2'));
            const router = fakeRouter();
            router.opens({ auth: { user: null } });
            expect(await native.biometricLogin.login('Log in')).toBe(true);
            expect(await native.offline.sync()).toMatchObject({ sent: 0 });

            router.brings(as(2));
            await settle();
            expect(urls(fetch)).toEqual(['/of-2']);
        });
    });

    it("follows Inertia's own router, from its first page object to a login", async () => {
        let respond = (_: Response) => {};
        const { outbox, fetch } = offlineApp((url) => (url === '/slow' ? new Promise((resolve) => (respond = resolve)) : ok()));
        outbox.push(row('a_31', '/of-1'), row(uuid, '/old'));
        const page = Object.assign(new EventTarget(), globals.window, { location: new URL('https://acme.com/'), navigator: globals.navigator, scrollTo: () => {}, requestAnimationFrame: () => 0 });
        const add = EventTarget.prototype.addEventListener;
        page.addEventListener = add;
        const history = { state: null as unknown, replaceState: (state: unknown) => (history.state = state), pushState: () => {} };
        globals.window = Object.assign(page, { history });
        globals.location = page.location;
        globals.document = Object.assign(new EventTarget(), {
            readyState: 'complete',
            cookie: '',
            querySelectorAll: () => [],
            documentElement: { style: {} },
            getElementById: () => null,
        });
        vi.resetModules();
        const { http, router } = await import('@inertiajs/core');
        connectRouter(router as unknown as Parameters<typeof connectRouter>[0]);

        const synced = native.offline.sync();
        await settle();
        expect(fetch).not.toHaveBeenCalled();

        router.init({
            initialPage: { component: 'Home', url: '/', version: null, flash: {}, props: { errors: {}, ...as(1) } } as never,
            resolveComponent: async () => ({}) as never,
            swapComponent: async () => {},
        } as Parameters<typeof inertia.init>[0]);
        expect(await synced).toEqual({ sent: 1, failed: 0, pending: 0 });
        expect(urls(fetch)).toEqual(['/of-1']);

        // User 2 logs in while user 1's requests go out.
        let answer = (_: { status: number; data: string; headers: Record<string, string> }) => {};
        http.setClient({ request: () => new Promise((resolve) => (answer = resolve)) });
        outbox.push(row('b_31', '/slow'), row('c_31', '/late'), row('d_32', '/of-2'));
        const running = native.offline.sync();
        await settle();
        router.post('/login', {});
        await settle();
        respond(ok());
        expect(await running).toEqual({ sent: 1, failed: 0, pending: 1 });

        const home = { component: 'Home', url: '/', version: null, props: { errors: {}, ...as(2) } };
        answer({ status: 200, data: JSON.stringify(home), headers: { 'x-inertia': 'true' } });
        await vi.waitFor(() => expect(urls(fetch)).toEqual(['/of-1', '/slow', '/of-2']));
        await settle();
        expect(outbox.map(({ id }) => id)).toEqual([uuid, 'c_31']);
    });
});
