// Runs the offline page's own scripts with a fake clock and a fake server.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const html = readFileSync(new URL('../../src/offline.html', import.meta.url), 'utf8').replace(
    'OFFLINE_STRINGS',
    JSON.stringify({
        offline: { title: "You're offline", message: 'Later.' },
        busy: { title: 'Not answering', message: 'Updating.' },
        secure: { title: 'No secure connection', message: 'Check the date.' },
        failed: { title: "This page can't open", message: 'Try again.' },
        try_again: 'Try again',
        lang: 'en',
        dir: 'ltr',
    }),
);
const to = 'https://acme.test/notes?tag=a';
const rules = 'https://acme.test/.well-known/lairport/path-configuration.json';
const refused = () => Promise.reject(new TypeError('Failed to fetch'));
const plain = { cors: refused, head: () => Promise.resolve({ status: 0 }) };
const down = { cors: refused, head: refused };
const up = { cors: () => Promise.resolve({ status: 200 }), head: refused };

function open({ reason, server = down, stored = {}, random = 0, now = 0 } = {}) {
    const element = () => Object.assign(new EventTarget(), { textContent: '' });
    const elements = { title: element(), message: element(), retry: element() };
    const page = { elements, server, stored, left: [], checks: [], requests: [], told: [], now };
    let timers = [];
    const search = `?to=${encodeURIComponent(to)}${reason ? `&reason=${reason}` : ''}`;
    const window = Object.assign(new EventTarget(), {
        __TAURI_INTERNALS__: { invoke: async (command, args) => { page.told.push([command, { ...args }]); } },
    });
    const context = createContext({
        window,
        document: { getElementById: (id) => elements[id], documentElement: {} },
        location: { search, set href(url) { page.left.push(url); } },
        addEventListener: window.addEventListener.bind(window),
        sessionStorage: {
            getItem: (key) => stored[key] ?? null,
            setItem: (key, value) => { stored[key] = value; },
        },
        URL, URLSearchParams, AbortController,
        fetch: (url, options = {}) => {
            page.requests.push([String(url), options.method ?? 'GET', options.mode]);
            if (String(url).startsWith('reachable')) return Promise.resolve({ status: 204 });
            if (String(url).startsWith('answers')) return Promise.resolve({ status: page.server.connects ? 204 : 504 });
            if (options.mode !== 'cors') return page.server.head();
            page.checks.push(page.now);
            return page.server.cors(options);
        },
        setTimeout: (run, wait) => {
            const timer = { run, at: page.now + wait };
            timers.push(timer);
            return timer;
        },
        clearTimeout: (timer) => { timers = timers.filter((other) => other !== timer); },
    });
    runInContext(`Math.random = () => ${random}; Date.now = () => clock();`, Object.assign(context, { clock: () => page.now }));
    for (const [, script] of html.matchAll(/<script>(.*?)<\/script>/gs)) runInContext(script, context);

    page.settle = async () => {
        for (let turn = 0; turn < 10; turn++) await new Promise((resolve) => setImmediate(resolve));
    };
    page.pass = async (seconds) => {
        const end = page.now + seconds * 1000;
        for (;;) {
            const next = timers.filter(({ at }) => at <= end).sort((a, b) => a.at - b.at)[0];
            if (!next) break;
            timers = timers.filter((timer) => timer !== next);
            page.now = next.at;
            next.run();
            await page.settle();
        }
        page.now = end;
    };
    page.tap = async () => { elements.retry.dispatchEvent(new Event('click')); await page.settle(); };
    page.pull = async () => { window.__lairportRetry(); await page.settle(); };
    page.online = async () => { window.dispatchEvent(new Event('online')); await page.settle(); };
    page.document = context.document;
    return page;
}

test('each reason has its own text', () => {
    for (const [reason, title] of [
        [undefined, "You're offline"], ['busy', 'Not answering'], ['secure', 'No secure connection'],
        ['failed', "This page can't open"],
        ['constructor', "You're offline"],
    ]) {
        const page = open({ reason });
        assert.equal(page.elements.title.textContent, title);
        assert.equal(page.document.title, title);
        assert.equal(page.elements.retry.textContent, 'Try again');
    }
});

test('a page that is broken waits for the user', async () => {
    const page = open({ reason: 'failed', server: up });
    await page.pass(600);
    await page.online();
    assert.deepEqual([page.left, page.checks], [[], []]);
    await page.tap();
    assert.deepEqual([page.left, page.checks], [[to], []]);
});

test('the waits grow to 30 seconds, with up to 30 percent added', async () => {
    const page = open();
    await page.pass(120);
    assert.deepEqual(page.checks, [2000, 6000, 14000, 29000, 59000, 89000, 119000]);
    assert.deepEqual(page.left, []);

    const later = open({ random: 1 });
    await later.pass(20);
    assert.deepEqual(later.checks, [2600, 7800, 18200]);
});

test('it returns when the navigation rules answer 200', async () => {
    const page = open();
    await page.pass(3);
    page.server = up;
    await page.pass(4);
    assert.deepEqual(page.left, [to]);
    assert.deepEqual(page.requests.slice(-2), [
        [rules, 'GET', 'cors'],
        [`reachable?to=${encodeURIComponent(to)}`, 'GET', undefined],
    ]);
    await page.pass(300);
    assert.deepEqual(page.left, [to], 'a slow page is not asked for again');
});

test('five plain answers in a row return', async () => {
    const page = open({ server: plain });
    await page.pass(58);
    assert.deepEqual([page.checks.length, page.left], [4, []]);
    await page.pass(2);
    assert.deepEqual(page.left, [to]);

    // One without an answer starts the count again.
    const again = open({ server: plain });
    await again.pass(30);
    again.server = down;
    await again.pass(30);
    again.server = plain;
    await again.pass(4 * 30);
    assert.deepEqual(again.left, []);
    await again.pass(30);
    assert.deepEqual(again.left, [to]);
});

test('a server that hides its answers from the page counts once it takes a connection', async () => {
    const hidden = { ...down, connects: true };
    const page = open({ server: hidden });
    await page.pass(58);
    assert.deepEqual(page.left, []);
    await page.pass(2);
    assert.deepEqual(page.left, [to]);

    // One with a bad certificate takes a connection too, and would fail again.
    const secure = open({ reason: 'secure', server: hidden });
    await secure.pass(300);
    assert.deepEqual(secure.left, []);
});

test('an answer that is not 200 is a plain one', async () => {
    const page = open({ server: { cors: () => Promise.resolve({ status: 404 }), head: refused } });
    await page.pass(58);
    assert.deepEqual(page.left, []);
    await page.pass(2);
    assert.deepEqual(page.left, [to]);
});

test('a busy server returns on 200, or after five of the longest waits', async () => {
    const page = open({ reason: 'busy', server: plain });
    await page.pass(29 + 4 * 30);
    for (let tap = 0; tap < 6; tap++) await page.tap();
    assert.deepEqual(page.left, []);
    await page.pass(30);
    assert.deepEqual(page.left, [to]);

    const updated = open({ reason: 'busy', server: up });
    await updated.pass(2);
    assert.deepEqual(updated.left, [to]);
});

test('Try again and a connection that comes back check at once', async () => {
    const page = open();
    await page.tap();
    assert.deepEqual([page.checks, page.left], [[0], []]);
    await page.pass(60);
    page.checks = [];
    await page.online();
    await page.pass(6);
    assert.deepEqual(page.checks, [60000, 62000, 66000], 'the waits start again');
    page.server = up;
    await page.tap();
    assert.deepEqual(page.left, [to]);
});

test('a pull on a saved screen leaves only once the server answers', async () => {
    const failed = ['plugin:lairport|visit_failed', { status: 0 }];
    const page = open();
    await page.pull();
    assert.deepEqual([page.checks, page.left, page.told], [[0], [], [failed]]);
    await page.pass(2);
    assert.deepEqual([page.checks, page.told], [[0, 2000], [failed]], 'the waits go on, and say nothing');
    page.server = up;
    await page.pull();
    assert.deepEqual([page.left, page.told], [[to], [failed]]);
});

test('a pull during a check waits for its answer', async () => {
    let answer;
    const page = open({ server: { cors: () => new Promise((_, reject) => { answer = reject; }), head: refused } });
    await page.pass(2);
    await page.pull();
    assert.deepEqual([page.checks, page.told], [[2000], []]);
    answer(new TypeError('Failed to fetch'));
    await page.settle();
    assert.deepEqual([page.checks.length, page.told.length], [1, 1]);
});

test('a page that fails right after a return waits the longest', async () => {
    const stored = {};
    const first = open({ reason: 'busy', server: up, stored });
    await first.pass(2);
    assert.deepEqual(first.left, [to]);

    const second = open({ reason: 'busy', server: up, stored, now: 5000 });
    await second.pass(29);
    assert.deepEqual(second.left, []);
    await second.pass(1);
    assert.deepEqual(second.left, [to]);

    const later = open({ reason: 'busy', server: up, stored, now: 60000 });
    await later.pass(2);
    assert.deepEqual(later.left, [to]);
});

test('a check that gets no answer ends after 4 seconds', async () => {
    const hangs = ({ signal } = {}) =>
        new Promise((_, reject) => signal.addEventListener('abort', () => reject(new Error('aborted'))));
    const page = open({ server: { cors: hangs, head: refused } });
    await page.pass(9);
    assert.deepEqual(page.checks, [2000]);
    await page.pass(2);
    assert.deepEqual(page.checks, [2000, 10000]);
});

test('the texts come in the closest language of the phone', () => {
    const script = readFileSync(new URL('../../src/language.js', import.meta.url), 'utf8');
    const pick = (language, tags) => {
        const languages = JSON.stringify(Object.fromEntries(tags.map((tag) => [tag, tag])));
        return runInContext(`${script.trimEnd()}(${languages})`, createContext({ navigator: { language } }));
    };
    assert.equal(pick('pt-BR', ['pt', 'pt-br']), 'pt-br');
    assert.equal(pick('pt-PT', ['pt', 'pt-br']), 'pt');
    assert.equal(pick('zh-Hans-CN', ['zh', 'zh-cn', 'zh-tw']), 'zh-cn');
    assert.equal(pick('zh-Hant-HK', ['zh-hans', 'zh-hant']), 'zh-hant');
    assert.equal(pick('es', ['es']), 'es');
    assert.equal(pick('de-DE', ['es', 'ar']), undefined);
});

test('the page says the language and direction of its texts', () => {
    const page = open();
    assert.deepEqual({ ...page.document.documentElement }, { lang: 'en', dir: 'ltr' });
});
