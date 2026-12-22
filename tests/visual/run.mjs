// Screenshots a made app at its key screens on one platform, and compares each with its reference
// image in tests/visual/references. Starts the app's Laravel server behind a small proxy that adds
// driver.js to every page, so the check can move the app from page to page and know when each has
// settled. Writes the screenshots, diffs, and results.json to --out.
//
//   node tests/visual/run.mjs --platform android --kit hybrid --app ../hybrid-app --bundle app.apk --out out/hybrid-android
//
// android-cloud checks an APK from `lairport build android --cloud`, whose server.url is an HTTPS
// address that reaches the proxy, such as a tunnel's or a name for 127.0.0.1 with TLS_CERT and
// TLS_KEY set; pass that address as --url.
//
// --upstream https://<demo> puts a deployed copy of the kit behind the proxy instead of a local
// server, so the app signs in to and saves on a real server. There's no database to query, so the
// plan's SQL is skipped and each check on what the server stored reads the page instead.
//
// The app must be built and migrated, with DATABASE_URL set. Android needs a running emulator,
// iOS a booted simulator. Exits 1 when a screen differs from its reference or can't be taken; a
// screen without a reference yet is reported as new and doesn't fail the run.
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, createWriteStream } from 'node:fs';
import http from 'node:http';
import https from 'node:https';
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
        // The public address the app loads, such as a tunnel's, when it isn't the proxy's.
        url: { type: 'string' },
        // A deployed server to check against instead of the app's own.
        upstream: { type: 'string' },
    },
});
for (const name of ['platform', 'kit', 'app', 'bundle', 'out']) {
    if (!args[name]) {
        console.error(`usage: run.mjs --platform <android|android-cloud|ios|desktop-macos|desktop-linux|desktop-windows> --kit <kit> --app <dir> --bundle <apk, .app, or binary> --out <dir>`);
        process.exit(2);
    }
}

const platform = args.platform;
const app = resolve(args.app);
const out = resolve(args.out);
const port = Number(args.port);
// A cloud build is the release build of the same app, so it must look like the emulator's.
const references = join(here, 'references', args.kit, platform === 'android-cloud' ? 'android' : platform);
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
const appUrl = args.url ?? `http://127.0.0.1:${port}`;
const publicUrl = args.url ? new URL(args.url) : null;
const upstreamUrl = args.upstream ? new URL(args.upstream) : null;
const serverUrl = upstreamUrl?.origin ?? `http://127.0.0.1:${port + 1}`;
const serverLog = createWriteStream(join(out, 'server.log'));
const server = upstreamUrl ? null : spawn(process.platform === 'win32' ? 'cargo.exe' : 'cargo', ['run', '-q'], {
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
server?.stdout.pipe(serverLog);
server?.stderr.pipe(serverLog);

// The proxy: commands for driver.js, its reports, and every other request passed to the server.
const driver = readFileSync(join(here, '../../crates/cli/verify/driver.js'), 'utf8');
const reports = [];
const commands = [];
let waiting = [];
let currentPage = null;
let reportArrived = () => {};
// The session and CSRF cookies the server hands out, which must never show up in a log.
const secrets = new Set();
// With --upstream, the props of the last full page the server sent, such as auth.user.
let lastProps = null;
const pageProps = (html) => {
    const json = /<script[^>]*data-page[^>]*>([\s\S]*?)<\/script>/.exec(html)?.[1]
        ?? /data-page="([^"]*)"/.exec(html)?.[1]?.replace(/&quot;/g, '"').replace(/&#039;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');
    try {
        return JSON.parse(json ?? 'null')?.props ?? null;
    } catch {
        return null;
    }
};
// Full page loads by address, so a deep link can be shown to open its page exactly once.
const pageLoads = new Map();
// Right to left: each page gets dir="rtl", as an app in Arabic or Hebrew would set it.
let rtl = false;
// A page that shows the safe areas and has a field at the bottom of the screen, for the keyboard.
const insetsPage = `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"><title>Insets</title>
<style>body { margin: 0; min-height: 100vh; font: 16px system-ui, sans-serif; background: #fff; color: #18181b; }
main { padding: max(16px, env(safe-area-inset-top)) max(16px, env(safe-area-inset-right)) 0 max(16px, env(safe-area-inset-left)); }
textarea { position: fixed; left: 0; right: 0; bottom: 0; height: 22vh; box-sizing: border-box; width: 100%; border: 0; border-top: 2px solid #18181b;
  padding: 12px 16px env(safe-area-inset-bottom); font: inherit; background: #f4f4f5; }</style>
<script src="/__lairport/driver.js"></script></head>
<body><main><h1>Safe areas</h1><p>The page starts below the status bar, and the field stays above the keyboard.</p></main>
<textarea aria-label="Note" placeholder="Type a note"></textarea></body></html>`;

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
    if (request.url === '/__lairport/insets') {
        return response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(insetsPage);
    }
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
    // A deployed server sees its own address, as if the app had loaded it directly.
    if (upstreamUrl) {
        headers.host = upstreamUrl.host;
        for (const name of ['origin', 'referer']) {
            if (headers[name]) headers[name] = headers[name].replace(/^https?:\/\/[^/]+/, upstreamUrl.origin);
        }
    }
    const target = upstreamUrl
        ? { protocol: 'https:', host: upstreamUrl.hostname, port: upstreamUrl.port || 443, servername: upstreamUrl.hostname }
        : { host: '127.0.0.1', port: port + 1 };
    const upstream = (upstreamUrl ? https : http).request({ ...target, method: request.method, path: request.url, headers }, (reply) => {
        if (upstreamUrl) {
            // The app talks plain http to the proxy: keep its redirects here, and its cookies too,
            // which a Secure flag would keep off http.
            if (reply.headers.location?.startsWith(upstreamUrl.origin)) {
                reply.headers.location = reply.headers.location.slice(upstreamUrl.origin.length) || '/';
            }
            reply.headers['set-cookie'] &&= [reply.headers['set-cookie']].flat()
                .map((cookie) => cookie.replace(/;\s*secure/gi, '').replace(/;\s*(domain=[^;]*|partitioned)/gi, '').replace(/samesite=none/gi, 'SameSite=Lax'));
            delete reply.headers['strict-transport-security'];
        }
        // Behind a tunnel the server sees plain http and doesn't trust its X-Forwarded-Proto (Laravel
        // Cloud is trusted on its own), so it redirects to http://<public host>. A release build
        // won't load that; put back the https the app came in on.
        if (publicUrl && reply.headers.location?.startsWith(`http://${publicUrl.host}`)) {
            reply.headers.location = `https://${reply.headers.location.slice('http://'.length)}`;
        }
        for (const cookie of [reply.headers['set-cookie'] ?? []].flat()) {
            const [, name, value] = /^([^=]+)=([^;]*)/.exec(cookie) ?? [];
            if (value && /session|xsrf/i.test(name)) {
                secrets.add(value);
                secrets.add(decodeURIComponent(value));
            }
        }
        const html = (reply.headers['content-type'] ?? '').includes('text/html');
        if (html && request.method === 'GET') pageLoads.set(request.url, (pageLoads.get(request.url) ?? 0) + 1);
        if (!html) {
            response.writeHead(reply.statusCode, reply.headers);
            return reply.pipe(response);
        }
        const chunks = [];
        reply.on('data', (chunk) => chunks.push(chunk));
        reply.on('end', () => {
            const tag = `${rtl ? '<script>document.documentElement.dir = "rtl";</script>' : ''}<script src="/__lairport/driver.js"></script>`;
            let page = Buffer.concat(chunks).toString('utf8');
            if (upstreamUrl) {
                page = page.replaceAll(upstreamUrl.origin, '');
                if (request.method === 'GET') lastProps = pageProps(page);
            }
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
// Also on IPv6's loopback, where `localhost` can point, for the check that another origin can't
// call native code.
const proxy6 = http.createServer((request, response) => proxy.emit('request', request, response));
proxy6.on('error', () => {});
proxy6.listen(port, '::1');
// With TLS_CERT and TLS_KEY (PEM files), the proxy also answers HTTPS on --url's port, for a
// release build whose server.url names a host that resolves to 127.0.0.1, such as
// ci-device.lairport.app: adb reverse carries the device's 127.0.0.1 to this machine.
const tlsPort = publicUrl?.protocol === 'https:' && process.env.TLS_CERT ? Number(publicUrl.port || 443) : null;
if (tlsPort) {
    const secure = https.createServer({ cert: readFileSync(process.env.TLS_CERT), key: readFileSync(process.env.TLS_KEY) },
        (request, response) => proxy.emit('request', request, response));
    await new Promise((done) => secure.listen(tlsPort, '127.0.0.1', done));
}

async function waitFor(what, test, seconds) {
    const deadline = Date.now() + seconds * 1000;
    while (Date.now() < deadline) {
        if (await test()) return true;
        await sleep(1000);
    }
    log(`Timed out after ${seconds} s waiting for ${what}.`);
    return false;
}

// A deployed server may be asleep; the first request wakes it.
const up = await waitFor('the Laravel server', () => fetch(`${serverUrl}/up`).then((r) => r.ok, () => false), 300);
if (!up) {
    log(`The Laravel server never answered${server ? '; see server.log' : ` at ${serverUrl}`}.`);
    process.exit(1);
}
log(`The Laravel server answers at ${serverUrl}, behind the proxy on ${port}.`);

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
const appId = /\nid = "([^"]+)"/.exec(readFileSync(join(app, 'lairport.toml'), 'utf8'))?.[1];
let desktopApp;
let iosRtl = false;
let androidLog = '';
// Demo mode: a fixed clock, full battery and signal, and no notification icons. The status bar
// leaves it when the text size changes, so it's entered again after that.
function androidDemoMode() {
    const demo = (...extra) => adb('shell', 'am', 'broadcast', '-a', 'com.android.systemui.demo', '-e', 'command', ...extra);
    demo('enter');
    demo('clock', '-e', 'hhmm', '0941');
    demo('battery', '-e', 'level', '100', '-e', 'plugged', 'false');
    demo('network', '-e', 'wifi', 'show', '-e', 'level', '4');
    demo('network', '-e', 'mobile', 'show', '-e', 'level', '4', '-e', 'datatype', 'none');
    demo('notifications', '-e', 'visible', 'false');
}
const platforms = {
    android: {
        prepare() {
            adb('reverse', `tcp:${port}`, `tcp:${port}`);
            if (tlsPort) adb('reverse', `tcp:${tlsPort}`, `tcp:${tlsPort}`);
            adb('install', '-r', args.bundle);
            adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1');
            adb('shell', 'cmd', 'uimode', 'night', 'no');
            adb('shell', 'settings', 'put', 'global', 'sysui_demo_allowed', '1');
            androidDemoMode();
            // Show the on-screen keyboard even though the emulator has a hardware keyboard.
            adb('shell', 'settings', 'put', 'secure', 'show_ime_with_hard_keyboard', '1');
        },
        stop() {
            adb('shell', 'am', 'force-stop', appId);
        },
        link(url) {
            // The quotes reach the device's shell, which would otherwise cut the link at `&`.
            adb('shell', 'am', 'start', '-W', '-a', 'android.intent.action.VIEW', '-d', `'${url}'`, appId);
        },
        textSize(large) {
            adb('shell', 'settings', 'put', 'system', 'font_scale', large ? '1.3' : '1.0');
            spawnSync(process.execPath, ['-e', 'setTimeout(() => {}, 1500)']);
            androidDemoMode();
        },
        rtl(on) {
            // The app in Arabic, as Settings › System › App languages sets it (Android 13 and later).
            adb('shell', 'cmd', 'locale', 'set-app-locales', appId, '--locales', on ? 'ar' : 'en-US');
        },
        keyboard(open) {
            if (!open) return adb('shell', 'input', 'keyevent', 'KEYCODE_BACK');
            // The test page's field fills the bottom of the screen.
            const [, width, height] = /(\d+)x(\d+)/.exec(adb('shell', 'wm', 'size').stdout.trim().split('\n').at(-1)) ?? [];
            adb('shell', 'input', 'tap', String(width >> 1), String(Math.round(height * 0.9)));
        },
        logs() {
            return androidLog + (adb('logcat', '-d').stdout ?? '');
        },
        // Why the app is no longer on screen, from logcat, or null while it is.
        leftApp() {
            const resumed = /(?:topResumedActivity|mResumedActivity)[^\n]*/.exec(adb('shell', 'dumpsys', 'activity', 'activities').stdout ?? '')?.[0];
            if (!resumed || resumed.includes(`${appId}/`)) return null;
            const id = appId.replace(/\./g, '\\.');
            const why = new RegExp(`[^\\n]*(?:Killing \\d+:${id}/|Process ${id} \\(pid \\d+\\) has died|FATAL EXCEPTION|ANR in ${id})[^\\n]*`, 'g');
            return [...(adb('logcat', '-d').stdout ?? '').matchAll(why)].at(-1)?.[0].trim() ?? `${resumed.trim()} is on screen instead`;
        },
        launch() {
            // Keep the log from before a relaunch, so a crash that made one is still in logcat.txt.
            androidLog += adb('logcat', '-d').stdout ?? '';
            adb('logcat', '-c');
            if (!adb('shell', 'pm', 'path', appId).stdout?.includes('package:')) throw new Error(`${appId} isn't installed on the emulator.`);
            adb('shell', 'monkey', '-p', appId, '-c', 'android.intent.category.LAUNCHER', '1');
        },
        dark(on) {
            adb('shell', 'cmd', 'uimode', 'night', on ? 'yes' : 'no');
        },
        // Android makes the activity again for a change the app doesn't take itself, such as a
        // theme overlay turned on after boot. A display cutout overlay is one.
        recreate(on) {
            adb('shell', 'cmd', 'overlay', on ? 'enable' : 'disable', 'com.android.internal.display.cutout.emulation.corner');
        },
        // The text of the native screen, which a uiautomator dump lists under its ComposeView.
        nativeText() {
            adb('shell', 'uiautomator', 'dump', '/sdcard/ui.xml');
            const ui = adb('shell', 'cat', '/sdcard/ui.xml').stdout ?? '';
            const texts = [];
            let depth = 0;
            for (const [tag] of ui.matchAll(/<\/node>|<node [^>]*>/g)) {
                if (tag === '</node>') {
                    if (depth) depth--;
                    continue;
                }
                if (depth || tag.includes('class="androidx.compose.ui.platform.ComposeView"')) {
                    const text = /\btext="([^"]+)"/.exec(tag)?.[1];
                    if (text) texts.push(text);
                    if (!tag.endsWith('/>')) depth++;
                }
            }
            return texts.join(' | ');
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
            writeFileSync(join(out, 'logcat.txt'), androidLog + (adb('logcat', '-d').stdout ?? ''));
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
            // Right to left needs the app started with these arguments.
            simctl('launch', 'booted', appId, ...(iosRtl ? ['-AppleTextDirection', 'YES', '-NSForceRightToLeftWritingDirection', 'YES'] : []));
        },
        stop() {
            simctl('terminate', 'booted', appId);
        },
        // The text of the native screen: the app's accessibility tree, which leaves out the page
        // under a screen, so it lists the screen's labels and field values and the native chrome.
        nativeText() {
            const booted = JSON.parse(simctl('list', 'devices', 'booted', '--json').stdout || '{}');
            const udid = Object.values(booted.devices ?? {}).flat()[0]?.udid;
            const described = run('axe', ['describe-ui', '--udid', udid], { allowFailure: true });
            if (!described.stdout) log(`axe describe-ui: ${(described.stderr || described.error?.message || 'no output').trim()}`);
            const ui = described.stdout || '[]';
            const texts = [];
            const walk = (node) => {
                for (const text of [node.AXLabel, node.AXValue]) if (typeof text === 'string' && text) texts.push(text);
                (node.children ?? []).forEach(walk);
            };
            [JSON.parse(ui)].flat().forEach(walk);
            return texts.join(' | ');
        },
        link(url) {
            simctl('openurl', 'booted', url);
            // iOS asks "Open in “App”?" before a link from outside any app opens one with a custom
            // scheme. Tap Open, as a person would; AXe works the simulator's accessibility tree.
            const booted = JSON.parse(simctl('list', 'devices', 'booted', '--json').stdout || '{}');
            const udid = Object.values(booted.devices ?? {}).flat()[0]?.udid;
            const tapped = run('axe', ['tap', '--label', 'Open', '--wait-timeout', '8', '--udid', udid], { allowFailure: true });
            if (tapped.status !== 0) log(`No "Open in" alert to tap: ${(tapped.stderr || tapped.stdout || tapped.error?.message || '').trim()}`);
        },
        textSize(large) {
            simctl('ui', 'booted', 'content_size', large ? 'extra-extra-large' : 'large');
        },
        rtl(on) {
            iosRtl = on;
        },
        logs() {
            const name = args.bundle.replace(/\/$/, '').split('/').at(-1).replace(/\.app$/, '');
            return run('xcrun', ['simctl', 'spawn', 'booted', 'log', 'show', '--last', '30m', '--style', 'compact',
                '--predicate', `process CONTAINS "WebContent" OR process == "${name}"`], { allowFailure: true }).stdout ?? '';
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
        logs() {
            return existsSync(join(out, 'app.log')) ? readFileSync(join(out, 'app.log'), 'utf8') : '';
        },
        finish() {
            rmSync(join(out, 'raw.png'), { force: true });
        },
    };
}
// The release APK Lairport Cloud built, on the same emulator.
platforms['android-cloud'] = platforms.android;
const device = platforms[platform];
if (!device) {
    log(`No support for ${platform} yet.`);
    process.exit(2);
}

// Against a deployed server, the same device's screens are listed apart, as <platform>-server.
const results = { kit: args.kit, platform: upstreamUrl ? `${platform}-server` : platform, commit: process.env.GITHUB_SHA ?? '', screens: [], checks: [] };
// The app's own deep link scheme, from lairport.toml, which make-app sets.
const scheme = /\nschemes = \["([^"]+)"/.exec(readFileSync(join(app, 'lairport.toml'), 'utf8'))?.[1];
const check = (label, ok, expected, got) => {
    results.checks.push({ label, status: ok ? 'pass' : 'fail', expected, got });
    log(`${label}: ${ok ? 'pass' : 'fail'} (expected ${expected}, got ${got})`);
};
// The pages visited since the app last launched, which build each tab's history and its Back.
const visited = [];
async function relaunch() {
    visited.length = 0;
    device.stop?.();
    await sleep(1000);
    const after = reports.length;
    device.launch();
    return nextReport(after, 240);
}
const plan = plans[args.kit] ?? plans.default;
let clickError = null;

async function screen(step, landed) {
    const entry = { name: step.screen, label: step.label, path: landed?.path ?? null, expected: step.path ?? null };
    try {
        // The native header and tab bar update after the page; give them a moment.
        await sleep(1500);
        const raw = device.screenshot();
        writeFileSync(join(out, `${step.screen}.full.png`), raw);
        Object.assign(entry, await compare(raw, join(references, `${step.screen}.png`), out, step.screen, step.tolerance));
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
    // One step of the plan; a step a platform skips returns early.
    const runStep = async (step) => {
        if (step.dark !== undefined) {
            dark = step.dark;
            device.dark?.(dark);
            await sleep(1500);
            return;
        }
        if (dark && !device.dark) return;
        if (step.phone && platform.startsWith('desktop')) return;
        if (step.debug && platform === 'android-cloud') return;
        if (step.upstream && !upstreamUrl) return;
        if (step.textSize !== undefined) {
            if (!device.textSize) return;
            device.textSize(step.textSize);
            await sleep(1500);
            return;
        }
        if (step.rtl !== undefined) {
            // Every page gets dir="rtl" from the proxy; the phones also flip their native views,
            // which needs a fresh launch.
            rtl = step.rtl;
            if (device.rtl) {
                device.rtl(rtl);
                landed = await relaunch();
            }
            return;
        }
        if (step.link) {
            if (!device.link || !scheme) return;
            if (step.cold) {
                device.stop();
                visited.length = 0;
            }
            await sleep(1000);
            const key = `${step.expectPath}${step.expectSearch}`;
            const loadsBefore = pageLoads.get(key) ?? 0;
            const after = reports.length;
            device.link(`${scheme}://${step.link}`);
            await nextReport(after, 240);
            // Long enough for a second delivery of the same link to show up.
            await sleep(4000);
            landed = reports.slice(after).filter((report) => report.type === 'ready').at(-1) ?? landed;
            const loads = (pageLoads.get(key) ?? 0) - loadsBefore;
            check(step.label, landed?.path === step.expectPath && landed?.search === step.expectSearch && loads === 1,
                `${key}, loaded once`, `${landed?.path}${landed?.search ?? ''}, loaded ${loads} times`);
            return;
        }
        if (step.keyboard !== undefined) {
            if (!device.keyboard) return;
            device.keyboard(step.keyboard);
            await sleep(2500);
            return;
        }
        if (step.invoke) {
            const reply = await command({ type: 'invoke', command: step.invoke });
            check(step.label, reply?.type === 'invoked' && reply.ok === step.allowed,
                step.allowed ? 'the command answers' : 'the command is refused', reply ? `${reply.ok ? 'answered' : 'refused'}: ${reply.message}` : 'no reply');
            return;
        }
        if (step.measure) {
            if (step.measure === 'keyboard' && !device.keyboard) return;
            const reply = await command({ type: 'measure' });
            const m = reply?.type === 'measured' ? JSON.parse(reply.message) : null;
            const ok = !m ? false : step.measure === 'keyboard'
                ? m.focused === 'TEXTAREA' && m.focusedBottom <= m.visualHeight + 1 && m.visualHeight < m.vh
                : m.vh > 0 && m.innerHeight > 0 && Math.abs(m.vh - m.innerHeight) <= m.innerHeight * 0.25;
            check(step.label, ok, step.measure === 'keyboard' ? 'the focused field above the keyboard' : '100vh about the window height', reply?.message ?? 'no reply');
            if (step.screen) await screen(step, landed);
            return;
        }
        if (step.recreate) {
            if (!device.recreate) return;
            // On, then off again: each makes the activity again, and its new WebView loads a page.
            for (const on of [true, false]) {
                const after = reports.length;
                device.recreate(on);
                await nextReport(after, 60);
            }
        }
        if (step.secrets) {
            const text = device.logs?.() ?? '';
            const found = [...secrets].filter((value) => value.length >= 16 && text.includes(value));
            check(step.label, secrets.size > 0 && found.length === 0, `none of ${secrets.size} cookie values in ${text.length} bytes of log`,
                found.length ? `${found.length} found` : secrets.size ? 'none found' : 'no cookies were handed out to look for');
            return;
        }
        if (step.visit) {
            const path = step.visit.replace('{other}', `http://localhost:${port}`).replace('{app}', appUrl);
            visited.push(path);
            landed = await command({ type: 'visit', path });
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
        if (step.click) {
            landed = await command({ type: 'click', text: step.click });
            clickError = landed?.type === 'error' ? landed.message : null;
        }
        // A page the app must reach after the last click, which must itself have worked.
        if (step.visit && step.expectPath) {
            check(step.label, !clickError && landed?.path === step.expectPath, step.expectPath, clickError ?? landed?.path ?? 'no page');
        }
        if (step.native && device.nativeText) {
            // Compose draws a moment after the page, and the simulator's accessibility tree can
            // come back empty while it settles, so read it a few times before failing.
            let text = '';
            for (let tries = 0; tries < 5 && !text.includes(step.native); tries++) {
                await sleep(1500);
                text = device.nativeText();
            }
            check(step.label, text.includes(step.native), `${step.native} on the native screen`, text || 'no native screen');
        }
        if (step.fill) landed = await command({ type: 'fill', fields: step.fill, submit: step.submit, stay: step.stay });
        if (step.sql && !upstreamUrl) {
            const result = run('psql', [process.env.DATABASE_URL, '-c', step.sql], { allowFailure: true });
            log(`SQL: ${step.sql} → ${(result.stdout || result.stderr).trim()}`);
        }
        // A deployed server's database is out of reach: read what it stored from a page's props.
        if (step.query && upstreamUrl && step.page) {
            landed = await command({ type: 'visit', path: step.page.visit });
            const got = step.page.prop.split('.').reduce((value, key) => value?.[key], lastProps) ?? null;
            const status = got === step.page.equals ? 'pass' : 'fail';
            results.checks.push({ label: step.label, status, expected: String(step.page.equals), got: String(got) });
            log(`${step.label}: ${status} (expected ${step.page.equals}, got ${got})`);
        }
        // A check on what the server stored, such as a saved profile or a deleted account.
        if (step.query && !upstreamUrl) {
            const result = run('psql', [process.env.DATABASE_URL, '-tAc', step.query], { allowFailure: true });
            const got = (result.stdout || result.stderr).trim();
            const status = got === step.equals ? 'pass' : 'fail';
            results.checks.push({ label: step.label, status, expected: step.equals, got });
            log(`${step.label}: ${status} (expected ${step.equals}, got ${got})`);
        }
        if (step.screen) await screen(step, landed);
    };
    for (const step of plan) {
        const marks = [results.screens.length, results.checks.length, visited.length];
        await runStep(step);
        // An emulator can close the app under a step for reasons of its own, such as Google Play
        // services restarting, which takes every WebView app with it. Relaunch it and take the
        // step once more; an app that leaves again fails.
        const reason = device.leftApp?.();
        if (!reason) continue;
        const name = step.label ?? step.screen ?? step.visit ?? Object.keys(step).join(', ');
        results.screens.length = marks[0];
        results.checks.length = marks[1];
        (results.retries ??= []).push({ step: name, reason });
        log(`The app left the screen during "${name}": ${reason}. Relaunching it to take the step again.`);
        // The step expects the history of the pages before it, such as Settings' Back on its
        // Appearance page, so visit them again first.
        const before = visited.slice(0, marks[2]);
        landed = await relaunch();
        for (const path of before) {
            visited.push(path);
            landed = await command({ type: 'visit', path });
        }
        await runStep(step);
        const again = device.leftApp?.();
        if (again) {
            check(`The app stays open through "${name}"`, false, 'the app on screen', again);
            landed = await relaunch();
        }
    }
} catch (error) {
    log(`The check stopped: ${error.stack ?? error}`);
    results.error = String(error.message ?? error);
} finally {
    device.finish?.();
    stopTree(desktopApp);
    stopTree(server);
    device.textSize?.(false);
    if (rtl) device.rtl?.(false);
    proxy.close();
    proxy.closeAllConnections?.();
    proxy6.close();
}

writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2));
const failed = results.error || [...results.screens, ...results.checks].some((entry) => ['fail', 'error'].includes(entry.status));
log(failed ? 'Some screens failed.' : 'Every screen matches or is new.');
logFile.end();
process.exit(failed ? 1 : 0);
