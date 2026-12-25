import type { router as inertia } from '@inertiajs/core';
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest';

import type { OfflineResult } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

let native: typeof import('../src/index').native;
let connectRouter: typeof import('../src/index').connectRouter;
let warn: MockInstance<typeof console.warn>;
let timers: MockInstance<typeof setTimeout>;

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
        timers = vi.spyOn(globalThis, 'setTimeout');
        globals.location = { href: 'https://acme.com/drafts/new', origin: 'https://acme.com' };
    });

    afterEach(() => {
        // A page's retries must not run in the next test.
        timers.mock.results.forEach(({ value }) => clearTimeout(value));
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
        expect(summary).toEqual({ sent: 2, failed: 0, pending: 0, blocked: null });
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

        expect(await native.offline.sync()).toMatchObject({ sent: 1, failed: 1, pending: 2, blocked: { url: 'https://acme.com/expired' } });
        expect(synced).toHaveBeenCalledWith(expect.objectContaining({ sent: 1, failed: 1, pending: 2 }));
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
        expect(await native.offline.sync()).toMatchObject({ sent: 0, failed: 0, pending: 2 });
        expect(outbox.map((entry) => [entry.url, entry.status, entry.attempts])).toEqual([
            ['https://acme.com/expired', 'pending', 2],
            ['https://acme.com/after', 'pending', 0],
        ]);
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

    it('sends right away in a browser and never queues', async () => {
        const fetch = vi.fn(async () => new Response('{}', { status: 200 }));
        globals.fetch = fetch;

        expect((await native.offline.patch('/drafts/3', { title: 'Taxi' })).status).toBe('sent');
        expect(fetch).toHaveBeenCalledOnce();
        expect(await native.offline.queued()).toEqual([]);
        expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });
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
        const on = (name: string, callback: (event: never) => void) => {
            const earlier = listeners[name];
            listeners[name] = (event) => {
                earlier?.(event);
                callback(event);
            };
        };
        connectRouter({ visit: vi.fn(), reload: vi.fn(), remember: vi.fn(), restore: vi.fn(), on } as unknown as Parameters<typeof connectRouter>[0]);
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
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });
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
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });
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

            expect(await native.offline.sync()).toEqual({ sent: 1, failed: 0, pending: 0, blocked: null });
            expect(urls(fetch)).toEqual(['/old']);
            expect(warn).not.toHaveBeenCalled();
        });

        it.each([404, 405])('fails a queued %i, goes on, and sends it again on retry', async (status) => {
            let there = false;
            const { outbox, fetch } = offlineApp((url) => (url === '/moved' && !there ? new Response('', { status }) : ok()));
            outbox.push(row(`${uuid}_31`, '/moved'), row('b_31', '/next'));
            native.offline.as(1);
            expect(await native.offline.sync()).toEqual({ sent: 1, failed: 1, pending: 0, blocked: null });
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

    describe('what counts as sent', () => {
        const limit = 15_000;
        /** A fetch as a page sees one to a server that never answers. */
        const stalls = (_: string, init: RequestInit) =>
            new Promise<Response>((_, reject) => {
                init.signal?.addEventListener('abort', () => reject(new DOMException('The operation was aborted.', 'AbortError')));
            });
        const answers = (status: number, headers: Record<string, string> = {}) => new Response(status === 204 ? null : '{"a":1}', { status, headers });
        // What the page gets for a redirect it doesn't follow.
        const redirect = () => Object.defineProperties(new Response(null), { type: { value: 'opaqueredirect' }, status: { value: 0 }, ok: { value: false } });
        const actions = (invoke: { mock: { calls: [string, ...unknown[]][] } }) =>
            invoke.mock.calls.filter(([command]) => command.startsWith(`plugin:${plugin}|`)).map(([command]) => command.split('|')[1]);

        beforeEach(() => native.offline.as(1));

        afterEach(() => {
            vi.useRealTimers();
        });

        it.each<[string, () => Response | Promise<Response>, string, string]>([
            ['a 200', () => answers(200), 'sent', 'gone'],
            ['a 204 for a redirect', () => answers(204, { 'X-Lairport-Redirect': '/drafts/7' }), 'sent', 'gone'],
            ['a 401', () => answers(401), 'signed-out', 'pending'],
            ['a 419', () => answers(419), 'signed-out', 'pending'],
            ['a CSRF refusal', () => answers(403, { 'X-CSRF-Error': 'token-mismatch' }), 'signed-out', 'pending'],
            ['a 409', () => answers(409), 'server', 'pending'],
            ['a 426', () => answers(426), 'server', 'pending'],
            ['a 429', () => answers(429), 'server', 'pending'],
            ['a 500', () => answers(500), 'server', 'pending'],
            ['a 502', () => answers(502), 'server', 'pending'],
            ['a 503', () => answers(503), 'server', 'pending'],
            ['a 504', () => answers(504), 'server', 'pending'],
            ['a 507', () => answers(507), 'server', 'pending'],
            ['no network', down, 'offline', 'pending'],
            ['an unmarked redirect', redirect, 'sent', 'failed'],
            ['a readable redirect', () => answers(302, { Location: '/drafts' }), 'sent', 'failed'],
            ['a 403', () => answers(403), 'sent', 'failed'],
            ['a 404', () => answers(404), 'sent', 'failed'],
            ['a 422', () => answers(422), 'sent', 'failed'],
        ])('handles %s', async (name, server, posted, synced) => {
            const { outbox } = offlineApp(server);
            const result = await native.offline.post('/drafts', { title: 'Lunch' });
            const redirected = name.endsWith(' redirect') && posted === 'sent' && synced === 'failed';

            if (posted === 'sent') {
                expect(result.status === 'sent' && result.response.ok).toBe(synced === 'gone');
                expect(outbox).toEqual([]);
            } else {
                expect(result).toEqual({ status: 'queued', id: outbox[0].id, reason: posted });
                expect(outbox).toMatchObject([{ url: 'https://acme.com/drafts', data: { title: 'Lunch' }, status: 'pending' }]);
            }
            expect(warn.mock.calls).toEqual(
                redirected
                    ? [
                          [
                              "POST /drafts answered with a redirect, which the page can't read. Add `lairport::idempotent` to your `web` middleware, or answer with JSON.",
                          ],
                      ]
                    : [],
            );

            outbox.splice(0, outbox.length, row('a_31', '/first'), row('b_31', '/second'));
            const summary = await native.offline.sync();
            expect(summary).toMatchObject({
                gone: { sent: 2, failed: 0, pending: 0, blocked: null },
                pending: { sent: 0, failed: 0, pending: 2, blocked: { id: 'a_31' } },
                failed: { sent: 0, failed: 2, pending: 0, blocked: null },
            }[synced]!);
            expect(outbox.map(({ status }) => status)).toEqual(synced === 'gone' ? [] : [synced, synced]);

            // A failed request is never sent again by itself.
            if (synced === 'failed') {
                expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });
            }
        });

        it("keeps the server's answer with a request that waits", async () => {
            const { outbox } = offlineApp(() => answers(503));
            await native.offline.post('/drafts', {});
            expect(outbox).toMatchObject([{ attempts: 1, response: { status: 503, body: { a: 1 } } }]);
        });

        it('says that a request waits behind earlier ones, or for the connection', async () => {
            const { outbox, fetch } = offlineApp(() => answers(503));
            outbox.push(row('a_31', '/first'));
            expect(await native.offline.post('/drafts', {})).toMatchObject({ status: 'queued', reason: 'waiting' });
            await settle();
            expect(urls(fetch)).toEqual(['/first']);

            fetch.mockClear();
            Object.assign(globals.navigator as object, { onLine: false });
            expect(await native.offline.post('/drafts', {})).toMatchObject({ status: 'queued', reason: 'offline' });
            expect(fetch).not.toHaveBeenCalled();
            expect(outbox).toHaveLength(3);
        });

        it('holds a request whose user leaves before it is sent', async () => {
            const { outbox, fetch, invoke } = offlineApp(ok);
            const respond = invoke.getMockImplementation()!;
            invoke.mockImplementation(async (command, args) => {
                const answer = await respond(command, args);
                if (command === `plugin:${plugin}|queue`) {
                    native.offline.as(2);
                }

                return answer;
            });
            expect(await native.offline.post('/drafts', {})).toMatchObject({ status: 'queued', reason: 'signed-out' });
            await settle();
            expect(fetch).not.toHaveBeenCalled();
            expect(outbox).toHaveLength(1);
        });

        it('marks its requests as offline ones to the app itself only', async () => {
            const { fetch } = offlineApp(ok);
            await native.offline.post('/drafts', {});
            await native.offline.post('https://api.other.com/drafts', {});
            expect(fetch.mock.calls.map(([, init]) => headers(init)['X-Lairport-Offline'])).toEqual(['1', undefined]);
        });

        it('writes a request down before it sends it, and removes it after the answer', async () => {
            const { outbox, invoke } = offlineApp(() => {
                expect(outbox).toMatchObject([{ url: 'https://acme.com/drafts', data: { title: 'Lunch' } }]);
                expect(actions(invoke)).toEqual(['entries', 'queue']);

                return ok();
            });
            expect((await native.offline.post('/drafts', { title: 'Lunch' })).status).toBe('sent');
            expect(actions(invoke)).toEqual(['entries', 'queue', 'forget']);
        });

        it('queues a request that gets no answer in 15 seconds, and a sync gives up on it too', async () => {
            vi.useFakeTimers();
            const { outbox } = offlineApp(stalls);
            const done = vi.fn();
            const posted = native.offline.post('/drafts', {}).then(done);
            await vi.advanceTimersByTimeAsync(limit - 1);
            expect(done).not.toHaveBeenCalled();
            await vi.advanceTimersByTimeAsync(1);
            await posted;
            expect(done).toHaveBeenCalledWith({ status: 'queued', id: outbox[0].id, reason: 'offline' });

            // The sync also asks whether the server answers at all.
            const synced = native.offline.sync();
            await vi.advanceTimersByTimeAsync(limit * 2);
            expect(await synced).toMatchObject({ sent: 0, failed: 0, pending: 1, blocked: { id: outbox[0].id } });
        });

        it('gives up on a stalled page load for a new CSRF token', async () => {
            vi.useFakeTimers();
            const { outbox, fetch } = offlineApp((url, init) => (init.method === 'GET' ? stalls(url, init) : answers(419)));
            const posted = native.offline.post('/drafts', {});
            await vi.advanceTimersByTimeAsync(limit);
            expect(await posted).toMatchObject({ status: 'queued', reason: 'offline' });
            expect(urls(fetch)).toEqual(['/drafts', 'https://acme.com/']);
            expect(outbox).toHaveLength(1);
        });

        it('goes on after an answer whose body stalls', async () => {
            vi.useFakeTimers();
            const { outbox } = offlineApp((url) => (url === '/first' ? new Response(new ReadableStream(), { status: 422 }) : ok()));
            outbox.push(row('a_31', '/first'), row('b_31', '/second'));
            const synced = native.offline.sync();
            await vi.advanceTimersByTimeAsync(limit);
            expect(await synced).toEqual({ sent: 1, failed: 1, pending: 0, blocked: null });
            expect(outbox).toMatchObject([{ url: '/first', response: { status: 422, body: '' } }]);
        });

        it('sets no time limit where nothing holds the request', async () => {
            vi.useFakeTimers();
            const { fetch, invoke } = offlineApp(stalls);
            const done = vi.fn();
            invoke.mockImplementation(notInApp);
            native.offline.post('/without-the-plugin', {}).then(done, done);
            await vi.advanceTimersByTimeAsync(limit * 10);
            globals.navigator = { userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' };
            delete (globals.window as Record<string, unknown>).__TAURI_INTERNALS__;
            native.offline.post('/in-a-browser', {}).then(done, done);
            await vi.advanceTimersByTimeAsync(limit * 10);
            expect(urls(fetch)).toEqual(['/without-the-plugin', '/in-a-browser']);
            expect(done).not.toHaveBeenCalled();
        });

        it('does not send a request twice when a sync runs during its first attempt', async () => {
            let respond = (_: Response) => {};
            const { outbox, fetch } = offlineApp(() => new Promise((resolve) => (respond = resolve)));
            const posted = native.offline.post('/drafts', {});
            await settle();
            expect(outbox).toHaveLength(1);
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });

            respond(ok());
            expect((await posted).status).toBe('sent');
            expect(fetch).toHaveBeenCalledOnce();
            expect(outbox).toEqual([]);
        });

        it('does not send a request again that finished while a sync read the outbox', async () => {
            let respond = (_: Response) => {};
            const { fetch, invoke } = offlineApp(() => new Promise((resolve) => (respond = resolve)));
            const posted = native.offline.post('/drafts', {});
            await settle();

            // The outbox reads its rows now and answers late.
            const reply = invoke.getMockImplementation()!;
            let deliverRows = () => {};
            invoke.mockImplementationOnce(async (command, args) => {
                const rows = await reply(command, args);
                await new Promise<void>((resolve) => (deliverRows = resolve));

                return rows;
            });
            const synced = native.offline.sync();
            await settle();
            respond(ok());
            await posted;
            deliverRows();
            await synced;
            expect(fetch).toHaveBeenCalledOnce();
        });

        it('sends requests made at the same time side by side', async () => {
            const { outbox } = offlineApp(ok);
            const results = await Promise.all([native.offline.post('/a', {}), native.offline.post('/b', {})]);
            expect(results.map(({ status }) => status)).toEqual(['sent', 'sent']);
            expect(outbox).toEqual([]);
        });

        it('sends directly in an app without the plugin, where nothing waits', async () => {
            const { fetch, invoke } = offlineApp(ok);
            invoke.mockImplementation(notInApp);
            expect((await native.offline.post('/drafts', {})).status).toBe('sent');
            expect(fetch).toHaveBeenCalledOnce();
            expect(await native.offline.queued()).toEqual([]);
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 0, blocked: null });
            expect(warn).not.toHaveBeenCalled();
        });

        it('sends directly, with a warning, when the outbox cannot be written', async () => {
            const { fetch, invoke } = offlineApp(ok);
            const reply = invoke.getMockImplementation()!;
            invoke.mockImplementation(async (command, args) => {
                if (command === `plugin:${plugin}|queue`) {
                    throw 'database or disk is full';
                }

                return reply(command, args);
            });
            expect((await native.offline.post('/drafts', {})).status).toBe('sent');
            expect(fetch).toHaveBeenCalledOnce();
            expect(warn.mock.calls).toEqual([['database or disk is full']]);
        });

        it('stays sent when the outbox cannot remove it', async () => {
            const { invoke } = offlineApp(ok);
            const reply = invoke.getMockImplementation()!;
            invoke.mockImplementation(async (command, args) => {
                if (command === `plugin:${plugin}|forget`) {
                    throw 'database is locked';
                }

                return reply(command, args);
            });
            expect((await native.offline.post('/drafts', {})).status).toBe('sent');
            expect(warn.mock.calls).toEqual([['database is locked']]);
        });

        const file = () => new File(['x'], 'lunch.jpg');
        const refused = (path: string) => `native.offline sends JSON, so it can't send the file in \`${path}\`. Upload it with native.files.upload while the phone is online.`;

        it.each<[string, () => unknown, string]>([
            ['a File', () => ({ photo: file() }), refused('photo')],
            ['a nested Blob', () => ({ items: [{}, { photo: new Blob([]) }] }), refused('items.1.photo')],
            ['a typed array', () => ({ bytes: new Uint8Array(2) }), refused('bytes')],
            ['an ArrayBuffer', () => ({ bytes: new ArrayBuffer(2) }), refused('bytes')],
            ['a FormData', () => new FormData(), "native.offline sends JSON, so it can't send a file or a `FormData`."],
        ])('refuses %s, on a phone and in a browser', async (_, data, message) => {
            const { fetch, invoke } = offlineApp(ok);
            await expect(native.offline.post('/drafts', data())).rejects.toThrow(message);
            expect(invoke).not.toHaveBeenCalled();
            delete (globals.window as Record<string, unknown>).__TAURI_INTERNALS__;
            await expect(native.offline.post('/drafts', data())).rejects.toThrow(message);
            expect(fetch).not.toHaveBeenCalled();
        });

        it('sends dates and empty values as JSON does', async () => {
            const { fetch } = offlineApp(ok);
            await native.offline.post('/drafts', { at: new Date(0), note: null, tags: [undefined] });
            expect(fetch.mock.calls[0][1].body).toBe('{"at":"1970-01-01T00:00:00.000Z","note":null,"tags":[null]}');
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

        describe('with a router connected after the first page event', () => {
            /** A loaded page, with the page object of its document and the one Inertia keeps in the history. */
            function loaded(inDocument: object | undefined, inHistory: unknown) {
                const json = JSON.stringify({ url: '/', props: inDocument });
                globals.document = {
                    readyState: 'complete',
                    cookie: '',
                    querySelector: () => (inDocument ? { tagName: 'SCRIPT', textContent: json } : null),
                };
                Object.assign(globals.window as object, { history: { state: { page: inHistory } } });
            }

            it('sends at once when the page objects agree on the user', async () => {
                const { fetch } = offlineApp(ok);
                loaded(as(1), { url: '/', props: as(1) });
                fakeRouter();
                expect((await native.offline.post('/a', {})).status).toBe('sent');
                expect(headers(fetch.mock.calls[0][1])['Idempotency-Key']).toMatch(/_31$/);
            });

            it.each([
                ['disagree', as(1), { url: '/', props: as(2) }, '32'],
                ['are encrypted', as(1), new ArrayBuffer(8), '31'],
                ['are missing', undefined, undefined, undefined],
            ])('keeps a request until the next page when the page objects %s', async (_, inDocument, inHistory, owner) => {
                vi.useFakeTimers();

                try {
                    const { outbox, fetch } = offlineApp(ok);
                    loaded(inDocument, inHistory);
                    const router = fakeRouter();
                    const posted = native.offline.post('/a', {});
                    await vi.advanceTimersByTimeAsync(3000);
                    expect(await posted).toMatchObject({ status: 'queued', reason: 'waiting' });
                    expect(outbox.map(({ id }) => id.split('_')[1])).toEqual([owner]);
                    expect(fetch).not.toHaveBeenCalled();

                    router.brings(owner === '31' ? as(1) : owner === '32' ? as(2) : { auth: { user: null } });
                    await vi.advanceTimersByTimeAsync(0);
                    expect(urls(fetch)).toEqual(['https://acme.com/a']);
                } finally {
                    vi.useRealTimers();
                }
            });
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
            expect(await synced).toEqual({ sent: 1, failed: 0, pending: 1, blocked: null });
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
            expect(await native.offline.sync()).toMatchObject({ sent: 0, failed: 0, pending: 1 });
            expect(urls(fetch)).toEqual(['/a']);
        });

        it('goes on after a form that keeps the user, but not during a GET visit', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            router.opens(as(1));
            router.fire('start', { visit: { method: 'patch' } });
            expect(await native.offline.sync()).toEqual({ sent: 0, failed: 0, pending: 1, blocked: null });
            router.fire('success', { page: { url: '/', props: as(1) } });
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

        it.each([
            ['HttpNetworkError of Inertia 3', 'networkError', { error: { name: 'HttpNetworkError' } }, ['/a']],
            ['network error of Inertia 2', 'exception', { exception: { name: 'AxiosError', code: 'ERR_NETWORK' } }, ['/a']],
            ['next page whose code fails to load', 'networkError', { error: new TypeError('Failed to fetch dynamically imported module') }, []],
        ])('goes on after a form only when it never reached the server: %s', async (_, event, detail, sent) => {
            const { outbox, fetch } = offlineApp(ok);
            const router = fakeRouter();
            router.opens(as(1));
            await native.offline.sync();
            outbox.push(row('a_31', '/a'));
            router.fire('start', { visit: { id: 'x', method: 'post' } });
            await native.offline.sync();
            router.fire(event, detail);
            router.fire('finish', { visit: { id: 'x', method: 'post' } });
            await settle();
            expect(urls(fetch)).toEqual(sent);
        });

        it("does not take another visit's page for the form's", async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            router.opens(as(1));
            router.fire('start', { visit: { id: 'form', method: 'post' } });
            router.fire('success', { page: { url: '/', props: as(1) }, visitId: 'poll' });
            router.fire('finish', { visit: { id: 'form', method: 'post' } });
            expect(await native.offline.sync()).toMatchObject({ sent: 0, pending: 1 });
            expect(fetch).not.toHaveBeenCalled();
        });

        it('keeps a new request during a form visit, and sends it after the page', async () => {
            const { outbox, fetch } = offlineApp(ok);
            const router = fakeRouter();
            router.opens(as(1));
            router.fire('start', { visit: { method: 'post' } });
            expect(await native.offline.post('/a', {})).toMatchObject({ status: 'queued', reason: 'waiting' });
            await settle();
            expect(fetch).not.toHaveBeenCalled();
            expect(outbox).toMatchObject([{ status: 'pending', attempts: 0 }]);

            router.brings(as(1));
            router.fire('finish', { visit: { method: 'post' } });
            await settle();
            expect(urls(fetch)).toEqual(['https://acme.com/a']);
            expect(outbox).toEqual([]);
        });

        it('keeps a new request after a biometric login, and never sends it as the next user', async () => {
            const { outbox, fetch } = offlineApp(ok);
            const router = fakeRouter();
            router.opens(as(1));
            await native.biometricLogin.login('Log in');
            expect(await native.offline.post('/a', {})).toMatchObject({ status: 'queued', reason: 'waiting' });
            router.brings(as(2));
            await settle();
            expect(fetch).not.toHaveBeenCalled();
            expect(outbox).toMatchObject([{ id: expect.stringMatching(/_31$/) }]);
        });

        it.each([
            ['the app', true],
            ['a browser', false],
        ])('does not send a new request again with the CSRF token of a new login, in %s', async (_, inPhone) => {
            const cookies = { readyState: 'complete', cookie: 'XSRF-TOKEN=old' };
            globals.document = cookies;
            const { outbox, fetch } = offlineApp((_, init) => {
                if (init.method === 'GET') {
                    router.fire('start', { visit: { method: 'post' } });
                    cookies.cookie = 'XSRF-TOKEN=new';

                    return new Response('');
                }

                return new Response('', { status: 419 });
            });
            if (!inPhone) {
                delete (globals.window as { __TAURI_INTERNALS__?: object }).__TAURI_INTERNALS__;
            }
            const router = fakeRouter();
            router.opens(as(1));
            expect(await native.offline.post('/a', {})).toMatchObject(inPhone ? { status: 'queued', reason: 'waiting' } : { status: 'sent' });
            expect(urls(fetch)).toEqual(['/a', 'https://acme.com/']);
            expect(outbox).toHaveLength(inPhone ? 1 : 0);
        });

        it('holds requests between as(null) and the next as()', async () => {
            const { outbox, fetch } = offlineApp(ok);
            outbox.push(row(uuid, '/old'));
            native.offline.as(1);
            expect(await native.offline.sync()).toMatchObject({ sent: 0, pending: 0 });

            native.offline.as(null);
            await settle();
            expect(await native.offline.sync()).toMatchObject({ sent: 0, pending: 1 });
            native.offline.as(2);
            await settle();
            expect(fetch).not.toHaveBeenCalled();

            // After a logout, the second call says that nobody is signed in now.
            native.offline.as(null);
            native.offline.as(null);
            await settle();
            expect(urls(fetch)).toEqual(['/old']);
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

        it('does not wait after a biometric login that the server rejects', async () => {
            const { outbox, fetch } = offlineApp(async (url) => new Response('{}', { status: url.endsWith('/dashboard') ? 401 : 200 }));
            outbox.push(row('b_32', '/of-2'));
            fakeRouter().opens(as(2));
            expect(await native.biometricLogin.login('Log in', { verify: '/dashboard' })).toBe(false);

            expect(await native.offline.sync()).toMatchObject({ pending: 0 });
            expect(urls(fetch)).toContain('/of-2');
        });
    });

    describe('when requests go out again', () => {
        const second = 1000;
        const minute = 60 * second;
        const status = (code: number, headers: Record<string, string> = {}) => new Response('{}', { status: code, headers });
        const wait = (milliseconds: number) => vi.advanceTimersByTimeAsync(milliseconds);

        /** The app, with the events of the page and of the app itself. */
        function listeningApp(server: Parameters<typeof offlineApp>[0], about?: object) {
            const app = offlineApp(server);
            const page: Record<string, () => void> = {};
            const channels: ((raw: unknown) => void)[] = [];
            const { __TAURI_INTERNALS__: tauri } = globals.window as { __TAURI_INTERNALS__: object };
            Object.assign(tauri, { transformCallback: (callback: (raw: unknown) => void) => channels.push(callback) - 1 });
            Object.assign(globals.window as object, {
                addEventListener: (event: string, callback: () => void) => (page[event] = callback),
                ...(about ? { __LAIRPORT__: about } : {}),
            });
            const comesBack = () => {
                const [, args] = app.invoke.mock.calls.find(([, args]) => args?.event === 'resume')!;
                channels[Number(String(args?.handler).split(':')[1])]({});
            };

            return { ...app, page, comesBack };
        }

        beforeEach(() => {
            vi.useFakeTimers({ now: new Date('2026-12-23T08:00:00Z') });
        });

        afterEach(() => {
            vi.useRealTimers();
        });

        it('sends a request 5 seconds after a failed fetch, with no online event', async () => {
            let online = false;
            const { outbox, fetch } = offlineApp(() => (online ? ok() : down()));
            native.offline.as(1);
            await native.offline.post('/drafts', {});
            online = true;
            await wait(5 * second - 1);
            expect(fetch).toHaveBeenCalledTimes(1);
            await wait(1);
            expect(fetch).toHaveBeenCalledTimes(2);
            expect(outbox).toEqual([]);

            // Nothing waits, so nothing runs.
            expect(vi.getTimerCount()).toBe(0);
        });

        it('waits twice as long each time, up to 5 minutes, and starts again after a sent request', async () => {
            let healthy = false;
            const times: number[] = [];
            const start = Date.now();
            const { outbox } = offlineApp((url) => {
                times.push((Date.now() - start) / second);

                return healthy && url === '/a' ? ok() : status(503);
            });
            native.offline.as(1);
            outbox.push(row('a_31', '/a'), row('b_31', '/b'));
            await native.offline.sync();
            await wait(20 * minute);
            expect(times).toEqual([0, 5, 15, 35, 75, 155, 315, 615, 915]);

            times.length = 0;
            healthy = true;
            await wait(minute);
            expect(times).toEqual([1215, 1215, 1220, 1230, 1250]);
        });

        it.each([
            ['seconds', '30'],
            ['a date', 'Wed, 23 Dec 2026 08:00:30 GMT'],
        ])('waits as long as a Retry-After in %s says', async (_, value) => {
            const { fetch } = offlineApp(() => status(429, { 'Retry-After': value }));
            native.offline.as(1);
            await native.offline.post('/drafts', {});
            await wait(30 * second - 1);
            expect(fetch).toHaveBeenCalledTimes(1);
            await wait(1);
            expect(fetch).toHaveBeenCalledTimes(2);
        });

        it.each(['0', '-5', 'soon', '99999999999'])('does not flood the server after a Retry-After of %s', async (value) => {
            const { fetch } = offlineApp(() => status(503, { 'Retry-After': value }));
            native.offline.as(1);
            await native.offline.post('/drafts', {});
            await wait(999);
            expect(fetch).toHaveBeenCalledTimes(1);
        });

        it('starts at once when the connection or the app comes back', async () => {
            const { fetch, page, comesBack } = listeningApp(down);
            native.offline.as(1);
            await native.offline.post('/drafts', {});
            await wait(10 * minute);
            fetch.mockClear();
            page.online();
            await wait(0);
            expect(fetch).toHaveBeenCalledTimes(1);
            comesBack();
            await wait(0);
            expect(fetch).toHaveBeenCalledTimes(2);
            // It no longer waits the 5 minutes it had come to.
            await wait(5 * second);
            expect(fetch).toHaveBeenCalledTimes(3);
        });

        it('keeps a request that fails 8 times in ten minutes, and passes it after an hour', async () => {
            const { outbox, fetch } = offlineApp((url) => (url === '/bad' ? status(500) : ok()));
            native.offline.as(1);
            outbox.push(row('a_31', '/bad'), row('b_31', '/ok'));
            const since = Date.now();
            await native.offline.sync();
            await wait(10.5 * minute);
            expect(outbox).toMatchObject([{ status: 'pending', response: { status: 500, failures: 8, failingSince: since } }, { url: '/ok' }]);

            await wait(45 * minute);
            expect(urls(fetch)).not.toContain('/ok');
            await wait(10 * minute);
            expect(urls(fetch).at(-1)).toBe('/ok');
            expect(outbox).toMatchObject([{ url: '/bad', status: 'failed', response: { status: 500, body: {} } }]);

            // Trying it again starts a new count.
            await native.offline.retry('a_31');
            await wait(0);
            expect(outbox).toMatchObject([{ status: 'pending', response: { failures: 1 } }]);
        });

        it('needs 8 failures, however long ago the first was', async () => {
            const { outbox } = offlineApp(() => status(500));
            native.offline.as(1);
            const response = { status: 500, body: '', failures: 6, failingSince: Date.now() - 120 * minute };
            outbox.push(row('a_31', '/bad', { response }));
            expect(await native.offline.sync()).toMatchObject({ failed: 0, blocked: { response: { failures: 7 } } });
            expect(await native.offline.sync()).toMatchObject({ failed: 1, blocked: null });
        });

        it.each([401, 409, 429, 502, 503, 504])('starts the count again after a %i, and never gives up on it', async (code) => {
            const { outbox } = offlineApp(() => status(code));
            native.offline.as(1);
            const response = { status: 500, body: '', failures: 20, failingSince: Date.now() - 120 * minute };
            outbox.push(row('a_31', '/drafts', { response }));
            await native.offline.sync();
            expect(outbox).toMatchObject([{ status: 'pending' }]);
            expect(outbox[0].response).toEqual({ status: code, body: {} });
        });

        it('keeps the count while the server gives no answer', async () => {
            const { outbox } = offlineApp(down);
            native.offline.as(1);
            const response = { status: 500, body: '', failures: 3, failingSince: Date.now() };
            outbox.push(row('a_31', '/drafts', { response }));
            expect(await native.offline.sync()).toMatchObject({ blocked: { id: 'a_31', response } });
        });

        describe('a request without an answer in 15 seconds', () => {
            const stalls = (init: RequestInit) =>
                new Promise<Response>((_, reject) => {
                    init.signal?.addEventListener('abort', () => reject(new DOMException('The operation was aborted.', 'AbortError')));
                });

            it('counts as a failure while the server answers a page load, so the others go on', async () => {
                const { outbox, fetch } = offlineApp((url, init) => (url === '/slow' ? stalls(init) : init.method === 'GET' ? status(500) : ok()));
                native.offline.as(1);
                outbox.push(row('a_31', '/slow'), row('b_31', '/ok'));
                const since = Date.now() + 15 * second;
                const synced = native.offline.sync();
                await wait(15 * second);
                expect(await synced).toMatchObject({ failed: 0, pending: 2, blocked: { id: 'a_31' } });
                expect(outbox[0]).toMatchObject({ status: 'pending', attempts: 1, response: { status: 0, body: '', failures: 1, failingSince: since } });
                expect(urls(fetch)).toEqual(['/slow', 'https://acme.com/']);

                await wait(80 * minute);
                expect(outbox).toMatchObject([{ url: '/slow', status: 'failed', response: { status: 0 } }]);
                expect(urls(fetch).at(-1)).toBe('/ok');
            });

            it('waits on for as long as the server answers nothing', async () => {
                const { outbox } = offlineApp((_, init) => stalls(init));
                native.offline.as(1);
                const response = { status: 500, body: '', failures: 20, failingSince: Date.now() - 120 * minute };
                outbox.push(row('a_31', '/drafts', { response }));
                const synced = native.offline.sync();
                await wait(30 * second);
                expect(await synced).toMatchObject({ failed: 0, blocked: { id: 'a_31', response } });
            });

            it('asks another server for its own page, without the session', async () => {
                const { outbox, fetch } = offlineApp((_, init) => (init.method === 'POST' ? stalls(init) : ok()));
                native.offline.as(1);
                outbox.push(row('a_31', 'https://api.other.com/v1/drafts'));
                const synced = native.offline.sync();
                await wait(15 * second);
                expect(await synced).toMatchObject({ blocked: { response: { failures: 1 } } });
                expect(fetch.mock.calls[1]).toMatchObject(['https://api.other.com/', { mode: 'no-cors', credentials: 'omit' }]);
            });
        });

        it('names the request that a 401 holds', async () => {
            const { outbox } = offlineApp((url) => (url === '/a' ? status(401) : ok()));
            native.offline.as(1);
            outbox.push(row('a_31', '/a'), row('b_31', '/b'));
            const { blocked, pending } = await native.offline.sync();
            expect(blocked).toMatchObject({ id: 'a_31', owner: '1', status: 'pending', attempts: 1, response: { status: 401 } });
            expect(pending).toBe(2);
        });

        it('sends a request that came in during a sync in that sync', async () => {
            const { outbox, fetch } = offlineApp((url) => {
                if (url === '/a') {
                    outbox.push(row('b_31', '/b'));
                }

                return ok();
            });
            native.offline.as(1);
            outbox.push(row('a_31', '/a'));
            expect(await native.offline.sync()).toEqual({ sent: 2, failed: 0, pending: 0, blocked: null });
            expect(urls(fetch)).toEqual(['/a', '/b']);
        });

        it('sends a request that was queued while a sync read the queue for the last time', async () => {
            const { outbox, fetch, invoke } = offlineApp(ok);
            native.offline.as(1);
            // The page now knows the plugin's name.
            await native.offline.queued();
            const reply = invoke.getMockImplementation()!;
            let deliverRows = () => {};
            invoke.mockImplementationOnce(async (command, args) => {
                const rows = await reply(command, args);
                await new Promise<void>((resolve) => (deliverRows = resolve));

                return rows;
            });
            const synced = native.offline.sync();
            await wait(0);
            outbox.push(row('a_31', '/a'));
            native.offline.sync();
            deliverRows();
            expect(await synced).toMatchObject({ sent: 1 });
            expect(fetch).toHaveBeenCalledOnce();
        });

        it('tells onSync() of a sync by itself only when it did something', async () => {
            let answer: () => Response = down;
            const { outbox, page } = listeningApp(() => answer());
            const synced = vi.fn();
            native.offline.as(1);
            native.offline.onSync(synced);
            await native.offline.post('/drafts', {});
            await wait(minute);
            page.online();
            await wait(0);
            expect(synced).not.toHaveBeenCalled();

            // The page asked for this one.
            await native.offline.sync();
            expect(synced.mock.calls).toMatchObject([[{ sent: 0, pending: 1, blocked: { id: outbox[0].id } }]]);
            answer = ok;
            await wait(minute);
            expect(synced.mock.calls.slice(1)).toEqual([[{ sent: 1, failed: 0, pending: 0, blocked: null }]]);
        });

        it('finishes the sync and tells the other callbacks when one throws', async () => {
            const { outbox } = offlineApp(ok);
            const error = vi.spyOn(console, 'error').mockImplementation(() => {});
            const synced = vi.fn();
            native.offline.as(1);
            native.offline.onSync(() => {
                throw new Error('broken callback');
            });
            native.offline.onSync(synced);
            outbox.push(row('a_31', '/a'));

            expect(await native.offline.sync()).toMatchObject({ sent: 1 });
            expect(synced).toHaveBeenCalledOnce();
            expect(error).toHaveBeenCalledOnce();
            error.mockRestore();
        });

        it('goes on after the outbox fails to answer', async () => {
            const { outbox, fetch, invoke } = offlineApp(ok);
            native.offline.as(1);
            outbox.push(row('a_31', '/a'));
            invoke.mockRejectedValueOnce('database is locked');
            await expect(native.offline.sync()).rejects.toThrow('database is locked');
            await wait(5 * second);
            expect(urls(fetch)).toEqual(['/a']);
        });

        it.each([
            ['lists the plugin', { plugins: ['offline'] }],
            ["is from before 0.14 and doesn't list any", { platform: 'ios' }],
        ])('sends what the last launch queued after the first page, in an app that %s', async (_, about) => {
            const { outbox, fetch } = listeningApp(ok, about);
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            await wait(0);
            expect(fetch).not.toHaveBeenCalled();
            router.opens(as(1));
            await wait(0);
            expect(urls(fetch)).toEqual(['/a']);
        });

        it('sends the requests of the user who logs in on the first page', async () => {
            const { outbox, fetch } = listeningApp(ok, { plugins: ['offline'] });
            outbox.push(row('a_31', '/a'));
            const router = fakeRouter();
            router.opens({ auth: { user: null } });
            await wait(0);
            expect(fetch).not.toHaveBeenCalled();
            router.brings(as(1));
            await wait(0);
            expect(urls(fetch)).toEqual(['/a']);
        });

        it('asks nothing of an app that does not list the plugin', async () => {
            const { invoke } = listeningApp(ok, { plugins: ['camera'] });
            fakeRouter().opens(as(1));
            await wait(0);
            expect(invoke.mock.calls.map(([command]) => command)).toEqual(['plugin:lairport|page']);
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
        expect(await synced).toEqual({ sent: 1, failed: 0, pending: 0, blocked: null });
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
        expect(await running).toEqual({ sent: 1, failed: 0, pending: 1, blocked: null });

        const home = { component: 'Home', url: '/', version: null, props: { errors: {}, ...as(2) } };
        answer({ status: 200, data: JSON.stringify(home), headers: { 'x-inertia': 'true' } });
        await vi.waitFor(() => expect(urls(fetch)).toEqual(['/of-1', '/slow', '/of-2']));
        await settle();
        expect(outbox.map(({ id }) => id)).toEqual([uuid, 'c_31']);

        // User 2 switches to an account the server opens with `Inertia::location`.
        fetch.mockClear();
        outbox.push(row('e_32', '/also-of-2'));
        router.post('/switch', {});
        await settle();
        answer({ status: 409, data: '', headers: { 'x-inertia-location': 'https://acme.com/admin' } });
        await settle();
        expect(page.location.href).toBe('https://acme.com/admin');
        expect(await native.offline.sync()).toMatchObject({ sent: 0, pending: 1 });
        expect(fetch).not.toHaveBeenCalled();
    });
});
