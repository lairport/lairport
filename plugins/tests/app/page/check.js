// The packages check page, bundled into bundle.js by make-app with @tauri-apps/api and nothing of
// @lairport/core. Each step reports `step <name>` first, so check-android knows when to press Back
// to close what the step opened.
import { open } from '@lairport/plugin-browser';
import { pick } from '@lairport/plugin-camera';
import { accessoryBar, hide, onChange } from '@lairport/plugin-keyboard';
import { share } from '@lairport/plugin-share';

const list = document.getElementById('results');

async function report(name, pass, detail = '') {
    const item = document.createElement('li');
    item.className = pass ? 'pass' : 'fail';
    item.textContent = `${pass ? 'PASS' : 'FAIL'} ${name} ${detail}`;
    list.append(item);
    await fetch(`/result?${new URLSearchParams({ name, pass, detail })}`).catch(() => {});
}

async function step(name, run) {
    document.getElementById('step').textContent = name;
    await fetch(`/result?${new URLSearchParams({ name: `step ${name}`, pass: true })}`).catch(() => {});
    try {
        const [pass, detail] = await run();
        await report(name, pass, detail);
    } catch (error) {
        await report(name, false, String(error?.message ?? error));
    }
}

await step('keyboard', async () => {
    const listener = await onChange(() => {});
    await hide();
    await accessoryBar(false);
    await listener.unregister();
    return [true, 'listened, hid, and stopped'];
});

await step('browser', async () => {
    await open('http://127.0.0.1:8000/closed.html');
    return [true, 'closed'];
});

await step('share', async () => {
    const shared = await share({ title: 'Check', files: [new File(['hello'], 'hello.txt', { type: 'text/plain' })] });
    return [shared === false, `shared=${shared}`];
});

await step('camera', async () => {
    const files = await pick({ limit: 2 });
    return [Array.isArray(files) && files.length === 0, `picked ${files.length}`];
});

// Only one can have the screen. The other is refused, and neither is left waiting.
await step('both', async () => {
    const calls = await Promise.allSettled([pick(), share({ text: 'hello' })]);
    const refused = calls.filter(({ status }) => status === 'rejected').map(({ reason }) => String(reason?.message ?? reason));
    return [refused.length === 1 && refused[0].startsWith('Another screen is already open'), refused.join(' ')];
});

await step('after', async () => {
    const files = await pick();
    return [files.length === 0, `picked ${files.length}`];
});

document.getElementById('step').textContent = 'Done';
await fetch(`/result?${new URLSearchParams({ name: 'done', pass: true, detail: list.querySelectorAll('.fail').length + ' failed' })}`);
