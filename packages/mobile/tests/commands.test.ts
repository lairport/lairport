/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

import source from '../src/index.ts?raw';
import generate from '../../../crates/config/src/generate.rs?raw';
import registry from '../../../crates/config/src/plugins.rs?raw';
import schema from '../../../crates/config/src/schema.rs?raw';

/** The build scripts of Lairport's own plugins, by path. The public repository has no `premium`. */
const buildScripts = import.meta.glob<string>(['../../../plugins/*/build.rs', '../../../premium/*/build.rs'], {
    query: '?raw',
    import: 'default',
    eager: true,
});

const paid = ['biometric-login', 'oauth', 'offline', 'privacy-screen', 'secure-storage', 'sqlite'];
const hasPaid = Object.keys(buildScripts).some((path) => path.includes('/premium/'));

/**
 * The commands of the plugins that Lairport doesn't write, copied from `COMMANDS` in the build.rs
 * of each crate at this version. Check them again when an app gets another version.
 */
const others: Record<string, { crate: string; version: string; commands: string[] }> = {
    autostart: { crate: 'tauri-plugin-autostart', version: '2.7.0', commands: ['enable', 'disable', 'is_enabled'] },
    'barcode-scanner': {
        crate: 'tauri-plugin-barcode-scanner',
        version: '2.5.3',
        commands: ['scan', 'cancel', 'request_permissions', 'check_permissions', 'open_app_settings', 'vibrate'],
    },
    biometric: { crate: 'tauri-plugin-biometric', version: '2.5.0', commands: ['authenticate', 'status', 'biometric_cipher'] },
    cli: { crate: 'tauri-plugin-cli', version: '2.5.0', commands: ['cli_matches'] },
    'clipboard-manager': {
        crate: 'tauri-plugin-clipboard-manager',
        version: '2.5.0',
        commands: ['write_text', 'read_text', 'write_image', 'read_image', 'write_html', 'clear', 'write_secret'],
    },
    dialog: { crate: 'tauri-plugin-dialog', version: '2.9.0', commands: ['open', 'save', 'message'] },
    fs: {
        crate: 'tauri-plugin-fs',
        version: '2.8.0',
        commands: [
            'mkdir',
            'create',
            'copy_file',
            'remove',
            'rename',
            'truncate',
            'ftruncate',
            'write',
            'write_file',
            'write_text_file',
            'read_dir',
            'read_file',
            'read',
            'open',
            'read_text_file',
            'read_text_file_lines',
            'read_text_file_lines_next',
            'seek',
            'stat',
            'lstat',
            'fstat',
            'exists',
            'watch',
            'unwatch',
            'size',
            'start_accessing_security_scoped_resource',
            'stop_accessing_security_scoped_resource',
        ],
    },
    geolocation: {
        crate: 'tauri-plugin-geolocation',
        version: '2.5.0',
        commands: ['get_current_position', 'watch_position', 'clear_watch', 'check_permissions', 'request_permissions'],
    },
    'global-shortcut': {
        crate: 'tauri-plugin-global-shortcut',
        version: '2.4.1',
        commands: ['register', 'unregister', 'unregister_all', 'is_registered'],
    },
    haptics: {
        crate: 'tauri-plugin-haptics',
        version: '2.4.2',
        commands: ['vibrate', 'impact_feedback', 'notification_feedback', 'selection_feedback'],
    },
    http: {
        crate: 'tauri-plugin-http',
        version: '2.10.0',
        commands: ['fetch', 'fetch_cancel', 'fetch_send', 'fetch_read_body', 'fetch_cancel_body'],
    },
    log: { crate: 'tauri-plugin-log', version: '2.10.2', commands: ['log'] },
    nfc: { crate: 'tauri-plugin-nfc', version: '2.4.2', commands: ['is_available', 'write', 'scan'] },
    notifications: {
        crate: 'tauri-plugin-notifications',
        version: '0.4.6',
        commands: [
            'register_listener',
            'remove_listener',
            'notify',
            'request_permission',
            'is_permission_granted',
            'register_for_push_notifications',
            'unregister_for_push_notifications',
            'register_action_types',
            'cancel',
            'cancel_all',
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
            'set_click_listener_active',
        ],
    },
    opener: { crate: 'tauri-plugin-opener', version: '2.7.3', commands: ['open_url', 'open_path', 'reveal_item_in_dir'] },
    os: {
        crate: 'tauri-plugin-os',
        version: '2.4.0',
        commands: ['platform', 'version', 'os_type', 'family', 'arch', 'exe_extension', 'locale', 'hostname'],
    },
    positioner: {
        crate: 'tauri-plugin-positioner',
        version: '2.4.0',
        commands: ['move_window', 'move_window_constrained', 'set_tray_icon_state'],
    },
    process: { crate: 'tauri-plugin-process', version: '2.4.0', commands: ['exit', 'restart'] },
    shell: { crate: 'tauri-plugin-shell', version: '2.6.0', commands: ['execute', 'spawn', 'stdin_write', 'kill', 'open'] },
    sql: { crate: 'tauri-plugin-sql', version: '2.7.0', commands: ['load', 'execute', 'select', 'close'] },
    store: {
        crate: 'tauri-plugin-store',
        version: '2.5.1',
        commands: [
            'load',
            'get_store',
            'set',
            'get',
            'has',
            'delete',
            'clear',
            'reset',
            'keys',
            'values',
            'entries',
            'length',
            'reload',
            'save',
        ],
    },
    stronghold: {
        crate: 'tauri-plugin-stronghold',
        version: '2.4.0',
        commands: [
            'initialize',
            'destroy',
            'save',
            'create_client',
            'load_client',
            'get_store_record',
            'save_store_record',
            'remove_store_record',
            'save_secret',
            'remove_secret',
            'execute_procedure',
        ],
    },
    updater: {
        crate: 'tauri-plugin-updater',
        version: '2.14.1',
        commands: ['check', 'download', 'install', 'download_and_install'],
    },
    upload: { crate: 'tauri-plugin-upload', version: '2.5.0', commands: ['download', 'upload'] },
    websocket: { crate: 'tauri-plugin-websocket', version: '2.5.1', commands: ['connect', 'send'] },
};

/** The commands of Tauri itself that a page may call. An app grants no others. */
const core: Record<string, string[]> = {
    event: ['listen', 'unlisten'],
    path: ['resolve_directory'],
    resources: ['close'],
};

/** The functions that put the plugin in front of a command's name. */
const builders: Record<string, string> = { callFiles: 'lairport-files', callMedia: 'media', database: 'sqlite' };

/** The names in the first Rust list after `start`. */
function rustList(rust: string, start: string): string[] {
    const from = rust.indexOf(start);
    expect(from, `\`${start}\` is gone, so this test must read the commands elsewhere.`).toBeGreaterThan(-1);
    const list = rust.slice(from + start.length).match(/&\[([^\]]*)\]/)![1];

    return Array.from(list.matchAll(/"([^"]+)"/g), ([, name]) => name);
}

/** What each plugin answers, by the name the source calls it. */
function commandsInApp(): Record<string, string[]> {
    const connectPage = rustList(generate, 'const FOR_CONNECT_PAGE: &[&str] =');
    const own = Object.entries(buildScripts).map(([path, script]) => {
        const key = path.split('/').at(-2)!;

        return [key === 'transfer' ? 'lairport-transfer' : key, rustList(script, 'const COMMANDS: &[&str] =')];
    });

    return {
        ...core,
        ...Object.fromEntries(Object.entries(others).map(([plugin, { commands }]) => [plugin, commands])),
        ...Object.fromEntries(own),
        lairport: rustList(generate, 'const COMMANDS: &[&str] =').filter((command) => !connectPage.includes(command)),
        'lairport-files': rustList(generate, 'let files = tauri_build::InlinedPlugin::new()'),
    };
}

/** Every command the package calls, as `<plugin>|<command>`. */
function commandsCalled(): string[] {
    const written = Array.from(source.matchAll(/['"`]plugin:([a-z-]+)\|([a-z_]+)['"`]/g), ([, plugin, command]) => `${plugin}|${command}`);
    const built = Object.entries(builders).flatMap(([name, plugin]) => {
        const calls = source.matchAll(new RegExp(`(?<!function )\\b${name}(?:<[^()]*>)?\\(\\s*([^,)]+)`, 'g'));

        return Array.from(calls, ([, command]) => `${plugin}|${command.replace(/^'|'$/g, '')}`);
    });
    // A listener that isn't kept for the life of the page is removed again.
    const listeners = source.matchAll(/\b(?:onNativeEvent|listen)(?:<[^()]*>)?\(\s*'([a-z-]+)'([^;]*);/g);
    const heard = Array.from(listeners, ([, plugin, rest]) =>
        rest.includes('keep: true') ? [`${plugin}|register_listener`] : [`${plugin}|register_listener`, `${plugin}|remove_listener`],
    ).flat();

    return [...new Set([...written, ...built, ...heard])].sort();
}

describe('the native commands in the source', () => {
    const called = commandsCalled();

    it('are all found', () => {
        expect(called).toEqual(
            expect.arrayContaining([
                'camera|read',
                'event|listen',
                'keyboard|remove_listener',
                'lairport-files|destination',
                'media|play',
                'microphone|start',
                'privacy-screen|register_listener',
                'sqlite|select',
            ]),
        );
        // A new function that builds a command's name gets a line in `builders`.
        const prefixed = Array.from(source.matchAll(/`plugin:([a-z-]+)\|\$\{/g), ([, plugin]) => plugin);
        expect(prefixed.sort()).toEqual(Object.values(builders).sort());
    });

    it.each(called)('has %s in the app', (name) => {
        const [plugin, command] = name.split('|');

        if (paid.includes(plugin) && !hasPaid) {
            return;
        }

        expect(commandsInApp()[plugin] ?? []).toContain(command);
    });
});

it.each(Object.values(others))('lists the commands of the $crate that apps get', ({ crate, version }) => {
    const wanted = registry.match(new RegExp(`"${crate}",\\s*"=?([\\d.]+)"`))?.[1];

    expect(`${version}.`.startsWith(`${wanted}.`), `Apps get ${crate} ${wanted}, and the list here is from ${version}.`).toBe(true);
});

it('has the icons of lairport.toml in TabIcon', () => {
    const type = source.match(/export type TabIcon =([^;]+);/)![1];
    const variants = schema.match(/pub enum TabIcon \{([^}]+)\}/)![1];
    const icons = Array.from(variants.matchAll(/^\s*([A-Z]\w*),/gm), ([, name]) => name.toLowerCase());

    expect(icons).toContain('home');
    expect(Array.from(type.matchAll(/'([^']+)'/g), ([, name]) => name).sort()).toEqual(icons.sort());
});
