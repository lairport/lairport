// Runs the shell's page script against the real Inertia router, with a fake server. Needs the
// packages of `packages/mobile`.
//
//   npm ci --prefix packages/mobile && node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, mock, test } from 'node:test';
import { runInThisContext } from 'node:vm';

const page = 'https://acme.test/notes/create';
let left = [];
const url = new URL(page);
const location = {
    get href() { return url.href; },
    set href(to) { left.push(to); },
    get origin() { return url.origin; },
    get pathname() { return url.pathname; },
    get search() { return url.search; },
    get hash() { return url.hash; },
    toString: () => url.href,
};
const stored = new Map();
const storage = {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, value),
    removeItem: (key) => stored.delete(key),
};
const window = Object.assign(new EventTarget(), {
    location,
    navigator: { userAgent: 'Lairport' },
    history: { state: null, pushState(state) { this.state = state; }, replaceState(state) { this.state = state; } },
    sessionStorage: storage,
    scrollTo() {},
    setTimeout: (...args) => setTimeout(...args),
    setInterval: (...args) => setInterval(...args),
    clearInterval: (...args) => clearInterval(...args),
    requestAnimationFrame: (run) => setImmediate(run),
});
const document = Object.assign(new EventTarget(), {
    hidden: false,
    querySelectorAll: () => [],
    getElementById: () => null,
});
// In a browser, the window's capturing listeners hear an event before the document's.
const capturing = new EventTarget();
const listenToWindow = window.addEventListener.bind(window);
window.addEventListener = (type, listener, capture) =>
    capture === true ? capturing.addEventListener(type, listener) : listenToWindow(type, listener);
const dispatchToDocument = document.dispatchEvent.bind(document);
document.dispatchEvent = (event) => {
    capturing.dispatchEvent(new CustomEvent(event.type, { detail: event.detail }));
    return dispatchToDocument(event);
};
for (const [name, value] of Object.entries({ window, document, location, sessionStorage: storage })) {
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
}

const { http, HttpNetworkError, HttpResponseError, router } = await import(
    '../../../../packages/mobile/node_modules/@inertiajs/core/dist/index.js'
);
runInThisContext(
    readFileSync(new URL('../../src/offline.js', import.meta.url), 'utf8').replace('OFFLINE_PAGE', 'lairport://localhost/').replace('TRANSLATIONS', '{}'),
);

let shown = [];
const component = { component: 'Notes', props: { errors: {} }, url: '/notes/create', version: null, flash: {} };
router.init({
    initialPage: { ...component, rememberedState: {}, clearHistory: false, encryptHistory: false },
    resolveComponent: async (name) => name,
    swapComponent: async ({ page }) => { shown.push(page.url); },
});

// Inertia rejects for an error that nobody handled. Each test says how many it leaves.
let rejections = [];
let leaves = 0;

let answer;
const noConnection = () => { throw new HttpNetworkError('Network error', page); };
const status = (code, headers = {}, data = '<h1>Failed</h1>') => () => {
    throw new HttpResponseError('Failed', { status: code, headers, data });
};
const inertia = { 'x-inertia': 'true' };
let sent = 0;
http.setClient({ request: async (request) => { sent += 1; return answer(request); } });

let toasts = [];
let failures = [];
let listeners = [];
const listen = (target, type, listener) => {
    target.addEventListener(type, listener);
    listeners.push(() => target.removeEventListener(type, listener));
};
const settle = async () => {
    for (let turn = 0; turn < 20; turn++) await new Promise((resolve) => setImmediate(resolve));
};
const offline = (path, reason) => `lairport://localhost/?to=${encodeURIComponent(`https://acme.test${path}`)}&reason=${reason}`;

beforeEach(async () => {
    await settle();
    // Node's test runner has its own listener, which fails the test for any rejection.
    process.removeAllListeners('unhandledRejection');
    process.on('unhandledRejection', (error) => rejections.push(error));
    listeners.forEach((remove) => remove());
    listeners = [];
    [left, toasts, failures, shown] = [[], [], [], []];
    [rejections, leaves, sent] = [[], 0, 0];
    router.flushAll();
    window.__TAURI_INTERNALS__ = {
        invoke: async (command, args) => { toasts.push([command, args.message]); },
    };
    delete window.__lairportToast;
    listen(window, 'lairport:form-failed', ({ detail }) => failures.push(detail));
    answer = noConnection;
});

afterEach(async () => {
    await settle();
    assert.equal(rejections.length, leaves, rejections.join('\n'));
});

const lost = "Couldn't reach the server. Your changes are still here, so try again.";
const broken = 'Something went wrong on the server. Your changes are still here, so try again.';
const messages = () => toasts.map(([, message]) => message);

test('a link without a connection opens the offline page', async () => {
    router.visit('/notes?tag=a');
    await settle();
    assert.deepEqual(left, [offline('/notes?tag=a', 'offline')]);
    assert.deepEqual([toasts, failures], [[], []]);
});

test('a refresh without a connection changes nothing', async () => {
    router.reload();
    await settle();
    assert.deepEqual([sent, left, toasts, failures], [1, [], [], []]);
});

test('a poll without a connection changes nothing', async () => {
    mock.timers.enable({ apis: ['setInterval'] });
    const poll = router.poll(1000);
    mock.timers.tick(1000);
    await settle();
    poll.destroy();
    mock.timers.reset();
    assert.deepEqual([sent, left, toasts, failures], [1, [], [], []]);
});

test('a prefetch without a connection changes nothing', async () => {
    leaves = 2;
    router.prefetch('/notes');
    await settle();
    assert.deepEqual([sent, left, toasts, failures], [1, [], [], []]);
});

test('a link that waits for its failed prefetch opens the offline page', async () => {
    let fail;
    answer = () => new Promise((_, reject) => { fail = reject; });
    router.prefetch('/notes');
    await settle();
    router.visit('/notes');
    await settle();
    fail(new HttpNetworkError('Network error', '/notes'));
    await settle();
    assert.deepEqual(left, [offline('/notes', 'offline')]);
});

test("a link that gets a proxy's 502 from a prefetch opens the offline page", async () => {
    answer = status(502);
    router.prefetch('/notes');
    await settle();
    assert.deepEqual(left, []);
    router.visit('/notes');
    await settle();
    assert.deepEqual([sent, left], [1, [offline('/notes', 'busy')]]);

    // A listener of the page can still take it over.
    left = [];
    listen(document, 'inertia:httpException', (event) => event.preventDefault());
    router.prefetch('/tags');
    await settle();
    router.visit('/tags');
    await settle();
    assert.deepEqual([sent, left], [2, []]);
});

test('a form without a connection stays, with one message', async () => {
    router.post('/notes', { title: 'Milk' });
    await settle();
    assert.deepEqual(toasts, [['plugin:lairport|toast', lost]]);
    assert.deepEqual(failures, [{ url: 'https://acme.test/notes', method: 'post', status: 0 }]);
    assert.deepEqual(left, []);
});

test('a poll that runs during a form does not hide the failure of either', async () => {
    const requests = [];
    answer = ({ method }) => new Promise((_, reject) => requests.push({ method, reject }));
    router.post('/notes', { title: 'Milk' });
    router.reload();
    await settle();
    assert.deepEqual(requests.map(({ method }) => method), ['post', 'get']);
    requests[1].reject(new HttpNetworkError('Network error', page));
    await settle();
    assert.deepEqual([left, toasts], [[], []]);
    requests[0].reject(new HttpNetworkError('Network error', page));
    await settle();
    assert.deepEqual([left, messages()], [[], [lost]]);
});

test('a form that gets a 5xx stays, with or without an Inertia page', async () => {
    answer = status(500);
    router.post('/notes');
    await settle();
    answer = status(503, inertia, { ...component, component: 'Error' });
    router.put('/notes/1');
    await settle();
    assert.deepEqual(messages(), [broken, broken]);
    assert.deepEqual(failures.map(({ status }) => status), [500, 503]);
    assert.deepEqual([left, shown], [[], []]);
});

test("a proxy's 502 opens the offline page, and other errors are the app's", async () => {
    answer = status(502);
    router.visit('/notes');
    await settle();
    assert.deepEqual(left, [offline('/notes', 'busy')]);

    left = [];
    answer = status(503, inertia, { ...component, component: 'Error', url: '/notes' });
    router.visit('/notes');
    await settle();
    assert.deepEqual([left, shown], [[], ['/notes']]);

    // Inertia shows a plain 500 itself, in a dialog.
    let dialogs = 0;
    listen(document, 'inertia:httpException', (event) => {
        if (!event.defaultPrevented) dialogs += 1;
        event.preventDefault();
    });
    answer = status(500);
    router.visit('/notes');
    await settle();
    assert.deepEqual([left, dialogs, toasts], [[], 1, []]);
});

test('a refresh that gets a 5xx keeps the page', async (context) => {
    const logged = context.mock.method(console, 'error', () => {});
    for (const failed of [status(502), status(500, inertia, { ...component, component: 'Error' })]) {
        answer = failed;
        router.reload();
        await settle();
    }
    assert.deepEqual([left, shown, toasts], [[], [], []]);
    assert.equal(logged.mock.callCount(), 2);
});

test('the page can take over the message, or the whole failure', async () => {
    listen(window, 'lairport:form-failed', (event) => event.preventDefault());
    router.post('/notes');
    await settle();
    assert.deepEqual([toasts, failures.length], [[], 1]);

    // Listeners of the page run first, and so do the visit's own callbacks.
    listen(document, 'inertia:networkError', (event) => event.preventDefault());
    router.visit('/notes');
    router.post('/notes');
    await settle();
    assert.deepEqual([left, failures.length], [[], 1]);
});

test("a visit's own callback that returns false stops everything", async () => {
    const seen = [];
    router.visit('/notes', { onNetworkError: () => { seen.push('page'); return false; } });
    await settle();
    router.post('/notes', {}, { onNetworkError: () => { seen.push('form'); return false; } });
    await settle();
    answer = status(500);
    router.post('/notes', {}, { onHttpException: () => { seen.push('500'); return false; } });
    await settle();
    assert.deepEqual(seen, ['page', 'form', '500']);
    assert.deepEqual([left, toasts, failures], [[], [], []]);
});

test('a saved form whose next page fails is a page, not a failed form', async () => {
    let own = 0;
    answer = ({ method }) => (method === 'post' ? status(409, { 'x-inertia-redirect': '/notes' })() : noConnection());
    router.post('/notes', {}, { onNetworkError: () => { own += 1; } });
    await settle();
    assert.deepEqual(left, [offline('/notes', 'offline')]);
    assert.deepEqual([failures, toasts, own], [[], [], 1]);
});

test('a sent form whose next page has no code does not ask to send it again', async () => {
    leaves = 1;
    answer = () => { throw new TypeError('Failed to fetch dynamically imported module'); };
    router.post('/notes');
    await settle();
    assert.deepEqual([left, toasts, failures], [[], [], []]);
});

test('a slow form says so once, and is not cancelled', async () => {
    mock.timers.enable({ apis: ['setTimeout'] });
    let finish;
    answer = ({ signal }) => new Promise((resolve) => { finish = () => resolve(signal.aborted); });
    router.post('/notes');
    await settle();
    mock.timers.tick(9999);
    assert.deepEqual(toasts, []);
    mock.timers.tick(60000);
    assert.deepEqual(messages(), ['Still sending. Keep this page open.']);

    // A form that ends in time says nothing.
    answer = noConnection;
    router.post('/tags');
    await settle();
    mock.timers.tick(60000);
    mock.timers.reset();
    assert.deepEqual(messages().slice(1), [lost]);
    finish();
});

test('the desktop shows the message in the page', async () => {
    window.__TAURI_INTERNALS__.invoke = async () => { throw 'toast not allowed'; };
    const inPage = [];
    window.__lairportToast = (text) => inPage.push(text);
    router.post('/notes');
    await settle();
    assert.deepEqual(inPage, [lost]);
});
