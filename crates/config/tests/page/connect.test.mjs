// Runs the connect page's own script with a fake page.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const html = readFileSync(new URL('../../src/connect.html', import.meta.url), 'utf8');
const script = html.split('<script>')[1].split('</script>')[0];

/** Loads the page in an app with these plugins, at the address `search`, with the app's `settings`. */
function load(plugins, { search = '', settings } = {}) {
    const element = () => ({
        hidden: true, dataset: {}, style: {}, classList: { toggle() {} },
        append() {}, after() {}, replaceChildren() {}, showModal() {}, close() {}, scrollIntoView() {},
        querySelectorAll: () => [],
    });
    const go = { value: 'go' };
    const elements = { '#confirm': { ...element(), querySelectorAll: () => [go] } };
    const location = { search, pathname: '/' };
    const typed = [...html.matchAll(/data-typed="([^"]*)">([^<]*)</g)].map(([, text, textContent]) => ({
        dataset: { typed: text }, textContent,
    }));
    const window = { __TAURI_INTERNALS__: { invoke: async () => {} }, __LAIRPORT__: { plugins }, __LAIRPORT_CONNECT__: settings, scrollTo() {} };
    runInNewContext(script, {
        window,
        URL,
        URLSearchParams,
        document: {
            body: element(),
            querySelector: (selector) => (elements[selector] ??= element()),
            querySelectorAll: (selector) => (selector === '[data-typed]' ? typed : []),
        },
        location,
        history: { replaceState() {} },
        localStorage: { getItem: () => null, setItem() {} },
        matchMedia: () => ({ addEventListener() {} }),
        getComputedStyle: () => ({ getPropertyValue: () => '' }),
    });
    return { elements, typed, go, location };
}

/** What the page shows in an app with these plugins. */
function open(plugins) {
    const { elements, typed } = load(plugins);
    // The button is hidden in the page itself, until the script shows it.
    return { scan: elements['#scan']?.hidden === false, steps: typed.map((step) => step.textContent) };
}

test('an app with the scanner offers to scan the code', () => {
    assert.deepEqual(open(['store', 'barcode-scanner']), { scan: true, steps: ['Scan the QR code', 'scan the code'] });
});

test('the desktop app has no scanner, so it asks for the address', () => {
    assert.deepEqual(open(['store']), { scan: false, steps: ['Type the address', 'type the address'] });
});

test('a link to a page asks, then opens it on the first server', async () => {
    const settings = { servers: ['https://demo.test'], startPath: '/features', preview: true };
    const link = (page) => `?page=${encodeURIComponent(page)}`;
    const { elements, go, location } = load([], { search: link('http://tauri.localhost/deep?from=cold#a'), settings });
    assert.equal(elements['#host'].textContent, 'demo.test');
    assert.equal(location.href, undefined);
    go.onclick();
    await new Promise(setImmediate);
    assert.equal(location.href, 'https://demo.test/deep?from=cold#a');

    // The path of a link can't name another server.
    const other = load([], { search: link('http://tauri.localhost//evil.test/'), settings });
    assert.equal(other.elements['#host'].textContent, 'demo.test');
});
