import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { fakePage, globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const user = (id: unknown) => ({ auth: { user: { id } } });
const guest = { auth: { user: null } };

type Router = (typeof import('@inertiajs/core'))['router'];

interface Shell {
    __lairportVisit(url: string, options?: Record<string, unknown>): void;
    __lairportToast(text: string): void;
}

let router: Router;
let native: typeof import('../src/index').native;
let headerButtons: typeof import('../src/index').headerButtons;
let shell: Shell;
let invoke: ReturnType<typeof inApp>;
/** What the app kept in the session, which a full load leaves alone. */
let session: Map<string, string>;
/** The page the server answers the next request with. */
let next: Record<string, unknown>;

const page = (url: string, props: Record<string, unknown> = {}) => ({ component: url, url, version: null, flash: {}, props: { errors: {}, ...props } });

/** What the app heard through `command`, in order. */
const heard = (command: string) => invoke.mock.calls.filter(([name]) => name === `plugin:lairport|${command}`).map(([, args]) => args!);
const userChanges = () => heard('page').filter(({ userChanged }) => userChanged).length;

/** Loads the page at `url` in full, with Inertia's own router. */
async function load(url: string, props: Record<string, unknown> = {}, reply?: Parameters<typeof inApp>[1]) {
    invoke = inApp(android, reply);
    const view = Object.assign(new EventTarget(), globals.window, {
        addEventListener: EventTarget.prototype.addEventListener,
        location: new URL(url, 'https://acme.com'),
        navigator: globals.navigator,
        scrollTo: () => {},
        requestAnimationFrame: () => 0,
        // Inertia drops a prefetched page after 30 seconds, long after the test.
        setTimeout: () => 0,
        clearTimeout: () => {},
        sessionStorage: { getItem: (key: string) => session.get(key) ?? null, setItem: (key: string, value: string) => session.set(key, value) },
    });
    const enter = (state: unknown, _?: string, to = '') => {
        history.state = structuredClone(state);
        view.location.href = new URL(to, view.location.href).href;
    };
    const history = { state: null as unknown, replaceState: enter, pushState: enter };
    globals.window = Object.assign(view, { history });
    globals.location = view.location;
    globals.document = Object.assign(new EventTarget(), {
        readyState: 'complete',
        cookie: '',
        querySelectorAll: () => [],
        documentElement: { style: {}, dataset: {} },
        getElementById: () => null,
    });

    vi.resetModules();
    const inertia = await import('@inertiajs/core');
    router = inertia.router;
    inertia.http.setClient({ request: async () => ({ status: 200, data: JSON.stringify(next), headers: { 'x-inertia': 'true' } }) });
    const core = await import('../src/index');
    native = core.native;
    headerButtons = core.headerButtons;
    core.connectRouter(router as unknown as Parameters<typeof core.connectRouter>[0]);
    router.init({
        initialPage: page(url, props) as never,
        resolveComponent: async () => ({}) as never,
        swapComponent: async () => {},
    } as Parameters<Router['init']>[0]);
    await settle();
    shell = globals.window as Shell;
}

/** Runs `visit`, which the server answers with the page at `url`. */
async function answered(url: string, props: Record<string, unknown>, visit: () => void) {
    next = page(url, props);
    visit();
    await settle();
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

beforeEach(() => {
    session = new Map();
    next = page('/notes/1');
});

afterEach(async () => {
    await settle();
    for (const name of ['window', 'document', 'location', 'navigator', 'HTMLDialogElement', 'requestAnimationFrame']) {
        delete globals[name];
    }
    vi.restoreAllMocks();
});

describe('the owner of offline requests', () => {
    it('is told with each page once the app names one', async () => {
        await load('/notes', user(1));
        expect(heard('page')).toEqual([{ signedOut: false, userChanged: false }]);

        native.offline.as('team-3');
        native.offline.as('team-3');
        expect(heard('page').slice(1)).toEqual([{ signedOut: false, userChanged: false, owner: 'team-3' }]);

        await answered('/notes/1', user(1), () => router.visit('/notes/1'));
        expect(heard('page').at(-1)).toEqual({ signedOut: false, userChanged: false, owner: 'team-3' });

        // The page is still team-3's, so only the next one has the new owner.
        const told = heard('page').length;
        native.offline.as(null);
        expect(heard('page')).toHaveLength(told);
        await answered('/login', {}, () => router.visit('/login'));
        expect(heard('page').at(-1)).toMatchObject({ owner: null });
    });

    // The app keeps each page it hears of, so another report would bring the deleted page back.
    it('is not told with a page that the app was just asked to forget', async () => {
        await load('/notes');
        await native.forgetPages();
        native.offline.as(null);
        expect(heard('page')).toHaveLength(1);

        await answered('/login', {}, () => router.visit('/login'));
        expect(heard('page').at(-1)).toMatchObject({ owner: null });
    });

    it('waits for the first page', async () => {
        invoke = inApp(android);
        vi.resetModules();
        ({ native } = await import('../src/index'));
        native.offline.as(7);
        await settle();
        expect(heard('page')).toEqual([]);
    });
});

describe('visiting', () => {
    beforeEach(() => load('/notes'));

    it.each<[string, () => void]>([
        ['a prefetch', () => router.prefetch('/notes/1')],
        ['a form', () => router.post('/notes', {})],
        ['a reload', () => router.reload()],
        ['an async visit', () => router.visit('/notes/1', { async: true })],
        ['some of the props', () => router.visit('/notes', { only: ['drafts'] })],
        ['all props but some', () => router.visit('/notes', { except: ['drafts'] })],
    ])('is not sent for %s', async (_, visit) => {
        visit();
        await settle();
        expect(heard('visiting')).toEqual([]);
    });

    it.each<[string, boolean, () => void]>([
        ['a new page', true, () => router.visit('/notes/1')],
        ['a visit from a native screen', true, () => shell.__lairportVisit('/notes/1', {})],
        ['a tab tap', false, () => shell.__lairportVisit('/notes/1')],
        ['a page that replaces this one', false, () => router.visit('/notes/1', { replace: true })],
        ['a page with its own transition', false, () => router.visit('/notes/1', { viewTransition: true })],
        ['the same path', false, () => router.visit('/notes?search=milk')],
    ])('says whether %s moves: %s', async (_, animate, visit) => {
        visit();
        expect(heard('visiting')).toEqual([{ url: expect.stringMatching(/^https:\/\/acme\.com\/notes/), animate }]);
        await settle();
    });

    it('moves a page again after a tab tap', async () => {
        shell.__lairportVisit('/notes/1');
        await settle();
        router.visit('/notes/2');
        expect(heard('visiting').map(({ animate }) => animate)).toEqual([false, true]);
        await settle();
    });
});

describe('the header items of a page that stays mounted', () => {
    const urls = () => heard('header_actions').map(({ url }) => url);

    beforeEach(async () => {
        await load('/notes/1');
        headerButtons().show({ actions: [{ label: 'Save' }] });
        expect(urls()).toEqual(['https://acme.com/notes/1']);
    });

    it.each<[string, () => void]>([
        ['a visit', () => router.visit('/notes/2', { preserveState: true })],
        ['a visit that replaces the page', () => router.visit('/notes/2', { replace: true, preserveState: true })],
        ['a replace without the server', () => router.replace({ url: '/notes/2', preserveState: true })],
    ])('are sent once for the new URL of %s', async (_, visit) => {
        await answered('/notes/2', {}, visit);
        expect(urls()).toEqual(['https://acme.com/notes/1', 'https://acme.com/notes/2']);
    });

    it('are sent for the new URL of a form that comes back with errors', async () => {
        await answered('/notes/2', { errors: { title: 'Missing' } }, () => router.post('/notes', {}, { replace: true }));
        expect(urls()).toEqual(['https://acme.com/notes/1', 'https://acme.com/notes/2']);
    });

    it('are not sent again for a reload', async () => {
        await answered('/notes/1', {}, () => router.reload());
        expect(urls()).toHaveLength(1);
    });
});

describe('userChanged', () => {
    it('is sent once when another user takes over', async () => {
        await load('/login', user(1));
        expect(userChanges()).toBe(0);
        await answered('/dashboard', user(2), () => router.post('/login', {}));
        expect(userChanges()).toBe(1);
        await answered('/notes', user(2), () => router.visit('/notes'));
        expect(userChanges()).toBe(1);
    });

    it('is sent once when the user logs out, and not again for the next one', async () => {
        await load('/dashboard', user(1));
        await answered('/', guest, () => router.post('/logout', {}));
        expect(userChanges()).toBe(1);
        expect(heard('page').at(-1)).toEqual({ signedOut: true, userChanged: true });
        await answered('/login', guest, () => router.visit('/login'));
        await answered('/dashboard', user(2), () => router.post('/login', {}));
        expect(userChanges()).toBe(1);
    });

    it('is sent once for a full load', async () => {
        await load('/dashboard', user(1));
        await load('/dashboard', user(2));
        expect(heard('page')).toEqual([{ signedOut: false, userChanged: true }]);
        await load('/notes', user(2));
        expect(userChanges()).toBe(0);
        // An error page shares no user, so the page after it is compared with the last one that did.
        await load('/broken');
        expect(userChanges()).toBe(0);
        await answered('/login', guest, () => router.visit('/login'));
        expect(userChanges()).toBe(1);
    });

    it('is sent for a login that comes back with errors for another user', async () => {
        await load('/login', user(1));
        await answered('/login', { ...guest, errors: { email: 'Wrong' } }, () => router.post('/login', {}));
        expect(heard('page').at(-1)).toEqual({ signedOut: true, userChanged: true });
        expect(userChanges()).toBe(1);
    });

    describe('after going back to a page of the last user', () => {
        const saved = () => JSON.parse(session.get('lairport.user')!).user.id;

        beforeEach(async () => {
            await load('/a', { ...user(1), drafts: [] });
            const back = entry();
            await answered('/b', user(2), () => router.visit('/b'));
            await back();
            expect(userChanges()).toBe(1);
            expect(saved()).toBe('2');
        });

        it.each<[string, () => void]>([
            ['a reload of some props', () => router.reload({ only: ['drafts'] })],
            ['a reload of all props but the user', () => router.reload({ except: ['auth'] })],
            ['a form that asks for some props', () => router.post('/a', {}, { only: ['drafts'] })],
            ['a reload of another part of the user', () => router.reload({ only: ['auth.user.name'] })],
            ['some props at another URL', () => router.visit('/a?page=2', { only: ['drafts'] })],
        ])('is not sent for %s', async (_, visit) => {
            await answered('/a', { drafts: ['milk'] }, visit);
            expect(heard('page').at(-1)).toEqual({ signedOut: false, userChanged: false });
            expect(userChanges()).toBe(1);
            expect(saved()).toBe('2');
            await answered('/b', user(2), () => router.visit('/b'));
            expect(userChanges()).toBe(1);
        });

        it.each<[string, ReturnType<typeof user>, () => void]>([
            ['a full reload', user(1), () => router.reload()],
            ['a reload that asks for the user', user(1), () => router.reload({ only: ['auth'] })],
            ['a partial reload that the server answers with another user', user(3), () => router.reload({ only: ['drafts'] })],
        ])('is sent for %s', async (_, props, visit) => {
            await answered('/a', props, visit);
            expect(userChanges()).toBe(2);
            expect(saved()).toBe(String(props.auth.user.id));
        });
    });

    it('is sent when a partial reload ends on the login page', async () => {
        await load('/a', user(1));
        await answered('/login', guest, () => router.reload({ only: ['drafts'] }));
        expect(heard('page').at(-1)).toEqual({ signedOut: true, userChanged: true });
        expect(userChanges()).toBe(1);
    });

    it.each([
        ['two guest pages', guest, guest],
        ['a login', guest, user(1)],
        ['the same user, as a number and as text', user(1), user('1')],
        ['pages that share no user', {}, {}],
        ['users without an ID', { auth: { user: { name: 'Ada' } } }, { auth: { user: { name: 'Bob' } } }],
    ])('is not sent for %s', async (_, first, second) => {
        await load('/a', first);
        await answered('/b', second, () => router.visit('/b'));
        expect(heard('page').length).toBeGreaterThan(1);
        expect(userChanges()).toBe(0);
    });
});

describe.each([
    ['navigation.reset', 'reset_navigation', () => native.navigation.reset()],
    ['forgetPages', 'forget_pages', () => native.forgetPages()],
])('native.%s', (_, command, run) => {
    it('asks the app', async () => {
        await load('/');
        await run();
        expect(heard(command)).toHaveLength(1);
    });

    it('does nothing in an app without it', async () => {
        await load('/', {}, notInApp);
        await expect(run()).resolves.toBeUndefined();
    });

    it('does nothing in a browser and on the desktop', async () => {
        await load('/');
        (globals.window as Record<string, unknown>).__LAIRPORT__ = { platform: 'linux' };
        await run();
        expect(heard(command)).toEqual([]);
        delete globals.window;
        await expect(run()).resolves.toBeUndefined();
    });
});

it('shows a message of the app in the page', async () => {
    await load('/');
    const body = fakePage();
    vi.useFakeTimers();
    shell.__lairportToast("Couldn't reach the server.");
    expect(body.map(({ textContent }) => textContent)).toEqual(["Couldn't reach the server."]);
    vi.advanceTimersByTime(3000);
    expect(body).toHaveLength(1);
    vi.advanceTimersByTime(1000);
    expect(body).toEqual([]);
    vi.useRealTimers();
});

describe('the entry for React and Vue', () => {
    it('carries tab taps and says where each visit goes', async () => {
        for (const [entry, inertia] of [
            ['../src/react', '@inertiajs/react'],
            ['../src/vue', '@inertiajs/vue3'],
        ] as const) {
            const invoke = inApp('Mozilla/5.0 (Linux; Android 15; moto g)');
            vi.resetModules();
            const visit = vi.fn();
            const listeners: Record<string, (event: unknown) => void> = {};
            const on = (name: string, callback: (event: unknown) => void) => {
                const earlier = listeners[name];
                listeners[name] = (event) => {
                    earlier?.(event);
                    callback(event);
                };
            };
            vi.doMock(inertia, () => ({ router: { visit, on, remember: vi.fn(), restore: vi.fn() }, usePage: vi.fn() }));
            await import(entry);
            Object.assign(globals.window as object, { location: new URL('http://localhost/receipts') });
            const shell = globals.window as {
                __lairportVisit: (url: string) => void;
                __lairportPost: (url: string, data: Record<string, unknown>) => void;
                __lairportPage?: unknown;
            };

            shell.__lairportVisit('http://localhost/receipts?page=2');
            expect(visit).toHaveBeenCalledWith('http://localhost/receipts?page=2', expect.any(Object));

            listeners.before({ detail: { visit: { url: new URL('http://localhost/receipts/new'), method: 'get' } } });
            expect(invoke).toHaveBeenCalledWith('plugin:lairport|visiting', { url: 'http://localhost/receipts/new', animate: true });

            // A native screen's form goes through the router, with the method its `_method` names,
            // such as a profile's PATCH, and the page that comes back, even to the same URL with errors,
            // is kept for the screen.
            shell.__lairportPost('/login', { email: 'a@b.c' });
            expect(visit).toHaveBeenCalledWith('/login', expect.objectContaining({ method: 'post', data: { email: 'a@b.c' } }));
            shell.__lairportPost('/settings/profile', { _method: 'PATCH', name: 'Ada' });
            expect(visit).toHaveBeenCalledWith('/settings/profile', expect.objectContaining({ method: 'patch', data: { name: 'Ada' } }));
            const page = { component: 'auth/Login', url: '/login', props: { status: 'Welcome', errors: {} } };
            listeners.navigate({ detail: { page } });
            expect(shell.__lairportPage).toBe(page);
            expect(invoke).toHaveBeenCalledWith('plugin:lairport|page', { signedOut: false, userChanged: false });
            // A guest's page, as after logging out, has the app forget the pages it kept.
            listeners.navigate({ detail: { page: { ...page, props: { auth: { user: null } } } } });
            expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|page', { signedOut: true, userChanged: false });
            listeners.navigate({ detail: { page: { ...page, props: { auth: { user: { name: 'Ada' } } } } } });
            expect(invoke).toHaveBeenLastCalledWith('plugin:lairport|page', { signedOut: false, userChanged: false });
            listeners.navigate({ detail: { page } });
            // Inertia 3 sends the page that came back with errors; Inertia 2 sends only the errors,
            // which replace the last page's.
            const failed = { ...page, props: { status: 'Welcome', errors: { email: 'Wrong' } } };
            listeners.error({ detail: { errors: failed.props.errors, page: failed } });
            expect(shell.__lairportPage).toBe(failed);
            listeners.error({ detail: { errors: { password: 'Too short' } } });
            expect(shell.__lairportPage).toEqual({ ...page, props: { status: 'Welcome', errors: { password: 'Too short' } } });
            vi.doUnmock(inertia);
        }
    });
});
