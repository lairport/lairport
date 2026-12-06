// Screenshots a made app at its key screens on one platform, and compares each with its reference
// image in tests/visual/references. Starts the app's Laravel server behind a small proxy that adds
// driver.js to every page, so the check can move the app from page to page and know when each has
// settled. Writes the screenshots, diffs, and results.json to --out.
//
//   node tests/visual/run.mjs --platform android --kit hybrid --app ../hybrid-app --bundle app.apk --out out/hybrid-android
//
// The app must be built and migrated, with DATABASE_URL set. Android needs a running emulator,
// iOS a booted simulator. Exits 1 when a screen differs from its reference or can't be taken; a
// screen without a reference yet is reported as new and doesn't fail the run.
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, createWriteStream } from 'node:fs';
import http from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { compare } from './compare.mjs';
import { plans } from './plans.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const { values: args } = parseArgs({
    options: {
        platform: { type: 'string' },
        kit: { type: 'string' },
        app: { type: 'string' },
        bundle: { type: 'string' },
        out: { type: 'string' },
        port: { type: 'string', default: '8000' },
    },
});
for (const name of ['platform', 'kit', 'app', 'bundle', 'out']) {
    if (!args[name]) {
        console.error(`usage: run.mjs --platform <android|ios|desktop-macos|desktop-linux|desktop-windows> --kit <kit> --app <dir> --bundle <apk, .app, or binary> --out <dir>`);
        process.exit(2);
    }
}

const platform = args.platform;
const app = resolve(args.app);
const out = resolve(args.out);
const port = Number(args.port);
const references = join(here, 'references', args.kit, platform);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const logFile = createWriteStream(join(out, 'check.log'));
const log = (message) => {
    const line = `[${new Date().toISOString().slice(11, 19)}] ${message}`;
    console.log(line);
    logFile.write(`${line}\n`);
};
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const run = (program, list, options = {}) => {
    const result = spawnSync(program, list, { encoding: options.encoding ?? 'utf8', maxBuffer: 64 * 1024 * 1024, ...options });
    if (result.status !== 0 && !options.allowFailure) {
        throw new Error(`${program} ${list.join(' ')} exited ${result.status}: ${result.stderr || result.stdout}`);
    }
    return result;
};

// The app's Laravel server, on the port after the proxy's.
const appUrl = `http://127.0.0.1:${port}`;
const serverLog = createWriteStream(join(out, 'server.log'));
const server = spawn(process.platform === 'win32' ? 'cargo.exe' : 'cargo', ['run', '-q'], {
    cwd: app,
    env: { ...process.env, SERVER_HOST: '127.0.0.1', SERVER_PORT: String(port + 1), APP_URL: appUrl },
    detached: process.platform !== 'win32',
});
// `cargo run` starts the server as its child, so stop the whole tree.
const stopTree = (child) => {
    if (!child?.pid) return;
    if (process.platform === 'win32') spawnSync('taskkill', ['/T', '/F', '/PID', String(child.pid)]);
    else {
        try {
            process.kill(-child.pid, 'SIGTERM');
        } catch {
            child.kill();
        }
    }
};
process.on('exit', () => stopTree(server));
server.stdout.pipe(serverLog);
server.stderr.pipe(serverLog);

// The proxy: commands for driver.js, its reports, and every other request passed to the server.
const driver = readFileSync(join(here, 'driver.js'), 'utf8');
const reports = [];
const commands = [];
let waiting = [];
let currentPage = null;
let reportArrived = () => {};

// Sends the next command to the page that reported last, which is the one on screen.
function deliver() {
    const index = waiting.findIndex((poll) => poll.page === currentPage);
    if (commands.length && index >= 0) {
        const [{ response }] = waiting.splice(index, 1);
        const next = commands.shift();
        log(`Sending ${next.type} ${next.path ?? next.text ?? Object.keys(next.fields ?? {}).join(', ')}.`);
        response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(next));
    }
}

const proxy = http.createServer((request, response) => {
    if (request.url === '/__lairport/driver.js') {
        return response.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(driver);
    }
    if (request.url.startsWith('/__lairport/next')) {
        const poll = { page: new URL(request.url, 'http://check').searchParams.get('page'), response };
        waiting.push(poll);
        const timer = setTimeout(() => {
            waiting = waiting.filter((other) => other !== poll);
            if (!response.writableEnded) response.writeHead(204).end();
        }, 20000);
        response.on('close', () => {
            clearTimeout(timer);
            waiting = waiting.filter((other) => other !== poll);
        });
        return deliver();
    }
    if (request.url === '/__lairport/report') {
        let body = '';
        request.on('data', (chunk) => (body += chunk));
        request.on('end', () => {
            const report = JSON.parse(body);
            reports.push(report);
            if (report.type === 'ready') currentPage = report.page;
            log(`Page reports ${report.type}: ${report.path ?? ''} ${report.message ?? ''}`.trim());
            reportArrived();
            response.writeHead(204).end();
            deliver();
        });
        return;
    }
    const headers = { ...request.headers };
    delete headers['accept-encoding'];
    const upstream = http.request({ host: '127.0.0.1', port: port + 1, method: request.method, path: request.url, headers }, (reply) => {
        const html = (reply.headers['content-type'] ?? '').includes('text/html');
        if (!html) {
            response.writeHead(reply.statusCode, reply.headers);
            return reply.pipe(response);
        }
        const chunks = [];
        reply.on('data', (chunk) => chunks.push(chunk));
        reply.on('end', () => {
            const tag = '<script src="/__lairport/driver.js"></script>';
            let page = Buffer.concat(chunks).toString('utf8');
            page = page.includes('</head>') ? page.replace('</head>', `${tag}</head>`) : tag + page;
            const replyHeaders = { ...reply.headers };
            delete replyHeaders['content-length'];
            response.writeHead(reply.statusCode, replyHeaders);
            response.end(page);
        });
    });
    upstream.on('error', (error) => response.writeHead(502).end(String(error)));
    request.pipe(upstream);
});
await new Promise((done) => proxy.listen(port, '127.0.0.1', done));

async function waitFor(what, test, seconds) {
    const deadline = Date.now() + seconds * 1000;
    while (Date.now() < deadline) {
        if (await test()) return true;
        await sleep(1000);
    }
    log(`Timed out after ${seconds} s waiting for ${what}.`);
    return false;
}

const up = await waitFor('the Laravel server', () => fetch(`http://127.0.0.1:${port + 1}/up`).then((r) => r.ok, () => false), 300);
if (!up) {
    log('The Laravel server never answered; see server.log.');
    process.exit(1);
}
log(`The Laravel server answers on ${port + 1}, behind the proxy on ${port}.`);

// Waits for driver.js to report after the given count of reports.
async function nextReport(after, seconds) {
    const deadline = Date.now() + seconds * 1000;
    while (reports.length <= after && Date.now() < deadline) {
        await new Promise((done) => {
            reportArrived = done;
            setTimeout(done, 1000);
        });
    }
    return reports.length > after ? reports[reports.length - 1] : null;
}

let commandId = 0;
async function command(body, seconds = 60) {
    const after = reports.length;
    commands.push({ id: ++commandId, ...body });
    deliver();
    return nextReport(after, seconds);
}

// Each platform's way to install, launch, switch to dark mode, and take a screenshot.
const adb = (...list) => run('adb', list, { allowFailure: true });
const simctl = (...list) => run('xcrun', ['simctl', ...list], { allowFailure: true });
const appId = /\nid = "([^"]+)"/.exec(readFileSync(join(app, 'mobile.toml'), 'utf8'))?.[1];
let desktopApp;
const platforms = {
    android: {
        prepare() {
            adb('reverse', `tcp:${port}`, `tcp:${port}`);
            adb('install', '-r', args.bundle);
            adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1');
            adb('shell', 'cmd', 'uimode', 'night', 'no');
            // Demo mode: a fixed clock, full battery and signal, and no notification icons.
            adb('shell', 'settings', 'put', 'global', 'sysui_demo_allowed', '1');
            const demo = (...extra) => adb('shell', 'am', 'broadcast', '-a', 'com.android.systemui.demo', '-e', 'command', ...extra);
            demo('enter');
            demo('clock', '-e', 'hhmm', '0941');
            demo('battery', '-e', 'level', '100', '-e', 'plugged', 'false');
            demo('network', '-e', 'wifi', 'show', '-e', 'level', '4');
            demo('network', '-e', 'mobile', 'show', '-e', 'level', '4', '-e', 'datatype', 'none');
            demo('notifications', '-e', 'visible', 'false');
        },
        launch() {
            adb('logcat', '-c');
            if (!adb('shell', 'pm', 'path', appId).stdout?.includes('package:')) throw new Error(`${appId} isn't installed on the emulator.`);
            adb('shell', 'monkey', '-p', appId, '-c', 'android.intent.category.LAUNCHER', '1');
        },
        dark(on) {
            adb('shell', 'cmd', 'uimode', 'night', on ? 'yes' : 'no');
        },
        screenshot() {
            // A loaded CI emulator shows "System UI isn't responding" and the like over the app;
            // tap Wait until it's gone, so the screenshot shows the app.
            for (let tries = 0; tries < 5; tries++) {
                adb('shell', 'uiautomator', 'dump', '/sdcard/ui.xml');
                const ui = adb('shell', 'cat', '/sdcard/ui.xml').stdout ?? '';
                if (!ui.includes("isn't responding")) break;
                const wait = /text="Wait"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/.exec(ui);
                log(`Dismissing a system "isn't responding" dialog.`);
                if (wait) adb('shell', 'input', 'tap', String((+wait[1] + +wait[3]) >> 1), String((+wait[2] + +wait[4]) >> 1));
                spawnSync(process.execPath, ['-e', 'setTimeout(() => {}, 1500)']);
            }
            return run('adb', ['exec-out', 'screencap', '-p'], { encoding: 'buffer' }).stdout;
        },
        finish() {
            writeFileSync(join(out, 'logcat.txt'), adb('logcat', '-d').stdout ?? '');
            adb('shell', 'am', 'force-stop', appId);
        },
    },
    ios: {
        prepare() {
            if (!existsSync(args.bundle)) throw new Error(`No app at ${args.bundle}.`);
            simctl('status_bar', 'booted', 'override', '--time', '9:41', '--dataNetwork', 'wifi', '--wifiMode', 'active', '--wifiBars', '3',
                '--cellularMode', 'active', '--cellularBars', '4', '--batteryState', 'charged', '--batteryLevel', '100');
            simctl('ui', 'booted', 'appearance', 'light');
            simctl('install', 'booted', args.bundle);
        },
        launch() {
            simctl('launch', 'booted', appId);
        },
        dark(on) {
            simctl('ui', 'booted', 'appearance', on ? 'dark' : 'light');
        },
        screenshot() {
            const file = join(out, 'raw.png');
            simctl('io', 'booted', 'screenshot', '--type=png', file);
            return readFileSync(file);
        },
        finish() {
            simctl('terminate', 'booted', appId);
            rmSync(join(out, 'raw.png'), { force: true });
        },
    },
};
// Desktop: the app's own binary, built by `lairport build desktop --debug`. Copy it out of
// target/ first: the Laravel server's binary has the same name and `cargo run` rebuilds it there. The screenshot is the
// app's window alone, so the rest of the screen (clock, dock, wallpaper) can't make it differ.
const windowShot = {
    'desktop-linux'(pid) {
        const ids = run('xdotool', ['search', '--onlyvisible', '--pid', String(pid)], { allowFailure: true }).stdout.trim().split('\n').filter(Boolean);
        if (!ids.length) throw new Error('The app has no visible window.');
        return run('import', ['-window', ids.at(-1), 'png:-'], { encoding: 'buffer' }).stdout;
    },
    'desktop-macos'(pid) {
        const id = run('swift', [join(here, 'window-id.swift'), String(pid)]).stdout.trim();
        if (!id) throw new Error('The app has no window on screen.');
        const file = join(out, 'raw.png');
        run('screencapture', ['-x', '-o', `-l${id}`, file]);
        return readFileSync(file);
    },
    'desktop-windows'(pid) {
        const file = join(out, 'raw.png');
        const script = `Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public struct RECT { public int Left, Top, Right, Bottom; }
public static class Win { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool repaint); }
'@
[Win]::SetProcessDPIAware() | Out-Null
$h = (Get-Process -Id ${pid}).MainWindowHandle
if ($h -eq [IntPtr]::Zero) { throw 'The app has no window.' }
[Win]::SetForegroundWindow($h) | Out-Null
# The runner's screen is 1024x768; keep the window clear of the taskbar and its clock.
[Win]::MoveWindow($h, 0, 0, 1000, 700, $true) | Out-Null
Start-Sleep -Milliseconds 1500
$r = New-Object RECT; [Win]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $t = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $t
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
$bmp.Save('${file.replaceAll("'", "''")}', [System.Drawing.Imaging.ImageFormat]::Png)`;
        run('powershell', ['-NoProfile', '-NonInteractive', '-Command', script]);
        return readFileSync(file);
    },
};
for (const name of Object.keys(windowShot)) {
    platforms[name] = {
        prepare() {},
        launch() {
            desktopApp = spawn(args.bundle, [], { cwd: app, stdio: ['ignore', 'pipe', 'pipe'], detached: process.platform !== 'win32' });
            const appLog = createWriteStream(join(out, 'app.log'));
            desktopApp.stdout.pipe(appLog);
            desktopApp.stderr.pipe(appLog);
        },
        screenshot() {
            return windowShot[name](desktopApp.pid);
        },
        finish() {
            rmSync(join(out, 'raw.png'), { force: true });
        },
    };
}
const device = platforms[platform];
if (!device) {
    log(`No support for ${platform} yet.`);
    process.exit(2);
}

const results = { kit: args.kit, platform, commit: process.env.GITHUB_SHA ?? '', screens: [], checks: [] };
const plan = plans[args.kit] ?? plans.default;

async function screen(step, landed) {
    const entry = { name: step.screen, label: step.label, path: landed?.path ?? null, expected: step.path ?? null };
    try {
        // The native header and tab bar update after the page; give them a moment.
        await sleep(1500);
        const raw = device.screenshot();
        writeFileSync(join(out, `${step.screen}.full.png`), raw);
        Object.assign(entry, await compare(raw, join(references, `${step.screen}.png`), out, step.screen));
        if (!landed) {
            entry.status = 'error';
            entry.message = 'The page never reported it had loaded, so this screenshot may show it part drawn.';
        } else if (landed.wrongMode) {
            entry.status = 'error';
            entry.message = `The device never switched to ${landed.dark ? 'light' : 'dark'} mode.`;
        } else if (step.expect && !new RegExp(step.expect).test(landed.path)) {
            entry.status = 'error';
            entry.message = `Expected ${step.expect}, but the app showed ${landed.path}.`;
        }
    } catch (error) {
        entry.status = 'error';
        entry.message = String(error.message ?? error);
    }
    log(`${step.screen}: ${entry.status}${entry.share !== undefined ? ` (${(entry.share * 100).toFixed(2)}% differs)` : ''}${entry.message ? `. ${entry.message}` : ''}`);
    results.screens.push(entry);
}

try {
    device.prepare();
    let after = reports.length;
    device.launch();
    let landed = await nextReport(after, 240);
    if (!landed) throw new Error('The app never loaded a page; see the platform log in the artifact.');
    log(`The app opened ${landed.path}.`);
    // Desktop apps follow the computer's appearance, which the check can't switch, so they skip
    // the dark screens.
    let dark = false;
    for (const step of plan) {
        if (step.dark !== undefined) {
            dark = step.dark;
            device.dark?.(dark);
            await sleep(1500);
            continue;
        }
        if (dark && !device.dark) continue;
        if (step.visit) {
            landed = await command({ type: 'visit', path: step.visit });
            // The simulator and emulator switch appearance a moment after asked; wait until the
            // page sees it, so a screenshot never shows the wrong mode.
            for (let tries = 0; device.dark && landed && step.screen && landed.dark !== dark && tries < 10; tries++) {
                await sleep(1500);
                landed = await command({ type: 'visit', path: step.visit });
            }
            if (device.dark && landed && step.screen && landed.dark !== dark) {
                landed = { ...landed, wrongMode: true };
            }
        }
        if (step.click) landed = await command({ type: 'click', text: step.click });
        if (step.fill) landed = await command({ type: 'fill', fields: step.fill, submit: step.submit, stay: step.stay });
        if (step.sql) {
            const result = run('psql', [process.env.DATABASE_URL, '-c', step.sql], { allowFailure: true });
            log(`SQL: ${step.sql} → ${(result.stdout || result.stderr).trim()}`);
        }
        // A check on what the server stored, such as a saved profile or a deleted account.
        if (step.query) {
            const result = run('psql', [process.env.DATABASE_URL, '-tAc', step.query], { allowFailure: true });
            const got = (result.stdout || result.stderr).trim();
            const status = got === step.equals ? 'pass' : 'fail';
            results.checks.push({ label: step.label, status, expected: step.equals, got });
            log(`${step.label}: ${status} (expected ${step.equals}, got ${got})`);
        }
        if (step.screen) await screen(step, landed);
    }
} catch (error) {
    log(`The check stopped: ${error.stack ?? error}`);
    results.error = String(error.message ?? error);
} finally {
    device.finish?.();
    stopTree(desktopApp);
    stopTree(server);
    proxy.close();
    proxy.closeAllConnections?.();
}

writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2));
const failed = results.error || [...results.screens, ...results.checks].some((entry) => ['fail', 'error'].includes(entry.status));
log(failed ? 'Some screens failed.' : 'Every screen matches or is new.');
logFile.end();
process.exit(failed ? 1 : 0);
