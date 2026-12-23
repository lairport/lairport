// `lairport verify`: opens the app, visits its pages, and checks and screenshots each one. The CLI
// writes this file and driver.js next to each other and runs `node verify.mjs <settings.json>`.
// It reports progress as JSON lines on stdout and writes results.json to the output folder.
//
// The app loads its pages through a small proxy that adds driver.js to every page, as the
// screenshot check in tests/visual does, so the run can move from page to page and know when each
// has settled. Needs Node 22 or newer and nothing from npm.
import { spawn, spawnSync } from 'node:child_process';
import { createWriteStream, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const settings = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const { root, out, port, target, device } = settings;
// Read once and removed, so the server, the app, and Chrome don't inherit it.
const password = process.env.LAIRPORT_VERIFY_PASSWORD;
delete process.env.LAIRPORT_VERIFY_PASSWORD;
const appUrl = `http://127.0.0.1:${port}`;
const serverPort = port + 1;

const emit = (event, message, extra = {}) => process.stdout.write(`${JSON.stringify({ event, message, ...extra })}\n`);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const run = (program, args, options = {}) =>
    spawnSync(program, args, { encoding: options.encoding ?? 'utf8', maxBuffer: 64 * 1024 * 1024, cwd: root, ...options });
const tail = (file, lines = 25) => (existsSync(file) ? readFileSync(file, 'utf8').trimEnd().split('\n').slice(-lines).join('\n') : '');
const windows = process.platform === 'win32';

const children = [];
function start(name, program, args, env = {}) {
    const log = createWriteStream(join(out, `${name}.log`));
    const child = spawn(program, args, { cwd: root, env: { ...process.env, ...env }, detached: !windows });
    child.stdout.pipe(log);
    child.stderr.pipe(log);
    child.exited = new Promise((done) => child.on('exit', (code) => done(code ?? 1)));
    child.on('error', (error) => {
        child.failed = error.code === 'ENOENT' ? `\`${program}\` isn't installed or isn't on PATH.` : String(error);
        log.write(`${error}\n`);
    });
    children.push(child);
    return child;
}
// `cargo run`, `lairport dev`, and Tauri start children of their own, so stop the whole tree.
async function stop(child) {
    if (!child?.pid || child.exitCode !== null) return;
    if (windows) {
        spawnSync('taskkill', ['/T', '/F', '/PID', String(child.pid)]);
        return;
    }
    try {
        process.kill(child.pid, 'SIGINT');
    } catch {}
    if (await Promise.race([child.exited.then(() => true), sleep(15000).then(() => false)])) return;
    try {
        process.kill(-child.pid, 'SIGKILL');
    } catch {}
}

// An interrupt stops everything this run started. The run itself waits for that in `interrupted`,
// which never resolves, so it doesn't report the stopped server as a failure or exit first.
let interrupted = null;
async function interrupt() {
    while (children.length) await Promise.all(children.splice(0).map(stop));
    userWindow?.();
    rmSync(join(out, 'chrome-profile'), { recursive: true, force: true });
    process.exit(130);
}
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => (interrupted ??= interrupt()));

// Builds the assets without blocking, so an interrupt can stop the build too.
async function buildAssets() {
    const build = spawn(settings.packageManager, ['run', 'build'], { cwd: root, shell: windows, detached: !windows, stdio: ['ignore', 'pipe', 'pipe'] });
    build.exited = new Promise((done) => build.on('exit', done));
    children.push(build);
    let output = '';
    for (const stream of [build.stdout, build.stderr]) stream.setEncoding('utf8').on('data', (text) => (output += text));
    const status = await new Promise((done) => {
        build.on('error', (error) => {
            output += `${error}\n`;
            done(1);
        });
        build.on('close', (code) => done(code ?? 1));
    });
    writeFileSync(join(out, 'build.log'), output);
    return status;
}

const results = { ok: false, target, device, url: appUrl, out, pages: [], problems: [], logs: {} };
const problem = (level, message) => {
    results.problems.push({ level, message });
    emit(level, message);
};

// The proxy: commands for driver.js, its reports, and every other request passed to the server.
const driver = readFileSync(join(here, 'driver.js'), 'utf8');
const reports = [];
const commands = [];
let waiting = [];
let currentPage = null;
let reportArrived = () => {};
// Every page and Inertia response, so a visit can be matched with the status the server gave it.
const responses = [];

function deliver() {
    const index = waiting.findIndex((poll) => poll.page === currentPage);
    if (commands.length && index >= 0) {
        const [{ response }] = waiting.splice(index, 1);
        response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(commands.shift()));
    }
}

const proxy = http.createServer((request, response) => {
    if (request.url === '/__lairport/driver.js') {
        return response.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(driver);
    }
    if (request.url.startsWith('/__lairport/next')) {
        const poll = { page: new URL(request.url, appUrl).searchParams.get('page'), response };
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
            reportArrived();
            response.writeHead(204).end();
            deliver();
        });
        return;
    }
    const headers = { ...request.headers };
    delete headers['accept-encoding'];
    const upstream = http.request({ host: '127.0.0.1', port: serverPort, method: request.method, path: request.url, headers }, (reply) => {
        const html = (reply.headers['content-type'] ?? '').includes('text/html');
        if (request.method === 'GET' || html || request.headers['x-inertia']) {
            responses.push({ method: request.method, path: request.url, status: reply.statusCode, location: reply.headers.location ?? null });
        }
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
    upstream.on('error', (error) => {
        responses.push({ method: request.method, path: request.url, status: 502, location: null });
        response.writeHead(502).end(String(error));
    });
    request.pipe(upstream);
});

async function nextReport(after, seconds, giveUp = () => false) {
    const deadline = Date.now() + seconds * 1000;
    while (reports.length <= after && Date.now() < deadline && !giveUp()) {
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

// A connection to one of Chrome's tabs over the DevTools protocol.
async function devtools(url) {
    const socket = new WebSocket(url);
    await new Promise((done, fail) => {
        socket.onopen = done;
        socket.onerror = () => fail(new Error("Couldn't connect to Chrome."));
    });
    const pending = new Map();
    let id = 0;
    socket.onmessage = (message) => {
        const reply = JSON.parse(message.data);
        pending.get(reply.id)?.(reply);
        pending.delete(reply.id);
    };
    return (method, params = {}) =>
        new Promise((done) => {
            pending.set(++id, done);
            socket.send(JSON.stringify({ id, method, params }));
        });
}

// What the Android app draws around a page: the status bar, the header when `[header]` is on
// and the page's rules keep it, the tab bar on pages under a tab, and the navigation bar. The
// page gets the height left between them, as it does in the app.
const PHONE = { width: 390, height: 844, statusBar: 24, header: 56, tabBar: 80, navigationBar: 24 };
function layout(path) {
    const native = settings.nativeChrome;
    const rule = {};
    for (const { patterns, properties } of settings.rules) {
        const matches = patterns.some((pattern) => {
            try {
                return new RegExp(pattern).test(path);
            } catch {
                return false;
            }
        });
        if (matches) Object.assign(rule, properties);
    }
    const modal = rule.presentation === 'modal';
    // The tab whose path is the longest prefix of the page's, as the app picks it.
    const tab = native.tabs
        .map((tab, index) => ({ ...tab, index }))
        .filter((tab) => parameters(tab.path, path))
        .sort((a, b) => b.path.length - a.path.length)[0];
    const header = native.header && rule.header !== false;
    const tabBar = Boolean(tab) && !modal;
    const height = PHONE.height - PHONE.statusBar - PHONE.navigationBar - (header ? PHONE.header : 0) - (tabBar ? PHONE.tabBar : 0);
    const root = path === settings.startPath || native.tabs.some((other) => parameters(other.path, path) && segments(other.path).length === segments(path).length);
    return { key: `${header}-${tabBar}`, header, tabBar, tab: tab?.index ?? null, modal, back: !root, height };
}

const segments = (path) => path.split('/').filter(Boolean);

// The values a tab's path takes from a page under it, such as { household: 'sunny-house' } for
// /{household}/lists and /sunny-house/lists/7, or null when the page isn't under it, as the app
// matches them.
function parameters(pattern, path) {
    const [want, have] = [segments(pattern), segments(path)];
    if (want.length > have.length) return null;
    const values = {};
    for (const [index, part] of want.entries()) {
        const name = /^\{(\w+)\}$/.exec(part)?.[1];
        if (name) values[name] = have[index];
        else if (part !== have[index]) return null;
    }
    return values;
}

// Route parameters from the pages visited so far, which fill tab paths such as /{household}/lists.
const routeValues = {};
const learn = (path) => (settings.nativeChrome?.tabs ?? []).forEach((tab) => Object.assign(routeValues, parameters(tab.path, path ?? '') ?? {}));
const filled = (path) => path.replace(/\{(\w+)\}/g, (match, name) => routeValues[name] ?? match);

const hex = (color) => [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
// Relative luminance, from 0 for black to 1 for white.
const luminance = (rgb) => {
    const [r, g, b] = rgb.map((v) => v / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

const escape = (text) => String(text ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const icon = (path, size = 24) => `<svg viewBox="0 -960 960 960" width="${size}" height="${size}" fill="currentColor"><path d="${path}"/></svg>`;
const ICONS = {
    back: 'M313-440l224 224-57 56-320-320 320-320 57 56-224 224h487v80H313Z',
    close: 'm256-200-56-56 224-224-224-224 56-56 224 224 224-224 56 56-224 224 224 224-56 56-224-224-224 224Z',
    more: 'M480-160q-33 0-56.5-23.5T400-240q0-33 23.5-56.5T480-320q33 0 56.5 23.5T560-240q0 33-23.5 56.5T480-160Zm0-240q-33 0-56.5-23.5T400-480q0-33 23.5-56.5T480-560q33 0 56.5 23.5T560-480q0 33-23.5 56.5T480-400Zm0-240q-33 0-56.5-23.5T400-720q0-33 23.5-56.5T480-800q33 0 56.5 23.5T560-720q0 33-23.5 56.5T480-640Z',
};

// The page's screenshot inside a stand-in for the app's native chrome.
function frameHtml(png, place, title, dark) {
    const native = settings.nativeChrome;
    const { background, text } = dark ? native.dark : native.light;
    const line = `color-mix(in srgb, ${text} 12%, transparent)`;
    const header = place.header
        ? `<div style="height:${PHONE.header}px;display:flex;align-items:center;gap:4px;padding:0 4px;border-bottom:1px solid ${line}">
            <div style="width:48px;height:48px;display:grid;place-items:center">${place.modal ? icon(ICONS.close) : place.back ? icon(ICONS.back) : ''}</div>
            <div style="flex:1;font-size:20px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${escape(title)}</div>
            <div style="width:48px;height:48px;display:grid;place-items:center">${native.menu ? icon(ICONS.more) : ''}</div>
        </div>`
        : '';
    const tabs = place.tabBar
        ? `<div style="height:${PHONE.tabBar}px;display:flex;border-top:1px solid ${line}">${native.tabs
              .map(
                  (tab, index) => `<div style="flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:4px;font-size:12px;font-weight:${index === place.tab ? 600 : 500};opacity:${index === place.tab ? 1 : 0.7}">
                    <div style="width:64px;height:32px;border-radius:16px;display:grid;place-items:center;background:${index === place.tab ? line : 'transparent'}">${tab.icon ? icon(tab.icon) : ''}</div>
                    <div>${escape(tab.title)}</div>
                </div>`,
              )
              .join('')}</div>`
        : '';
    return `<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1"></head><body style="margin:0;width:${PHONE.width}px;height:${PHONE.height}px;display:flex;flex-direction:column;overflow:hidden;background:${background};color:${text};font-family:Roboto,system-ui,sans-serif">
        <div style="height:${PHONE.statusBar}px;display:flex;align-items:center;padding:0 20px;font-size:13px;font-weight:500">9:41</div>
        ${header}
        <img src="data:image/png;base64,${png.toString('base64')}" style="display:block;width:${PHONE.width}px;height:${place.height}px">
        ${tabs}
        <div style="height:${PHONE.navigationBar}px;display:grid;place-items:center"><div style="width:108px;height:4px;border-radius:2px;background:${text};opacity:.4"></div></div>
    </body></html>`;
}

// Chrome, driven over the DevTools protocol, as a phone with touch and the app's user agent. Each
// page gets the room the app's native chrome leaves it, and its screenshot shows that chrome
// around it, unless --bare.
async function browser() {
    const profile = join(out, 'chrome-profile');
    rmSync(profile, { recursive: true, force: true });
    const args = [
        '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run',
        '--no-default-browser-check', '--hide-scrollbars', `--window-size=${PHONE.width},${PHONE.height}`, 'about:blank',
    ];
    if (process.getuid?.() === 0) args.unshift('--no-sandbox');
    const chrome = spawn(settings.chrome, args, { stdio: 'ignore', detached: !windows });
    chrome.exited = new Promise((done) => chrome.on('exit', done));
    children.push(chrome);
    let debugPort;
    for (let tries = 0; tries < 100 && !debugPort; tries++) {
        await sleep(200);
        if (existsSync(join(profile, 'DevToolsActivePort'))) debugPort = readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0];
    }
    if (!debugPort) throw new Error(`Chrome at ${settings.chrome} didn't start.`);
    const tabs = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
    const send = await devtools(tabs.find((tab) => tab.type === 'page').webSocketDebuggerUrl);
    // A second tab draws the frame around each screenshot.
    const frameTab = await (await fetch(`http://127.0.0.1:${debugPort}/json/new?about:blank`, { method: 'PUT' })).json();
    const frame = await devtools(frameTab.webSocketDebuggerUrl);
    await send('Page.bringToFront');
    await frame('Emulation.setDeviceMetricsOverride', { width: PHONE.width, height: PHONE.height, deviceScaleFactor: 3, mobile: true });
    await frame('Page.enable');
    const frameId = (await frame('Page.getFrameTree')).result.frameTree.frame.id;

    let place = null;
    let dark = false;
    const fit = async (path) => {
        const next = layout(path);
        if (place?.height === next.height) return (place = next);
        place = next;
        await send('Emulation.setDeviceMetricsOverride', { width: PHONE.width, height: place.height, deviceScaleFactor: 3, mobile: true });
        // Let the page lay itself out at its new height.
        await sleep(500);
    };
    await fit(settings.startPath);
    await send('Emulation.setUserAgentOverride', { userAgent: settings.userAgent });
    await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    return {
        launch: () => send('Page.navigate', { url: `${appUrl}${settings.startPath}` }),
        fit,
        screenshot: async ({ path, title } = {}) => {
            if (path) await fit(path);
            const png = Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64');
            if (settings.bare) return png;
            await frame('Page.setDocumentContent', { frameId, html: frameHtml(png, place, title, dark) });
            await frame('Runtime.evaluate', { expression: 'document.images[0].decode()', awaitPromise: true });
            return Buffer.from((await frame('Page.captureScreenshot', { format: 'png' })).result.data, 'base64');
        },
        dark: (on) => {
            dark = on;
            return send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: on ? 'dark' : 'light' }] });
        },
        process: chrome,
    };
}

// Each target's way to open the app, take a screenshot, switch to dark mode, and read its log.
const adb = (...args) => run(settings.adb, ['-s', device.id, ...args]);
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const simctl = (...args) => run(settings.xcrun, ['simctl', ...args]);
// The desktop app's own window, and nothing else on screen: other apps' windows and notifications
// must never end up in a screenshot. macOS and Windows draw the window's own content, even when
// it is covered. Wayland and X11 can only copy what is on screen, so the app's window is brought to
// the front and checked to be the focused one first; when that can't be confirmed, no screenshot.
const macWindowId = `import CoreGraphics
let name = CommandLine.arguments[1]
let windows = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
// By title: in development the window's owner is the app's binary, such as native.
let mine = windows.filter { ($0[kCGWindowName as String] as? String) == name && ($0[kCGWindowLayer as String] as? Int) == 0 }
let area = { (w: [String: Any]) -> Double in let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]; return (b["Width"] ?? 0) * (b["Height"] ?? 0) }
if let w = mine.max(by: { area($0) < area($1) }), let id = w[kCGWindowNumber as String] as? Int { print(id) }
`;
function desktopScreenshot() {
    const file = join(out, 'screen.png');
    rmSync(file, { force: true });
    if (process.platform === 'darwin') {
        const script = join(out, 'window-id.swift');
        writeFileSync(script, macWindowId);
        const id = run('swift', [script, settings.appName]).stdout?.trim();
        rmSync(script, { force: true });
        if (!id) throw new Error(`No window called ${settings.appName} to capture. macOS shows window titles only to apps allowed to record the screen, so allow your terminal under System Settings, Privacy & Security, Screen Recording.`);
        // -l captures that window alone, even behind others; -o leaves out its shadow.
        run('screencapture', ['-x', '-o', `-l${id}`, file]);
    } else if (windows) {
        run('powershell', ['-NoProfile', '-NonInteractive', '-Command', `Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public struct RECT { public int Left, Top, Right, Bottom; }
public static class Win { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags); }
'@
[Win]::SetProcessDPIAware() | Out-Null
$p = Get-Process | Where-Object { $_.MainWindowTitle -eq '${settings.appName.replaceAll("'", "''")}' } | Select-Object -First 1
if (-not $p) { exit 1 }
$r = New-Object RECT; [Win]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
$bmp = New-Object System.Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
$g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
# 2 is PW_RENDERFULLCONTENT: the window's own drawing, WebView included, whatever covers it.
[Win]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
$bmp.Save('${file.replaceAll("'", "''")}', [System.Drawing.Imaging.ImageFormat]::Png)`]);
    } else if (process.env.WAYLAND_DISPLAY) {
        const box = frontWaylandWindow();
        run('grim', ['-g', `${box.x},${box.y} ${box.width}x${box.height}`, file]);
    } else {
        const window = run('xdotool', ['search', '--onlyvisible', '--name', `^${settings.appName}$`]).stdout?.trim().split('\n').filter(Boolean).at(-1);
        if (!window) throw new Error(`No window called ${settings.appName} on screen; verify finds it with xdotool.`);
        const before = run('xdotool', ['getactivewindow']).stdout?.trim();
        userWindow ??= () => before && run('xdotool', ['windowactivate', before]);
        run('xdotool', ['windowactivate', '--sync', window]);
        if (run('xdotool', ['getactivewindow']).stdout?.trim() !== window) {
            throw new Error(`${settings.appName}'s window couldn't be brought to the front, so no screenshot was taken.`);
        }
        run('import', ['-window', window, file]);
    }
    if (!existsSync(file)) throw new Error(`Could not capture ${settings.appName}'s window.`);
    const png = readFileSync(file);
    rmSync(file);
    return png;
}

// Gives focus back to the window the user had before verify brought the app to the front, so they
// end up on the workspace they were on.
let userWindow = null;

// Focuses a Hyprland window: with the dispatcher of a Lua config first, which Omarchy uses, then
// the classic one.
function hyprlandFocus(address) {
    if (!address) return;
    const lua = run('hyprctl', ['dispatch', `hl.dsp.focus({ window = "address:${address}" })`]);
    if (lua.status !== 0 || !lua.stdout?.trim().startsWith('ok')) run('hyprctl', ['dispatch', 'focuswindow', `address:${address}`]);
}

// Brings the app's window to the front on Hyprland or Sway and returns where it is, once the
// compositor confirms it is the focused window on a visible workspace.
function frontWaylandWindow() {
    const json = (program, args) => {
        const result = run(program, args);
        if (result.error || result.status !== 0) return null;
        try {
            return JSON.parse(result.stdout);
        } catch {
            return null;
        }
    };
    const refused = new Error(`${settings.appName}'s window couldn't be confirmed as the focused window on screen, so no screenshot was taken, to keep other apps out of it.`);
    const clients = json('hyprctl', ['clients', '-j']);
    if (clients) {
        const client = clients.find((entry) => entry.title === settings.appName);
        if (!client) throw new Error(`No window called ${settings.appName}; verify finds it with hyprctl.`);
        userWindow ??= hyprlandFocus.bind(null, json('hyprctl', ['activewindow', '-j'])?.address);
        hyprlandFocus(client.address);
        spawnSync(process.execPath, ['-e', 'setTimeout(() => {}, 500)']);
        const active = json('hyprctl', ['activewindow', '-j']);
        const monitors = json('hyprctl', ['monitors', '-j']) ?? [];
        const shown = monitors.some((monitor) => monitor.activeWorkspace?.id === active?.workspace?.id);
        if (active?.address !== client.address || !shown || active.fullscreen === 2) throw refused;
        return { x: active.at[0], y: active.at[1], width: active.size[0], height: active.size[1] };
    }
    const named = (node) => node.name === settings.appName && node.pid;
    const find = (tree) => {
        const nodes = [tree];
        while (nodes.length) {
            const node = nodes.pop();
            if (named(node)) return node;
            nodes.push(...(node.nodes ?? []), ...(node.floating_nodes ?? []));
        }
        return null;
    };
    const tree = json('swaymsg', ['-t', 'get_tree']);
    if (!tree) throw new Error('Capturing a window on Wayland needs Hyprland or Sway.');
    const node = find(tree);
    if (!node) throw new Error(`No window called ${settings.appName}; verify finds it with swaymsg.`);
    const focused = (tree) => {
        const nodes = [tree];
        while (nodes.length) {
            const node = nodes.pop();
            if (node.focused) return node;
            nodes.push(...(node.nodes ?? []), ...(node.floating_nodes ?? []));
        }
        return null;
    };
    const before = focused(tree)?.id;
    userWindow ??= () => before && run('swaymsg', [`[con_id=${before}]`, 'focus']);
    run('swaymsg', [`[con_id=${node.id}]`, 'focus']);
    spawnSync(process.execPath, ['-e', 'setTimeout(() => {}, 500)']);
    const now = find(json('swaymsg', ['-t', 'get_tree']) ?? {});
    if (!now?.focused || !now.visible) throw refused;
    return now.rect;
}
async function app() {
    if (target === 'browser') return browser();
    const args = ['dev', target, '--no-server', '--port', String(port)];
    if (target === 'android') args.push('--device', device.id);
    // `dev` opens a simulator on 127.0.0.1, where the proxy listens.
    if (target === 'ios') args.push('--device', device.name);
    const dev = start('dev', settings.lairport, args);
    return {
        launch() {},
        process: dev,
        screenshot() {
            // As bytes: decoded as text, every byte above 0x7F would be lost.
            if (target === 'android') return run(settings.adb, ['-s', device.id, 'exec-out', 'screencap', '-p'], { encoding: 'buffer' }).stdout;
            if (target === 'ios') {
                const file = join(out, 'screen.png');
                simctl('io', device.id, 'screenshot', '--type=png', file);
                const png = readFileSync(file);
                rmSync(file);
                return png;
            }
            return desktopScreenshot();
        },
        dark(on) {
            if (target === 'android') adb('shell', 'cmd', 'uimode', 'night', on ? 'yes' : 'no');
            if (target === 'ios') simctl('ui', device.id, 'appearance', on ? 'dark' : 'light');
        },
    };
}

const slug = (path) => path.replace(/^\/+|\/+$/g, '').replace(/[^a-zA-Z0-9]+/g, '-').toLowerCase() || 'home';
let screenshots = 0;
async function screenshot(opened, name, shown = {}) {
    // The native header and tab bar update after the page; give them a moment.
    await sleep(1500);
    const file = join(out, `${String(++screenshots).padStart(2, '0')}-${name}.png`);
    try {
        const png = await opened.screenshot(shown);
        if (!Buffer.isBuffer(png) || !png.subarray(0, 8).equals(PNG)) throw new Error('the capture is not a PNG');
        writeFileSync(file, png);
        return file;
    } catch (error) {
        problem('warn', `Couldn't take a screenshot of ${name}: ${error.message ?? error}`);
        return null;
    }
}

// Checks the page on screen after a visit to `path`, and screenshots it.
async function check(opened, path, landed, since, dark) {
    const page = { path, dark, landed: landed ? `${landed.path}${landed.search}` : null, title: landed?.title ?? null, status: null, screenshot: null, problems: [] };
    const say = (level, message) => page.problems.push({ level, message });
    if (!landed || landed.type !== 'ready') {
        say('fail', `${path} never finished loading${landed?.message ? `: ${landed.message}` : ''}.`);
        results.pages.push(page);
        return;
    }
    const pathname = new URL(path, appUrl).pathname;
    const response = responses.slice(since).find((entry) => new URL(entry.path, appUrl).pathname === pathname);
    // The status the page itself got, after any redirect.
    const final = responses.slice(since).filter((entry) => new URL(entry.path, appUrl).pathname === landed.path).at(-1);
    page.status = final?.status ?? response?.status ?? null;
    page.redirect = response && response.status >= 300 && response.status < 400 ? response.status : null;
    page.screenshot = await screenshot(opened, `${slug(path)}${dark ? '-dark' : ''}`, { path: landed.path, title: landed.title });
    if (response?.status >= 500) say('fail', `The server answered ${response.status} for ${path}. server.log in the output folder says why.`);
    else if (page.status >= 500) say('fail', `The server answered ${page.status} for ${path}. server.log in the output folder says why.`);
    else if (page.status === 404) say('fail', `The server has no page at ${path} (404).`);
    if (landed.path !== pathname) {
        const login = /login|sign-?in/.test(landed.path);
        if (login) say('warn', `${path} redirected to ${landed.path}.${settings.login ? '' : ' Pass --login with an account to check pages behind it.'}`);
        else say('info', `${path} redirected to ${landed.path}.`);
    }
    const inspected = await command({ type: 'inspect' });
    const facts = inspected?.type === 'inspected' ? JSON.parse(inspected.message) : null;
    if (facts) {
        page.title = facts.title;
        if (facts.errors.length) say('fail', `${facts.errors.length} JavaScript error${facts.errors.length === 1 ? '' : 's'}, the first: ${facts.errors[0].split('\n')[0]}`);
        if (facts.overflowX) say('warn', 'The page is wider than the screen and scrolls sideways.');
        if (facts.inertia && !('nativeProp' in facts)) say('warn', 'The page has no `native` prop. Share `native => lairport::Native::from(request)` from HandleInertiaRequests, so pages know they run in the app.');
        else if (target !== 'desktop' && facts.nativeProp && !facts.nativeProp.is_app) {
            say('warn', facts.serviceWorker
                ? "A service worker served this page, so the server never saw the app's user agent and sent the web version (the `native` prop says is_app is false). Register the service worker only outside the app: skip `navigator.serviceWorker.register()` when the `native` prop's is_app is true."
                : "The `native` prop says is_app is false, so the server didn't recognize the app's user agent.");
        } else if (target !== 'desktop' && facts.serviceWorker) {
            say('warn', "A service worker controls this page. In the app it can serve pages it cached for the browser, with the web header and navigation. Skip `navigator.serviceWorker.register()` when the `native` prop's is_app is true.");
        }
        // The page's own header, bottom navigation, or Back under the app's.
        const chrome = target === 'desktop' ? null : layout(landed.path);
        const list = (names) => names.map((name) => `"${name}"`).join(', ');
        if (chrome?.header && facts.headers?.length) say('warn', `The page draws its own header (${list(facts.headers)}) under the native one. Hide it when \`native.chrome.header\` is true, as with \`useNativeChrome()\`.`);
        if (chrome?.tabBar && facts.bottomBars?.length) say('warn', `The page draws its own bottom bar (${list(facts.bottomBars)}) above the native tab bar. Hide it when \`native.chrome.tabs\` is true, as with \`useNativeChrome()\`.`);
        // Dark native chrome over a page that stays light, as when the app has its own theme switch.
        const nativeDark = settings.nativeChrome?.dark?.background;
        if (dark && nativeDark && (chrome?.header || chrome?.tabBar) && facts.background && Math.abs(luminance(facts.background) - luminance(hex(nativeDark))) > 0.5) {
            say('warn', `In dark mode the app's header and tab bar are ${nativeDark}, but the page stays rgb(${facts.background.join(', ')}). Follow the phone's appearance with \`prefers-color-scheme\` or Tailwind's \`dark:\` variant, or set \`dark_background\` under \`[splash]\` to match the page.`);
        }
        if (chrome?.header && chrome.back && facts.backButtons?.length) say('warn', `The page has its own Back (${list(facts.backButtons)}) beside the native header's. Hide it when \`native.chrome.header\` is true.`);
        if (target !== 'browser' && !facts.nativeBridge) say('warn', "The page can't call native code: Tauri's bridge isn't on it.");
        // Dialogs, drawers, and menus look the same in dark mode, so they're opened once.
        if (!dark) await popups(opened, page, landed, say);
    }
    results.pages.push(page);
    const worst = page.problems.some((entry) => entry.level === 'fail') ? 'fail' : page.problems.some((entry) => entry.level === 'warn') ? 'warn' : 'pass';
    emit('page', `${path}${dark ? ' in dark mode' : ''}`, { status: worst });
}

// Opens each dialog, drawer, and menu on the page in turn, checks it fits on the screen with its
// buttons inside it, and screenshots it.
async function popups(opened, page, landed, say) {
    page.dialogs = [];
    const found = await command({ type: 'triggers' });
    const names = found?.type === 'triggers' ? JSON.parse(found.message) : [];
    for (const [index, name] of names.entries()) {
        const reply = await command({ type: 'open', index });
        const facts = reply?.type === 'opened' ? JSON.parse(reply.message) : null;
        if (facts?.opened) {
            const popup = facts.popups[0];
            const kind = { 'drawer-content': 'drawer', 'sheet-content': 'sheet', 'dialog-content': 'dialog', alertdialog: 'dialog' }[popup.kind] ?? popup.kind;
            const outside = [
                popup.top < -1 && `its top is ${-popup.top} pixels above the screen`,
                popup.bottom > facts.height + 1 && `its bottom is ${popup.bottom - facts.height} pixels below the screen`,
                popup.left < -1 && `it starts ${-popup.left} pixels left of the screen`,
                popup.right > facts.width + 1 && `it ends ${popup.right - facts.width} pixels right of the screen`,
            ].filter(Boolean);
            if (outside.length) say('fail', `The ${kind} that ${name} opens runs off the screen: ${outside.join(', and ')}.`);
            if (popup.clipped.length) say('warn', `The ${kind} that ${name} opens cuts off ${popup.clipped.map((label) => `"${label}"`).join(', ')}, outside its box or the screen.`);
            const file = await screenshot(opened, `${slug(page.path)}-${slug(name)}${page.dark ? '-dark' : ''}`, { path: landed.path, title: landed.title });
            page.dialogs.push({ trigger: name, kind, screenshot: file });
        } else if (facts && !facts.navigated) {
            say('info', `Tapping ${name} opened no dialog, drawer, or menu.`);
        }
        const closed = facts?.opened ? await command({ type: 'close' }) : null;
        // Back to the page as it was, when Escape left something open or the tap went elsewhere.
        if (!facts || facts.navigated || (closed && JSON.parse(closed.message ?? '{}').open)) await command({ type: 'visit', path: page.path });
    }
}

let opened;
try {
    // Assets: a running Vite dev server serves them; otherwise they're built into public/build.
    const hot = join(root, 'public', 'hot');
    const viteRunning = existsSync(hot) && (await fetch(readFileSync(hot, 'utf8').trim()).then(() => true, () => false));
    if (!viteRunning && settings.hasBuildScript !== false) {
        emit('step', `Building the app's assets with \`${settings.packageManager} run build\`...`);
        const status = await buildAssets();
        if (interrupted) await interrupted;
        if (status !== 0) throw new Error(`\`${settings.packageManager} run build\` failed:\n${tail(join(out, 'build.log'))}`);
    }

    emit('step', `Starting the Laravel Rust server on port ${serverPort}...`);
    const server = start('server', 'cargo', ['run', '--quiet'], { SERVER_HOST: '127.0.0.1', SERVER_PORT: String(serverPort), APP_URL: appUrl });
    await new Promise((done, fail) => proxy.once('error', fail).listen(port, '127.0.0.1', done));
    const deadline = Date.now() + 15 * 60 * 1000;
    let up = false;
    while (!up && Date.now() < deadline && server.exitCode === null) {
        up = await fetch(`http://127.0.0.1:${serverPort}${settings.startPath}`, { redirect: 'manual' }).then(() => true, () => false);
        if (!up) await sleep(1000);
    }
    if (!up) throw new Error(server.failed ?? `The Laravel Rust server never answered on port ${serverPort}:\n${tail(join(out, 'server.log'))}`);

    emit('step', target === 'browser' ? 'Opening the pages in Chrome at phone size...' : `Opening the app on ${device.name}; the first build takes a few minutes...`);
    opened = await app();
    const after = reports.length;
    await opened.launch();
    const first = await nextReport(after, target === 'browser' ? 60 : 30 * 60, () => opened.process.exitCode !== null);
    if (!first) {
        const log = opened.process.exitCode !== null ? `\`lairport dev\` stopped:\n${tail(join(out, 'dev.log'))}` : 'Nothing reported from the app.';
        throw new Error(`The app never opened a page. ${log}`);
    }

    if (settings.login) {
        emit('step', `Logging in as ${settings.login.email}...`);
        const login = await command({ type: 'visit', path: settings.loginPath });
        learn(login?.path);
        if (login?.type === 'ready' && login.path !== settings.loginPath) {
            emit('info', `The app is already logged in: ${settings.loginPath} sent it to ${login.path}.`);
        } else {
            const landed = await command({ type: 'fill', fields: { email: settings.login.email, password } });
            learn(landed?.path);
            if (!landed || landed.type !== 'ready') {
                problem('fail', `The login page at ${settings.loginPath} never finished submitting${landed?.message ? `: ${landed.message}` : ''}.`);
            } else if (landed.path === settings.loginPath) {
                problem('fail', `Logging in as ${settings.login.email} on ${settings.loginPath} didn't leave the login page. Check the email and password.`);
            }
        }
    }

    // The desktop app follows the system's appearance, which verify can't switch yet.
    if (settings.dark && target === 'desktop') problem('warn', "`--dark` doesn't work on the desktop app yet, so only the system's current appearance was checked. Set the system's appearance to the one you want to check, then run `lairport verify desktop` again.");
    for (const dark of settings.dark && target !== 'desktop' ? [false, true] : [false]) {
        if (dark) {
            await opened.dark(true);
            await sleep(1500);
        }
        for (const listed of settings.paths) {
            const path = filled(listed);
            if (path.includes('{')) {
                problem('warn', `${listed} wasn't checked: no page visited before it had a value for its route parameters. List a page that has them first with --path, such as \`lairport verify --path /sunny-house/lists\`.`);
                continue;
            }
            const since = responses.length;
            await opened.fit?.(path);
            const landed = await command({ type: 'visit', path });
            learn(landed?.path);
            await check(opened, path, landed, since, dark);
        }
        if (dark) await opened.dark(false);
    }
} catch (error) {
    if (interrupted) await interrupted;
    problem('fail', String(error.message ?? error));
} finally {
    if (target === 'android' && device) writeFileSync(join(out, 'device.log'), adb('logcat', '-d', '-t', '3000').stdout ?? '');
    for (const child of children.reverse()) await stop(child);
    if (interrupted) await interrupted;
    userWindow?.();
    proxy.close();
    proxy.closeAllConnections?.();
    rmSync(join(out, 'chrome-profile'), { recursive: true, force: true });
}

const serverLog = existsSync(join(out, 'server.log')) ? readFileSync(join(out, 'server.log'), 'utf8') : '';
for (const line of serverLog.split('\n').filter((line) => line.includes('panicked at')).slice(0, 5)) {
    results.problems.push({ level: 'fail', message: `The server panicked: ${line.trim()}` });
}
for (const name of ['server', 'dev', 'device', 'build']) {
    if (existsSync(join(out, `${name}.log`))) results.logs[name] = join(out, `${name}.log`);
}
// The native header shows each page's title, so one title everywhere says nothing.
const titles = [...new Set(results.pages.filter((page) => !page.dark && page.title).map((page) => page.title))];
if (settings.nativeChrome?.header && titles.length === 1 && results.pages.filter((page) => !page.dark).length >= 3) {
    results.problems.push({ level: 'warn', message: `Every page's title is "${titles[0]}", which the native header shows. Give each page its own with Inertia's <Head title="...">.` });
}
if (results.pages.length && results.pages.every((page) => !page.dialogs?.length) && !results.pages.some((page) => page.problems.some((entry) => entry.message.startsWith('Tapping ')))) {
    results.problems.push({ level: 'info', message: 'verify found no dialogs, drawers, or menus to open. It opens buttons with aria-haspopup, popovertarget, or commandfor, and <details> menus.' });
}
const failed = [...results.problems, ...results.pages.flatMap((page) => page.problems)].some((entry) => entry.level === 'fail');
results.ok = !failed && results.pages.length > 0;
writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2));
process.exit(0);
