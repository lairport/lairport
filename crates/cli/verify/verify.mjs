// `lairport verify`: opens the app, visits its pages, and checks and screenshots each one. The CLI
// writes this file and driver.js next to each other and runs `node verify.mjs <settings.json>`.
// It reports progress as JSON lines on stdout and writes results.json to the output folder.
//
// The app loads its pages through a small proxy that adds driver.js to every page, as the
// screenshot check in tests/visual does, so the run can move from page to page and know when each
// has settled. Needs Node 22 or newer and nothing from npm.
import { spawn, spawnSync } from 'node:child_process';
import { createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const settings = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const { root, out, port, target, device } = settings;
const appUrl = `http://127.0.0.1:${port}`;
const serverPort = port + 1;
mkdirSync(out, { recursive: true });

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

// Chrome, driven over the DevTools protocol, as a phone-sized window with the app's user agent.
async function browser() {
    const profile = join(out, 'chrome-profile');
    rmSync(profile, { recursive: true, force: true });
    const args = [
        '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run',
        '--no-default-browser-check', '--hide-scrollbars', '--window-size=390,844', 'about:blank',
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
    const pages = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
    const socket = new WebSocket(pages.find((page) => page.type === 'page').webSocketDebuggerUrl);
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
    const send = (method, params = {}) =>
        new Promise((done) => {
            pending.set(++id, done);
            socket.send(JSON.stringify({ id, method, params }));
        });
    await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
    await send('Emulation.setUserAgentOverride', { userAgent: settings.userAgent });
    await send('Emulation.setTouchEmulationEnabled', { enabled: true });
    return {
        launch: () => send('Page.navigate', { url: `${appUrl}${settings.startPath}` }),
        screenshot: async () => Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).result.data, 'base64'),
        dark: (on) => send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: on ? 'dark' : 'light' }] }),
        process: chrome,
    };
}

// Each target's way to open the app, take a screenshot, switch to dark mode, and read its log.
const adb = (...args) => run(settings.adb, ['-s', device.id, ...args]);
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const simctl = (...args) => run('xcrun', ['simctl', ...args]);
function desktopScreenshot() {
    const file = join(out, 'screen.png');
    if (process.platform === 'darwin') run('screencapture', ['-x', file]);
    else if (windows) {
        run('powershell', ['-NoProfile', '-NonInteractive', '-Command', `Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$bmp.Save('${file.replaceAll("'", "''")}', [System.Drawing.Imaging.ImageFormat]::Png)`]);
    } else if (process.env.WAYLAND_DISPLAY) {
        const box = waylandWindow();
        if (!box) throw new Error(`No window called ${settings.appName} on screen; verify finds it with hyprctl or swaymsg.`);
        const grim = run('grim', ['-g', `${box.x},${box.y} ${box.width}x${box.height}`, file]);
        if (grim.error) throw new Error('Capturing a window on Wayland needs grim.');
    } else {
        const window = run('xdotool', ['search', '--onlyvisible', '--name', settings.appName]).stdout?.trim().split('\n').filter(Boolean).at(-1);
        if (!window) throw new Error(`No window called ${settings.appName} on screen; verify finds it with xdotool.`);
        run('import', ['-window', window, file]);
    }
    if (!existsSync(file)) throw new Error('Could not capture the screen.');
    const png = readFileSync(file);
    rmSync(file);
    return png;
}
// The app window's position and size on Hyprland or Sway, from its title.
function waylandWindow() {
    const named = (title) => typeof title === 'string' && title.includes(settings.appName);
    const clients = run('hyprctl', ['clients', '-j']);
    if (!clients.error && clients.status === 0) {
        try {
            const found = JSON.parse(clients.stdout).find((client) => named(client.title));
            if (found) return { x: found.at[0], y: found.at[1], width: found.size[0], height: found.size[1] };
        } catch {}
    }
    const tree = run('swaymsg', ['-t', 'get_tree']);
    if (!tree.error && tree.status === 0) {
        const nodes = [JSON.parse(tree.stdout)];
        while (nodes.length) {
            const node = nodes.pop();
            if (named(node.name) && node.pid) return node.rect;
            nodes.push(...(node.nodes ?? []), ...(node.floating_nodes ?? []));
        }
    }
    return null;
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
async function screenshot(opened, name) {
    // The native header and tab bar update after the page; give them a moment.
    await sleep(1500);
    const file = join(out, `${String(++screenshots).padStart(2, '0')}-${name}.png`);
    try {
        const png = await opened.screenshot();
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
    page.screenshot = await screenshot(opened, `${slug(path)}${dark ? '-dark' : ''}`);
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
        if (facts.inertia && !('mobileProp' in facts)) say('warn', 'The page has no `mobile` prop. Share `mobile => lairport::Mobile::from(request)` from HandleInertiaRequests, so pages know they run in the app.');
        else if (target !== 'desktop' && facts.mobileProp && !facts.mobileProp.is_app) say('warn', "The `mobile` prop says is_app is false, so the server didn't recognize the app's user agent.");
        if (target !== 'browser' && !facts.nativeBridge) say('warn', "The page can't call native code: Tauri's bridge isn't on it.");
    }
    results.pages.push(page);
    const worst = page.problems.some((entry) => entry.level === 'fail') ? 'fail' : page.problems.some((entry) => entry.level === 'warn') ? 'warn' : 'pass';
    emit('page', `${path}${dark ? ' in dark mode' : ''}`, { status: worst });
}

let opened;
try {
    // Assets: a running Vite dev server serves them; otherwise they're built into public/build.
    const hot = join(root, 'public', 'hot');
    const viteRunning = existsSync(hot) && (await fetch(readFileSync(hot, 'utf8').trim()).then(() => true, () => false));
    if (!viteRunning) {
        emit('step', `Building the app's assets with \`${settings.packageManager} run build\`...`);
        const build = run(settings.packageManager, ['run', 'build'], { shell: windows });
        writeFileSync(join(out, 'build.log'), `${build.stdout ?? ''}${build.stderr ?? ''}`);
        if (build.status !== 0) throw new Error(`\`${settings.packageManager} run build\` failed:\n${tail(join(out, 'build.log'))}`);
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
        if (login?.type === 'ready' && login.path !== settings.loginPath) {
            emit('info', `The app is already logged in: ${settings.loginPath} sent it to ${login.path}.`);
        } else {
            const landed = await command({ type: 'fill', fields: { email: settings.login.email, password: settings.login.password } });
            if (!landed || landed.type !== 'ready') {
                problem('fail', `The login page at ${settings.loginPath} never finished submitting${landed?.message ? `: ${landed.message}` : ''}.`);
            } else if (landed.path === settings.loginPath) {
                problem('fail', `Logging in as ${settings.login.email} on ${settings.loginPath} didn't leave the login page. Check the email and password.`);
            }
        }
    }

    for (const dark of settings.dark ? [false, true] : [false]) {
        if (dark) {
            await opened.dark(true);
            await sleep(1500);
        }
        for (const path of settings.paths) {
            const since = responses.length;
            const landed = await command({ type: 'visit', path });
            await check(opened, path, landed, since, dark);
        }
        if (dark) await opened.dark(false);
    }
} catch (error) {
    problem('fail', String(error.message ?? error));
} finally {
    if (target === 'android' && device) writeFileSync(join(out, 'device.log'), adb('logcat', '-d', '-t', '3000').stdout ?? '');
    for (const child of children.reverse()) await stop(child);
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
const failed = [...results.problems, ...results.pages.flatMap((page) => page.problems)].some((entry) => entry.level === 'fail');
results.ok = !failed && results.pages.length > 0;
writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2));
process.exit(0);
