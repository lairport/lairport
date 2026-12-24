// Runs the connect page's own script with a fake page.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const html = readFileSync(new URL('../../src/connect.html', import.meta.url), 'utf8');
const script = html.split('<script>')[1].split('</script>')[0];

/** Opens the page in an app with these plugins, and answers what it shows. */
function open(plugins) {
    const element = () => ({
        hidden: true, dataset: {}, style: {}, classList: { toggle() {} },
        append() {}, after() {}, replaceChildren() {}, showModal() {}, scrollIntoView() {},
    });
    const elements = {};
    const typed = [...html.matchAll(/data-typed="([^"]*)">([^<]*)</g)].map(([, text, textContent]) => ({
        dataset: { typed: text }, textContent,
    }));
    const window = { __TAURI_INTERNALS__: { invoke: async () => {} }, __LAIRPORT__: { plugins }, scrollTo() {} };
    runInNewContext(script, {
        window,
        URL,
        URLSearchParams,
        document: {
            body: element(),
            querySelector: (selector) => (elements[selector] ??= element()),
            querySelectorAll: (selector) => (selector === '[data-typed]' ? typed : []),
        },
        location: { search: '', pathname: '/' },
        localStorage: { getItem: () => null, setItem() {} },
        matchMedia: () => ({ addEventListener() {} }),
        getComputedStyle: () => ({ getPropertyValue: () => '' }),
    });
    // The button is hidden in the page itself, until the script shows it.
    return { scan: elements['#scan']?.hidden === false,steps: typed.map((step) => step.textContent) };
}

test('an app with the scanner offers to scan the code', () => {
    assert.deepEqual(open(['store', 'barcode-scanner']), { scan: true, steps: ['Scan the QR code', 'scan the code'] });
});

test('the desktop app has no scanner, so it asks for the address', () => {
    assert.deepEqual(open(['store']), { scan: false, steps: ['Type the address', 'type the address'] });
});
