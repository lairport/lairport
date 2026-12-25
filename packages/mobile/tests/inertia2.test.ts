import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
// Loaded before a test has a document, in which Vue would make an element.
import { createRenderer, defineComponent, h } from 'vue';

import { fakeReactRoot, fakeVueRoot, globals, inApp, notInApp } from './helpers';

/** How the server answers a request that Inertia sent. */
interface Asked {
    method: string;
    url: string;
    headers: Record<string, unknown>;
    answer(status: number, body?: unknown, headers?: Record<string, string>): Promise<void>;
    lose(): Promise<void>;
}

interface Shell {
    __lairportVisit(url: string, options?: Record<string, unknown>): void;
    __lairportPost(url: string, data: Record<string, unknown>, files?: Record<string, string>[], options?: { replace?: boolean }): boolean;
    __lairportReload(only?: string[]): void;
    __lairportMore(prop: string): void;
    __lairportPage: { url: string; props: Record<string, unknown> };
}

type Router = (typeof import('@inertiajs/core'))['router'];
type Version = 2 | 3;

const android = 'Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android; header; tabs; actions)';
const inertia = { 'x-inertia': 'true' };
const settle = (time = 10) => new Promise((resolve) => setTimeout(resolve, time));
const user = (id: number) => ({ auth: { user: { id } } });
const guest = { auth: { user: null } };
const page = (url: string, props: Record<string, unknown> = {}, more: Record<string, unknown> = {}) => ({
    component: url.split('?')[0],
    url,
    version: null,
    flash: {},
    props: { errors: {}, ...props },
    ...more,
});

let requests: Asked[];
let invoke: ReturnType<typeof inApp>;
let router: Router;
let shell: Shell;
let native: typeof import('../src/index').native;
let dialogs: number;
/** The entries of the window's history, up to the page shown now. */
let trail: { href: string; state: unknown }[];
const unhandled = vi.fn();
const process = globals.process as Record<'on' | 'off', (event: string, listener: () => void) => void>;

const heard = (command: string) => invoke.mock.calls.filter(([name]) => name === `plugin:lairport|${command}`).map(([, args]) => args!);
const userChanges = () => heard('page').filter(({ userChanged }) => userChanged).length;
const failures = () => heard('visit_failed');

/** Gives the app a page at `url`, before any script runs. */
function openWindow(url: string) {
    const outbox: Record<string, unknown>[] = [];
    const saved = new Map<string, string>();
    invoke = inApp(android, (command, args) => {
        if (command.startsWith('plugin:lairport-offline|')) {
            return notInApp(command);
        }

        if (command === 'plugin:offline|queue') {
            outbox.push({ ...(args!.entry as object), queuedAt: 1, attempts: 0, status: 'pending', response: null });
        }

        return command === 'plugin:offline|entries' ? outbox : undefined;
    });
    const view = Object.assign(new EventTarget(), globals.window, {
        addEventListener: EventTarget.prototype.addEventListener,
        location: new URL(url, 'https://acme.com'),
        navigator: globals.navigator,
        scrollTo: () => {},
        requestAnimationFrame: () => 0,
        // Inertia drops a prefetched page after 30 seconds, long after the test.
        setTimeout: () => 0,
        clearTimeout: () => {},
        sessionStorage: { getItem: (key: string) => saved.get(key) ?? null, setItem: (key: string, value: string) => saved.set(key, value) },
        // React asks whether the focus is in a frame.
        HTMLIFrameElement: class {},
    });
    const enter = (state: unknown, _?: string, to = '') => {
        history.state = structuredClone(state);
        view.location.href = new URL(to, view.location.href).href;
        trail.push({ href: view.location.href, state: history.state });
    };
    const replaceState: typeof enter = (...entry) => {
        trail.pop();
        enter(...entry);
    };
    const history = { state: null as unknown, replaceState, pushState: enter };
    trail = [{ href: view.location.href, state: null }];
    globals.window = Object.assign(view, { history });
    globals.location = view.location;
    globals.document = Object.assign(new EventTarget(), {
        readyState: 'complete',
        cookie: '',
        head: { childNodes: [] },
        querySelector: () => null,
        querySelectorAll: () => [],
        documentElement: { style: {}, dataset: {} },
        // The element of the app, which Inertia asks whether the server rendered it.
        getElementById: () => ({ hasAttribute: () => false }),
        // Inertia opens its error dialog with this.
        createElement: () => {
            dialogs++;
            throw new Error('A dialog opened.');
        },
    });
    // The offline requests of a page find no connection.
    globals.fetch = async () => {
        throw new TypeError('Failed to fetch');
    };
}

/** Has `answer` and `lose` of `requests` settle what Inertia 3 sends with its own HTTP client. */
async function answerInertia3() {
    const { http, HttpNetworkError, HttpResponseError } = await import('@inertiajs/core');
    http.setClient({
        request: ({ method, url, headers }) =>
            new Promise((resolve, reject) => {
                requests.push({
                    method,
                    url,
                    headers: headers as Record<string, unknown>,
                    answer: async (status, body = '<h1>Error</h1>', headers = {}) => {
                        const response = { status, data: typeof body === 'string' ? body : JSON.stringify(body), headers };
                        status >= 400 ? reject(new HttpResponseError(`Status ${status}`, response)) : resolve(response);
                        await settle();
                    },
                    lose: async () => {
                        reject(new HttpNetworkError('Network error'));
                        await settle();
                    },
                });
            }),
    });
}

/** The same for Inertia 2, which sends its requests with Axios. */
async function answerInertia2() {
    const { default: axios, AxiosError, CanceledError } = await import('axios');
    axios.defaults.adapter = (config) =>
        new Promise((resolve, reject) => {
            (config.signal as AbortSignal).addEventListener('abort', () => reject(new CanceledError()));
            requests.push({
                method: config.method!,
                url: config.url!,
                headers: config.headers,
                answer: async (status, body = '<h1>Error</h1>', headers = {}) => {
                    const response = { status, statusText: '', data: typeof body === 'string' ? body : JSON.stringify(body), headers, config };
                    status >= 400 ? reject(new AxiosError(`Status ${status}`, 'ERR_BAD_RESPONSE', config, null, response)) : resolve(response);
                    await settle();
                },
                lose: async () => {
                    reject(new AxiosError('Network Error', AxiosError.ERR_NETWORK, config));
                    await settle();
                },
            });
        });
}

const answerWith = (version: Version) => (version === 3 ? answerInertia3() : answerInertia2());

/** Connects the package to the router of this version. Inertia starts with `start`. */
async function connect(version: Version, url: string, prepare = () => {}) {
    openWindow(url);
    prepare();
    vi.resetModules();
    ({ router } = (await (version === 3 ? import('@inertiajs/core') : import('inertia-core-2'))) as unknown as { router: Router });
    await answerWith(version);
    const core = await import('../src/index');
    native = core.native;
    core.connectRouter(router as unknown as Parameters<typeof core.connectRouter>[0]);
    shell = globals.window as Shell;
}

async function start(initialPage: ReturnType<typeof page>) {
    router.init({ initialPage: initialPage as never, resolveComponent: async () => ({}) as never, swapComponent: async () => {} } as Parameters<Router['init']>[0]);
    await settle();
    // Inertia lives on between the tests, and writes no entry for the page that the last one ended on.
    trail[0].state ??= { page: initialPage };
}

async function load(version: Version, url: string, props: Record<string, unknown> = {}, more: Record<string, unknown> = {}) {
    await connect(version, url);
    await start(page(url, props, more));
}

/** Runs `visit`, and answers its request with `body`. */
async function answered(body: ReturnType<typeof page>, visit: () => void) {
    const index = requests.length;
    visit();
    await settle();
    await requests[index].answer(200, body, inertia);
}

/** Remembers the page shown now. Calling the result goes back to it. */
function entry() {
    const view = globals.window as EventTarget & { location: URL; history: { state: unknown } };
    const { href } = view.location;
    const { state } = view.history;

    return async () => {
        view.location.href = href;
        view.history.state = state;
        view.dispatchEvent(Object.assign(new Event('popstate'), { state }));
        await settle();
    };
}

/** Goes back one entry, as the Back button does. */
async function goBack() {
    trail.pop();
    const { href, state } = trail.at(-1)!;
    const view = globals.window as EventTarget & { location: URL; history: { state: unknown } };
    view.location.href = href;
    view.history.state = state;
    view.dispatchEvent(Object.assign(new Event('popstate'), { state }));
    await settle();
}

/** The owner of an offline request that the page makes now. */
async function owner() {
    const result = await native.offline.post('/notes', {});
    expect(result.status).toBe('queued');

    return (await native.offline.queued()).at(-1)?.owner;
}

/** Whether the page holds its offline requests back until it knows the user. */
const paused = async () => {
    const result = await native.offline.post('/notes', {});

    return result.status === 'queued' && result.reason === 'waiting';
};

// Inertia 2 has hundreds of small files, which take a slow machine longer than a test may. It looks
// for a window as it loads.
beforeAll(async () => {
    openWindow('/');
    await Promise.all([import('inertia-core-2'), import('inertia-react-2'), import('inertia-vue-2')]);
}, 60_000);

beforeEach(() => {
    requests = [];
    dialogs = 0;
    unhandled.mockClear();
    process.on('unhandledRejection', unhandled);
    vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.spyOn(console, 'warn').mockImplementation(() => {});
});

afterEach(async () => {
    // Vitest loads Inertia once, so its router lives on into the next test.
    router.cancelAll();
    await settle();
    process.off('unhandledRejection', unhandled);
    vi.doUnmock('@inertiajs/react');
    vi.doUnmock('@inertiajs/vue3');
    vi.restoreAllMocks();
    for (const name of ['window', 'document', 'location', 'navigator', 'fetch']) {
        delete globals[name];
    }
});

describe.each<[Version]>([[2], [3]])('with Inertia %i', (version) => {
    describe('the page the app hears of', () => {
        it('is each page that opens, and each one that comes back to the same URL', async () => {
            await load(version, '/notes', user(1));
            expect(heard('page')).toEqual([{ signedOut: false, userChanged: false }]);

            await answered(page('/notes/1', user(1)), () => router.visit('/notes/1'));
            expect(heard('visiting')).toEqual([{ url: 'https://acme.com/notes/1', animate: true }]);
            expect(shell.__lairportPage).toMatchObject({ url: '/notes/1' });

            await answered(page('/notes/1', { ...user(1), title: 'Milk' }), () => router.post('/notes/1', {}));
            expect(shell.__lairportPage).toMatchObject({ props: { title: 'Milk' } });
            expect(userChanges()).toBe(0);
        });

        it('has all props of a form that comes back with errors', async () => {
            await load(version, '/login', { tries: 0 });
            await answered(page('/login', { errors: { email: 'Wrong' }, tries: 1 }), () => router.post('/login', {}));
            expect(shell.__lairportPage).toMatchObject({ url: '/login', props: { errors: { email: 'Wrong' }, tries: 1 } });
        });

        it('says once that another user took over, or left', async () => {
            await load(version, '/login', user(1));
            await answered(page('/home', user(2)), () => router.post('/login', {}));
            expect(userChanges()).toBe(1);
            await answered(page('/login', guest), () => router.post('/logout', {}));
            expect(heard('page').at(-1)).toEqual({ signedOut: true, userChanged: true });
            expect(userChanges()).toBe(2);
            await answered(page('/login', guest), () => router.visit('/login'));
            expect(userChanges()).toBe(2);
        });

        it('says so also for a form that comes back with errors', async () => {
            await load(version, '/login', user(1));
            await answered(page('/login', { ...guest, errors: { email: 'Wrong' } }), () => router.post('/login', {}));
            expect(heard('page').at(-1)).toEqual({ signedOut: true, userChanged: true });
            expect(userChanges()).toBe(1);
        });
    });

    describe('the owner of an offline request', () => {
        it('follows a login, a logout and Back', async () => {
            await load(version, '/a', user(1));
            const back = entry();
            expect(await owner()).toBe('1');
            await answered(page('/home', user(2)), () => router.post('/login', {}));
            expect(await owner()).toBe('2');
            await back();
            expect(shell.__lairportPage).toMatchObject({ url: '/a', props: user(1) });
            expect(await owner()).toBe('2');
            await answered(page('/login', guest), () => router.post('/logout', {}));
            expect(await owner()).toBeNull();
            await back();
            expect(await owner()).toBeNull();
        });

        it('is the user of a form that comes back with errors', async () => {
            await load(version, '/login', user(1));
            await answered(page('/login', { ...user(2), errors: { email: 'Wrong' } }), () => router.post('/login', {}));
            expect(await owner()).toBe('2');
        });

        it('is not read from a part of an old page, also while another visit runs', async () => {
            await load(version, '/a', { ...user(1), drafts: [] });
            const back = entry();
            await answered(page('/b', user(2)), () => router.visit('/b'));
            await back();

            const first = requests.length;
            router.reload({ only: ['drafts'] });
            router.reload({ only: ['other'] });
            await settle();
            await requests[first + 1].answer(200, page('/a', { other: 1 }), inertia);
            await requests[first].answer(200, page('/a', { drafts: ['milk'] }), inertia);
            expect(shell.__lairportPage).toMatchObject({ props: { ...user(1), drafts: ['milk'], other: 1 } });
            expect(await owner()).toBe('2');
        });

        it('waits for the next page after a login that brought none', async () => {
            await load(version, '/a', { ...user(1), drafts: [] });
            router.post('/login', {});
            router.reload({ only: ['drafts'] });
            await settle();
            const [login, reload] = requests;
            await reload.answer(200, page('/a', { drafts: ['milk'] }), inertia);
            await login.answer(409, '', { 'x-inertia-location': 'https://acme.com/admin' });
            expect(await paused()).toBe(true);
            await answered(page('/admin', user(2)), () => router.visit('/admin'));
            expect(await paused()).toBe(false);
            expect(await owner()).toBe('2');
        });

        it('does not wait after a form that never reached the server', async () => {
            await load(version, '/a', user(1));
            (globals.document as EventTarget).addEventListener(version === 3 ? 'inertia:networkError' : 'inertia:exception', (event) => event.preventDefault());
            router.post('/login', {});
            await settle();
            await requests[0].lose();
            expect(await paused()).toBe(false);
        });

        // Inertia 2 asks for the deferred props before it says that the page is there.
        it('does not wait after a form or a visit that lands on a page with deferred props', async () => {
            const deferredProps = { default: ['stats'] };
            // Each `init()` of an earlier test has the router ask once more, so there can be several.
            const stats = () => requests.at(-1)!.answer(200, page('/home', { stats: 1 }), inertia);
            await load(version, '/login', user(1));
            await answered(page('/home', user(2), { deferredProps }), () => router.post('/login', {}));
            expect(requests.at(-1)).toMatchObject({ method: 'get', headers: { 'X-Inertia-Partial-Data': 'stats' } });
            expect(userChanges()).toBe(1);
            expect(await paused()).toBe(false);
            await stats();
            expect(await owner()).toBe('2');

            await answered(page('/home', user(3), { deferredProps }), () => router.visit('/home'));
            expect(userChanges()).toBe(2);
            expect(await owner()).toBe('3');
        });

        it('does not wait after a form with errors on a page with deferred props', async () => {
            await load(version, '/home', user(1));
            const errors = { title: 'Required' };
            await answered(page('/home', { ...user(1), errors }, { deferredProps: { default: ['stats'] } }), () => router.post('/home', {}));
            expect(await paused()).toBe(false);
        });

        it('does not wait after a form while the page reloads a part of itself', async () => {
            await load(version, '/home', user(1));
            router.reload({ only: ['stats'] });
            await answered(page('/home', { ...user(1), stats: 1 }), () => router.reload({ only: ['other'] }));
            router.post('/home', {});
            await settle();
            await requests[2].answer(200, page('/home', user(2)), inertia);
            expect(await paused()).toBe(false);
            expect(await owner()).toBe('2');
        });

        it('is the last known user on a page that a full load takes from the history', async () => {
            await connect(version, '/a');
            (globals.window as Window).sessionStorage.setItem('lairport.user', JSON.stringify({ user: { id: '2' } }));
            Object.assign(globals.window as object, { performance: { getEntriesByType: () => [{ type: 'back_forward' }] } });
            const detail = { page: page('/a', user(1)), ...(version === 3 && { type: 'history' }) };
            (globals.document as EventTarget).dispatchEvent(new CustomEvent('inertia:navigate', { detail }));
            expect(await owner()).toBe('2');
        });
    });

    describe('Back after a form', () => {
        const old = page('/notes', { notes: ['Milk', 'Bread'] });
        const fresh = page('/notes', { notes: ['Bread'] });

        beforeEach(async () => {
            await load(version, '/notes', { notes: ['Milk', 'Bread'] });
            await answered(page('/notes/1'), () => router.visit('/notes/1'));
        });

        it('keeps the page of the history when no form was sent', async () => {
            await goBack();
            expect(requests).toHaveLength(1);
            expect(shell.__lairportPage).toMatchObject(old);
        });

        it.each<[string, () => void, ReturnType<typeof page>]>([
            ['that opened another page', () => router.delete('/notes/1'), page('/trash')],
            ['that came back to the same page', () => router.patch('/notes/1', {}), page('/notes/1')],
            ['that came back with errors', () => router.patch('/notes/1', {}), page('/notes/1', { errors: { title: 'Required' } })],
        ])('loads the page again after one %s, once', async (_, send, answer) => {
            await answered(answer, send);

            while (trail.length > 1) {
                await goBack();
            }

            const reload = requests.at(-1)!;
            expect(reload).toMatchObject({ method: 'get', url: expect.stringMatching(/\/notes$/) });
            expect(shell.__lairportPage).toMatchObject(old);
            await reload.answer(200, fresh, inertia);
            expect(shell.__lairportPage).toMatchObject(fresh);

            // The page is new now, so the next Back finds it as it is.
            const sent = requests.length;
            await answered(page('/notes/2'), () => router.visit('/notes/2'));
            await goBack();
            expect(requests).toHaveLength(sent + 1);
            expect(shell.__lairportPage).toMatchObject(fresh);
        });

        it('keeps the page, without a dialog or the offline page, when the server fails or has no such page', async () => {
            const lost = vi.fn();
            (globals.document as EventTarget).addEventListener(version === 3 ? 'inertia:networkError' : 'inertia:exception', (event) => event.defaultPrevented || lost());
            await answered(page('/notes/1'), () => router.patch('/notes/1', {}));

            for (const fail of [(reload: Asked) => reload.answer(404), (reload: Asked) => reload.lose()]) {
                await goBack();
                await fail(requests.at(-1)!);
                expect(shell.__lairportPage).toMatchObject(old);
                await answered(page('/notes/1'), () => router.visit('/notes/1'));
            }

            expect(requests).toHaveLength(6);
            expect(dialogs).toBe(0);
            expect(lost).not.toHaveBeenCalled();
            expect(unhandled).not.toHaveBeenCalled();
        });

        it('shows a page that your app answers with, such as its error page', async () => {
            await answered(page('/trash'), () => router.delete('/notes/1'));
            await goBack();
            const reload = requests.at(-1)!;
            expect(reload.url).toMatch(/\/notes\/1$/);
            await reload.answer(version === 3 ? 404 : 200, page('/notes/1', { status: 404 }), inertia);
            expect(shell.__lairportPage).toMatchObject({ props: { status: 404 } });
            expect(dialogs).toBe(0);
        });

        it('starts a list again from its first page', async () => {
            const scrollProps = { notes: { pageName: 'page', previousPage: null, nextPage: 2, currentPage: 1, reset: false } };
            await answered(page('/list', { notes: ['a'] }, { scrollProps }), () => router.visit('/list'));
            await answered(page('/list/1'), () => router.visit('/list/1'));
            await answered(page('/list/1'), () => router.patch('/list/1', {}));
            await goBack();
            expect(requests.at(-1)).toMatchObject({ method: 'get', headers: { 'X-Inertia-Reset': 'notes' } });
        });

        it('leaves the page alone when the app turns it off', async () => {
            native.navigation.refreshOnBack(false);
            await answered(page('/notes/1'), () => router.patch('/notes/1', {}));
            await goBack();
            expect(requests).toHaveLength(2);
            expect(shell.__lairportPage).toMatchObject(old);
        });

        it('keeps the pages that a function leaves out, with the rows they had, and loads the others again', async () => {
            const refresh = vi.fn(({ component }: { component: string; url: string; props: Record<string, unknown> }) => component !== '/notes');
            native.navigation.refreshOnBack(refresh);
            await answered(page('/notes/1/edit'), () => router.visit('/notes/1/edit'));
            await answered(page('/notes/1/edit'), () => router.patch('/notes/1', {}));
            expect(refresh).not.toHaveBeenCalled();

            await goBack();
            expect(requests).toHaveLength(4);
            expect(requests.at(-1)).toMatchObject({ method: 'get', url: expect.stringMatching(/\/notes\/1$/) });
            await requests.at(-1)!.answer(200, page('/notes/1'), inertia);

            await goBack();
            expect(requests).toHaveLength(4);
            expect(shell.__lairportPage).toMatchObject(old);
            expect(refresh.mock.calls.map(([{ component, url, props }]) => ({ component, url, props }))).toEqual([
                { component: '/notes/1', url: '/notes/1', props: { errors: {} } },
                { component: '/notes', url: '/notes', props: { errors: {}, notes: ['Milk', 'Bread'] } },
            ]);
        });

        it('loads each page again when the function throws, and logs the error once', async () => {
            const error = new Error('No such prop.');
            native.navigation.refreshOnBack(() => {
                throw error;
            });
            await answered(page('/notes/1/edit'), () => router.visit('/notes/1/edit'));
            await answered(page('/notes/1/edit'), () => router.patch('/notes/1', {}));

            for (const url of [/\/notes\/1$/, /\/notes$/]) {
                await goBack();
                expect(requests.at(-1)).toMatchObject({ method: 'get', url: expect.stringMatching(url) });
            }

            expect(requests).toHaveLength(5);
            expect(vi.mocked(console.error).mock.calls).toEqual([[expect.stringContaining('`native.navigation.refreshOnBack` failed'), error]]);
            expect(unhandled).not.toHaveBeenCalled();
        });
    });

    describe('Back after a form, by where the page runs', () => {
        /** Opens a page, sends a form on the next one, and goes back. Gives the requests that Back made. */
        async function backAfterForm(prepare: () => void, afterwards = () => {}) {
            await connect(version, '/notes', prepare);
            afterwards();
            await start(page('/notes', { notes: ['Milk'] }));
            await answered(page('/notes/1'), () => router.visit('/notes/1'));
            await answered(page('/notes/1'), () => router.patch('/notes/1', {}));
            const sent = requests.length;
            await goBack();

            return requests.slice(sent).map(({ method, url }) => `${method} ${new URL(url, 'https://acme.com').pathname}`);
        }

        it.each<[string, object | undefined]>([
            ['a phone app from before 0.14, which only names its platform', { platform: 'android' }],
            ['an app that says nothing about itself', undefined],
            ['the desktop app', { platform: 'linux', lairport: '0.14.0' }],
        ])('loads the page again in %s', async (_, details) => {
            expect(await backAfterForm(() => void Object.assign(globals.window as object, { __LAIRPORT__: details }))).toEqual(['get /notes']);
        });

        it.each([undefined, true, false, () => true])('leaves Inertia as it is in a browser, with refreshOnBack(%s)', async (refresh) => {
            const remember = vi.spyOn((await (version === 3 ? import('@inertiajs/core') : import('inertia-core-2'))).router, 'remember');
            const listen = vi.fn(EventTarget.prototype.addEventListener);
            let heard: unknown[] = [];
            const made = await backAfterForm(
                () => {
                    delete (globals.window as Record<string, unknown>).__TAURI_INTERNALS__;
                    (globals.window as EventTarget).addEventListener = listen;
                },
                () => {
                    heard = listen.mock.calls.map(([event]) => event);

                    if (refresh !== undefined) {
                        native.navigation.refreshOnBack(refresh);
                    }
                },
            );

            expect(made).toEqual([]);
            // What the package itself listened for, before Inertia started.
            expect(heard).not.toContain('popstate');
            expect(remember).not.toHaveBeenCalled();
            expect(JSON.stringify(trail)).not.toContain('last_form');
            expect(shell.__lairportPage).toMatchObject({ url: '/notes', props: { notes: ['Milk'] } });
        });
    });

    // The page's script starts again, so it can't know of the forms before.
    it('loads a page again that Back loaded in full', async () => {
        await connect(version, '/notes');
        const state = { page: page('/notes', { notes: ['Milk'] }), rememberedState: {} };
        Object.assign(globals.window as object, { performance: { getEntriesByType: () => [{ type: 'back_forward' }] } });
        // Inertia read the kind of load as it started, before this test.
        const detail = { page: state.page, ...(version === 3 && { type: 'history' }) };
        vi.resetModules();
        const core = await import('../src/index');
        core.connectRouter(router as unknown as Parameters<typeof core.connectRouter>[0]);
        (globals.document as EventTarget).dispatchEvent(new CustomEvent('inertia:navigate', { detail }));
        await settle();
        expect(requests.at(-1)).toMatchObject({ method: 'get', url: expect.stringMatching(/\/notes$/) });
    });

    describe('under a native screen', () => {
        const scroll = (nextPage: number | null) => ({ notes: { pageName: 'page', previousPage: null, nextPage, currentPage: 1, reset: false } });

        beforeEach(async () => {
            await load(version, '/notes', { notes: ['a'] }, { scrollProps: scroll(2) });
            (globals.document as { documentElement: { dataset: Record<string, string> } }).documentElement.dataset.lairportScreen = '/notes';
        });

        it('a form ends with a page, or with its errors', async () => {
            const running = () => heard('visit_progress').map(({ kind, running }) => [kind, running]);
            expect(shell.__lairportPost('/notes', { title: '' })).toBe(true);
            expect(shell.__lairportPost('/notes', { title: '' })).toBe(false);
            await settle();
            await requests[0].answer(200, page('/notes', { errors: { title: 'Required' } }), inertia);
            expect(shell.__lairportPage.props.errors).toEqual({ title: 'Required' });

            await answered(page('/notes/1', { title: 'Milk' }), () => shell.__lairportPost('/notes', { title: 'Milk' }));
            expect(shell.__lairportPage).toMatchObject({ url: '/notes/1', props: { title: 'Milk' } });
            expect(running()).toEqual([['form', true], ['form', false], ['form', true], ['form', false]]);
            expect(requests[1].headers['Idempotency-Key']).not.toBe(requests[0].headers['Idempotency-Key']);
            expect(failures()).toEqual([]);
        });

        it('a form that fails keeps the screen and its key', async () => {
            const before = shell.__lairportPage;
            const send = async () => {
                expect(shell.__lairportPost('/notes', { title: 'Milk' })).toBe(true);
                await settle();
            };
            await send();
            await requests[0].answer(500);
            await send();
            await requests[1].lose();
            await send();
            expect(failures()).toEqual([{ status: 500 }, { status: 0 }]);
            expect(new Set(requests.map(({ headers }) => headers['Idempotency-Key'])).size).toBe(1);
            expect(shell.__lairportPage).toBe(before);
            expect(dialogs).toBe(0);
            expect(unhandled).not.toHaveBeenCalled();
        });

        it("a form that fails with the app's own error page opens it only in Inertia 2", async () => {
            shell.__lairportPost('/notes', {});
            await settle();
            await requests[0].answer(500, page('/notes', {}, { component: 'Error' }), inertia);
            expect(shell.__lairportPage).toMatchObject({ component: version === 2 ? 'Error' : '/notes' });
            expect(failures()).toEqual(version === 2 ? [] : [{ status: 500 }]);
            expect(heard('visit_progress').at(-1)).toEqual({ kind: 'form', running: false });
        });

        it('a form on an expired page gets a new token', async () => {
            shell.__lairportPost('/notes', {});
            await settle();
            await requests[0].answer(419);
            expect(requests[1]).toMatchObject({ method: 'get', url: 'https://acme.com/notes' });
            await requests[1].answer(200, page('/notes'), inertia);
            expect(failures()).toEqual([{ status: 419, reason: 'expired' }]);
        });

        describe('a form that makes a note', () => {
            const photo = { field: 'photo', name: 'a.png', type: 'image/png', data: btoa('png') };
            const paths = () => trail.map(({ href }) => new URL(href).pathname);
            const saved = page('/notes/1', { title: 'Milk' });

            beforeEach(async () => {
                await answered(page('/notes/create'), () => shell.__lairportVisit('/notes/create'));
                expect(paths()).toEqual(['/notes', '/notes/create']);
                requests = [];
            });

            it.each([
                ['without files', []],
                ['with files', [photo]],
            ])('gives its place to the saved note with `replace`, %s', async (_, files) => {
                await answered(saved, () => shell.__lairportPost('/notes', { title: 'Milk' }, files, { replace: true }));
                expect(shell.__lairportPage).toMatchObject({ url: '/notes/1', props: { title: 'Milk' } });
                expect(paths()).toEqual(['/notes', '/notes/1']);
                await goBack();
                expect(shell.__lairportPage).toMatchObject({ url: '/notes', props: { notes: ['a'] } });
            });

            it.each([
                ['no options', undefined],
                ['`replace` off', { replace: false }],
            ])('stays behind the saved note with %s', async (_, options) => {
                await answered(saved, () => shell.__lairportPost('/notes', { title: 'Milk' }, [], options));
                expect(paths()).toEqual(['/notes', '/notes/create', '/notes/1']);
                await goBack();
                expect(shell.__lairportPage).toMatchObject({ url: '/notes/create' });
            });

            it('stays in the history while it fails, and gives its place once the note is saved', async () => {
                const send = async () => {
                    expect(shell.__lairportPost('/notes', { title: 'Milk' }, [], { replace: true })).toBe(true);
                    await settle();

                    return requests.at(-1)!;
                };
                const waits = () => expect(paths()).toEqual(['/notes', '/notes/create']);

                await (await send()).answer(200, page('/notes/create', { errors: { title: 'Taken' } }), inertia);
                expect(shell.__lairportPage).toMatchObject({ url: '/notes/create', props: { errors: { title: 'Taken' } } });
                waits();
                await (await send()).answer(500);
                waits();
                await (await send()).lose();
                waits();
                await (await send()).answer(419);
                expect(requests.at(-1)).toMatchObject({ method: 'get', url: 'https://acme.com/notes/create' });
                await requests.at(-1)!.answer(200, page('/notes/create'), inertia);
                expect(failures().at(-1)).toEqual({ status: 419, reason: 'expired' });
                waits();

                await (await send()).answer(200, saved, inertia);
                expect(paths()).toEqual(['/notes', '/notes/1']);
                await goBack();
                expect(shell.__lairportPage).toMatchObject({ url: '/notes' });
            });
        });

        it('a visit, a reload and more rows say that they failed', async () => {
            const starts = [() => shell.__lairportVisit('/notes/1'), () => shell.__lairportReload(), () => shell.__lairportMore('notes')];
            for (const [index, start] of starts.entries()) {
                start();
                await settle();
                await requests[index].answer(503);
            }
            expect(failures()).toEqual([{ status: 503 }, { status: 503 }, { status: 503 }]);
            expect(dialogs).toBe(0);
        });

        it("a visit of the page itself keeps Inertia's own error handling", async () => {
            const events: string[] = [];
            for (const name of ['invalid', 'httpException']) {
                (globals.document as EventTarget).addEventListener(`inertia:${name}`, (event) => {
                    events.push(name);
                    expect(event.defaultPrevented).toBe(false);
                    event.preventDefault();
                });
            }
            shell.__lairportReload();
            router.visit('/notes/1');
            await settle();
            await requests.find(({ url }) => url.endsWith('/1'))!.answer(500);
            expect(events).toEqual([version === 3 ? 'httpException' : 'invalid']);
            expect(failures()).toEqual([]);
        });

        it("a failed poll of the page is not taken for the screen's reload of the same URL", async () => {
            const handled: boolean[] = [];
            for (const name of ['invalid', 'httpException']) {
                (globals.document as EventTarget).addEventListener(`inertia:${name}`, (event) => {
                    handled.push(event.defaultPrevented);
                    event.preventDefault();
                });
            }
            shell.__lairportReload();
            router.reload();
            await settle();
            expect(requests[0].url).toBe(requests[1].url);
            await requests[1].answer(500);
            expect(handled).toEqual([false]);
            expect(failures()).toEqual([]);
            await requests[0].answer(503);
            expect(failures()).toEqual([{ status: 503 }]);
        });

        // Inertia 2 asks again, because it compares the callbacks of the two visits.
        it.runIf(version === 3)('a visit opens a page that Inertia prefetched', async () => {
            router.prefetch('/notes/1', {}, { cacheFor: 60_000 });
            await settle();
            await requests[0].answer(200, page('/notes/1'), inertia);
            shell.__lairportVisit('/notes/1');
            await settle();
            expect(requests).toHaveLength(1);
            expect(shell.__lairportPage).toMatchObject({ url: '/notes/1' });
        });

        it('more rows come after the ones it has', async () => {
            await answered(page('/notes?page=2', { notes: ['b'] }, { component: '/notes', mergeProps: ['notes'], scrollProps: scroll(null) }), () =>
                shell.__lairportMore('notes'),
            );
            expect(requests[0].url).toBe('https://acme.com/notes?page=2');
            expect(shell.__lairportPage).toMatchObject({ url: '/notes', props: { notes: ['a', 'b'] } });
        });

        // Inertia 3.11 drops them itself when the whole page is asked for.
        it.each([[{}], [{ only: ['notes'] }]])('more rows of the last search are dropped, with %o', async (options) => {
            shell.__lairportMore('notes');
            await settle();
            const more = (props: string[], url: string, scrollProps: object) =>
                page(url, { notes: props }, { component: '/notes', mergeProps: ['notes'], scrollProps });
            await answered(page('/notes?search=milk', { notes: ['milk'] }, { component: '/notes', scrollProps: scroll(2) }), () =>
                shell.__lairportVisit('/notes?search=milk', { replace: true, preserveState: true, ...options }),
            );
            await requests[0].answer(200, more(['b'], '/notes?page=2', scroll(3)), inertia);
            expect(shell.__lairportPage).toMatchObject({ url: '/notes?search=milk', props: { notes: ['milk'] }, scrollProps: scroll(2) });

            await answered(more(['oat milk'], '/notes?search=milk&page=2', scroll(null)), () => shell.__lairportMore('notes'));
            expect(requests.at(-1)!.url).toBe('https://acme.com/notes?search=milk&page=2');
            expect(shell.__lairportPage).toMatchObject({ url: '/notes?search=milk', props: { notes: ['milk', 'oat milk'] } });
        });
    });

    // One test for each, because the `App` of Inertia keeps its router until the next full load.
    describe('<NativeHeader>', () => {
        const drawn = { native: { is_app: true, chrome: { header: true, tabs: true, actions: true } } };
        /** The buttons of each page, by its component. `/notes/3` has none. */
        const buttons: Record<string, string> = { '/notes/1': 'Save', '/notes/2': 'Print', '/notes/4': 'Archive' };
        const sent = () => heard('header_actions').map(({ url, actions }) => [url, (actions as { label: string }[]).map(({ label }) => label).join()]);

        async function openReact() {
            const adapter = (await (version === 3 ? import('@inertiajs/react') : import('inertia-react-2'))) as typeof import('@inertiajs/react');
            vi.doMock('@inertiajs/react', () => adapter);
            const { NativeHeader } = await import('../src/react');
            const { createElement } = await import('react');
            const { createRoot } = await import('react-dom/client');
            const component = (url: string) => () => (buttons[url] ? createElement(NativeHeader, { actions: [{ label: buttons[url] }] }) : null);
            let app: unknown;
            await adapter.createInertiaApp({
                page: page('/notes/1', drawn),
                progress: false,
                resolve: component,
                setup: ({ App, props }: never) => void (app = createElement(App, props)),
            } as never);
            const root = createRoot(fakeReactRoot());
            root.render(app as never);

            return { router: adapter.router as unknown as Router, close: () => root.unmount() };
        }

        async function openVue() {
            const adapter = (await (version === 3 ? import('@inertiajs/vue3') : import('inertia-vue-2'))) as typeof import('@inertiajs/vue3');
            vi.doMock('@inertiajs/vue3', () => adapter);
            const { NativeHeader } = await import('../src/vue');
            const { render, root } = fakeVueRoot(createRenderer);
            const component = (url: string) => defineComponent({ inheritAttrs: false, render: () => (buttons[url] ? h(NativeHeader, { actions: [{ label: buttons[url] }] }) : null) });
            let app: unknown;
            await adapter.createInertiaApp({
                page: page('/notes/1', drawn),
                progress: false,
                resolve: component,
                setup: ({ App, props }: never) => void (app = h(App, props)),
            } as never);
            render(app as never, root);

            return { router: adapter.router as unknown as Router, close: () => render(null, root) };
        }

        it.each([
            ['React', openReact],
            ['Vue', openVue],
        ])("in %s never sends a page's buttons for the URL of another", async (_, open) => {
            openWindow('/notes/1');
            vi.resetModules();
            await answerWith(version);
            const opened = await open();
            router = opened.router;
            await vi.waitFor(() => expect(sent().at(-1)).toEqual(['https://acme.com/notes/1', 'Save']));
            await settle();

            invoke.mockClear();
            await answered(page('/notes/2', drawn), () => router.visit('/notes/2'));
            await settle(20);
            expect(sent().at(-1)).toEqual(['https://acme.com/notes/2', 'Print']);
            expect(sent()).not.toContainEqual(['https://acme.com/notes/2', 'Save']);

            // A page that stays mounted and changes only its URL.
            await answered(page('/notes/2?tab=history', drawn), () => router.visit('/notes/2?tab=history', { preserveState: true }));
            expect(sent().at(-1)).toEqual(['https://acme.com/notes/2?tab=history', 'Print']);
            router.replace({ url: '/notes/2', preserveState: true });
            await settle(20);
            expect(sent().at(-1)).toEqual(['https://acme.com/notes/2', 'Print']);

            await answered(page('/notes/3', drawn), () => router.visit('/notes/3'));
            await settle(20);
            expect(sent().at(-1)).toEqual(['https://acme.com/notes/3', '']);
            await answered(page('/notes/4', drawn), () => router.visit('/notes/4', { replace: true }));
            await settle(20);
            expect(sent().at(-1)).toEqual(['https://acme.com/notes/4', 'Archive']);
            opened.close();
            await settle();
        });
    });
});
