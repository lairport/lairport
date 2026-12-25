#!/usr/bin/env node
// Installs an app from each installer of `lairport build desktop`, opens a link in it, installs the
// next version over it, and removes it: .deb and .AppImage on Linux, .dmg on macOS, and -setup.exe
// and .msi on Windows. Each start must ask this script's server for the link's page, with the
// version it is in the user agent. It also checks the names of the files, the window's first size,
// and the size of each installer (tests/perf/budgets.json).
//
//   cargo build -p lairport
//   CI=1 node tests/desktop-installers/run.mjs --platform linux
//
// --platform <linux|macos|windows>  This computer's system.
// --installers <folder>             Checks the installers in this folder, such as those of a cloud
//                                   build, and builds nothing. Kinds that aren't there are skipped.
// --app <folder>                    Where to make the app. A new temporary folder by default.
// --port <port>                     The server's port, 8124 by default.
//
// It installs and removes apps on the computer it runs on, so it only runs in CI or a container. On
// Linux it needs an X display and the packages in .github/workflows/desktop-installers.yml, and uses
// sudo unless you are root. Start a container with --init, or xvfb-run never gets going:
//
//   xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- node tests/desktop-installers/run.mjs --platform linux
//
// Ready installers must be of 1.0.0 and 1.0.1 of an app with the settings in `makeApp` below, whose
// server.url leads to this script's server, such as the https address of a tunnel to --port.
import { spawnSync } from 'node:child_process';
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

const NAME = 'Setup Check';
const ID = 'app.lairport.setupcheck';
const SCHEME = 'setupcheck';
const SIZE = { width: 900, height: 600 };
const [OLD, NEW] = ['1.0.0', '1.0.1'];
const SYSTEMS = { linux: 'linux', macos: 'darwin', windows: 'win32' };

const root = resolve(import.meta.dirname, '../..');
const windows = process.platform === 'win32';
const lairport = join(root, 'target/debug', windows ? 'lairport.exe' : 'lairport');
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const stopWith = (message) => {
    console.error(message);
    process.exit(2);
};

let args;
try {
    ({ values: args } = parseArgs({
        options: {
            platform: { type: 'string' },
            installers: { type: 'string' },
            app: { type: 'string' },
            port: { type: 'string', default: '8124' },
        },
    }));
} catch (error) {
    stopWith(error.message);
}
if (!SYSTEMS[args.platform]) stopWith('Name this computer\'s system with --platform linux, macos or windows.');
if (SYSTEMS[args.platform] !== process.platform) stopWith(`--platform ${args.platform} needs a computer with that system.`);
if (!process.env.CI && !existsSync('/.dockerenv') && !existsSync('/run/.containerenv')) {
    stopWith('This check installs and removes apps on this computer. Run it in a container, or set CI=1 on a computer that is only for tests.');
}
if (args.installers && !existsSync(args.installers)) stopWith(`There is no folder ${args.installers}.`);

const made = [];
process.on('exit', () => made.forEach((folder) => rmSync(folder, { recursive: true, force: true, maxRetries: 5 })));
function temporaryFolder() {
    const folder = mkdtempSync(join(tmpdir(), 'desktop-installers-'));
    made.push(folder);
    return folder;
}

/** Runs a program and gives what it wrote, or throws with its output. `show` prints it instead. */
function run(program, list, { show = false, codes = [0], ...options } = {}) {
    const { status, signal, stdout, stderr, error } = spawnSync(program, list, {
        encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', show ? 'inherit' : 'pipe', show ? 'inherit' : 'pipe'], ...options,
    });
    if (error) throw new Error(`${program} can't run: ${error.message}`);
    if (!codes.includes(status)) throw new Error(`\`${program} ${list.join(' ')}\` ended with ${status ?? signal}. ${show ? '' : `${stdout}${stderr}`.trim()}`.trim());
    return stdout ?? '';
}

async function until(what, seconds, test) {
    const deadline = Date.now() + seconds * 1000;
    for (;;) {
        const found = await test();
        if (found) return found;
        if (Date.now() > deadline) throw new Error(`Expected ${what} within ${seconds} seconds.`);
        await sleep(500);
    }
}

function makeApp(dir) {
    mkdirSync(join(dir, 'src'), { recursive: true });
    writeFileSync(join(dir, 'Cargo.toml'), '[package]\nname = "installers-check"\nversion = "0.1.0"\nedition = "2024"\n\n[lib]\nname = "app"\n\n[dependencies]\nlaravel-rust = "0.5"\n');
    writeFileSync(join(dir, 'src/lib.rs'), '');
    writeFileSync(join(dir, 'package.json'), '{ "scripts": { "dev:server": "exit" } }\n');
    const cli = (...list) => run(lairport, list, { cwd: dir, show: true });
    cli('init', '--yes', '--name', NAME, '--id', ID, '--url', 'https://example.com', '--no-install');
    // The page is static, so the server-side crate isn't needed.
    const cargo = join(dir, 'Cargo.toml');
    writeFileSync(cargo, readFileSync(cargo, 'utf8').split('\n').filter((line) => !line.startsWith('lairport')).join('\n'));
    // Nor is @lairport/core, whose version may not be on npm yet.
    const file = join(dir, 'package.json');
    const json = JSON.parse(readFileSync(file, 'utf8'));
    for (const list of [json.dependencies, json.devDependencies]) delete list?.['@lairport/core'];
    writeFileSync(file, `${JSON.stringify(json, null, 2)}\n`);
    // npm is a script on Windows, which only a shell runs.
    run('npm install --no-audit --no-fund --loglevel=error', [], { cwd: dir, show: true, shell: true });
    appendFileSync(join(dir, 'lairport.toml'), `\n[deep_links]\nschemes = ["${SCHEME}"]\n\n[desktop]\nwidth = ${SIZE.width}\nheight = ${SIZE.height}\n`);
    cli('sync');
}

/** Builds both versions, and gives the folder with their installers. */
function build(kinds) {
    const app = args.app ? resolve(args.app) : join(temporaryFolder(), 'app');
    makeApp(app);
    const folder = temporaryFolder();
    // Lairport refuses a release build whose server is this machine, so Tauri gets the address last.
    // It must be `localhost`: a release app opens no other host over plain http.
    const settings = join(folder, 'server.json');
    writeFileSync(settings, JSON.stringify({
        build: { frontendDist: `http://localhost:${args.port}` },
        // macOS refuses plain http otherwise.
        bundle: { macOS: { exceptionDomain: 'localhost' } },
    }));
    const target = resolve(app, process.env.CARGO_TARGET_DIR ?? 'target');
    for (const version of [OLD, NEW]) {
        console.log(`Building ${NAME} ${version}...`);
        run(lairport, ['config', 'set', 'app.version', version], { cwd: app, show: true });
        const bundles = kinds.map((kind) => kind.bundle).join(',');
        run(lairport, ['build', 'desktop', '--', '--bundles', bundles, '--config', settings], { cwd: app, show: true });
        for (const kind of kinds) {
            const name = kind.file(NAME, version);
            const from = join(target, 'release/bundle', kind.bundle, name);
            if (!existsSync(from)) throw new Error(`The build made no ${from}.`);
            cpSync(from, join(folder, name));
        }
    }
    return folder;
}

// Every page the app asks for, with the app's version from its user agent, and the window's size.
let pages = [];
let size = null;
const PAGE = `<!doctype html><title>${NAME}</title><p>Installed.</p><script>fetch('/size/' + innerWidth + '/' + innerHeight)</script>`;
function answer(request, response) {
    const version = /Lairport\/(\S+) /.exec(request.headers['user-agent'])?.[1];
    const [, width, height] = /^\/size\/(\d+)\/(\d+)$/.exec(request.url) ?? [];
    if (width) {
        size ??= { width: Number(width), height: Number(height) };
        response.end();
    } else if (request.headers.accept?.includes('text/html')) {
        pages.push(`${request.url} from ${version}`);
        response.writeHead(200, { 'content-type': 'text/html' }).end(PAGE);
    } else {
        response.writeHead(404).end();
    }
}
async function serve() {
    // `localhost` is either address, and some systems have no IPv6.
    for (const host of ['127.0.0.1', '::1']) {
        const server = createServer(answer);
        await new Promise((done, failed) => {
            server.once('error', (error) => (host === '::1' && error.code !== 'EADDRINUSE' ? done() : failed(new Error(`Port ${args.port} is not free: ${error.message}. Pass another --port.`))));
            server.listen(Number(args.port), host, done);
        });
    }
}

const same = (what, actual, expected) => {
    if (JSON.stringify(actual) !== JSON.stringify(expected)) throw new Error(`${what}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}.`);
};

async function check(kind, folder) {
    const installers = [OLD, NEW].map((version) => join(folder, kind.file(NAME, version)));
    for (const [index, version] of [OLD, NEW].entries()) {
        pages = [];
        size = null;
        await kind.install(installers[index]);
        // One entry in the system's list, also after the second version.
        if (kind.entries) same(`the versions of ${NAME} that are installed`, await kind.entries(), [version]);
        // The system learns the link from the app's first start.
        if (kind.start) {
            await kind.start();
            await until(`the start page from ${version}`, 90, () => pages.includes(`/ from ${version}`));
            // The page can ask before the app is ready to take a link.
            await sleep(3000);
        }
        // Otherwise the link itself starts the app.
        const page = `/receipts/42?for=${version}`;
        kind.open(`${SCHEME}:/${page}`);
        await until(`${page} from ${version}`, 90, () => pages.includes(`${page} from ${version}`)).catch((error) => {
            throw new Error(`${error.message} The server was asked for: ${pages.join(', ') || 'nothing'}.`);
        });
        same('the size of the window', await until('the size of the window', 20, () => size), SIZE);
        await kind.stop();
        console.log(`${kind.name}: ${version} opened the link.`);
    }
    await kind.remove();
    let left;
    await until(`nothing left of ${NAME}`, 60, async () => (left = await kind.left()).length === 0).catch((error) => {
        throw new Error(`${error.message} It left: ${left.join(', ')}.`);
    });
    run(process.execPath, [join(root, 'tests/perf/measure'), 'desktop', installers[1]], { show: true });
}

const { installers } = await import(`./${args.platform}.mjs`);
const all = installers({ name: NAME, id: ID, scheme: SCHEME, run, sleep, until, temporaryFolder });
try {
    await serve();
    for (const kind of all) {
        const found = (await kind.entries?.()) ?? [];
        if (found.length) throw new Error(`${NAME} ${found.join(' and ')} is already installed. Remove it, then run the check again.`);
    }
} catch (error) {
    stopWith(error.message);
}

const folder = args.installers ? resolve(args.installers) : build(all);
const there = (kind) => [OLD, NEW].some((version) => existsSync(join(folder, kind.file(NAME, version))));
const kinds = all.filter(there);
if (!kinds.length) stopWith(`${folder} has no installer of ${NAME} for this computer, such as ${all[0].file(NAME, OLD)}.`);

const failed = [];
for (const kind of kinds) {
    try {
        for (const version of [OLD, NEW]) {
            if (!existsSync(join(folder, kind.file(NAME, version)))) throw new Error(`${folder} has no ${kind.file(NAME, version)}.`);
        }
        await check(kind, folder);
        console.log(`PASS ${kind.name}`);
    } catch (error) {
        failed.push(kind.name);
        console.error(`FAIL ${kind.name}: ${error.message}`);
        // The next kind starts without this one.
        try {
            await kind.stop();
            await kind.remove();
        } catch (problem) {
            console.error(`${kind.name} could not be removed: ${problem.message}`);
        }
    }
}
const missing = all.filter((kind) => !kinds.includes(kind)).map((kind) => kind.name);
if (missing.length) console.log(`Not checked: ${missing.join(', ')}. ${folder} has none.`);
process.exit(failed.length ? 1 : 0);
