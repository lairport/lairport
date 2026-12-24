import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest';

import { globals, inApp } from './helpers';

/** What Inertia's HTTP client is asked to send. */
interface Sent {
    method: string;
    url: string;
    data: unknown;
    headers: Record<string, string>;
    onUploadProgress?: (progress: { percentage: number }) => void;
}

interface Shell {
    __lairportVisit(url: string, options?: Record<string, unknown>): void;
    __lairportPost(url: string, data: Record<string, unknown>, files?: Array<Record<'field' | 'name' | 'type' | 'data', string>>, options?: { replace?: boolean }): boolean;
    __lairportReload(only?: string[]): void;
    __lairportMore(prop: string): void;
    __lairportPage: { props: Record<string, unknown>; scrollProps?: Record<string, { nextPage: number | null }> };
}

type Router = (typeof import('@inertiajs/core'))['router'];

const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const inertia = { 'x-inertia': 'true' };
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const refusals = [
    [419, {}],
    [403, { 'x-csrf-error': 'token-mismatch' }],
] as const;

let router: Router;
let shell: Shell;
let invoke: ReturnType<typeof inApp>;
let error: MockInstance<typeof console.error>;
let dialogs: number;
let requests: Array<Sent & { answer(status: number, body?: unknown, headers?: Record<string, string>): Promise<void>; lose(): Promise<void> }>;
const unhandled = vi.fn();
const process = globals.process as Record<'on' | 'off', (event: string, listener: () => void) => void>;

const page = (props: Record<string, unknown> = {}, more: Record<string, unknown> = {}) => ({
    component: 'notes/Index',
    url: '/notes',
    version: null,
    flash: {},
    props: { errors: {}, ...props },
    ...more,
});

/** What the app heard through `command`, in order. */
const heard = (command: string) => invoke.mock.calls.filter(([name]) => name === `plugin:lairport|${command}`).map(([, args]) => args);
const progress = () => heard('visit_progress');
const failures = () => heard('visit_failed');
const screen = () => (globals.document as { documentElement: { dataset: Record<string, string> } }).documentElement.dataset;

/** Opens the notes page under a native screen, with Inertia's own router and a fake server. */
beforeEach(async () => {
    process.on('unhandledRejection', unhandled);
    unhandled.mockClear();
    requests = [];
    dialogs = 0;
    invoke = inApp('Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android)');
    const add = EventTarget.prototype.addEventListener;
    const view = Object.assign(new EventTarget(), globals.window, {
        addEventListener: add,
        location: new URL('https://acme.com/notes'),
        navigator: globals.navigator,
        scrollTo: () => {},
        requestAnimationFrame: () => 0,
    });
    const history = { state: null as unknown, replaceState: (state: unknown) => (history.state = state), pushState: (state: unknown) => (history.state = state) };
    globals.window = Object.assign(view, { history });
    globals.location = view.location;
    globals.document = Object.assign(new EventTarget(), {
        readyState: 'complete',
        cookie: '',
        querySelectorAll: () => [],
        documentElement: { style: {}, dataset: { lairportScreen: '/notes' } },
        getElementById: () => null,
        // Inertia opens its error dialog with this.
        createElement: () => {
            dialogs++;
            throw new Error('A dialog opened.');
        },
    });
    error = vi.spyOn(console, 'error').mockImplementation(() => {});

    vi.resetModules();
    const { http, router: own, HttpNetworkError, HttpResponseError } = await import('@inertiajs/core');
    router = own;
    http.setClient({
        request: (config) =>
            new Promise((resolve, reject) => {
                requests.push({
                    ...(config as unknown as Sent),
                    answer: async (status, body = '<h1>Error</h1>', headers = {}) => {
                        const response = { status, data: typeof body === 'string' ? body : JSON.stringify(body), headers };
                        if (status >= 400) {
                            reject(new HttpResponseError(`Status ${status}`, response));
                        } else {
                            resolve(response);
                        }
                        await settle();
                    },
                    lose: async () => {
                        reject(new HttpNetworkError('Network error'));
                        await settle();
                    },
                });
            }),
    });
    const { connectRouter } = await import('../src/index');
    connectRouter(router as unknown as Parameters<typeof connectRouter>[0]);
    router.init({
        initialPage: page({ notes: ['a'] }, { scrollProps: { notes: { pageName: 'page', previousPage: null, nextPage: 2, currentPage: 1, reset: false } } }) as never,
        resolveComponent: async () => ({}) as never,
        swapComponent: async () => {},
    } as Parameters<Router['init']>[0]);
    await settle();
    shell = globals.window as Shell;
    invoke.mockClear();
});

afterEach(async () => {
    await settle();
    // Vitest loads Inertia once, so its router lives on into the next test.
    router.cancelAll();
    await settle();
    process.off('unhandledRejection', unhandled);
    for (const name of ['window', 'document', 'location', 'navigator']) {
        delete globals[name];
    }
    vi.restoreAllMocks();
});

/** The request with this number, which Inertia sends a moment after the visit starts. */
async function sent(index: number) {
    await settle();

    return requests[index];
}

const key = (index: number) => requests[index].headers['Idempotency-Key'];

describe('a form of a native screen', () => {
    it('goes out once when it is sent twice, and tells the app while it runs', async () => {
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(true);
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(false);
        await settle();
        expect(requests).toMatchObject([{ method: 'post', url: 'https://acme.com/notes', data: { title: 'Milk' } }]);
        expect(key(0)).toMatch(uuid);
        expect(progress()).toEqual([{ kind: 'form', running: true }]);

        await (await sent(0)).answer(200, page(), inertia);
        expect(progress()).toEqual([
            { kind: 'form', running: true },
            { kind: 'form', running: false },
        ]);
        expect(failures()).toEqual([]);
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(true);
    });

    it('uses the method that `_method` names', async () => {
        shell.__lairportPost('/notes/1', { _method: 'PATCH', title: 'Milk' });
        await settle();
        expect(requests).toMatchObject([{ method: 'patch', data: { title: 'Milk' } }]);
        expect(requests[0].data).not.toHaveProperty('_method');
    });

    it('keeps its key after a lost connection, also when it is sent a third time', async () => {
        for (const index of [0, 1]) {
            shell.__lairportPost('/notes', { title: 'Milk' });
            await (await sent(index)).lose();
        }
        shell.__lairportPost('/notes', { title: 'Milk' });
        await settle();

        expect(key(1)).toBe(key(0));
        expect(key(2)).toBe(key(0));
        expect(failures()).toEqual([{ status: 0 }, { status: 0 }]);
        expect(error).toHaveBeenCalledWith('The form for /notes got no answer.', expect.any(Error));
        expect(unhandled).not.toHaveBeenCalled();
    });

    it('passes `replace` on only when it is set, and keeps its key either way', async () => {
        const visit = vi.spyOn(router, 'visit');
        for (const [index, options] of [undefined, { replace: false }, { replace: true }].entries()) {
            shell.__lairportPost('/notes', { title: 'Milk' }, [], options);
            await (await sent(index)).lose();
        }

        const [plain, off, on] = visit.mock.calls.map(([, options]) => options!);
        expect(plain).not.toHaveProperty('replace');
        expect(Object.keys(off)).toEqual(Object.keys(plain));
        expect(on).toMatchObject({ replace: true });
        expect(requests.map(({ data }) => data)).toEqual(Array(3).fill({ title: 'Milk' }));
        expect(new Set([key(0), key(1), key(2)]).size).toBe(1);
    });

    it('has a new key when what was typed changed', async () => {
        shell.__lairportPost('/notes', { title: 'Milk' });
        await (await sent(0)).lose();
        shell.__lairportPost('/notes', { title: 'Bread' });
        await settle();
        expect(key(1)).not.toBe(key(0));
    });

    it('has a new key once a page arrived', async () => {
        shell.__lairportPost('/notes', { title: '' });
        await (await sent(0)).answer(200, page({ errors: { title: 'Required' } }), inertia);
        expect(shell.__lairportPage.props.errors).toEqual({ title: 'Required' });
        shell.__lairportPost('/notes', { title: '' });
        await (await sent(1)).answer(200, page(), inertia);
        shell.__lairportPost('/notes', { title: '' });
        await (await sent(2)).lose();
        // The user looks at another page, then sends the same note on purpose.
        shell.__lairportVisit('/dashboard');
        await (await sent(3)).answer(200, page({}, { url: '/dashboard', component: 'Dashboard' }), inertia);
        shell.__lairportPost('/notes', { title: '' });
        await settle();

        expect(new Set([key(0), key(1), key(2), key(4)]).size).toBe(4);
    });

    it.each([500, 429, 409, 413, 404])('keeps the screen and reports a %i, also when it is an Inertia page', async (status) => {
        for (const [index, headers] of [{}, inertia].entries()) {
            const before = shell.__lairportPage;
            shell.__lairportPost('/login', { email: 'a@b.c' });
            await (await sent(index)).answer(status, page({}, { component: 'Error' }), headers);
            expect(shell.__lairportPage).toBe(before);
        }

        expect(failures()).toEqual([{ status }, { status }]);
        expect(progress().at(-1)).toEqual({ kind: 'form', running: false });
        expect(dialogs).toBe(0);
        const log = status >= 500 ? " The server's log has the error." : '';
        expect(error).toHaveBeenCalledWith(`The form for /login failed with status ${status}.${log}`);
    });

    it.each(refusals)('gets a new token after a %i for an expired page, then asks to try again', async (status, headers) => {
        shell.__lairportPost('/notes', { title: 'Milk' });
        await (await sent(0)).answer(status, '<h1>Expired</h1>', headers);
        expect(requests).toHaveLength(2);
        expect(requests[1]).toMatchObject({ method: 'get', url: 'https://acme.com/notes' });

        // Until the token is here, the form still runs.
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(false);
        expect(failures()).toEqual([]);

        await (await sent(1)).answer(200, page(), inertia);
        expect(failures()).toEqual([{ status, reason: 'expired' }]);
        expect(progress()).toEqual([
            { kind: 'form', running: true },
            { kind: 'form', running: false },
        ]);
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(true);
    });

    it('asks to try again also when the new token does not come', async () => {
        shell.__lairportPost('/notes', { title: 'Milk' });
        await (await sent(0)).answer(419);
        await (await sent(1)).lose();
        expect(failures()).toEqual([{ status: 419, reason: 'expired' }]);

        router.on('before', (event) => !event.detail.visit.async);
        shell.__lairportPost('/notes', { title: 'Milk' });
        await (await sent(2)).answer(419);
        expect(requests).toHaveLength(3);
        expect(failures()).toHaveLength(2);
        expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(true);
    });

    it('treats a 403 without the header as any other failure', async () => {
        shell.__lairportPost('/notes', {});
        await (await sent(0)).answer(403);
        expect(requests).toHaveLength(1);
        expect(failures()).toEqual([{ status: 403 }]);
    });

    it('ends when a visit takes its place, or when the page stops it', async () => {
        shell.__lairportPost('/notes', {});
        shell.__lairportVisit('/dashboard');
        expect(progress()).toEqual([
            { kind: 'form', running: true },
            { kind: 'form', running: false },
            { kind: 'page', running: true },
        ]);

        const stop = router.on('before', () => false);
        expect(shell.__lairportPost('/notes', {})).toBe(false);
        stop();
        expect(shell.__lairportPost('/notes', {})).toBe(true);
    });

    describe('with files', () => {
        const photo = { field: 'photo', name: 'a.png', type: 'image/png', data: btoa('\x00\xff\x80png') };

        it('sends each as a file, after `_method`, and reports the upload', async () => {
            expect(shell.__lairportPost('/notes/1', { title: 'Milk', _method: 'patch' }, [photo])).toBe(true);
            await settle();
            expect(requests[0].method).toBe('post');
            const form = requests[0].data as FormData;
            expect([...form.keys()]).toEqual(['_method', 'title', 'photo']);
            expect(form.get('_method')).toBe('patch');
            const file = form.get('photo') as File;
            expect(file).toBeInstanceOf(File);
            expect(file).toMatchObject({ name: 'a.png', type: 'image/png' });
            expect([...new Uint8Array(await file.arrayBuffer())]).toEqual([0, 255, 128, 112, 110, 103]);

            for (const percentage of [40, 40, 100]) {
                requests[0].onUploadProgress!({ percentage });
            }
            expect(progress()).toEqual([
                { kind: 'form', running: true },
                { kind: 'form', running: true, percent: 40 },
                { kind: 'form', running: true, percent: 100 },
            ]);
        });

        it('keeps its key only for the same file', async () => {
            shell.__lairportPost('/notes', {}, [photo]);
            await (await sent(0)).lose();
            shell.__lairportPost('/notes', {}, [photo]);
            await (await sent(1)).lose();
            shell.__lairportPost('/notes', {}, [{ ...photo, data: btoa('other') }]);
            await settle();
            expect(key(1)).toBe(key(0));
            expect(key(2)).not.toBe(key(0));
        });

        it('refuses more than 10 MB in total', async () => {
            const half = btoa('a'.repeat(5 * 1024 * 1024));
            const files = [
                { ...photo, data: half },
                { ...photo, field: 'other', data: half },
            ];
            expect(shell.__lairportPost('/notes', {}, [...files, { ...photo, field: 'last', data: btoa('a') }])).toBe(false);
            await settle();
            expect(requests).toEqual([]);
            expect(failures()).toEqual([{ status: 413 }]);
            expect(shell.__lairportPost('/notes', {}, files)).toBe(true);
        });
    });
});

describe('a visit of a native screen', () => {
    it('passes its options on, and tells the app while it runs', async () => {
        const visit = vi.spyOn(router, 'visit');
        shell.__lairportVisit('/notes?search=milk', { replace: true, preserveState: true, preserveScroll: true });
        expect(visit).toHaveBeenCalledWith('/notes?search=milk', expect.objectContaining({ replace: true, preserveState: true, preserveScroll: true }));
        await (await sent(0)).answer(200, page(), inertia);
        expect(progress()).toEqual([
            { kind: 'page', running: true },
            { kind: 'page', running: false },
        ]);
    });

    it("shows the app's own 404 page", async () => {
        shell.__lairportVisit('/notes/9');
        await (await sent(0)).answer(404, page({ status: 404 }, { component: 'Error', url: '/notes/9' }), inertia);
        expect(shell.__lairportPage).toMatchObject({ component: 'Error' });
        expect(failures()).toEqual([]);
    });

    it('reports an answer that is no Inertia page', async () => {
        shell.__lairportVisit('/notes/9');
        await (await sent(0)).answer(500);
        expect(failures()).toEqual([{ status: 500 }]);
        expect(dialogs).toBe(0);
    });

    it("leaves a lost connection to the app's own script", async () => {
        const lost = vi.fn((event: Event) => event.preventDefault());
        (globals.document as EventTarget).addEventListener('inertia:networkError', lost);
        shell.__lairportVisit('/notes/9');
        await (await sent(0)).lose();
        expect(lost).toHaveBeenCalledOnce();
        expect(failures()).toEqual([]);
    });
});

describe('a reload of a native screen', () => {
    it('asks for all props, or for some, with a list from its first page', async () => {
        shell.__lairportReload();
        await settle();
        expect(requests[0].headers).not.toHaveProperty('X-Inertia-Partial-Data');
        shell.__lairportReload(['user']);
        await settle();
        expect(requests[1].headers['X-Inertia-Partial-Data']).toBe('user');
        expect(requests[1].headers).not.toHaveProperty('X-Inertia-Reset');
        shell.__lairportReload(['user', 'notes']);
        await settle();
        expect(requests[2].headers['X-Inertia-Reset']).toBe('notes');
    });

    it('keeps the screen when it fails', async () => {
        const before = shell.__lairportPage;
        shell.__lairportReload();
        await (await sent(0)).answer(503, page({}, { component: 'Error' }), inertia);
        shell.__lairportReload();
        await (await sent(1)).lose();
        expect(shell.__lairportPage).toBe(before);
        expect(failures()).toEqual([{ status: 503 }, { status: 0 }]);
    });
});

describe('more rows for a native screen', () => {
    it('adds the next page once, until there is none', async () => {
        shell.__lairportMore('notes');
        shell.__lairportMore('notes');
        await settle();
        expect(requests).toHaveLength(1);
        expect(requests[0].url).toBe('https://acme.com/notes?page=2');
        expect(requests[0].headers).toMatchObject({ 'X-Inertia-Partial-Data': 'notes', 'X-Inertia-Infinite-Scroll-Merge-Intent': 'append' });

        const last = { notes: { pageName: 'page', previousPage: 1, nextPage: null, currentPage: 2, reset: false } };
        await (await sent(0)).answer(200, page({ notes: ['b'] }, { url: '/notes?page=2', mergeProps: ['notes'], scrollProps: last }), inertia);
        expect(shell.__lairportPage).toMatchObject({ url: '/notes', props: { notes: ['a', 'b'] } });
        expect(progress()).toEqual([
            { kind: 'more', running: true },
            { kind: 'more', running: false },
        ]);

        shell.__lairportMore('notes');
        shell.__lairportMore('users');
        await settle();
        expect(requests).toHaveLength(1);
    });

    it('can be asked for again after a failure', async () => {
        shell.__lairportMore('notes');
        await (await sent(0)).lose();
        shell.__lairportMore('notes');
        await (await sent(1)).answer(500);
        shell.__lairportMore('notes');
        await settle();
        expect(requests.map(({ url }) => url)).toEqual(Array(3).fill('https://acme.com/notes?page=2'));
        expect(failures()).toEqual([{ status: 0 }, { status: 500 }]);
    });

    describe('while the list starts again', () => {
        const list = (current: number, next: number | null) => ({
            notes: { pageName: 'page', previousPage: null, nextPage: next, currentPage: current, reset: false },
        });
        const rows = (index: number, row: string, current: number) =>
            requests[index].answer(200, page({ notes: [row] }, { url: `/notes?page=${current}`, mergeProps: ['notes'], scrollProps: list(current, current + 1) }), inertia);
        const first = (index: number) => requests[index].answer(200, page({ notes: ['new'] }, { scrollProps: list(1, 2) }), inertia);
        const starts: [string, () => void][] = [
            ['a reload of the list', () => shell.__lairportReload(['notes'])],
            ['a reload of the page', () => shell.__lairportReload()],
            ['a form', () => shell.__lairportPost('/notes', {})],
        ];
        const more = () => shell.__lairportMore('notes');

        beforeEach(async () => {
            more();
            await settle();
            await rows(0, 'b', 2);
            expect(shell.__lairportPage.props.notes).toEqual(['a', 'b']);
        });

        it.each(starts.flatMap(([name, start]) => [
            [`${name} that came later`, more, start, 1, 2] as const,
            [`${name} that came first`, start, more, 2, 1] as const,
        ]))('drops late rows after %s', async (_, one, two, late, early) => {
            one();
            await settle();
            two();
            await settle();
            await first(early);
            await rows(late, 'c', 3);
            expect(shell.__lairportPage).toMatchObject({ props: { notes: ['new'] }, scrollProps: { notes: { nextPage: 2 } } });
            expect(progress().filter((args) => args?.kind === 'more').at(-1)).toEqual({ kind: 'more', running: false });

            more();
            await settle();
            expect(requests[3].url).toBe('https://acme.com/notes?page=2');
            await rows(3, 'b', 2);
            expect(shell.__lairportPage.props.notes).toEqual(['new', 'b']);
        });

        it('keeps rows that still follow the list', async () => {
            shell.__lairportReload(['user']);
            more();
            await settle();
            await requests[1].answer(200, page({ user: 1 }), inertia);
            await rows(2, 'c', 3);
            expect(shell.__lairportPage.props.notes).toEqual(['a', 'b', 'c']);
        });
    });
});

describe('without a native screen', () => {
    beforeEach(() => {
        delete screen().lairportScreen;
    });

    it.each<[string, () => void]>([
        ['a tab tap', () => shell.__lairportVisit('/notes')],
        ['a form', () => shell.__lairportPost('/notes', {})],
        ['a reload', () => shell.__lairportReload()],
        ['more rows', () => shell.__lairportMore('notes')],
    ])("leaves Inertia's own error handling to %s", async (_, start) => {
        const events: string[] = [];
        for (const name of ['httpException', 'networkError'] as const) {
            router.on(name, (event) => {
                events.push(name);
                event.preventDefault();
            });
        }

        for (const [index, headers] of ([{}, inertia, { 'x-csrf-error': 'token-mismatch' }] as Record<string, string>[]).entries()) {
            start();
            await (await sent(index)).answer(403, page(), headers);
        }
        start();
        await (await sent(3)).lose();

        expect(events).toEqual(['httpException', 'httpException', 'httpException', 'networkError']);
        expect(requests).toHaveLength(4);
        expect(failures()).toEqual([]);
    });

    it('says nothing about a tab tap', async () => {
        shell.__lairportVisit('/notes');
        await (await sent(0)).answer(200, page(), inertia);
        expect(progress()).toEqual([]);
    });
});
