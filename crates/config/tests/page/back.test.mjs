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
function page() {
    const window = new EventTarget();
    const listeners = new Map();
    const dialog = { closed: 0, requestClose: () => (dialog.closed += 1) };
    const context = createContext({
        window,
        document: { querySelectorAll: (selector) => (selector === 'dialog:modal' ? [dialog] : []) },
        addEventListener: (kind, run) => listeners.set(kind, run),
        removeEventListener: (kind) => listeners.delete(kind),
    });
    return {
        dialog,
        window,
        listeners,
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
