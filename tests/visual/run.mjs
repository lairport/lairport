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
// android-previous checks an app from an earlier release against the pages of --app, as after a
// deploy: --bundle is that older APK. android-upgrade starts in the older APK, --previous, and
// installs --bundle over it part way, signed in. tests/starter-kits/upgrade-app makes --app for both.
//
// ios-ipad is the iOS app on an iPad, and ios-16.4 on that version of iOS. --simulator <udid> names the
// simulator, for when more than one is booted.
//
// --upstream https://<demo> puts a deployed copy of the kit behind the proxy instead of a local
// server, so the app signs in to and saves on a real server. There's no database to query, so the
// plan's SQL is skipped and each check on what the server stored reads the page instead.
//
// The app must be built and migrated, with DATABASE_URL set. The chrome app has no database, and
// takes no screenshots: it checks tabs, sheets, Back and pull to refresh, and what the app does while
// its server is away. Android needs a running emulator, iOS a booted simulator. Exits 1 when a
// screen differs from its reference or can't be taken; a screen without a reference yet is reported
// as new and doesn't fail the run.
//
// On Android the check changes a few of the device's settings, such as dark mode and the text
// size, and puts them back when it ends, also after an error or Ctrl+C.
//
// On a Wayland desktop, start the bus without the desktop's own variables. With them, the bus starts
// a second desktop portal, which connects to the real desktop and crashes when the bus ends:
//
//   env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE -u XDG_CURRENT_DESKTOP dbus-run-session -- node tests/visual/run.mjs ...
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync, createWriteStream } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { compare, middleColor } from './compare.mjs';
import { androidDriver, CUTOUT_OVERLAY, iosDriver, MESSAGE_TIME, saveAndroidSettings, savedPages } from './native-driver.mjs';
import { plans } from './plans.mjs';
import { startProxy } from './proxy.mjs';
import { endSessionBusWithCheck } from './session-bus.mjs';
import { linkTo, plain, recreateActivity, sameColor, serverCommand, stepsBefore, textGrew } from './runner.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const { values: args } = parseArgs({
    options: {
        platform: { type: 'string' },
        kit: { type: 'string' },
        app: { type: 'string' },
        bundle: { type: 'string' },
        // The older APK that android-upgrade starts in.
        previous: { type: 'string' },
        out: { type: 'string' },
        port: { type: 'string', default: '8000' },
        // The public address the app loads, such as a tunnel's, when it isn't the proxy's.
        url: { type: 'string' },
        // A deployed server to check against instead of the app's own.
        upstream: { type: 'string' },
        // The iOS simulator's ID.
        simulator: { type: 'string', default: 'booted' },
    },
});
for (const name of ['platform', 'kit', 'app', 'bundle', 'out']) {
    if (!args[name]) {
        console.error(`usage: run.mjs --platform <android|android-cloud|android-previous|android-upgrade|ios|ios-ipad|ios-<version>|desktop-macos|desktop-linux|desktop-windows> --kit <kit> --app <dir> --bundle <apk, .app, or binary> [--previous <apk>] --out <dir>`);
        process.exit(2);
    }
}

const platform = args.platform;
if ((platform === 'android-upgrade') !== Boolean(args.previous)) {
    console.error('android-upgrade needs the older APK as --previous <apk>, and no other platform takes one.');
    process.exit(2);
}
const app = resolve(args.app);
const out = resolve(args.out);
const port = Number(args.port);
// A cloud build is the release build of the same app, and an older app shows the same pages, so both
// must look like the emulator's.
const references = join(here, 'references', args.kit, platform.startsWith('android-') ? 'android' : platform);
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
const [serverProgram, serverArguments] = serverCommand(JSON.parse(readFileSync(join(app, 'package.json'), 'utf8')).scripts?.['dev:server'] ?? 'cargo run');
const server = upstreamUrl ? null : spawn(serverProgram, serverArguments, {
    cwd: app,
    env: { ...process.env, SERVER_HOST: '127.0.0.1', SERVER_PORT: String(port + 1), APP_URL: appUrl },
    detached: process.platform !== 'win32',
});
// `cargo run` and `npm run` start the server as their child, so stop the whole tree.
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
let desktopApp;
endSessionBusWithCheck();
process.on('exit', () => {
    stopTree(desktopApp);
    stopTree(server);
});
// Ctrl+C and a stopped job end the check through `exit` too, so what it started and changed is
// put back.
for (const [signal, code] of [['SIGINT', 130], ['SIGTERM', 143], ['SIGHUP', 129]]) process.on(signal, () => process.exit(code));
server?.on('error', (error) => {
    log(`The app's server didn't start: ${error.message}.`);
    process.exit(1);
});
server?.stdout.pipe(serverLog);
server?.stderr.pipe(serverLog);

// With TLS_CERT and TLS_KEY (PEM files), the proxy also answers HTTPS on --url's port, for a
// release build whose server.url names a host that resolves to 127.0.0.1, such as
// ci-device.lairport.app: adb reverse carries the device's 127.0.0.1 to this machine.
const tlsPort = publicUrl?.protocol === 'https:' && process.env.TLS_CERT ? Number(publicUrl.port || 443) : null;
const plan = plans[args.kit] ?? plans.default;
// A plan that takes the server away reaches its pages on a port of their own, after the server's.
const controlPort = plan.some((step) => step.server) ? port + 2 : null;
const proxy = await startProxy({
    port,
    serverPort: port + 1,
    publicUrl,
    upstreamUrl,
    where: plan.some((step) => step.at !== undefined),
    watchRejections: plan.some((step) => step.rejections),
    core: join(app, 'node_modules/@lairport/core/dist/index.js'),
    controlPort,
    tls: tlsPort && { port: tlsPort, cert: readFileSync(process.env.TLS_CERT), key: readFileSync(process.env.TLS_KEY) },
    log,
});
const { reports, secrets, pageLoads, nextReport } = proxy;
// A page that leaves for the offline page never reports.
const command = (body, leaves = false) => proxy.command(body, proxy.mode === 'up' && !leaves ? 60 : 5);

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

// Each platform's way to install, launch, switch to dark mode, and take a screenshot.
const adb = (...list) => run('adb', list, { allowFailure: true });
const simctl = (...list) => run('xcrun', ['simctl', ...list], { allowFailure: true });
const { simulator } = args;
const axe = (...list) => {
    const booted = JSON.parse(simctl('list', 'devices', 'booted', '--json').stdout || '{}');
    const udid = simulator === 'booted' ? Object.values(booted.devices ?? {}).flat()[0]?.udid : simulator;
    return run('axe', [...list, '--udid', udid], { allowFailure: true });
};
const appId = /\nid = "([^"]+)"/.exec(readFileSync(join(app, 'lairport.toml'), 'utf8'))?.[1];
const android = androidDriver({ adb, sleep });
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
        native: android,
        async prepare() {
            process.on('exit', saveAndroidSettings(adb, appId));
            adb('reverse', `tcp:${port}`, `tcp:${port}`);
            if (controlPort) adb('reverse', `tcp:${controlPort}`, `tcp:${controlPort}`);
            if (tlsPort) adb('reverse', `tcp:${tlsPort}`, `tcp:${tlsPort}`);
            adb('install', '-r', args.previous ?? args.bundle);
            adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1');
            adb('shell', 'cmd', 'uimode', 'night', 'no');
            adb('shell', 'settings', 'put', 'global', 'sysui_demo_allowed', '1');
            androidDemoMode();
            // Show the on-screen keyboard even though the emulator has a hardware keyboard.
            adb('shell', 'settings', 'put', 'secure', 'show_ime_with_hard_keyboard', '1');
            // The app's messages go after 3 seconds, and reading the screen can take as long.
            if (plan.some((step) => step.nativeBanner)) adb('shell', 'settings', 'put', 'secure', MESSAGE_TIME, '10000');
            // hide_error_dialogs stops new ones, but one from before it would cover the app.
            await this.closeDialogs();
        },
        stop() {
            adb('shell', 'am', 'force-stop', appId);
        },
        // Installs the app over the one that is there, as a store does while the app is off the
        // screen. Android refuses it when the two are signed with different keys.
        async installOver() {
            adb('shell', 'input', 'keyevent', 'KEYCODE_HOME');
            await sleep(2000);
            run('adb', ['install', '-r', args.bundle]);
        },
        // A connection to a port that `adb reverse` carries always opens, also with nothing behind
        // it, so a server that refuses connections must lose its port on the device too.
        port(open) {
            for (const carried of [port, tlsPort].filter(Boolean)) {
                if (open) adb('reverse', `tcp:${carried}`, `tcp:${carried}`);
                else adb('reverse', '--remove', `tcp:${carried}`);
            }
        },
        savedPages() {
            return savedPages(adb, appId);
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
            adb('shell', 'cmd', 'overlay', on ? 'enable' : 'disable', CUTOUT_OVERLAY);
        },
        capture() {
            return run('adb', ['exec-out', 'screencap', '-p'], { encoding: 'buffer' }).stdout;
        },
        // A loaded CI emulator shows "System UI isn't responding" and the like over the app; tap
        // Wait until it's gone.
        async closeDialogs() {
            for (let tries = 0; tries < 5; tries++) {
                const nodes = (await android.nodes(1)) ?? [];
                if (!nodes.some((node) => node.text.includes("isn't responding"))) break;
                log(`Dismissing a system "isn't responding" dialog.`);
                // The dialog can close on its own before the tap.
                if (nodes.some((node) => node.text === 'Wait')) await android.tap('Wait').catch(() => {});
                await sleep(1500);
            }
        },
        async screenshot() {
            await this.closeDialogs();
            return this.capture();
        },
        finish() {
            writeFileSync(join(out, 'logcat.txt'), androidLog + (adb('logcat', '-d').stdout ?? ''));
            adb('shell', 'am', 'force-stop', appId);
        },
    },
    ios: {
        native: iosDriver({ axe, sleep, log }),
        prepare() {
            if (!existsSync(args.bundle)) throw new Error(`No app at ${args.bundle}.`);
            simctl('status_bar', simulator, 'override', '--time', '9:41', '--dataNetwork', 'wifi', '--wifiMode', 'active', '--wifiBars', '3',
                '--cellularMode', 'active', '--cellularBars', '4', '--batteryState', 'charged', '--batteryLevel', '100');
            simctl('ui', simulator, 'appearance', 'light');
            simctl('install', simulator, args.bundle);
        },
        launch() {
            // Right to left needs the app started with these arguments.
            simctl('launch', simulator, appId, ...(iosRtl ? ['-AppleTextDirection', 'YES', '-NSForceRightToLeftWritingDirection', 'YES'] : []));
        },
        stop() {
            simctl('terminate', simulator, appId);
        },
        // iPadOS doesn't let an app that runs beside others lock its orientation, so the iPad turns
        // as a person turns it: from the Device menu of Simulator, which opens on this simulator.
        turn(orientation) {
            run('open', ['-a', 'Simulator', '--args', '-CurrentDeviceUDID', simulator]);
            const item = orientation === 'landscape' ? 'Rotate Left' : 'Rotate Right';
            const menu = `tell application "System Events" to tell process "Simulator" to click menu item "${item}" of menu "Device" of menu bar 1`;
            run('osascript', ['-e', 'tell application "Simulator" to activate', '-e', 'delay 2', '-e', menu]);
        },
        // From the `left` or `right` edge to the other side, with the mouse in Simulator's window,
        // since only that swipe starts a screen-edge gesture.
        edgeSwipe(side) {
            run('open', ['-a', 'Simulator', '--args', '-CurrentDeviceUDID', simulator]);
            run('osascript', ['-e', 'tell application "Simulator" to activate', '-e', 'delay 1']);
            run('swift', [join(here, 'edge-swipe.swift'), side]);
        },
        // iOS closes the app to install over it.
        installOver() {
            run('xcrun', ['simctl', 'install', simulator, args.bundle]);
        },
        link(url) {
            simctl('openurl', simulator, url);
            // iOS asks "Open in “App”?" before a link from outside any app opens one with a custom
            // scheme. Tap Open, as a person would; AXe works the simulator's accessibility tree.
            const tapped = axe('tap', '--label', 'Open', '--wait-timeout', '8');
            if (tapped.status !== 0) log(`No "Open in" alert to tap: ${(tapped.stderr || tapped.stdout || tapped.error?.message || '').trim()}`);
        },
        textSize(large) {
            simctl('ui', simulator, 'content_size', large ? 'extra-extra-large' : 'large');
        },
        rtl(on) {
            iosRtl = on;
        },
        logs() {
            const name = args.bundle.replace(/\/$/, '').split('/').at(-1).replace(/\.app$/, '');
            return run('xcrun', ['simctl', 'spawn', simulator, 'log', 'show', '--last', '30m', '--style', 'compact',
                '--predicate', `process CONTAINS "WebContent" OR process == "${name}"`], { allowFailure: true }).stdout ?? '';
        },
        dark(on) {
            simctl('ui', simulator, 'appearance', on ? 'dark' : 'light');
        },
        savedPages() {
            const data = run('xcrun', ['simctl', 'get_app_container', simulator, appId, 'data']).stdout.trim();
            const folder = join(data, 'Library/Application Support/lairport-pages');
            return existsSync(folder) ? readdirSync(folder).map((file) => JSON.parse(readFileSync(join(folder, file), 'utf8')).component) : [];
        },
        capture() {
            return this.screenshot();
        },
        screenshot() {
            const file = join(out, 'raw.png');
            simctl('io', simulator, 'screenshot', '--type=png', file);
            return readFileSync(file);
        },
        finish() {
            simctl('terminate', simulator, appId);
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
        stop() {
            stopTree(desktopApp);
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
// An app from an earlier release, and one that is upgraded.
platforms['android-previous'] = platforms.android;
platforms['android-upgrade'] = platforms.android;
const device = platform.startsWith('ios-') ? platforms.ios : platforms[platform];
if (!device) {
    log(`No support for ${platform} yet.`);
    process.exit(2);
}

// Against a deployed server, the same device's screens are listed apart, as <platform>-server.
const results = { kit: args.kit, platform: upstreamUrl ? `${platform}-server` : platform, commit: process.env.GITHUB_SHA ?? '', screens: [], checks: [] };
const lairportToml = readFileSync(join(app, 'lairport.toml'), 'utf8');
// The app's own deep link scheme, which make-app sets.
const scheme = /\nschemes = \["([^"]+)"/.exec(lairportToml)?.[1];
const check = (label, ok, expected, got) => {
    results.checks.push({ label, status: ok ? 'pass' : 'fail', expected, got });
    log(`${label}: ${ok ? 'pass' : 'fail'} (expected ${expected}, got ${got})`);
};
async function relaunch() {
    device.stop?.();
    await sleep(1000);
    const after = reports.length;
    device.launch();
    return nextReport(after, 240);
}
// Sends the emails that wait in the app's queue, which has no other worker here, and returns what the
// worker wrote. A new app logs its emails.
let mail = '';
const sendMail = () => new Promise((done) => {
    const worker = spawn('cargo', ['run', '-q', '--', 'queue:work', '--stop-when-empty'], { cwd: app, env: { ...process.env, APP_URL: appUrl } });
    let text = '';
    for (const stream of [worker.stdout, worker.stderr]) {
        stream.on('data', (chunk) => (text += chunk));
        stream.pipe(serverLog, { end: false });
    }
    worker.on('error', (error) => done(String(error)));
    worker.on('close', () => done(text));
});
let clickError = null;
async function setServer(mode) {
    device.port?.(mode !== 'stopped');
    await proxy.setServer(mode);
}

// How wide the first word of each screen's text was.
const words = new Map();
async function screen(step, landed) {
    const entry = { name: step.screen, label: step.label, path: landed?.path ?? null, expected: step.path ?? null };
    try {
        // The native header and tab bar update after the page; give them a moment.
        await sleep(1500);
        // Before the screenshot: a slow one holds up the page's reports to the proxy, and the last
        // one is then too old to count.
        words.set(step.screen, proxy.where()?.word ?? null);
        const raw = await device.screenshot();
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

// Checks where a step left the page, what the app shows around it, and how often it loaded in full.
async function checkShell(step, pageError, loaded, loadsBefore, reportsBefore, historyBefore) {
    // Long enough for a screen that should not draw to do so.
    if (step.drawn === 'web') await sleep(4000);
    if (step.loads !== undefined) {
        // The new page reports itself, which must not pass for the answer to a later command.
        if (step.loads > 0) await nextReport(reportsBefore, 30);
        // Long enough for a load too many to show up.
        await sleep(3000);
    }
    // Only a phone has a tab bar and names to read.
    const selects = device.native && step.nativeSelected !== undefined;
    const wanted = [step.at ?? "no page of the server's"];
    for (const [name, value] of Object.entries(step.typed ?? {})) wanted.push(`${name} holding ${value}`);
    if (step.pageText) wanted.push(`the text ${step.pageText}`);
    if (step.scrolled) wanted.push('scrolled down');
    if (step.drawn) wanted.push(`drawn by the ${step.drawn === 'web' ? 'web page' : 'native screen'}`);
    if (step.sameHistory) wanted.push(`a history of ${historyBefore}`);
    if (step.noFrame) wanted.push('no frame');
    if (step.wide !== undefined) wanted.push(step.wide ? 'wider than tall' : 'taller than wide');
    if (selects) wanted.push(step.nativeSelected === null ? 'no tab bar' : `under ${step.nativeSelected}`);
    if (step.nativeHidden) wanted.push(`without ${step.nativeHidden.join(', ')}`);
    if (step.loads !== undefined) wanted.push(`full loads: ${step.loads}`);

    let got = [];
    let ok = false;
    // The visit takes a moment. The first look waits too, so that a page that must stay has had time
    // to leave.
    for (let tries = 0; tries < 8 && !ok; tries++) {
        await sleep(2000);
        const where = proxy.where();
        got = [where?.at ?? 'no page'];
        ok = !pageError && (where ? plain(where.at) : null) === step.at;
        for (const [name, value] of Object.entries(step.typed ?? {})) {
            got.push(`${name} holding ${where?.typed?.[name] ?? 'nothing'}`);
            ok &&= where?.typed?.[name] === value;
        }
        if (step.pageText) {
            const showed = proxy.showed(step.pageText);
            got.push(`${showed ? 'the' : 'without the'} text ${step.pageText}`);
            ok &&= showed;
        }
        if (step.scrolled) {
            got.push(where?.scroll > 0 ? 'scrolled down' : 'at the top');
            ok &&= where?.scroll > 0;
        }
        if (step.drawn) {
            got.push(`drawn by the ${where?.drawn === 'web' ? 'web page' : where?.drawn === 'native' ? 'native screen' : 'offline page'}`);
            ok &&= where?.drawn === step.drawn;
        }
        if (step.sameHistory) {
            got.push(`a history of ${where?.history}`);
            // A browser keeps 50 pages, and a full history has the same length with a page more.
            ok &&= historyBefore < 50 && where?.history === historyBefore;
        }
        if (step.noFrame) {
            got.push(where?.frame === false ? 'no frame' : "a frame with the server's answer");
            ok &&= where?.frame === false;
        }
        if (step.wide !== undefined) {
            got.push(where?.wide ? 'wider than tall' : 'taller than wide');
            ok &&= where?.wide === step.wide;
        }
        if (selects) {
            const selected = await device.native.selected();
            got.push(selected === null ? 'a screen that could not be read' : selected.length ? `under ${selected.join(', ')}` : 'no tab bar');
            ok &&= selected !== null && (step.nativeSelected === null ? selected.length === 0 : selected.includes(step.nativeSelected));
        }
        if (step.nativeHidden) {
            const names = await device.native.names();
            const found = step.nativeHidden.filter((name) => names?.includes(name));
            got.push(names === null ? 'a screen that could not be read' : found.length ? `with ${found.join(', ')}` : `without ${step.nativeHidden.join(', ')}`);
            ok &&= names !== null && found.length === 0;
        }
        if (step.loads !== undefined) {
            got.push(`full loads: ${loaded() - loadsBefore}`);
            ok &&= loaded() - loadsBefore === step.loads;
        }
    }
    check(step.label, ok, wanted.join(', '), [pageError, ...got].filter(Boolean).join(', '));
}

try {
    await device.prepare();
    let after = reports.length;
    device.launch();
    let landed = await nextReport(after, 240);
    if (!landed) throw new Error('The app never loaded a page; see the platform log in the artifact.');
    log(`The app opened ${landed.path}.`);
    if (platform.startsWith('ios')) {
        const startPath = /\nstart_path = "([^"?]+)/.exec(lairportToml)?.[1] ?? '/';
        // Long enough for a second request to show up.
        await sleep(3000);
        const count = proxy.requestCount('GET', startPath);
        check('A cold start asks for the first page once', count === 1, `1 of GET ${startPath}`, String(count));
    }
    // Desktop apps follow the computer's appearance, which the check can't switch, so they skip
    // the dark screens.
    let dark = false;
    // The steps this run leaves out.
    const skips = (step) => (step.only && !platform.startsWith(step.only))
        || (dark && !device.dark && step.dark === undefined)
        || (step.needs && !existsSync(join(app, step.needs)))
        || (step.phone && platform.startsWith('desktop'))
        || (step.debug && platform === 'android-cloud')
        || (step.upstream && !upstreamUrl)
        || (step.local && upstreamUrl);
    // One step of the plan. One that needs what the platform doesn't have returns early.
    const runStep = async (step) => {
        const loaded = () => [...pageLoads.values()].reduce((sum, count) => sum + count, 0);
        const [loadsBefore, reportsBefore] = [loaded(), reports.length];
        const historyBefore = proxy.where()?.history;
        proxy.clearTexts();
        if (step.dark !== undefined) {
            dark = step.dark;
            device.dark?.(dark);
            await sleep(1500);
            return;
        }
        if (step.server) await setServer(step.server);
        if (step.restart) {
            device.stop();
            await sleep(1000);
            device.launch();
        }
        if (step.installOver) {
            await device.installOver();
            const after = reports.length;
            device.launch();
            landed = await nextReport(after, 240);
        }
        if (step.textSize !== undefined) {
            if (!device.textSize) return;
            device.textSize(step.textSize);
            await sleep(1500);
            return;
        }
        if (step.rtl !== undefined) {
            // Every page gets dir="rtl" from the proxy; the phones also flip their native views,
            // which needs a fresh launch.
            proxy.rtl = step.rtl;
            if (device.rtl) {
                device.rtl(proxy.rtl);
                landed = await relaunch();
            }
            return;
        }
        if (step.fault) {
            proxy.fault(step.fault);
            return;
        }
        if (step.faultClear) {
            proxy.clearFaults();
            return;
        }
        if (step.link) {
            if (!device.link || !scheme) return;
            if (step.cold) device.stop();
            await sleep(1000);
            const key = `${step.expectPath}${step.expectSearch}`;
            // The app can encode a character of the link that the plan writes as it is.
            const loadsOf = () => [...pageLoads].reduce((sum, [url, count]) => sum + (plain(url) === key ? count : 0), 0);
            const loadsBefore = loadsOf();
            const after = reports.length;
            device.link(`${scheme}://${step.link}`);
            await nextReport(after, 240);
            // Long enough for a second delivery of the same link to show up.
            await sleep(4000);
            landed = reports.slice(after).filter((report) => report.type === 'ready').at(-1) ?? landed;
            const loads = loadsOf() - loadsBefore;
            check(step.label, landed?.path === step.expectPath && plain(landed?.search ?? '') === step.expectSearch && loads === 1,
                `${key}, loaded once`, `${landed?.path}${landed?.search ?? ''}, loaded ${loads} times`);
            return;
        }
        if (step.keyboard !== undefined) {
            if (!device.keyboard) return;
            device.keyboard(step.keyboard);
            await sleep(2500);
            return;
        }
        if (step.rotate && platform === 'ios-ipad') {
            device.turn(step.rotate);
        } else if (step.rotate) {
            const reply = await command({ type: 'invoke', command: 'plugin:lairport|lock_orientation', args: { orientation: step.rotate } });
            if (!reply?.ok) check(step.label ?? `Turn the app to ${step.rotate}`, false, 'the app to turn', reply?.message ?? 'no reply');
        }
        if (step.rotate) {
            // The turn has an animation.
            await sleep(2500);
            if (step.screen) await screen(step, landed);
            return;
        }
        if (step.savedPages) {
            let pages = [];
            const same = () => [...new Set(pages)].sort().join(', ') === step.savedPages.join(', ');
            // The app writes and deletes them a moment after its page.
            for (let tries = 0; tries < 5 && (!tries || !same()); tries++) {
                await sleep(1500);
                pages = await device.savedPages();
            }
            check(step.label, same(), step.savedPages.join(', ') || 'none', pages.join(', ') || 'none');
            return;
        }
        if (step.paints) {
            const loadsOf = () => pageLoads.get(step.visit) ?? 0;
            const before = loadsOf();
            const visit = command({ type: 'visit', path: step.visit });
            for (let waited = 0; loadsOf() === before && waited < 30000; waited += 20) await sleep(20);
            await sleep(1000);
            const color = await middleColor(await device.capture());
            landed = await visit;
            check(step.label, loadsOf() > before && sameColor(color, step.paints), `${step.paints} in the middle of the screen a second after the page came`, color);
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
            if (!await recreateActivity(device, proxy)) {
                check(step.label, false, 'a page from each new activity', 'no page, so Android may not have made the activity again');
                return;
            }
        }
        if (step.rejections) {
            const { rejections } = proxy;
            check(step.label, rejections.length === 0, 'none', rejections.length ? rejections.join('; ') : 'none');
            return;
        }
        if (step.secrets) {
            const text = device.logs?.() ?? '';
            const found = [...secrets].filter((value) => value.length >= 16 && text.includes(value));
            check(step.label, secrets.size > 0 && found.length === 0, `none of ${secrets.size} cookie values in ${text.length} bytes of log`,
                found.length ? `${found.length} found` : secrets.size ? 'none found' : 'no cookies were handed out to look for');
            return;
        }
        if (step.visit) {
            let path = step.visit.replace('{other}', `http://localhost:${port}`).replace('{app}', appUrl);
            if (path.startsWith('{mailed}')) {
                const wanted = path.slice('{mailed}'.length);
                mail += await sendMail();
                path = linkTo(wanted, mail) ?? wanted;
            }
            landed = await command({ type: 'visit', path });
            // The simulator and emulator switch appearance a moment after asked; wait until the
            // page sees it, so a screenshot never shows the wrong mode.
            for (let tries = 0; device.dark && landed && step.screen && landed.dark !== dark && tries < 10; tries++) {
                await sleep(1500);
                landed = await command({ type: 'visit', path });
            }
            if (device.dark && landed && step.screen && landed.dark !== dark) {
                landed = { ...landed, wrongMode: true };
            }
        }
        if (step.click) {
            landed = await command({ type: 'click', text: step.click }, step.at === null);
            clickError = landed?.type === 'error' ? landed.message : null;
        }
        // A page the app must reach after the last click, which must itself have worked.
        if (step.visit && step.expectPath) {
            check(step.label, !clickError && landed?.path === step.expectPath, step.expectPath, clickError ?? landed?.path ?? 'no page');
        }
        if (device.native) {
            try {
                for (const [name, value] of Object.entries(step.nativeFill ?? {})) await device.native.fill(name, value);
                if (step.nativeScroll) await device.native.scrollTo(step.nativeScroll, { tappable: step.nativeScroll === step.nativeTap });
                if (step.nativeTap) await device.native.tap(step.nativeTap);
                if (step.nativeTapTwice) await device.native.tapTwice(step.nativeTapTwice);
                if (step.nativeMenu) await device.native.menu(step.nativeMenu);
                if (step.nativeBack) await device.native.back();
                if (step.nativePull) await device.native.pull();
                if (step.nativeSwipeDown) await device.native.swipeDown();
                if (step.nativeEdgeSwipe) device.edgeSwipe(step.nativeEdgeSwipe);
            } catch (error) {
                check(step.label ?? `Use ${step.nativeTap ?? step.nativeTapTwice ?? step.nativeScroll ?? step.nativeMenu ?? Object.keys(step.nativeFill ?? step).join(', ')} on the native screen`, false, 'the control to answer', error.message);
                return;
            }
            // A screen draws a moment after its page, and a form takes the server a moment, so read
            // it a few times before failing. Text that can't be read isn't gone.
            const reads = async (test, pause = 1500) => {
                let text = null;
                for (let tries = 0; tries < 10; tries++) {
                    await sleep(pause);
                    text = await device.native.text();
                    if (text !== null && test(text)) return [true, text];
                }
                return [false, text];
            };
            // First, because a message goes by itself.
            if (step.nativeBanner) {
                const [ok, text] = await reads((shown) => shown.includes(step.nativeBanner), 300);
                check(step.label, ok, `the message ${step.nativeBanner}`, text || 'no native screen');
            }
            if (step.nativeText) {
                const [ok, text] = await reads((shown) => shown.includes(step.nativeText));
                check(step.label, ok, `${step.nativeText} on the native screen`, text || 'no native screen');
            }
            if (step.nativeGone) {
                const [ok, text] = await reads((shown) => !shown.includes(step.nativeGone));
                check(step.label, ok, `no ${step.nativeGone} on the native screen`, text ?? 'a screen that could not be read');
            }
        }
        if (step.requests) {
            const { method, path, equals, sameKey } = step.requests;
            // Long enough for a request too many to show up.
            await sleep(3000);
            const count = proxy.requestCount(method, path);
            if (sameKey) {
                const keys = proxy.requestKeys(method, path);
                check(step.label, count > 1 && keys.length === 1 && keys[0] !== null, `one key for more than one ${method} ${path}`,
                    `${count} with ${keys.map((key) => key ?? 'no key').join(', ')}`);
            } else check(step.label, count === equals, `${equals} of ${method} ${path}`, String(count));
        }
        if (step.fill) {
            const filled = command({ type: 'fill', fields: step.fill, submit: step.submit, stay: step.stay });
            if (step.relaunch) {
                // As soon as the page is there, so nothing gets time to save the login later.
                for (let waited = 0; proxy.where()?.at !== step.at && waited < 30000; waited += 50) await sleep(50);
                const { at } = proxy.where() ?? {};
                if (at !== step.at) return check(step.label, false, `${step.at} before the app stops`, at ?? 'no page');
                landed = await relaunch();
            } else landed = await filled;
        }
        if (step.at !== undefined) await checkShell(step, (step.click || step.fill) && landed?.type === 'error' ? landed.message : null, loaded, loadsBefore, reportsBefore, historyBefore);
        if (step.sql && !upstreamUrl) {
            const result = run('psql', [process.env.DATABASE_URL, '-c', step.sql], { allowFailure: true });
            log(`SQL: ${step.sql} → ${(result.stdout || result.stderr).trim()}`);
        }
        // A deployed server's database is out of reach: read what it stored from a page's props.
        if (step.query && upstreamUrl && step.page) {
            landed = await command({ type: 'visit', path: step.page.visit });
            const got = step.page.prop.split('.').reduce((value, key) => value?.[key], proxy.lastProps) ?? null;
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
        // Only a phone has a text size to change. On an iPad only the header and the tab bar follow it,
        // because WebKit ignores `-webkit-text-size-adjust` there.
        if (step.textLargerThan && platform === 'ios-ipad') {
            log("Skipped: the page's text follows the text size. On an iPad WebKit keeps page text at its own size.");
        } else if (step.textLargerThan && device.textSize) {
            const [before, now] = [step.textLargerThan, step.screen].map((name) => words.get(name));
            check("The page's text follows the phone's text size", textGrew(before, now), `a word at least 1.15 times as wide as ${before ?? 'none'}`, String(now ?? 'none'));
        }
    };
    for (const [index, step] of plan.entries()) {
        if (skips(step)) continue;
        const marks = [results.screens.length, results.checks.length];
        const clickedBefore = clickError;
        await runStep(step);
        // An emulator can close the app under a step for reasons of its own, such as Google Play
        // services restarting, which takes every WebView app with it. Relaunch it and take the
        // step once more; an app that leaves again fails.
        const reason = device.leftApp?.();
        if (!reason) continue;
        const name = step.label ?? step.screen ?? step.visit ?? Object.keys(step).join(', ');
        (results.retries ??= []).push({ step: name, reason });
        log(`The app left the screen during "${name}": ${reason}. Relaunching it to take the step again.`);
        // The step expects the page and the history that the steps before it left. Their own checks
        // are done, so what they find now doesn't count.
        await setServer('up');
        landed = await relaunch();
        for (const before of stepsBefore(plan, index, skips)) await runStep(before);
        results.screens.length = marks[0];
        results.checks.length = marks[1];
        clickError = clickedBefore;
        log(`Taking "${name}" again.`);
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
    if (proxy.rtl) device.rtl?.(false);
    proxy.close();
}

writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2));
const failed = results.error || [...results.screens, ...results.checks].some((entry) => ['fail', 'error'].includes(entry.status));
log(failed ? 'Some screens failed.' : 'Every screen matches or is new.');
logFile.end();
process.exit(failed ? 1 : 0);
