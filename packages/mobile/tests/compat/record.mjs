/**
 * Writes `<minor>.json`: the commands that an app of a release takes, and what the release's own
 * page sent. `compat.test.ts` reads it. `npm run compat:record` records the version in
 * package.json. To record an earlier release from its tag, run `npm run compat:record -- v0.13.1`.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { describeArguments, methodsOf, PLATFORMS, runIn, samples } from './app.ts';

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const here = fileURLToPath(new URL('.', import.meta.url));

/** The commands that the `default` permission of each plugin from elsewhere allows. */
const DEFAULTS = {
    autostart: ['enable', 'disable', 'is_enabled'],
    'barcode-scanner': ['scan', 'cancel', 'check_permissions', 'request_permissions', 'open_app_settings', 'vibrate'],
    biometric: ['authenticate', 'status'],
    cli: ['cli_matches'],
    'deep-link': ['get_current'],
    dialog: ['message', 'open', 'save'],
    http: ['fetch', 'fetch_cancel', 'fetch_send', 'fetch_read_body', 'fetch_cancel_body'],
    log: ['log'],
    nfc: ['is_available', 'scan'],
    notification: [
        'is_permission_granted',
        'request_permission',
        'notify',
        'register_action_types',
        'register_listener',
        'remove_listener',
        'cancel',
        'get_pending',
        'remove_active',
        'get_active',
        'check_permissions',
        'show',
        'batch',
        'list_channels',
        'delete_channel',
        'create_channel',
        'permission_state',
    ],
    opener: ['open_url', 'reveal_item_in_dir'],
    os: ['arch', 'exe_extension', 'family', 'locale', 'os_type', 'platform', 'version'],
    process: ['exit', 'restart'],
    sql: ['close', 'load', 'select'],
    store: ['load', 'get_store', 'set', 'get', 'has', 'delete', 'clear', 'reset', 'keys', 'values', 'entries', 'length', 'reload', 'save'],
    upload: ['download', 'upload'],
    websocket: ['connect', 'send'],
};
DEFAULTS.notifications = [
    ...DEFAULTS.notification,
    'cancel_all',
    'register_for_push_notifications',
    'unregister_for_push_notifications',
    'set_click_listener_active',
];

/** The commands of Tauri itself that `@lairport/core` calls, from `core:default`. */
const CORE = ['event|listen', 'event|unlisten', 'path|resolve_directory', 'resources|close'];

function git(...args) {
    return execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 1 << 26 });
}

function isReleased(version) {
    try {
        return git('tag', '--list', `v${version}`).trim() !== '';
    } catch {
        // A copy without a Git history.
        return false;
    }
}

/** The quoted names in the first Rust list after `start`. */
function rustList(rust, start) {
    const from = rust.indexOf(start);

    if (from === -1) {
        throw new Error(`\`${start}\` is gone from the source, so record.mjs must read the commands elsewhere.`);
    }

    return Array.from(rust.slice(from + start.length).match(/&\[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g), ([, name]) => name);
}

/** The platforms of one plugin in plugins.rs. A trailing `true` meant the desktop too, before 0.14. */
function platformsOf(plugin) {
    const named = plugin.match(/\b(PHONES|DESKTOPS|EVERYWHERE)\b|&\[(Os::[^\]]+)\]/);

    if (named?.[2]) {
        return PLATFORMS.filter((platform) => named[2].toLowerCase().includes(`os::${platform}`));
    }

    if (named?.[1] === 'EVERYWHERE' || (!named && /\btrue,?\s*\)/.test(plugin))) {
        return [...PLATFORMS];
    }

    return named?.[1] === 'DESKTOPS' ? ['macos'] : ['android', 'ios'];
}

/** The plugins and the commands of an app with every plugin on, from the Rust source. */
function appOf(read) {
    const plugins = {};
    const commands = {};
    const grant = (command, platforms) => {
        const known = commands[`plugin:${command}`]?.platforms ?? [];
        commands[`plugin:${command}`] = { platforms: PLATFORMS.filter((platform) => known.includes(platform) || platforms.includes(platform)) };
    };
    const generate = read('crates/config/src/generate.rs');
    const forConnectPage = generate.includes('const FOR_CONNECT_PAGE') ? rustList(generate, 'const FOR_CONNECT_PAGE: &[&str] =') : [];
    const own = rustList(generate, 'const COMMANDS: &[&str] =').filter((command) => !forConnectPage.includes(command));
    const files = rustList(generate, 'let files = tauri_build::InlinedPlugin::new()');
    [...CORE, ...own.map((command) => `lairport|${command}`), ...files.map((command) => `lairport-files|${command}`)].forEach((command) =>
        grant(command, PLATFORMS),
    );

    const registry = read('crates/config/src/plugins.rs').split('pub const PLUGINS: &[Plugin] = &[')[1].split('\n];')[0];

    // One entry of the list each, with the fields that come before its `..alpha(`.
    for (const plugin of registry.replace(/^\s*\/\/.*$/gm, '').split(/^ {4}(?=\w+(?: \{|\())/m).slice(1)) {
        const [, key, crate] = plugin.match(/\b(?:plugin|alpha|free|paid)\(\s*"([^"]+)",\s*"([^"]+)"/);
        const platforms = platformsOf(plugin);
        plugins[key] = PLATFORMS.filter((platform) => plugins[key]?.includes(platform) || platforms.includes(platform));

        for (const [, name, permission] of plugin.matchAll(/"([a-z-]+):(default|allow-[a-z-]+)"/g)) {
            // This one allows addresses, not a command.
            if (permission === 'allow-default-urls') {
                continue;
            }

            const allowed =
                permission !== 'default'
                    ? [permission.slice('allow-'.length).replaceAll('-', '_')]
                    : crate.startsWith('lairport-')
                      ? rustList(read(`${/\bpaid\(/.test(plugin) ? 'premium' : 'plugins'}/${key}/build.rs`), 'const COMMANDS: &[&str] =')
                      : DEFAULTS[name];

            if (!allowed) {
                throw new Error(`record.mjs doesn't know what \`${name}:default\` allows. Add it to DEFAULTS, from the plugin's permissions/default.toml.`);
            }

            allowed.forEach((command) => grant(`${name}|${command}`, platforms));
        }
    }

    return { plugins, commands };
}

const sorted = (record) => Object.fromEntries(Object.entries(record).sort(([a], [b]) => (a < b ? -1 : 1)));

/** Runs every method of the package at `script` in the app, and adds what it sent to the release. */
async function record(release, script) {
    let copies = 0;
    const load = () => import(`${pathToFileURL(script)}?copy=${++copies}`);
    const { native } = await load();
    const missing = methodsOf(native).filter((method) => !(method in samples));

    if (missing.length > 0) {
        throw new Error(`Add a call of each of these methods to \`samples\` in app.ts: ${missing.join(', ')}.`);
    }

    const present = new Set([...methodsOf(native), ...Object.keys(await load())]);
    const calls = {};

    for (const method of Object.keys(samples).filter((name) => present.has(name))) {
        for (const platform of PLATFORMS) {
            const sent = new Set();

            for (const sample of samples[method]) {
                for (const { command, args } of (await runIn(release, platform, load, sample)).accepted) {
                    sent.add(command);
                    (calls[command] ??= []).push(args);
                }
            }

            if (sent.size > 0) {
                (release.methods[method] ??= {})[platform] = [...sent].sort();
            }
        }
    }

    for (const [command, args] of Object.entries(calls)) {
        release.commands[command].arguments = describeArguments(args);
    }
}

async function main(tag) {
    const read = tag ? (path) => git('show', `${tag}:${path}`) : (path) => readFileSync(join(root, path), 'utf8');
    const { version } = JSON.parse(read('packages/mobile/package.json'));
    const file = join(here, `${version.split('.').slice(0, 2).join('.')}.json`);

    if (!tag && existsSync(file)) {
        const recorded = JSON.parse(readFileSync(file, 'utf8')).version;

        // The file stands for apps that people have, so a later page must not change it. A release
        // candidate has a tag too, but its minor is still to come.
        if (!recorded.includes('-') && isReleased(recorded)) {
            throw new Error(
                `${recorded} is released, so its record stays as it is. Set the next minor version in package.json, or record the release again with \`npm run compat:record -- v${recorded}\`.`,
            );
        }
    }

    const release = { version, ...appOf(read), methods: {} };
    const folder = mkdtempSync(join(tmpdir(), 'lairport-compat-'));

    try {
        writeFileSync(join(folder, 'package.json'), '{ "type": "module" }');
        writeFileSync(join(folder, 'index.ts'), read('packages/mobile/src/index.ts'));
        const options = ['--ignoreConfig', '--target', 'ES2022', '--module', 'ESNext', '--lib', 'ES2022,DOM', '--noCheck', '--outDir', folder];
        execFileSync(process.execPath, [join(here, '../../node_modules/typescript/bin/tsc'), ...options, join(folder, 'index.ts')], { stdio: 'inherit' });
        await record(release, join(folder, 'index.js'));
    } finally {
        rmSync(folder, { recursive: true, force: true });
    }

    const { plugins, commands, methods } = release;
    const json = JSON.stringify({ version, plugins: sorted(plugins), commands: sorted(commands), methods: sorted(methods) }, null, 4);
    // A list of names goes on one line, so a change of one command is one line in the diff.
    writeFileSync(file, `${json.replace(/\[\s+([^[\]{}]*?)\s+\]/g, (_, names) => `[${names.replace(/\s*\n\s*/g, ' ')}]`)}\n`);
    console.log(`Recorded ${version} in ${file}.`);
}

main(process.argv[2]).catch((error) => {
    console.error(error.message);
    process.exit(1);
});
