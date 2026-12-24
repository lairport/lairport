// Runs measure with stand-ins for `adb`, `bundletool` and `xcrun`, so it needs no device.
//
//   node --test tests/perf/measure.test.mjs
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

// Five starts, whose median is 700, and a page that shows once the offline page has gone.
const ADB = `
const { appendFileSync, readFileSync } = await import('node:fs');
const said = process.argv.slice(2).join(' ');
appendFileSync(process.env.CALLS, said + '\\n');
const calls = (text) => readFileSync(process.env.CALLS, 'utf8').split('\\n').filter((line) => line.includes(text)).length;
const web = (id, text) => '<node class="android.webkit.WebView" text="Acme"><node class="android.widget.Button" resource-id="' + id + '" text="' + text + '" /></node>';
if (said.includes('ro.product.cpu.abi')) console.log('x86_64');
else if (said.includes('ro.kernel.qemu')) console.log(process.env.PHONE ? '' : '1');
else if (said.includes('resolve-activity')) console.log('priority=0\\ncom.acme.app/.MainActivity');
else if (said.includes('am start')) console.log('Status: ok\\nLaunchState: ' + (process.env.WARM ? 'WARM' : 'COLD') + '\\nTotalTime: ' + [900, 650, 700, 3000, 600][calls('am start') - 1] + '\\nWaitTime: 5000');
else if (said.includes('uiautomator')) console.log('<hierarchy>' + (calls('uiautomator') < 2 ? web('retry', 'Try again') : web('login', 'Log in')) + '</hierarchy>');
else if (said.includes('meminfo')) console.log('  TOTAL PSS:   100000            TOTAL RSS:   200000\\n  TOTAL PSS:    50000            TOTAL RSS:    90000');
`;
const BUNDLETOOL = `
const { appendFileSync } = await import('node:fs');
appendFileSync(process.env.CALLS, 'bundletool ' + process.argv.slice(2).join(' ') + '\\n');
if (process.argv[2] === 'get-size') console.log('ABI,MIN,MAX\\narm64-v8a,1000000,2000000\\nx86_64,5000000,5340000');
`;
// The simulator: \`launch\` asks for the navigation rules, then for the page, as the app does.
const XCRUN = `
if (process.argv[3] === 'launch' && !process.env.SILENT) {
    await fetch('http://127.0.0.1:' + process.env.PORT + '/rules', { headers: { accept: 'application/json' } });
    await new Promise((done) => setTimeout(done, 300));
    await fetch('http://127.0.0.1:' + process.env.PORT + '/dashboard', { headers: { accept: 'text/html' } });
}
`;

function machine(t, limits = {}) {
    const dir = mkdtempSync(join(tmpdir(), 'measure-test-'));
    t.after(() => rmSync(dir, { recursive: true }));
    mkdirSync(join(dir, 'bin'));
    for (const [name, script] of Object.entries({ adb: ADB, bundletool: BUNDLETOOL, xcrun: XCRUN })) {
        writeFileSync(join(dir, 'bin', name), `#!${process.execPath}\n${script}`, { mode: 0o755 });
    }
    const none = { launch_ms: null, memory_mb: null, size_mb: null };
    writeFileSync(join(dir, 'budgets.json'), JSON.stringify({ android: { ...none, ...limits }, ios: { ...none, ...limits }, desktop: { deb: { size_mb: 2 }, AppImage: { size_mb: 4 } } }));
    mkdirSync(join(dir, 'Acme.app', 'Contents'), { recursive: true });
    writeFileSync(join(dir, 'Acme.app', 'Contents', 'binary'), Buffer.alloc(1_500_000));
    writeFileSync(join(dir, 'Acme.app', 'Info.plist'), Buffer.alloc(500_000));
    for (const name of ['app.apk', 'app.deb', 'app.AppImage']) writeFileSync(join(dir, name), Buffer.alloc(3_000_000));
    writeFileSync(join(dir, 'app.aab'), '');
    writeFileSync(join(dir, 'calls'), '');
    const file = (name) => join(dir, name);
    const measure = (args, env = {}) => new Promise((done) => {
        const { BUNDLETOOL: _, GITHUB_STEP_SUMMARY: __, ...inherited } = process.env;
        const child = spawn(process.execPath, ['--import', FAST, join(import.meta.dirname, 'measure'), ...args, '--budgets', file('budgets.json')],
            { env: { ...inherited, PATH: `${file('bin')}:${process.env.PATH}`, CALLS: file('calls'), ...env } });
        const out = { stdout: '', stderr: '' };
        child.stdout.on('data', (data) => (out.stdout += data));
        child.stderr.on('data', (data) => (out.stderr += data));
        child.on('close', (status) => done({ status, ...out }));
    });
    return { file, measure };
}
// Every wait takes a hundredth of its time.
const FAST = `data:text/javascript,${encodeURIComponent('const wait = globalThis.setTimeout; globalThis.setTimeout = (done, ms) => wait(done, ms / 100);')}`;
const APP = ['--app', 'com.acme.app'];

test('an .aab gives the median start, the memory of every process, and the size for the device', async (t) => {
    const { file, measure } = machine(t);
    const { status, stdout, stderr } = await measure(['android', file('app.aab'), ...APP, '--json', file('new/out.json')], { GITHUB_STEP_SUMMARY: file('summary.md') });
    assert.equal(status, 0, stderr);
    assert.equal(stdout, 'launch: 700 ms (limit: none yet)\nmemory: 153.6 MB (limit: none yet)\nsize: 5.3 MB (limit: none yet)\n');
    assert.deepEqual(JSON.parse(readFileSync(file('new/out.json'), 'utf8')), { launch_ms: 700, memory_mb: 153.6, size_mb: 5.3 });
    assert.match(readFileSync(file('summary.md'), 'utf8'), /### Android performance[\s\S]*\| launch \| 700 ms \| none yet \|/);
    const calls = readFileSync(file('calls'), 'utf8');
    assert.match(calls, /bundletool install-apks/);
    assert.equal(calls.match(/am force-stop com\.acme\.app/g).length, 5);
    // The first look finds the offline page, so it looks again before it reads the memory.
    assert.ok(calls.match(/uiautomator/g).length >= 2);
    assert.ok(calls.lastIndexOf('uiautomator') < calls.indexOf('meminfo'));
});

test('a figure over its limit exits 1 and says which', async (t) => {
    const { file, measure } = machine(t, { size_mb: 1 });
    const { status, stdout, stderr } = await measure(['android', file('app.apk'), '--only', 'size']);
    assert.equal(status, 1);
    assert.equal(stdout, 'size: 3 MB (limit: 1 MB), over the limit\n');
    assert.match(stderr, /The size of the android app is 3 MB, over its limit of 1 MB\..*raise size_mb in tests\/perf\/budgets\.json/);
    // Nothing is installed for the size alone.
    assert.doesNotMatch(readFileSync(file('calls'), 'utf8'), /install/);
});

test("a real phone's launch and memory have no limit, but its size does", async (t) => {
    const { file, measure } = machine(t, { launch_ms: 1, memory_mb: 1, size_mb: 4 });
    const phone = await measure(['android', file('app.apk'), ...APP], { PHONE: '1' });
    assert.equal(phone.status, 0, phone.stderr);
    assert.match(phone.stdout, /launch: 700 ms \(limit: 1 ms, for CI only\)/);
    assert.match(phone.stdout, /size: 3 MB \(limit: 4 MB\)/);
});

test('a launch over its limit fails on the emulator', async (t) => {
    const { file, measure } = machine(t, { launch_ms: 699 });
    const { status, stderr } = await measure(['android', file('app.apk'), ...APP, '--only', 'launch']);
    assert.equal(status, 1);
    assert.match(stderr, /The launch of the android app is 700 ms/);
});

test('a start that is not cold is no figure', async (t) => {
    const { file, measure } = machine(t);
    const { status, stderr } = await measure(['android', file('app.apk'), ...APP, '--only', 'launch'], { WARM: '1' });
    assert.equal(status, 1);
    assert.match(stderr, /did not start com\.acme\.app cold/);
});

test('iOS times the first request for a page, not the one for the rules', async (t) => {
    const { file, measure } = machine(t);
    const port = 20_000 + (process.pid % 20_000);
    const { status, stdout, stderr } = await measure(['ios', file('Acme.app'), ...APP, '--port', String(port), '--json', file('out.json')], { PORT: String(port) });
    assert.equal(status, 0, stderr);
    assert.match(stdout, /size: 2 MB \(limit: none yet\)/);
    assert.ok(JSON.parse(readFileSync(file('out.json'), 'utf8')).launch_ms >= 300);
});

test('an iOS app that loads another server is named as such', async (t) => {
    const { file, measure } = machine(t);
    const port = 20_001 + (process.pid % 20_000);
    const { status, stderr } = await measure(['ios', file('Acme.app'), ...APP, '--port', String(port), '--only', 'launch'], { SILENT: '1' });
    assert.equal(status, 1);
    assert.match(stderr, /com\.acme\.app never asked http:\/\/127\.0\.0\.1:\d+ for a page\. Build it with that server\.url/);
});

test('a desktop app has a size, and nothing else', async (t) => {
    const { file, measure } = machine(t);
    const { status, stdout } = await measure(['desktop', file('Acme.app')]);
    assert.equal(status, 0);
    assert.equal(stdout, 'size: 2 MB (limit: none yet)\n');
    const launch = await measure(['desktop', file('Acme.app'), ...APP, '--only', 'launch']);
    assert.equal(launch.status, 2);
    assert.match(launch.stderr, /There is no figure "launch" for desktop\. Usage:/);
});

test('each kind of installer has a limit of its own', async (t) => {
    const { file, measure } = machine(t);
    const appImage = await measure(['desktop', file('app.AppImage')], { GITHUB_STEP_SUMMARY: file('summary.md') });
    assert.equal(appImage.status, 0, appImage.stderr);
    assert.equal(appImage.stdout, 'size: 3 MB (limit: 4 MB)\n');
    assert.match(readFileSync(file('summary.md'), 'utf8'), /### Desktop performance, app\.AppImage/);
    const deb = await measure(['desktop', file('app.deb')]);
    assert.equal(deb.status, 1);
    assert.match(deb.stderr, /The size of the desktop app is 3 MB, over its limit of 2 MB\..*raise size_mb of deb in tests\/perf\/budgets\.json/);
});

test('a missing app ID, and a tool that is not installed, say what to do', async (t) => {
    const { file, measure } = machine(t);
    const noApp = await measure(['android', file('app.apk')]);
    assert.equal(noApp.status, 2);
    assert.match(noApp.stderr, /Name the app ID with --app\./);
    rmSync(file('bin'), { recursive: true });
    const noAdb = await measure(['android', file('app.apk'), ...APP], { PATH: file('nowhere') });
    assert.equal(noAdb.status, 1);
    assert.match(noAdb.stderr, /adb is not on your PATH\. Install it/);
    assert.ok(!existsSync(file('out.json')));
});

test('budgets.json has a limit or null for every figure', () => {
    const budgets = JSON.parse(readFileSync(join(import.meta.dirname, 'budgets.json'), 'utf8'));
    const { desktop, ...phones } = budgets;
    const keys = (tables) => Object.fromEntries(Object.entries(tables).map(([name, limits]) => [name, Object.keys(limits)]));
    assert.deepEqual(keys(phones), { android: ['launch_ms', 'memory_mb', 'size_mb'], ios: ['launch_ms', 'size_mb'] });
    const size = ['size_mb'];
    assert.deepEqual(keys(desktop), { deb: size, AppImage: size, dmg: size, exe: size, msi: size });
    for (const limit of [...Object.values(phones), ...Object.values(desktop)].flatMap(Object.values)) assert.ok(limit === null || limit > 0);
});
