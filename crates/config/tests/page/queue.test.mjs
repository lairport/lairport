// Runs the script that keeps a saved screen's form on the phone, with a fake outbox.
//
//   node --test crates/config/tests/page/
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const script = readFileSync(new URL('../../src/queue.js', import.meta.url), 'utf8');
const to = 'https://acme.test/notes?tag=a';
const uuid = '[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}';

async function send(url, data, user, outbox = () => Promise.resolve()) {
    const calls = [];
    const invoke = (command, args) => {
        calls.push([command, structuredClone(args)]);
        return command === 'plugin:lairport-offline|queue' ? outbox() : Promise.resolve();
    };
    const window = { __TAURI_INTERNALS__: { invoke } };
    const location = { search: `?to=${encodeURIComponent(to)}&reason=offline` };
    const quiet = { error() {} };
    runInContext(script, createContext({ window, location, crypto, console: quiet, URL, URLSearchParams, TextEncoder }));
    const taken = window.__lairportQueue(url, data, user);
    await new Promise((resolve) => setImmediate(resolve));
    return { taken, calls, entry: calls[0]?.[1].entry };
}

test('a form waits in the outbox under its user', async () => {
    const { taken, calls, entry } = await send('/notes', { title: 'Lunch', tags: ['food'] }, 7);
    assert.equal(taken, true);
    assert.match(entry.id, new RegExp(`^${uuid}_37$`));
    assert.deepEqual({ ...entry, id: null }, {
        id: null, method: 'POST', url: 'https://acme.test/notes', data: { title: 'Lunch', tags: ['food'] },
    });
    assert.deepEqual(calls.map(([command]) => command), ['plugin:lairport-offline|queue', 'plugin:lairport|form_queued']);
    assert.deepEqual(calls[1][1], { saved: true });
    assert.notEqual((await send('/notes', {}, 7)).entry.id, entry.id);
});

test('_method picks the method and is not sent', async () => {
    const { entry } = await send('/notes/1', { _method: 'patch', title: 'Taxi' }, 7);
    assert.deepEqual([entry.method, entry.data], ['PATCH', { title: 'Taxi' }]);
});

test('an owner has at most 100 bytes', async () => {
    const longest = 'é'.repeat(50);
    const { entry } = await send('/notes', {}, longest);
    assert.equal(entry.id.length, 237);
    assert.equal(Buffer.from(entry.id.split('_')[1], 'hex').toString(), longest);

    const { taken, calls } = await send('/notes', {}, `${longest}a`);
    assert.deepEqual([taken, calls], [false, []]);
});

test('a form without a user has no owner', async () => {
    for (const user of [null, undefined, '', { id: 7 }]) {
        assert.match((await send('/notes', {}, user)).entry.id, new RegExp(`^${uuid}$`));
    }
});

test('a form for another server is refused', async () => {
    for (const url of ['https://evil.test/notes', '/\\evil.test/notes']) {
        const { taken, calls } = await send(url, {}, 7);
        assert.deepEqual([taken, calls], [false, []]);
    }
});

test('the app hears when the outbox fails', async () => {
    const { taken, calls } = await send('/notes', {}, 7, () => Promise.reject('The outbox is unavailable.'));
    assert.equal(taken, true);
    assert.deepEqual(calls[1], ['plugin:lairport|form_queued', { saved: false }]);
});
