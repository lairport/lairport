// The packages check page, bundled into bundle.js by make-app with @tauri-apps/api and without this
// repository's @lairport/core. It has a step for each folder in plugins/, by the folder's name. Each step reports
// `step <name>` first, so check-android knows when to press Back to close what the step opened.
import { Channel, invoke } from '@tauri-apps/api/core';
import { close, open } from '@lairport/plugin-browser';
import { pick } from '@lairport/plugin-camera';
import { battery, flashlight, installId, model } from '@lairport/plugin-device';
import { accessoryBar, hide, onChange } from '@lairport/plugin-keyboard';
import * as media from '@lairport/plugin-media';
import * as microphone from '@lairport/plugin-microphone';
import { request } from '@lairport/plugin-review';
import { share } from '@lairport/plugin-share';
// The @lairport/core that make-app installs from npm, as pages from before the new plugin names have it.
import { native as released } from 'released-core';

// make-app fills in WITHOUT, the plugins it left out of the app.
const without = WITHOUT.trim().split(' ');
const android = /Android/.test(navigator.userAgent);
const list = document.getElementById('results');
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Sends the server a line for its log, which the check scripts read. */
const tell = (name, verdict = 'PASS', detail = '') =>
    fetch(`/result?${new URLSearchParams({ name, verdict, detail })}`).catch(() => {});

async function report(name, verdict, detail) {
    const item = document.createElement('li');
    item.className = verdict.toLowerCase();
    item.textContent = `${verdict} ${name} ${detail}`;
    list.append(item);
    await tell(name, verdict, detail);
}

/**
 * Runs a step, unless the app was made without one of its `plugins`. With `tap`, only a tap closes
 * what it opens, which check-android does with Back and nothing can do in the iOS simulator.
 */
async function step(name, run, { plugins = [name], tap = false } = {}) {
    document.getElementById('step').textContent = name;
    const missing = plugins.filter((plugin) => without.includes(plugin));
    if (missing.length > 0) return report(name, 'SKIP', `the app has no ${missing.join(' or ')} plugin`);
    if (tap && !android) return report(name, 'SKIP', 'the simulator cannot tap to close it');

    await tell(`step ${name}`);
    try {
        const [pass, detail] = await run();
        await report(name, pass ? 'PASS' : 'FAIL', detail);
    } catch (error) {
        await report(name, 'FAIL', `${error?.code ?? ''} ${error?.message ?? error}`.trim());
    }
}

/** The code a call is refused with, or `none` when it is not refused. */
async function refusal(call) {
    try {
        await call;
        return 'none';
    } catch (error) {
        return error?.code ?? String(error?.message ?? error);
    }
}

await step('keyboard', async () => {
    const listener = await onChange(() => {});
    await hide();
    await accessoryBar(false);
    await listener.unregister();
    return [true, 'listened, hid, and stopped'];
});

// All but openSettings(), which leaves the app. plugins/device/tests checks it.
await step('device', async () => {
    const [id, again] = [await installId(), await installId()];
    const phone = await model();
    const { level, charging } = await battery();
    const [on, off] = [await flashlight(true), await flashlight(false)];
    const ok =
        /^[0-9a-f-]{36}$/.test(id) &&
        id === again &&
        phone.model.length > 0 &&
        (level === null || (level >= 0 && level <= 1)) &&
        typeof charging === 'boolean' &&
        on === off;
    return [ok, JSON.stringify({ id, again, ...phone, level, charging, on, off })];
});

await step('browser', async () => {
    const closed = open('http://127.0.0.1:8000/closed.html');
    if (!android) {
        // A refusal to open ends the step at once, rather than after the wait.
        await Promise.race([closed, wait(3000)]);
        const answer = await close();
        await closed;
        return [answer, `close()=${answer}`];
    }
    await closed;
    return [true, 'closed'];
});

await step('share', async () => {
    const shared = await share({ title: 'Check', files: [new File(['hello'], 'hello.txt', { type: 'text/plain' })] });
    return [shared === false, `shared=${shared}`];
}, { tap: true });

await step('camera', async () => {
    const files = await pick({ limit: 2 });
    return [Array.isArray(files) && files.length === 0, `picked ${files.length}`];
}, { tap: true });

// Only one can have the screen. The other is refused, and neither is left waiting.
await step('both', async () => {
    const calls = await Promise.allSettled([pick(), share({ text: 'hello' })]);
    const refused = calls.filter(({ status }) => status === 'rejected').map(({ reason }) => String(reason?.message ?? reason));
    return [refused.length === 1 && refused[0].startsWith('Another screen is already open'), refused.join(' ')];
}, { plugins: ['camera', 'share'], tap: true });

await step('after', async () => {
    const files = await pick();
    return [files.length === 0, `picked ${files.length}`];
}, { plugins: ['camera'], tap: true });

/** Waits until the player is as `ready` says, and answers its state. */
async function player(ready) {
    let state;
    for (let i = 0; i < 40; i++) {
        state = await media.state();
        if (ready(state)) return state;
        await wait(500);
    }
    throw new Error(`The player stayed at ${JSON.stringify(state)}.`);
}

/** Resolves once the user has left the app and come back. */
function leftAndBack() {
    return new Promise((resolve) => {
        let left = false;
        const listen = () => {
            if (document.hidden) left = true;
            else if (left) {
                document.removeEventListener('visibilitychange', listen);
                resolve();
            }
        };
        document.addEventListener('visibilitychange', listen);
    });
}

await step('media', async () => {
    await media.play({ url: new URL('/tone.wav', location.href).href, title: 'The packages check' });
    const { position: played, duration } = await player(({ playing, position }) => playing && position > 1);
    await media.seek(60);
    const { position: sought } = await player(({ position }) => position > 60);
    await media.pause();
    const paused = await player(({ playing }) => !playing);
    await wait(1500);
    const still = await media.state();
    await media.resume();
    await player(({ playing }) => playing);
    if (android) {
        // check-android goes to the home screen, looks for the session, and opens the app again.
        const back = leftAndBack();
        await tell('home now');
        await back;
        await player(({ playing }) => playing);
    }
    await media.stop();
    const { url } = await media.state();
    const ok = played < 60 && Math.abs(duration - 120) < 1 && Math.abs(still.position - paused.position) < 0.5 && url === null;
    return [ok, JSON.stringify({ played, duration, sought, paused: paused.position, still: still.position, url })];
});

await step('microphone', async () => {
    await microphone.start();
    await wait(2000);
    const recording = await microphone.stop();
    const file = await recording.file();
    const listed = async () => (await microphone.recordings()).some(({ path }) => path === recording.path);
    const before = await listed();
    await microphone.remove(recording.path);
    const after = await listed();
    const ok = recording.duration >= 1 && file.size > 0 && file.size === recording.size && before && !after;
    return [ok, JSON.stringify({ duration: recording.duration, size: file.size, before, after })];
});

// The crate has no JavaScript package, so any Tauri app calls its commands like this.
await step('transfer', async () => {
    const transfer = (command, args) => invoke(`plugin:lairport-transfer|${command}`, { onProgress: new Channel(), ...args });
    const address = (path) => new URL(path, location.href).href;

    const saved = await transfer('download', { url: address('/report.txt'), name: 'check-report.txt' });
    const answer = await transfer('upload', { url: address('/upload'), path: saved.path });

    // The server sends the first part of this file and then waits, so it still runs when it is cancelled.
    const started = new Channel();
    const running = new Promise((resolve) => (started.onmessage = resolve));
    const slow = refusal(transfer('download', { id: 'slow', url: address('/slow.txt'), name: 'check-slow.txt', onProgress: started }));
    await Promise.race([running, slow]);
    await invoke('plugin:lairport-transfer|cancel', { id: 'slow' });
    const cancelled = await slow;

    const upload = await refusal(transfer('upload', { url: address('/upload'), path: '/etc/hosts' }));
    const download = await refusal(transfer('download', { url: address('/report.txt'), name: '../check-report.txt' }));
    const ok =
        saved.name === 'check-report.txt' &&
        saved.size === 12 &&
        answer === 'hello report' &&
        cancelled === 'cancelled' &&
        upload === 'notAllowed' &&
        download === 'notAllowed';
    return [ok, JSON.stringify({ ...saved, answer, cancelled, upload, download })];
});

// A page deployed with @lairport/core 0.13.1 opens in this app until the server has the new one. It
// calls the plugins by their old names, which are gone, and must say to rebuild the app. Its
// downloads and uploads must still work.
await step('released', async () => {
    const text = new File(['hello'], 'hello.txt', { type: 'text/plain' });
    const refused = [];
    for (const call of [() => released.camera.takePhoto(), () => released.share({ files: [text] }), () => released.device.installId()]) {
        refused.push(await refusal(call()));
    }
    const saved = await released.files.download('/report.txt', { name: 'check-released.txt' });
    const answer = await released.files.upload(new URL('/upload', location.href).href, saved.path);
    const ok = refused.every((message) => message.includes('run `lairport sync` and rebuild the app')) && answer === 'hello report';
    return [ok, JSON.stringify({ refused, ...saved, answer })];
}, { plugins: ['camera', 'share', 'device', 'transfer'] });

// Last, since the iOS simulator leaves the prompt open over the page.
await step('review', async () => {
    await request();
    return [true, 'asked'];
});

document.getElementById('step').textContent = 'Done';
await tell('done', 'PASS', `${list.querySelectorAll('.fail').length} failed`);
