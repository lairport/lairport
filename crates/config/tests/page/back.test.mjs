// What Android's Back does with a dialog on the page.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const source = readFileSync(new URL('../../src/generate.rs', import.meta.url), 'utf8');
const script = (name) => source.split(`const val ${name} = """`)[1].split('"""')[0];

/** A page with a modal dialog. `back` presses Back, and `arrive` goes to the page with Back. */
function page({ layers = [], modal = true } = {}) {
    const window = new EventTarget();
    const listeners = new Map();
    const later = [];
    const find = (selector) => layers.filter((layer) => selector.includes(`[role="${layer.getAttribute('role')}"]`));
    const dialog = { closed: 0, requestClose: () => (dialog.closed += 1), querySelectorAll: find };
    const context = createContext({
        window,
        document: { querySelectorAll: (selector) => (selector === 'dialog:modal' ? (modal ? [dialog] : []) : find(selector)) },
        KeyboardEvent: class {
            constructor(kind, options) {
                Object.assign(this, { kind }, options);
            }
        },
        setTimeout: (run) => later.push(run),
        addEventListener: (kind, run) => listeners.set(kind, run),
        removeEventListener: (kind) => listeners.delete(kind),
    });
    return {
        dialog,
        window,
        listeners,
        wait: () => later.splice(0).forEach((run) => run()),
        back: () => runInContext(script('CLOSE_DIALOG'), context),
        arrive: () => runInContext(script('UNTOUCHED'), context),
        send: (kind, isTrusted = true) => listeners.get(kind)?.({ isTrusted }),
    };
}

test('Back closes a dialog', () => {
    const { back, dialog } = page();
    assert.equal(back(), true);
    assert.equal(dialog.closed, 1);
});

test('Back leaves the dialog of a page that Back opened', () => {
    const { arrive, back, dialog } = page();
    arrive();
    assert.equal(back(), false);
    assert.equal(dialog.closed, 0);
});

test('a page that Back opened still takes Back itself', () => {
    const { arrive, back, window } = page();
    window.__lairportBack = () => true;
    arrive();
    assert.equal(back(), true);
});

for (const kind of ['pointerdown', 'keydown', 'click']) {
    test(`Back closes a dialog after a ${kind}`, () => {
        const { arrive, back, dialog, listeners, send } = page();
        arrive();
        send(kind);
        assert.equal(back(), true);
        assert.equal(dialog.closed, 1);
        assert.equal(listeners.size, 0);
    });
}

test("a page's own click is no touch", () => {
    const { arrive, back, send } = page();
    arrive();
    send('click', false);
    assert.equal(back(), false);
});

/** A dialog, menu or list that a package draws as a plain element. It closes on Escape, unless it `stays`. */
function layer(attributes, { stays = false } = {}) {
    const element = {
        keys: [],
        shown: true,
        getAttribute: (name) => ({ role: 'menu', ...attributes })[name] ?? null,
        hasAttribute: (name) => name in attributes,
        getClientRects: () => (element.shown ? [{}] : []),
        dispatchEvent: (event) => {
            element.keys.push(event.key);
            if (!stays) element.shown = false;
        },
    };
    return element;
}

for (const attributes of [{ 'data-state': 'open' }, { 'data-open': '' }, { 'aria-modal': 'true' }]) {
    test(`Back closes a package's dialog with ${Object.keys(attributes)[0]}`, () => {
        const open = layer(attributes);
        const { back, wait } = page({ layers: [open], modal: false });
        assert.equal(back(), true);
        assert.deepEqual(open.keys, ['Escape']);
        wait();
        assert.equal(back(), false);
        assert.equal(open.keys.length, 1);
    });
}

for (const role of ['dialog', 'alertdialog', 'menu', 'listbox']) {
    test(`Back closes a package's ${role}`, () => {
        const open = layer({ role, 'data-state': 'open' });
        assert.equal(page({ layers: [open], modal: false }).back(), true);
        assert.deepEqual(open.keys, ['Escape']);
    });
}

test('a list that is always on the page leaves Back alone', () => {
    assert.equal(page({ layers: [layer({ role: 'listbox' })], modal: false }).back(), false);
});

test('Back closes the top one first', () => {
    const [under, top] = [layer({ 'data-state': 'open' }), layer({ 'data-state': 'open' })];
    const { back } = page({ layers: [under, top], modal: false });
    back();
    assert.deepEqual([under.keys.length, top.keys.length], [0, 1]);
    back();
    assert.deepEqual([under.keys.length, top.keys.length], [1, 1]);
});

test('a menu inside a dialog closes before the dialog', () => {
    const { back, dialog } = page({ layers: [layer({ 'data-state': 'open' })] });
    back();
    assert.equal(dialog.closed, 0);
    back();
    assert.equal(dialog.closed, 1);
});

test('one that ignores Escape takes a single Back', () => {
    const [under, top] = [layer({ 'data-state': 'open' }), layer({ 'data-state': 'open' }, { stays: true })];
    const { back, wait } = page({ layers: [under, top], modal: false });
    assert.equal(back(), true);
    wait();
    assert.equal(back(), false);
    wait();
    assert.equal(back(), false);
    assert.equal(under.keys.length, 0);
});

test('an element that is closed, hidden or always there leaves Back alone', () => {
    const hidden = Object.assign(layer({ 'aria-modal': 'true' }), { shown: false });
    const layers = [layer({ 'data-state': 'closed', 'aria-modal': 'true' }), hidden, layer({})];
    assert.equal(page({ layers, modal: false }).back(), false);
});

test("Back leaves a package's dialog of a page that Back opened", () => {
    const open = layer({ 'data-state': 'open' });
    const { arrive, back, send } = page({ layers: [open], modal: false });
    arrive();
    assert.equal(back(), false);
    send('pointerdown');
    assert.equal(back(), true);
    assert.deepEqual(open.keys, ['Escape']);
});
