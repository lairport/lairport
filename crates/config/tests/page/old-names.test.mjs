// Runs the script for pages with `@lairport/core` 0.13 the way Tauri's own script follows it.
//
//   node --test crates/config/tests/page/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createContext, runInContext } from 'node:vm';

const script = readFileSync(new URL('../../src/old_names.js', import.meta.url), 'utf8').replace(
    'OLD_NAMES',
    JSON.stringify(['camera', 'sqlite']),
);

function app(answer = async () => 'ok') {
    const sent = [];
    const context = createContext({ window: {}, invoke: (...call) => { sent.push(call); return answer(); } });
    runInContext("Object.defineProperty(window, '__TAURI_INTERNALS__', { value: { plugins: {} } });", context);
    const before = runInContext('Object.defineProperty', context);
    // Tauri joins it to its own script like this.
    runInContext(`(function () {})()\n${script}`, context);
    runInContext("Object.defineProperty(window.__TAURI_INTERNALS__, 'metadata', { value: 1 });", context);
    runInContext("Object.defineProperty(window.__TAURI_INTERNALS__, 'invoke', { value: invoke });", context);
    const { invoke } = context.window.__TAURI_INTERNALS__;
    return { invoke, sent, context, before };
}

test('the old name of a plugin reaches it, with what the page sent', async () => {
    const { invoke, sent } = app();
    assert.equal(await invoke('plugin:sqlite|select', { query: 'select 1' }, { headers: {} }), 'ok');
    await invoke('plugin:camera|register_listener', {});
    assert.deepEqual(sent, [
        ['plugin:lairport-sqlite|select', { query: 'select 1' }, { headers: {} }],
        ['plugin:lairport-camera|register_listener', {}],
    ]);
});

test('every other command stays as it is', async () => {
    const { invoke, sent } = app();
    const commands = ['plugin:lairport-sqlite|select', 'plugin:lairport|toast', 'plugin:share|share', 'plugin:sqlite', 'greet'];
    for (const command of commands) await invoke(command);
    assert.deepEqual(sent, commands.map((command) => [command]));
});

test('a refusal is a text again where it was one', async () => {
    const refused = { code: 'busy', message: 'The camera is open.' };
    const { invoke } = app(() => Promise.reject(refused));
    await assert.rejects(invoke('plugin:camera|pick'), (error) => error === 'The camera is open.');
    await assert.rejects(invoke('plugin:lairport-camera|pick'), (error) => error === refused);
    await assert.rejects(invoke('plugin:sqlite|select'), (error) => error === refused);

    const plain = app(() => Promise.reject('camera.pick not allowed. Plugin not found'));
    await assert.rejects(plain.invoke('plugin:camera|pick'), (error) => error === 'camera.pick not allowed. Plugin not found');
});

test('the page gets the browser its own functions back, and `invoke` stays locked', () => {
    const { context, before } = app();
    assert.equal(runInContext('Object.defineProperty', context), before);
    assert.equal(Object.getOwnPropertyDescriptor(context.window.__TAURI_INTERNALS__, 'invoke').writable, false);
});
