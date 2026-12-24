// The keys that go back, forward, and reload in the Linux app.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL('../../src/generate.rs', import.meta.url), 'utf8');
const script = source.split('const NEW_TAB_LINKS: &str = r"')[1].split('})();";')[0] + '})();';

/** Runs the page script on `platform`, and answers what a key press does there. */
function press(platform, keys, { usedBy } = {}) {
    const did = [];
    const later = [];
    const window = new EventTarget();
    const values = {
        EVERYWHERE: 'false', ORIGINS: '[]', MADE_BY: '0.14.0', VERSION: '1.0.0', PLUGINS: '[]', COMMANDS: '[]',
        HOSTS: '[]', PLATFORM: platform, DESKTOP: 'true', DEBUG: 'false', HEADER_TITLES: '',
    };
    const filled = Object.entries(values).reduce((text, [name, value]) => text.replaceAll(name, value), script);
    runInNewContext(filled, {
        window,
        addEventListener: window.addEventListener.bind(window),
        setTimeout: (run) => later.push(run),
        history: { back: () => did.push('back'), forward: () => did.push('forward') },
        location: { origin: 'https://acme.test', reload: () => did.push('reload') },
    });
    if (usedBy) window.addEventListener('keydown', usedBy);
    const event = Object.assign(new Event('keydown', { cancelable: true }), keys);
    window.dispatchEvent(event);
    later.forEach((run) => run());
    return did;
}

test('Linux has the keys of a browser', () => {
    assert.deepEqual(press('linux', { key: 'ArrowLeft', altKey: true }), ['back']);
    assert.deepEqual(press('linux', { key: 'ArrowRight', altKey: true }), ['forward']);
    assert.deepEqual(press('linux', { key: 'F5' }), ['reload']);
    assert.deepEqual(press('linux', { key: 'r', ctrlKey: true }), ['reload']);
    assert.deepEqual(press('linux', { key: 'R', ctrlKey: true }), ['reload']);
});

test('other keys stay with the page', () => {
    for (const keys of [
        { key: 'ArrowLeft' },
        { key: 'r' },
        { key: 'r', ctrlKey: true, shiftKey: true },
        { key: 'ArrowLeft', altKey: true, ctrlKey: true },
        { key: 'F5', shiftKey: true },
    ]) {
        assert.deepEqual(press('linux', keys), [], JSON.stringify(keys));
    }
});

test('a page that uses the key keeps it, however late it listens', () => {
    const usedBy = (event) => event.preventDefault();
    assert.deepEqual(press('linux', { key: 'ArrowLeft', altKey: true }, { usedBy }), []);
});

test('the other systems have these keys already', () => {
    for (const platform of ['macos', 'windows']) {
        assert.deepEqual(press(platform, { key: 'F5' }), [], platform);
    }
});
