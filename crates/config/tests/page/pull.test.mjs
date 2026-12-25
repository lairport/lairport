// Which pulls the page keeps from Android's pull to refresh.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const source = readFileSync(new URL('../../src/generate.rs', import.meta.url), 'utf8');
const script = source.split('const val KEEPS_PULL = """')[1].split('"""')[0];

/** An element with the styles a browser gives it. */
const element = ({ height = 100, content = height, top = 0, ...style } = {}) => ({
    style: { touchAction: 'auto', overflowY: 'visible', display: 'block', flexDirection: 'row', ...style },
    scrollTop: top,
    scrollHeight: content,
    clientHeight: height,
    getRootNode: () => ({}),
});

/** Whether the page keeps a pull on the first of these elements, each inside the next. */
function keeps(elements, { visualViewport, at = [] } = {}) {
    const root = element({ content: 1000 });
    const chain = [...elements, root];
    chain.forEach((el, i) => (el.parentElement ??= chain[i + 1] ?? null));
    const context = createContext({
        window: { visualViewport },
        document: {
            scrollingElement: root,
            elementFromPoint: (...point) => {
                at.push(point);
                return chain[0];
            },
        },
        getComputedStyle: (el) => el.style,
    });
    return runInContext(`${script}(100, 200)`, context);
}

const list = (options) => element({ overflowY: 'auto', content: 1000, ...options });

test('a pull on a plain page reloads it', () => assert.equal(keeps([element()]), false));
test('a list that is scrolled down keeps the pull', () => assert.equal(keeps([element(), list({ top: 300 })]), true));
test('a list at its top leaves the pull', () => assert.equal(keeps([element(), list()]), false));
test('a list at its top inside one that is scrolled down keeps the pull', () =>
    assert.equal(keeps([list(), list({ top: 300 })]), true));

const chat = (options) => list({ display: 'flex', flexDirection: 'column-reverse', ...options });
test('a chat at its newest message keeps the pull', () => assert.equal(keeps([element(), chat()]), true));
test('a chat at its oldest message leaves the pull', () => assert.equal(keeps([element(), chat({ top: -900 })]), false));
test('a chat with few messages leaves the pull', () => assert.equal(keeps([element(), chat({ content: 100 })]), false));

test('a row that scrolls sideways leaves the pull', () =>
    // A browser computes overflow-y as auto beside overflow-x: auto.
    assert.equal(keeps([element(), list({ content: 100 })]), false));

for (const touchAction of ['none', 'pan-x', 'pinch-zoom', 'pan-down']) {
    test(`touch-action: ${touchAction} keeps the pull`, () => assert.equal(keeps([element({ touchAction })]), true));
}
for (const touchAction of ['auto', 'manipulation', 'pan-y', 'pan-x pan-y', 'pan-up']) {
    test(`touch-action: ${touchAction} leaves the pull`, () => assert.equal(keeps([element({ touchAction })]), false));
}
test('touch-action counts up to the nearest list', () => {
    assert.equal(keeps([element(), list({ touchAction: 'none' })]), true);
    assert.equal(keeps([element(), list(), element({ touchAction: 'none' })]), false);
});

test('a list in a shadow root keeps the pull', () => {
    const inner = Object.assign(element(), { parentElement: list({ top: 300 }) });
    const host = Object.assign(element(), { shadowRoot: { elementFromPoint: () => inner } });
    inner.parentElement.getRootNode = () => ({ host });
    assert.equal(keeps([host]), true);
});

test('a page that is zoomed in finds the right point', () => {
    const at = [];
    keeps([element()], { visualViewport: { scale: 2, offsetLeft: 10, offsetTop: 20 }, at });
    assert.deepEqual(at, [[60, 120]]);
});
