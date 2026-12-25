/**
 * Native device APIs for Inertia pages running in a lairport app.
 *
 * Every method is safe to call anywhere: in the native app it uses the device, in a browser or
 * during server-side rendering it does nothing (or uses the matching web API), so one Inertia
 * frontend serves the web, iOS, Android, and the desktop app on macOS, Windows, and Linux. On the
 * desktop, phone-only features such as haptics and the barcode scanner do nothing, as in a browser.
 *
 * ```ts
 * import { native } from '@lairport/core';
 *
 * await native.haptics.success();
 *
 * if (await native.biometrics.authenticate('Unlock your wallet')) {
 *     router.visit('/wallet');
 * }
 * ```
 */

export type Platform = 'ios' | 'android' | 'macos' | 'windows' | 'linux' | 'web';

/** The `native` prop that `lairport::Native` shares with every page. */
export interface NativeProp {
    is_app: boolean;
    platform?: Exclude<Platform, 'web'> | null;
    version?: string | null;
    /** The Lairport version that built the app, from 0.14 on. */
    lairport_version?: string | null;
    /** The chrome the installed app draws natively on this page, from apps that report it. */
    chrome?: Partial<NativeChrome> | null;
}

/** Which parts of the current page's chrome the app draws natively, so the page can hide its own. */
export interface NativeChrome {
    header: boolean;
    tabs: boolean;
    /** Whether the native header shows the buttons of `<NativeHeader>`. */
    actions: boolean;
}

/**
 * The chrome the app draws natively on the current page, read from its `native` prop. In a browser,
 * all are false. Apps that don't report their chrome yet have no native header, and a native
 * tab bar in place of the page's own navigation.
 */
export function nativeChrome(prop: NativeProp | null | undefined): NativeChrome {
    return {
        header: prop?.chrome?.header ?? false,
        tabs: prop?.chrome?.tabs ?? prop?.is_app ?? false,
        actions: prop?.chrome?.actions ?? false,
    };
}

/** A built-in icon, for `icon` under [[tabs]] and [[menu]] in lairport.toml and for `<NativeHeader>`. */
export type TabIcon =
    | 'bell'
    | 'book'
    | 'bookmark'
    | 'calendar'
    | 'camera'
    | 'cart'
    | 'chart'
    | 'chat'
    | 'check'
    | 'edit'
    | 'filter'
    | 'folder'
    | 'heart'
    | 'home'
    | 'inbox'
    | 'list'
    | 'map'
    | 'money'
    | 'plus'
    | 'search'
    | 'settings'
    | 'share'
    | 'star'
    | 'trash'
    | 'user'
    | 'wallet';

/** A button or menu item of `<NativeHeader>`. Give it an `href` or an `onClick`. */
export interface HeaderItem {
    /** What the item says, also to a screen reader. */
    label: string;
    /** Without one, or in an older app that lacks it, a button shows its label. */
    icon?: TabIcon;
    /** The page to open, as an Inertia visit. */
    href?: string;
    /** What a tap runs. */
    onClick?: () => void;
    /** Shows the item dimmed, and ignores taps. */
    disabled?: boolean;
    /** Draws the item in red, for something such as Delete. */
    destructive?: boolean;
}

/** What `<NativeHeader>` puts in the app's native header. */
export interface HeaderItems {
    /** The buttons. The header has room for two, and the others go first in its menu. */
    actions?: HeaderItem[];
    /** The items of the header's menu, above those of [[menu]] in lairport.toml. */
    menu?: HeaderItem[];
}

/** A download that ended in the desktop or Android app, as the window event `lairport:download` gives it in `detail`. */
export interface DesktopDownload {
    /** The address it came from. */
    url: string;
    /**
     * Where the file is on this device, or `null` when the download failed. The methods of
     * `native.files` can reach it on the desktop, and not on a phone.
     */
    path: string | null;
    success: boolean;
}

declare global {
    interface WindowEventMap {
        /** A download of the page ended. The desktop and Android apps send it, the latter from 0.14 on. */
        'lairport:download': CustomEvent<DesktopDownload>;
    }
}

const DESKTOPS: readonly Platform[] = ['macos', 'windows', 'linux'];

export type ImpactStyle = 'light' | 'medium' | 'heavy' | 'soft' | 'rigid';

export interface ShareData {
    title?: string;
    text?: string;
    url?: string;
    /**
     * Files to share: a `File`, such as a photo from `native.camera`, or a file on the phone. That is
     * the `MediaFile` that `as: 'path'` gave, which the other app sees under its `name`, or a path or
     * bare name from `native.files.download`. A `name` without an extension gets the file's own. The
     * page never reads a file on the phone, so its size doesn't matter, while the `File`s of one
     * call may hold 100 MB together. On a phone, needs `share = true` under [plugins]. A file on the
     * phone throws an `UnsupportedError` in a browser, in the desktop app, and in an app from before
     * 0.14.
     */
    files?: (File | MediaFile | string)[];
}

/**
 * A native call that failed. `code` says why: the plugin's own code when it has one, `denied` when
 * the app doesn't answer pages at this address, and `failed` for anything else.
 */
export class NativeError extends Error {
    constructor(
        message: string,
        /** Why it failed, such as `'denied'` or a plugin's own `'busy'`. */
        public readonly code: string,
        /** The plugin's key under [plugins], such as `'camera'`, or `null` for your own commands. */
        public readonly plugin: string | null = null,
        cause?: unknown,
    ) {
        super(message);
        this.name = 'NativeError';

        // A WebView older than Chromium 93 ignores the `cause` option of `Error`.
        if (cause !== undefined) {
            Object.defineProperty(this, 'cause', { value: cause, configurable: true, writable: true });
        }
    }
}

/** The installed app has no such feature: its plugin is off, or the app is older than the page. */
export class UnsupportedError extends NativeError {
    constructor(
        message: string,
        /** What the app lacks, such as `'camera'` or `'files.list'`. */
        public readonly feature: string,
        plugin: string | null = null,
        cause?: unknown,
    ) {
        super(message, 'unsupported', plugin, cause);
        this.name = 'UnsupportedError';
    }
}

/** The plugins whose Tauri name isn't their key under [plugins]. */
const PLUGIN_KEYS: Record<string, string> = {
    upload: 'transfer',
    'lairport-transfer': 'transfer',
    notifications: 'push-notifications',
};

/**
 * Lairport's own plugins, by key. Tauri knows them as `lairport-<key>` in apps from 0.14, and as
 * `<key>` in the apps before. The source writes the key, and `call` finds the name.
 */
const RENAMED = new Set([
    'browser',
    'camera',
    'device',
    'keyboard',
    'media',
    'microphone',
    'review',
    'share',
    'biometric-login',
    'oauth',
    'offline',
    'privacy-screen',
    'secure-storage',
    'sqlite',
]);

/** The Tauri name of each plugin that has answered a call in this app, by key. */
const answeredAs = new Map<string, string>();

/** What a method needs from the app, for `native.supports()`. */
interface Method {
    /** The plugin's key under [plugins], or the keys of which it needs one. Every app has the methods without. */
    plugin?: string | string[];
    /** The Lairport version that added the method, when that came after 0.14.0. */
    since?: string;
    /** Whether only the desktop app has the method, though phones have its plugin too. */
    desktop?: boolean;
    /** The command of the app's own plugins behind the method, to name the method when an app lacks it. */
    command?: string;
}

/** Every method of `native` that depends on the app. Add a line with each new method. */
const METHODS: Record<string, Method> = {
    setTheme: { command: 'plugin:lairport|set_theme' },
    toast: { command: 'plugin:lairport|toast' },
    share: { plugin: 'share', command: 'plugin:lairport|share' },
    forgetPages: { command: 'plugin:lairport|forget_pages' },
    'navigation.reset': { command: 'plugin:lairport|reset_navigation' },
    'navigation.refreshOnBack': {},
    'app.onPause': { command: 'plugin:lairport|register_listener' },
    'app.onResume': {},
    'app.onBack': {},
    'screen.lock': { command: 'plugin:lairport|lock_orientation' },
    'screen.unlock': {},
    'screen.keepAwake': { command: 'plugin:lairport|keep_awake' },
    'screen.allowSleep': {},
    'haptics.impact': { plugin: 'haptics' },
    'haptics.success': { plugin: 'haptics' },
    'haptics.warning': { plugin: 'haptics' },
    'haptics.error': { plugin: 'haptics' },
    'haptics.selection': { plugin: 'haptics' },
    'haptics.vibrate': { plugin: 'haptics' },
    'biometrics.method': { plugin: 'biometric', command: 'plugin:lairport|device_secure' },
    'biometrics.available': { plugin: 'biometric' },
    'biometrics.authenticate': { plugin: 'biometric' },
    'biometrics.verify': { plugin: 'biometric' },
    'browser.open': { plugin: 'browser' },
    'browser.close': { plugin: 'browser' },
    'deepLink.onOpen': { plugin: 'deep-link' },
    'device.installId': { plugin: 'device' },
    'device.model': { plugin: 'device' },
    'device.battery': { plugin: 'device' },
    'device.flashlight': { plugin: 'device' },
    'device.openSettings': { plugin: 'device' },
    'files.download': { plugin: 'transfer', command: 'plugin:path|resolve_directory' },
    'files.upload': { plugin: 'transfer' },
    'files.move': { command: 'plugin:lairport-files|move_file' },
    'files.copy': { command: 'plugin:lairport-files|copy_file' },
    'files.list': { command: 'plugin:lairport-files|list' },
    'files.delete': { command: 'plugin:lairport-files|delete_file' },
    'files.read': { plugin: 'fs' },
    'files.readText': { plugin: 'fs' },
    'files.write': { plugin: 'fs' },
    'files.writeText': { plugin: 'fs' },
    'files.exists': { plugin: 'fs' },
    'files.makeFolder': { plugin: 'fs' },
    'keyboard.hide': { plugin: 'keyboard' },
    'keyboard.onChange': { plugin: 'keyboard' },
    'keyboard.accessoryBar': { plugin: 'keyboard' },
    'media.play': { plugin: 'media' },
    'media.pause': { plugin: 'media' },
    'media.resume': { plugin: 'media' },
    'media.stop': { plugin: 'media' },
    'media.seek': { plugin: 'media' },
    'media.state': { plugin: 'media' },
    'media.onChange': { plugin: 'media' },
    'microphone.start': { plugin: 'microphone' },
    'microphone.pause': { plugin: 'microphone' },
    'microphone.resume': { plugin: 'microphone' },
    'microphone.stop': { plugin: 'microphone' },
    'microphone.recordings': { plugin: 'microphone' },
    'microphone.delete': { plugin: 'microphone' },
    'microphone.onLevel': { plugin: 'microphone' },
    'microphone.onInterrupt': { plugin: 'microphone' },
    'notifications.granted': { plugin: ['notification', 'push-notifications'] },
    'notifications.requestPermission': { plugin: ['notification', 'push-notifications'] },
    'notifications.send': { plugin: ['notification', 'push-notifications'] },
    'push.register': { plugin: 'push-notifications' },
    'push.registerWith': { plugin: 'push-notifications' },
    'push.unregister': { plugin: 'push-notifications' },
    'push.onTap': { plugin: 'push-notifications' },
    'push.onReceive': { plugin: 'push-notifications' },
    'review.request': { plugin: 'review' },
    'storage.get': { plugin: 'store' },
    'storage.put': { plugin: 'store' },
    'storage.has': { plugin: 'store' },
    'storage.forget': { plugin: 'store' },
    'clipboard.copy': { plugin: 'clipboard-manager' },
    'clipboard.read': { plugin: 'clipboard-manager' },
    'dialog.alert': { plugin: 'dialog' },
    'dialog.confirm': { plugin: 'dialog' },
    'dialog.pickFile': { plugin: 'dialog', desktop: true },
    'dialog.pickFiles': { plugin: 'dialog', desktop: true },
    'dialog.saveFile': { plugin: 'dialog', desktop: true },
    'dialog.actionSheet': { command: 'plugin:lairport|action_sheet' },
    'opener.open': { plugin: 'opener' },
    'os.version': { plugin: 'os' },
    'os.arch': { plugin: 'os' },
    'os.locale': { plugin: 'os' },
    'location.current': { plugin: 'geolocation' },
    'location.watch': { plugin: 'geolocation' },
    'scanner.scan': { plugin: 'barcode-scanner' },
    'scanner.cancel': { plugin: 'barcode-scanner' },
    'camera.takePhoto': { plugin: 'camera' },
    'camera.recordVideo': { plugin: 'camera' },
    'camera.checkPermissions': { plugin: 'camera' },
    'camera.requestPermissions': { plugin: 'camera' },
    'camera.restored': { plugin: 'camera' },
    'gallery.pickOne': { plugin: 'camera' },
    'gallery.pick': { plugin: 'camera' },
    'gallery.save': { plugin: 'camera' },
    'network.online': {},
    'network.onChange': {},
    'secureStorage.get': { plugin: 'secure-storage' },
    'secureStorage.put': { plugin: 'secure-storage' },
    'secureStorage.has': { plugin: 'secure-storage' },
    'secureStorage.forget': { plugin: 'secure-storage' },
    'biometricLogin.available': { plugin: 'biometric-login' },
    'biometricLogin.enabled': { plugin: 'biometric-login' },
    'biometricLogin.account': { plugin: 'biometric-login' },
    'biometricLogin.enable': { plugin: 'biometric-login' },
    'biometricLogin.enableResult': { plugin: 'biometric-login' },
    'biometricLogin.login': { plugin: 'biometric-login' },
    'biometricLogin.loginResult': { plugin: 'biometric-login' },
    'biometricLogin.disable': { plugin: 'biometric-login' },
    'privacyScreen.enable': { plugin: 'privacy-screen' },
    'privacyScreen.disable': { plugin: 'privacy-screen' },
    'privacyScreen.lockAfter': { plugin: 'privacy-screen' },
    'privacyScreen.lockAfterIdle': { plugin: 'privacy-screen' },
    'privacyScreen.status': { plugin: 'privacy-screen' },
    'privacyScreen.unlock': { plugin: 'privacy-screen' },
    'privacyScreen.onLock': { plugin: 'privacy-screen' },
    'privacyScreen.onUnlock': { plugin: 'privacy-screen' },
    'oauth.redirectUri': { plugin: 'oauth' },
    'oauth.signIn': { plugin: 'oauth' },
    'oauth.refresh': { plugin: 'oauth' },
    'oauth.pendingResult': { plugin: 'oauth' },
    'oauth.signOut': { plugin: 'oauth' },
    'db.select': { plugin: 'sqlite' },
    'db.selectOne': { plugin: 'sqlite' },
    'db.insert': { plugin: 'sqlite' },
    'db.update': { plugin: 'sqlite' },
    'db.delete': { plugin: 'sqlite' },
    'db.statement': { plugin: 'sqlite' },
    'db.transaction': { plugin: 'sqlite' },
    'db.migrate': { plugin: 'sqlite' },
    'db.use': { plugin: 'sqlite' },
    'db.wipe': { plugin: 'sqlite' },
    'sql.open': { plugin: 'sql' },
    'vault.open': { plugin: 'stronghold' },
    'updates.check': { plugin: 'updater' },
    'log.trace': { plugin: 'log' },
    'log.debug': { plugin: 'log' },
    'log.info': { plugin: 'log' },
    'log.warn': { plugin: 'log' },
    'log.error': { plugin: 'log' },
    'nfc.available': { plugin: 'nfc' },
    'nfc.scan': { plugin: 'nfc' },
    'nfc.write': { plugin: 'nfc' },
    'http.fetch': { plugin: 'http' },
    'websocket.connect': { plugin: 'websocket' },
    'autostart.enable': { plugin: 'autostart' },
    'autostart.disable': { plugin: 'autostart' },
    'autostart.enabled': { plugin: 'autostart' },
    'process.exit': { plugin: 'process' },
    'process.restart': { plugin: 'process' },
    'window.moveTo': { plugin: 'positioner' },
    'cli.matches': { plugin: 'cli' },
    'shell.run': { plugin: 'shell' },
    'shortcuts.register': { plugin: 'global-shortcut' },
    'offline.post': { plugin: 'offline' },
    'offline.put': { plugin: 'offline' },
    'offline.patch': { plugin: 'offline' },
    'offline.delete': { plugin: 'offline' },
    'offline.queued': { plugin: 'offline' },
    'offline.sync': { plugin: 'offline' },
    'offline.onSync': { plugin: 'offline' },
    'offline.forget': { plugin: 'offline' },
    'offline.retry': { plugin: 'offline' },
    'offline.clear': { plugin: 'offline' },
    'offline.as': { plugin: 'offline' },
};

/** The keys under [plugins] that the methods use. */
const KNOWN_PLUGINS = new Set(Object.values(METHODS).flatMap((method) => method.plugin ?? []));

/** The key under [plugins] of the plugin that Tauri knows as `name`. */
function pluginKey(name: string): string {
    const key = name.replace(/^lairport-/, '');

    return RENAMED.has(key) ? key : (PLUGIN_KEYS[name] ?? name);
}

/** The code a plugin gave its refusal, if any. */
function pluginCode(error: unknown): string | undefined {
    const code = error && typeof error === 'object' && 'code' in error ? error.code : undefined;

    return typeof code === 'string' && code !== '' ? code : undefined;
}

/** The text a command was refused with, if any. */
function refusalText(error: unknown): string | undefined {
    const said = error && typeof error === 'object' && 'message' in error ? error.message : error;

    return typeof said === 'string' && said !== '' ? said : undefined;
}

/**
 * What the command `sent` rejected with, as a `NativeError` that names the plugin by its key. This
 * is the only place that reads Tauri's own refusals. A release build says only "not allowed by
 * ACL", for a missing command and a wrong address alike, so there both read as unsupported.
 */
function nativeError(error: unknown, sent: string): NativeError {
    const [, plugin, name] = sent.match(/^plugin:([^|]+)\|(.*)$/) ?? [undefined, undefined, sent];
    const key = plugin === undefined ? null : pluginKey(plugin);
    const command = key && RENAMED.has(key) ? `plugin:${key}|${name}` : sent;
    const message = refusalText(error) ?? `The native command \`${command}\` failed.`;
    const refused = `${plugin === undefined ? '' : `${plugin}.`}${name} not allowed`;

    if (message.startsWith(`${refused} on window`) || message.startsWith(`${refused} on origin`)) {
        return new NativeError(
            "This page's address may not call the app's native code. Set `server.url` in lairport.toml to the address your pages load from, run `lairport sync`, and release a new build.",
            'denied',
            key,
            error,
        );
    }

    const missing =
        [
            `${refused}. Plugin not found`,
            `${refused}. Command not found`,
            `${refused}. Permissions associated`,
            `Command ${sent} not allowed by ACL`,
            `plugin ${plugin} not found`,
            `Command ${name} not found`,
        ].some((refusal) => message.startsWith(refusal)) || /^No command \S+ found for plugin /.test(message);

    return missing ? unsupported(command, key, error) : new NativeError(message, pluginCode(error) ?? 'failed', key, error);
}

/** Says which feature the app lacks, and how to add it. */
function unsupported(command: string, key: string | null, cause: unknown): UnsupportedError {
    if (key === null) {
        return new UnsupportedError(
            `This app has no \`${command}\` command. Check \`native.supports('${command}')\` before you call it. To add it, write the command in apps/native/src/lib.rs, and release a new build.`,
            command,
            null,
            cause,
        );
    }

    const method = Object.keys(METHODS).find((name) => METHODS[name].command === command);

    if (method || key === 'lairport' || key === 'lairport-files') {
        return tooOld(method ?? command.split('|')[1], key, cause);
    }

    if (!KNOWN_PLUGINS.has(key)) {
        const permissions = refusalText(cause)?.match(/Permissions associated with this command: (.+)/)?.[1];
        const table = `[plugins.custom.${key}]`;

        return new UnsupportedError(
            permissions
                ? `Your pages may not call \`${command}\`. Add a permission that allows it to \`permissions\` under ${table} in lairport.toml, run \`lairport sync\`, and release a new build. These allow it: ${permissions}.`
                : `This app has no \`${command}\`, or your pages may not call it. Check that lairport.toml has the plugin under ${table}, with a permission for the command in \`permissions\`. Then run \`lairport sync\`, and release a new build.`,
            key,
            key,
            cause,
        );
    }

    return new UnsupportedError(
        pluginInstalled(key, cause)
            ? `This app has an older version of \`${key}\`, without what this page calls. Run \`lairport upgrade\`, and release a new build.`
            : `This app has no \`${key}\`. Check \`native.supports('${key}')\` before you call it. To add it, set \`${key} = true\` under [plugins] in lairport.toml, run \`lairport sync\`, and release a new build.`,
        key,
        key,
        cause,
    );
}

function tooOld(method: string, key: string | null, cause: unknown): UnsupportedError {
    return new UnsupportedError(
        `This app is too old for \`native.${method}\`. Check \`native.supports('${method}')\` before you call it.`,
        method,
        key,
        cause,
    );
}

/** The failure of a command that several methods share, naming the `method` that the page called. */
function failureOf(method: string, error: unknown): unknown {
    return error instanceof UnsupportedError ? tooOld(method, error.plugin, error.cause) : error;
}

/** What `method` rejects with where nothing can answer it, such as in a browser. */
function needsApp(method: string, plugin: string, app = 'app'): UnsupportedError {
    return new UnsupportedError(
        `\`native.${method}\` needs the ${app}. Check \`native.supports('${plugin}')\` before you call it.`,
        plugin,
        plugin,
    );
}

/** Whether the app can't run the call at all, which the developer has to hear about. */
function unreachable(error: unknown): boolean {
    return error instanceof UnsupportedError || (error instanceof NativeError && error.code === 'denied');
}

const warned = new Set<string>();

/** Warns once about `feature`, in debug builds only. */
function warnOnce(feature: string, message: string): void {
    if (appDetails()?.debug && !warned.has(feature)) {
        warned.add(feature);
        console.warn(message);
    }
}

/** Warns once of a failure that the page can't catch, such as one behind a call that already returned. */
function warnOfFailure(error: unknown): void {
    const message = error instanceof Error ? error.message : String(error);

    if (!warned.has(message)) {
        warned.add(message);
        console.warn(message);
    }
}

/** Calls each callback with `value`. One that throws doesn't stop the others. */
function callEach<T>(callbacks: Set<(value: T) => void>, value: T): void {
    for (const callback of [...callbacks]) {
        // An earlier callback may have stopped this one.
        if (!callbacks.has(callback)) {
            continue;
        }

        try {
            callback(value);
        } catch (error) {
            console.error(error);
        }
    }
}

/** Waits for `call`, or for `fallback` in an app without the feature, as an extra must not break the page. */
async function orElse<T>(call: Promise<T>, fallback: () => T | Promise<T>): Promise<T> {
    try {
        return await call;
    } catch (error) {
        if (!(error instanceof UnsupportedError)) {
            throw error;
        }

        warnOnce(error.feature, error.message);

        return fallback();
    }
}

/** A file's bytes in base64, read in chunks so a large file doesn't overflow the call stack. */
async function base64(file: Blob): Promise<string> {
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = '';

    for (let at = 0; at < bytes.length; at += 0x8000) {
        binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
    }

    return btoa(binary);
}

/** Why the share sheet refused, as `ShareError`'s `code` says it. */
export type ShareErrorCode = 'busy' | 'closed' | 'nothingToShare' | 'notAllowed' | 'unavailable';

/**
 * The share sheet refused. `code` says why: `busy` while the sheet, or another plugin's screen, is
 * already open, `closed` when the app's screen closed behind it, `nothingToShare` without text, a
 * url, or files, `notAllowed` for files that are too large or that the app may not share, and
 * `unavailable` when the sheet can't open or a file can't be copied.
 */
export class ShareError extends NativeError {
    declare readonly code: ShareErrorCode;

    constructor(message: string, code: ShareErrorCode, cause?: unknown) {
        super(message, code, 'share', cause);
        this.name = 'ShareError';
    }
}

/** Calls the share plugin, turning its refusals into a `ShareError`. */
async function callShare<T>(command: string, args: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await call<T>(command, args);
    } catch (error) {
        if (error instanceof NativeError && !unreachable(error) && pluginCode(error.cause)) {
            throw new ShareError(error.message, error.code as ShareErrorCode, error.cause);
        }

        throw error;
    }
}

/** The most the `File`s of one share may hold together, and how much of one the page reads at a time. */
const MOST_SHARED = 100 * 1024 * 1024;
const SHARED_PIECE = 1024 * 1024;

/** Copies `file` to the app piece by piece, so the page never holds all of it in base64. */
async function writeShared(file: File): Promise<Record<string, string>> {
    // Not crypto.randomUUID(), which a page served over plain http doesn't have.
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
    let at = 0;

    // An empty file is one empty piece.
    do {
        await callShare('plugin:share|write', { id, name: file.name, data: await base64(file.slice(at, at + SHARED_PIECE)) });
        at += SHARED_PIECE;
    } while (at < file.size);

    return { id, name: file.name, type: file.type };
}

/**
 * Whether the file is on the phone, where the app reads it by its path and the page never does. A
 * `File` can have a `path` too, which react-dropzone adds, and the page has its bytes.
 */
function isOnPhone(file: File | MediaFile | string): file is MediaFile | string {
    return typeof file === 'string' || ('path' in file && !(file instanceof Blob));
}

/** The files as the share plugin takes them, each as `send` gives a `File`. */
async function sharedFiles(files: (File | MediaFile | string)[], send: (file: File) => Promise<Record<string, string>>) {
    const shared = [];

    // One after another, so only one piece is in memory at a time.
    for (const file of files) {
        if (typeof file === 'string') {
            shared.push({ path: file });
        } else {
            shared.push(isOnPhone(file) ? { path: file.path, name: file.name, type: file.type } : await send(file));
        }
    }

    return shared;
}

/**
 * Shares through the share plugin, resolving whether the user shared, or `undefined` when the
 * app doesn't have the plugin.
 */
async function shareOnPhone(data: ShareData): Promise<boolean | undefined> {
    const given = data.files ?? [];
    const size = given.reduce((total, file) => total + (isOnPhone(file) ? 0 : file.size), 0);

    if (size > MOST_SHARED) {
        throw new ShareError(
            'The files are over 100 MB together. Save a large file with `native.files.download()`, then share its `name`.',
            'notAllowed',
        );
    }

    if (given.some(isOnPhone) && !appDetails()?.lairport) {
        throw new UnsupportedError(
            'This app is too old to share a file by its path. Pass a `File`, or run `lairport upgrade`, and release a new build.',
            'share',
            'share',
        );
    }

    try {
        const files = await sharedFiles(given, writeShared).catch((error) => {
            if (!(error instanceof UnsupportedError)) {
                throw error;
            }

            // An app from before 0.14 can't write pieces, and takes each file whole.
            return sharedFiles(given, async (file) => ({ name: file.name, type: file.type, data: await base64(file) }));
        });
        const result = await callShare<{ shared: boolean }>('plugin:share|share', {
            share: { title: data.title, text: data.text, url: data.url, files },
        });

        // The plugin always answers; anything else isn't the share plugin.
        return typeof result?.shared === 'boolean' ? result.shared : undefined;
    } catch (error) {
        // Text and links have another way out, but files need the plugin.
        if (error instanceof UnsupportedError && !given.length) {
            return undefined;
        }

        throw error;
    }
}

export interface NotificationOptions {
    body?: string;
}

export interface AuthenticateOptions {
    /** The prompt's title on Android. Defaults to "Verify it's you". */
    title?: string;
    /** Let the user fall back to the phone's passcode, PIN, or pattern. Defaults to `true`. */
    allowDeviceCredential?: boolean;
    /** The label of the cancel button. */
    cancelTitle?: string;
}

interface TauriInternals {
    invoke<T>(command: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
    transformCallback?(callback: (raw: unknown) => void): number;
    unregisterCallback?(id: number): void;
}

function internals(): TauriInternals | undefined {
    if (typeof window === 'undefined') {
        return undefined;
    }

    return (window as unknown as { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__;
}

/** The phone's native APIs, or `undefined` in a browser and in the desktop app. */
function phone(): TauriInternals | undefined {
    return native.isDesktop() ? undefined : internals();
}

/** What the app says about itself, in `window.__LAIRPORT__`. Apps from before 0.14 name only their platform. */
interface AppDetails {
    platform?: string;
    /** The app's own version, `version` under [app]. */
    version?: string;
    /** The Lairport version that generated the app. */
    lairport?: string;
    /** The keys of the plugins on this platform. Empty at an address that may not call native code. */
    plugins?: string[];
    /** Your own commands that pages may call. */
    commands?: string[];
    /** Whether this is a debug build. */
    debug?: boolean;
}

function appDetails(): AppDetails | undefined {
    return (window as unknown as { __LAIRPORT__?: AppDetails }).__LAIRPORT__;
}

/** The app's version from the `Lairport/1.2.0 (` marker in the user agent, which every released app sends. */
function markedVersion(): string | null {
    return (typeof navigator !== 'undefined' && navigator.userAgent?.match(/\bLairport\/(\S+) \(/)?.[1]) || null;
}

/** Whether `version` is `minimum` or newer, by its three numbers. `false` when either can't be read. */
function isAtLeast(version: string | null | undefined, minimum: string): boolean {
    const [have, want] = [version ?? '', minimum].map((text) => text.match(/^(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/)?.slice(1).map(Number));

    if (!have || !want) {
        return false;
    }

    const differs = have.findIndex((number, at) => number !== want[at]);

    return differs === -1 || have[differs] > want[differs];
}

/**
 * Whether the app has the plugin with this key under [plugins], though it refused a call with
 * `refusal`. Apps from before 0.14 don't list their plugins. There, the refusal may say which of
 * the plugin and the command is missing, and otherwise an earlier answer shows the plugin.
 */
function pluginInstalled(key: string, refusal: unknown): boolean {
    const text = refusalText(refusal) ?? '';

    if (appDetails()?.plugins?.includes(key)) {
        return true;
    }

    if (/^\S+ not allowed\. Plugin not found|^plugin \S+ not found/.test(text)) {
        return false;
    }

    return (
        answeredAs.has(key) ||
        /^\S+ not allowed\. (Command not found|Permissions associated)|^Command \S+ not found|^No command \S+ found for plugin /.test(text)
    );
}

/** The platform the app names, or one read from the WebView's user agent in apps synced before it did. */
function nativePlatform(): Platform {
    const named = appDetails()?.platform;

    if (named && (['ios', 'android', ...DESKTOPS] as string[]).includes(named)) {
        return named as Platform;
    }

    const agent = typeof navigator === 'undefined' ? '' : navigator.userAgent;

    if (/android/i.test(agent)) {
        return 'android';
    }

    if (/windows/i.test(agent)) {
        return 'windows';
    }

    if (/linux|x11/i.test(agent)) {
        return 'linux';
    }

    // iPads say Macintosh too, but have a touch screen.
    if (/macintosh/i.test(agent) && !(navigator.maxTouchPoints > 1)) {
        return 'macos';
    }

    return 'ios';
}

/** Calls a phone-only plugin command, or does nothing in a browser or the desktop app. */
async function callPhone<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    return phone() ? call<T>(command, args) : undefined;
}

/**
 * Calls a native plugin command, or does nothing outside the app. Rejects with a `NativeError`.
 * A plugin in `RENAMED` is called by its new name first, and by its old one in an app without that.
 * A command that takes raw bytes as `args` takes its arguments in `headers`.
 */
async function call<T>(
    command: string,
    args?: Record<string, unknown> | Uint8Array,
    headers?: Record<string, string>,
): Promise<T | undefined> {
    const tauri = internals();

    if (!tauri) {
        return undefined;
    }

    const written = command.match(/^plugin:([^|]+)\|/)?.[1];

    if (written === undefined) {
        return sendCommand<T>(tauri, command, args, headers);
    }

    const key = pluginKey(written);
    const callAs = async (name: string) => {
        const result = await sendCommand<T>(tauri, command.replace(`plugin:${written}|`, `plugin:${name}|`), args, headers);
        answeredAs.set(key, name);

        return result;
    };

    // Two plugins of other names can share a key, as `upload` and `lairport-transfer` do.
    if (!RENAMED.has(key)) {
        return callAs(written);
    }

    const known = answeredAs.get(key);

    if (known) {
        return callAs(known);
    }

    try {
        return await callAs(`lairport-${key}`);
    } catch (error) {
        if (!(error instanceof UnsupportedError)) {
            throw error;
        }

        return callAs(key);
    }
}

/** Sends `command` to the app as it is, turning a refusal into a `NativeError`. */
async function sendCommand<T>(
    tauri: TauriInternals,
    command: string,
    args?: Record<string, unknown> | Uint8Array,
    headers?: Record<string, string>,
): Promise<T> {
    try {
        return await (headers ? tauri.invoke<T>(command, args, { headers }) : tauri.invoke<T>(command, args));
    } catch (error) {
        throw nativeError(error, command);
    }
}

/** Calls a native command that only adds polish, doing nothing in an app without it. */
async function callExtra(command: string, args?: Record<string, unknown>, method?: string): Promise<void> {
    const called = callPhone(command, args).catch((error) => {
        throw method ? failureOf(method, error) : error;
    });
    await orElse<unknown>(called, () => undefined);
}

/** What pages report that this app has no command for. A page load clears it. */
const notReported = new Set<string>();

/** Tells the app what the page does, for an app that wants to know. One that lacks the command is told once. */
function tellApp(command: string, args?: Record<string, unknown>): void {
    if (notReported.has(command)) {
        return;
    }

    callPhone(command, args).catch((error) => {
        if (error instanceof UnsupportedError) {
            notReported.add(command);
        }
    });
}

/** Runs `own`, a command of the app's own, where `has` is true. Runs `plugin` elsewhere, and in an app without that command. */
async function ownOrPlugin<T>(has: boolean, own: () => Promise<T>, plugin: () => Promise<T>): Promise<T> {
    if (!has) {
        return plugin();
    }

    try {
        return await own();
    } catch (error) {
        if (!(error instanceof UnsupportedError)) {
            throw error;
        }

        return plugin();
    }
}

/**
 * Plays a haptic: `own` with the app's command on iOS, where the plugin's can crash, as it leaves
 * the main thread, and `command` with the plugin.
 *
 * Upstream: https://github.com/tauri-apps/plugins-workspace/issues/2471. Remove when the haptics
 * plugin makes its generators on the main thread.
 */
async function playHaptic(own: { kind: string; style?: string }, command: string, args?: Record<string, unknown>): Promise<void> {
    await ownOrPlugin<unknown>(
        native.platform() === 'ios',
        () => call('plugin:lairport|haptic', own),
        () => callExtra(command, args),
    );
}

/** Haptics. An app without the plugin does nothing, so a missing tap never breaks a form. */
const haptics = {
    /** A tap, as when a view lands or snaps into place. */
    async impact(style: ImpactStyle = 'medium'): Promise<void> {
        await playHaptic({ kind: 'impact', style }, 'plugin:haptics|impact_feedback', { style });
    },

    /** The haptic for a task that succeeded. */
    async success(): Promise<void> {
        await playHaptic({ kind: 'notification', style: 'success' }, 'plugin:haptics|notification_feedback', { type: 'success' });
    },

    /** The haptic for a task that needs attention. */
    async warning(): Promise<void> {
        await playHaptic({ kind: 'notification', style: 'warning' }, 'plugin:haptics|notification_feedback', { type: 'warning' });
    },

    /** The haptic for a task that failed. */
    async error(): Promise<void> {
        await playHaptic({ kind: 'notification', style: 'error' }, 'plugin:haptics|notification_feedback', { type: 'error' });
    },

    /** The light tick of a changing selection, such as a picker value. */
    async selection(): Promise<void> {
        await playHaptic({ kind: 'selection' }, 'plugin:haptics|selection_feedback');
    },

    /** Vibrates for the given number of milliseconds. */
    async vibrate(milliseconds: number): Promise<void> {
        await callExtra('plugin:haptics|vibrate', { duration: milliseconds });
    },
};

/** How `native.biometrics.authenticate` checks it's the user. */
export type VerificationMethod = 'face' | 'fingerprint' | 'iris' | 'passcode';

/**
 * Why `native.biometrics.verify` could not confirm it's the user: they `cancelled`, too many
 * failed tries brought a `lockout`, the check is `unavailable` on this device, or it `failed`.
 */
export type VerificationFailure = 'cancelled' | 'lockout' | 'unavailable' | 'failed';

/** What `native.biometrics.verify` answers. */
export type VerificationResult = { verified: true } | { verified: false; reason: VerificationFailure };

/** What the codes of `tauri-plugin-biometric` mean, on iOS and Android. Any other code is `failed`. */
const VERIFICATION_FAILURES: Record<string, VerificationFailure> = {
    userCancel: 'cancelled',
    systemCancel: 'cancelled',
    appCancel: 'cancelled',
    userFallback: 'cancelled',
    biometryLockout: 'lockout',
    biometryNotAvailable: 'unavailable',
    biometryNotEnrolled: 'unavailable',
    passcodeNotSet: 'unavailable',
};

interface BiometricStatus {
    isAvailable: boolean;
    biometryType?: number;
    errorCode?: string;
}

/** Whether this is an app that can check it's the user: on a phone or a Mac, not on Windows or Linux. */
function checksBiometrics(): boolean {
    return native.isMobile() || native.platform() === 'macos';
}

/** Whether a Mac app refused as it has no Touch ID, like those from before 0.14. There `native.biometrics` does nothing. */
function macWithoutTouchId(error: unknown): boolean {
    return native.platform() === 'macos' && error instanceof UnsupportedError;
}

/**
 * Checks that it's the user, on phones and with Touch ID on a Mac. Needs `biometric = true` under
 * [plugins]. The desktop app on Windows and Linux has no biometrics, as a browser has none.
 */
const biometrics = {
    /**
     * How `authenticate` will check it's the user: `'face'`, `'fingerprint'`, or `'iris'` when one
     * is set up, `'passcode'` when the device only has a passcode, PIN, pattern, or a Mac's
     * password, and `null` when it has none or this is not the app on a phone or a Mac.
     */
    async method(): Promise<VerificationMethod | null> {
        if (!checksBiometrics()) {
            return null;
        }

        const status = await call<BiometricStatus>('plugin:biometric|status').catch((error) => {
            if (!macWithoutTouchId(error)) {
                throw error;
            }

            return undefined;
        });

        if (status?.isAvailable) {
            return ({ 2: 'face', 3: 'iris', 4: 'iris' } as const)[status.biometryType ?? 1] ?? 'fingerprint';
        }

        return (await hasPasscode(status)) ? 'passcode' : null;
    },

    /**
     * Whether `authenticate` can check it's the user, with biometrics or the device's passcode.
     * Call `method()` to tell which.
     */
    async available(): Promise<boolean> {
        return (await biometrics.method()) !== null;
    },

    /**
     * Asks the user to confirm it's them, with biometrics or else the device's passcode. Resolves
     * `true` once they do, and `false` when they cancel, fail, or the device can't check,
     * including in a browser. Call `verify()` to tell which. Pass `allowDeviceCredential: false`
     * to accept biometrics only. Throws `UnsupportedError` in a phone app without the plugin.
     *
     * The answer goes to your page, and your server can't check it. Use it to guard the screen, not
     * as access control: a route that needs proof must ask for a password or a passkey itself.
     */
    async authenticate(reason: string, options: AuthenticateOptions = {}): Promise<boolean> {
        return (await biometrics.verify(reason, options)).verified;
    },

    /**
     * Asks as `authenticate` does, and says why when it could not confirm it's the user. A browser
     * and the desktop app on Windows and Linux answer `unavailable`.
     *
     * ```ts
     * const check = await native.biometrics.verify('Unlock your wallet');
     *
     * if (!check.verified && check.reason === 'lockout') {
     *     // Too many tries. Ask for the password.
     * }
     * ```
     */
    async verify(reason: string, options: AuthenticateOptions = {}): Promise<VerificationResult> {
        if (!checksBiometrics()) {
            return { verified: false, reason: 'unavailable' };
        }

        try {
            // Without a title, Android names the sensor, such as "Fingerprint", even for a PIN fallback.
            await call('plugin:biometric|authenticate', {
                reason,
                title: "Verify it's you",
                allowDeviceCredential: true,
                ...options,
            });

            return { verified: true };
        } catch (error) {
            if (macWithoutTouchId(error)) {
                return { verified: false, reason: 'unavailable' };
            }

            if (!(error instanceof NativeError) || unreachable(error)) {
                throw error;
            }

            return { verified: false, reason: VERIFICATION_FAILURES[error.code] ?? 'failed' };
        }
    },
};

/**
 * Whether a device without usable biometrics has a passcode. iOS and macOS report a missing one in
 * the biometric status; Android's WebView can't tell, so the app's own plugin asks the system.
 */
async function hasPasscode(status: BiometricStatus | undefined): Promise<boolean> {
    if (native.platform() !== 'android') {
        return status !== undefined && status.errorCode !== 'passcodeNotSet';
    }

    try {
        return (await call<{ secure: boolean }>('plugin:lairport|device_secure'))?.secure ?? false;
    } catch {
        // Apps synced before the plugin existed don't have it.
        return false;
    }
}

export interface Coordinates {
    latitude: number;
    longitude: number;
    /** How far off the reading may be, in meters. */
    accuracy: number;
}

export interface ScanOptions {
    /**
     * Show the camera behind the page instead of over it. Give the page a transparent background
     * and a Cancel button while it scans. Defaults to `true` on Android, and to `false` on iOS,
     * where the app draws a Cancel button over the camera. An iOS app from before that button
     * scans behind the page unless you set `false`. On iOS, `true` can hang the app once a code
     * is read.
     *
     * Upstream: https://github.com/tauri-apps/plugins-workspace/pull/3349. Remove when it ships.
     */
    windowed?: boolean;
    /** Which camera to use. Defaults to `back`. */
    camera?: 'back' | 'front';
    /**
     * How long to look for a code, in milliseconds, before the camera closes and `scan()` resolves
     * `null`. Counts from when the user has allowed the camera. Without it, the camera stays open
     * until it reads a code or the user cancels.
     */
    timeout?: number;
}

/** The file the app's key-value storage lives in. The app opens a store only by one plain name that ends in `.json`. */
const STORE = 'lairport.json';
let store: Promise<number> | undefined;

/** The native store's resource ID, loaded once per page. */
function nativeStore(): Promise<number> {
    store ??= call<number>('plugin:store|load', {
        path: STORE,
        options: {},
    }).then(
        (rid) => rid ?? 0,
        (error) => {
            store = undefined;
            throw error;
        },
    );

    return store;
}

function webStorage(): Storage | undefined {
    try {
        return typeof localStorage === 'undefined' ? undefined : localStorage;
    } catch {
        return undefined;
    }
}

/**
 * Small values the app keeps on the device between launches, like Laravel's cache: settings,
 * a draft, the last tab. In a browser they live in `localStorage`. Not for secrets.
 */
const storage = {
    /** The value stored under `key`, or `fallback` when there is none. */
    async get<T>(key: string, fallback?: T): Promise<T | undefined> {
        if (internals()) {
            const [value, exists] = (await call<[T, boolean]>('plugin:store|get', {
                rid: await nativeStore(),
                key,
            })) ?? [undefined, false];

            return exists ? value : fallback;
        }

        const text = webStorage()?.getItem(key);

        if (text == null) {
            return fallback;
        }

        // A value another script stored, or one cut short, isn't JSON; it reads as missing.
        try {
            return JSON.parse(text) as T;
        } catch {
            return fallback;
        }
    },

    /** Stores `value`, which must be JSON, under `key`. */
    async put(key: string, value: unknown): Promise<void> {
        if (internals()) {
            await call('plugin:store|set', { rid: await nativeStore(), key, value });

            return;
        }

        webStorage()?.setItem(key, JSON.stringify(value));
    },

    /** Whether anything is stored under `key`. */
    async has(key: string): Promise<boolean> {
        return (await storage.get(key)) !== undefined;
    },

    /** Removes `key`. */
    async forget(key: string): Promise<void> {
        if (internals()) {
            await call('plugin:store|delete', { rid: await nativeStore(), key });

            return;
        }

        webStorage()?.removeItem(key);
    },
};

/** Why the in-app browser refused, as `BrowserError`'s `code` says it. */
export type BrowserErrorCode = 'busy' | 'closed' | 'notAllowed' | 'unavailable';

/**
 * The in-app browser refused. `code` says why: `busy` while a page, or another plugin's screen, is
 * already open, `closed` when the app's screen closed behind the page, `notAllowed` for an address
 * that isn't an http or https page or an option it can't use, and `unavailable` when it can't open.
 */
export class BrowserError extends NativeError {
    declare readonly code: BrowserErrorCode;

    constructor(message: string, code: BrowserErrorCode, cause?: unknown) {
        super(message, code, 'browser', cause);
        this.name = 'BrowserError';
    }
}

/** Calls the browser plugin, turning its refusals into a `BrowserError`. */
async function callBrowser<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await call<T>(command, args);
    } catch (error) {
        if (error instanceof NativeError && !unreachable(error) && pluginCode(error.cause)) {
            throw new BrowserError(error.message, error.code as BrowserErrorCode, error.cause);
        }

        throw error;
    }
}

/** The full address of a web page. Other schemes, such as `javascript:`, would run code rather than show a page. */
function webPage(url: string): string {
    try {
        const page = new URL(absolute(url));

        if (page.protocol === 'https:' || page.protocol === 'http:') {
            return page.href;
        }
    } catch {
        // Not an address at all.
    }

    throw new BrowserError(
        `native.browser opens http and https pages, not "${url}". Pass a full address, or a path on your server such as \`/terms\`.`,
        'notAllowed',
    );
}

/** How the in-app browser looks around the page. An app from before 0.14 ignores it. */
export interface BrowserOptions {
    /** The toolbar's color, as `#rgb` or `#rrggbb`. The phone's own by default. */
    toolbarColor?: string;
    /** `light` or `dark` whatever the phone uses, or `system` to follow the phone. */
    colorScheme?: 'light' | 'dark' | 'system';
}

/**
 * An in-app browser: a web page over the app, such as your terms or a help article, in a Custom
 * Tab on Android and a Safari view on iOS. Needs `browser = true` under [plugins]. Alpha.
 */
const browser = {
    /**
     * Opens `url`, an http or https page or a path on your server such as `/terms`, resolving once
     * the user or `close` closes it. `options` sets the colors around the page. The desktop app
     * opens it in the default browser and a browser in a new tab, resolving straight away. A
     * refusal throws a `BrowserError`.
     */
    async open(url: string, options?: BrowserOptions): Promise<void> {
        const page = webPage(url);

        if (phone()) {
            await callBrowser('plugin:browser|open', { url: page, options });

            return;
        }

        if (native.isNative()) {
            await call('plugin:opener|open_url', { url: page });

            return;
        }

        window.open(page, '_blank', 'noopener');
    },

    /**
     * Closes the open page on iOS, such as after a payment, and resolves `true`. Resolves `false`
     * when no page is open, and always on Android, where only the user can close a Custom Tab, in
     * the desktop app, in a browser, and in an app from before 0.14.
     */
    async close(): Promise<boolean> {
        return phone() ? orElse(callBrowser<boolean>('plugin:browser|close').then((closed) => closed ?? false), () => false) : false;
    },
};

export interface AlertOptions {
    title?: string;
    /** The icon on desktops: `'info'` (the default), `'warning'`, or `'error'`. */
    kind?: 'info' | 'warning' | 'error';
}

export interface ConfirmOptions extends AlertOptions {
    /** The confirming button's label, such as `'Delete'`. Defaults to OK. */
    okLabel?: string;
    /** The other button's label. Defaults to Cancel. */
    cancelLabel?: string;
}

/** The files a picker offers, such as `{ name: 'Images', extensions: ['png', 'jpg'] }`. */
export interface FileFilter {
    /** What the picker calls them. */
    name: string;
    /** Their extensions, without the dot. */
    extensions: string[];
}

/** Opens a picker of the desktop app for `native.dialog.<method>`, or rejects with what to use `instead`. */
async function openPicker<T>(method: string, command: string, options: Record<string, unknown>, instead: string): Promise<T> {
    if (!native.isDesktop()) {
        throw new UnsupportedError(`\`native.dialog.${method}\` needs the desktop app. ${instead}`, `dialog.${method}`, 'dialog');
    }

    return (await call<T>(command, { options })) as T;
}

const USE_FILE_INPUT = 'On a phone and in a browser, use `<input type="file">`, which gives your page a `File`.';

/**
 * Shows a dialog, resolving whether the user pressed OK. On a phone it's the app's own, whose OK and
 * Cancel the app's `lang` files can translate. On iOS the plugin's may also never show. The plugin
 * answers with the pressed button, `ok` for OK.
 *
 * Upstream: https://github.com/tauri-apps/plugins-workspace/issues/3237, for iOS. Remove when the
 * dialog plugin answers without a view controller.
 */
async function showDialog(message: string, options: ConfirmOptions, buttons: unknown, ok: string): Promise<boolean> {
    const { title, kind, okLabel, cancelLabel } = options;

    return ownOrPlugin(
        native.isMobile(),
        async () => (await call<{ ok: boolean }>('plugin:lairport|message_dialog', { title, message, okLabel, cancelLabel }))?.ok ?? false,
        async () => (await call<string>('plugin:dialog|message', { message, title, kind, buttons })) === ok,
    );
}

/**
 * The system's own alert and confirm dialogs, and the desktop's file pickers. Every app has them.
 * In a browser the first two are `window.alert` and `window.confirm`.
 */
const dialog = {
    /** Shows `message` with an OK button, resolving once the user closes it. */
    async alert(message: string, options: AlertOptions = {}): Promise<void> {
        if (internals()) {
            await showDialog(message, { title: options.title, kind: options.kind }, 'Ok', 'Ok');

            return;
        }

        if (typeof window !== 'undefined' && typeof window.alert === 'function') {
            window.alert(message);
        }
    },

    /** Asks the user to confirm `message`, resolving `true` when they press OK. */
    async confirm(message: string, options: ConfirmOptions = {}): Promise<boolean> {
        if (internals()) {
            const cancelLabel = options.cancelLabel || 'Cancel';
            const shown = { ...options, okLabel: options.okLabel || undefined, cancelLabel };

            if (!options.okLabel && !options.cancelLabel) {
                return showDialog(message, shown, 'OkCancel', 'Ok');
            }

            // Custom labels come back as the pressed button's label.
            const ok = options.okLabel || 'OK';

            return showDialog(message, shown, { OkCancelCustom: [ok, cancelLabel] }, ok);
        }

        return typeof window !== 'undefined' && typeof window.confirm === 'function' && window.confirm(message);
    },

    /**
     * Asks the user for a file, resolving its path, or `null` when they cancel. Read it with
     * `native.files.read`, which needs `fs = true` under [plugins]. Every script on your pages can
     * then read and change that file too.
     *
     * Only the desktop app has it. On a phone and in a browser it throws an `UnsupportedError`,
     * so use `<input type="file">` there.
     *
     * ```ts
     * const path = await native.dialog.pickFile({ filters: [{ name: 'Images', extensions: ['png', 'jpg'] }] });
     * ```
     */
    async pickFile(options: { multiple?: false; filters?: FileFilter[] } = {}): Promise<string | null> {
        const sent = { multiple: false, filters: options.filters ?? [] };

        return openPicker('pickFile', 'plugin:dialog|open', sent, USE_FILE_INPUT);
    },

    /** Asks the user for any number of files, as `pickFile` does for one. Resolves `[]` when they cancel. */
    async pickFiles(options: { filters?: FileFilter[] } = {}): Promise<string[]> {
        const sent = { multiple: true, filters: options.filters ?? [] };

        return (await openPicker<string[] | null>('pickFiles', 'plugin:dialog|open', sent, USE_FILE_INPUT)) ?? [];
    },

    /**
     * Asks the user where to save a file, suggesting `name`, and resolves the path they chose, or
     * `null` when they cancel. It saves nothing itself: write the file with `native.files.write`,
     * which needs `fs = true` under [plugins].
     *
     * Only the desktop app has it. On a phone and in a browser it throws an `UnsupportedError`,
     * so give the file to `native.share` there.
     *
     * ```ts
     * const path = await native.dialog.saveFile({ name: 'report.csv' });
     *
     * if (path) {
     *     await native.files.writeText(path, csv);
     * }
     * ```
     */
    async saveFile(options: { name?: string; filters?: FileFilter[] } = {}): Promise<string | null> {
        const sent = { defaultPath: options.name, filters: options.filters ?? [] };

        return openPicker('saveFile', 'plugin:dialog|save', sent, 'On a phone and in a browser, give the file to `native.share`.');
    },

    /**
     * Offers a list of actions, resolving the chosen one's label, or `null` when the user cancels.
     * A bottom sheet on Android and the system's action sheet on iOS, which need no plugin. The
     * desktop app, a browser, and an app older than this command show a dialog in the page instead.
     *
     * ```ts
     * const choice = await native.dialog.actionSheet({
     *     title: 'Receipt',
     *     actions: ['Share', 'Duplicate', { label: 'Delete', destructive: true }],
     * });
     *
     * if (choice === 'Delete') { ... }
     * ```
     */
    async actionSheet(options: ActionSheetOptions): Promise<string | null> {
        const actions = options.actions.map((action) => (typeof action === 'string' ? { label: action } : action));
        const inPage = () => sheetInPage(options, actions);
        const onPhone = async () => {
            const chosen = await call<{ index?: number | null }>('plugin:lairport|action_sheet', {
                title: options.title,
                message: options.message,
                actions: actions.map(({ label, destructive }) => ({ label, destructive: destructive === true })),
                cancelLabel: options.cancelLabel,
            });

            return chosen?.index ?? null;
        };
        const index = native.isMobile() ? await orElse(onPhone(), inPage) : await inPage();

        return typeof index === 'number' ? (actions[index]?.label ?? null) : null;
    },
};

export interface SheetAction {
    label: string;
    /** Shows it in red, for actions such as Delete. */
    destructive?: boolean;
}

export interface ActionSheetOptions {
    title?: string;
    message?: string;
    /** Each action's label, or the label with `destructive: true`. */
    actions: (string | SheetAction)[];
    /** The cancel button's label on iOS, the desktop, and in a browser. Defaults to Cancel. Android has none. */
    cancelLabel?: string;
}

/** The action sheet as a `<dialog>` in the page, where there is no native one. */
function sheetInPage(options: ActionSheetOptions, actions: SheetAction[]): Promise<number | null> {
    if (typeof document === 'undefined' || typeof HTMLDialogElement === 'undefined') {
        return Promise.resolve(null);
    }

    return new Promise((resolve) => {
        let chosen: number | null = null;
        const dialog = document.createElement('dialog');
        dialog.setAttribute('aria-label', options.title ?? options.message ?? 'Actions');
        dialog.style.cssText =
            'border:none;border-radius:14px;padding:8px;min-width:260px;max-width:min(360px,calc(100% - 32px));font:15px/1.4 system-ui,sans-serif;color:CanvasText;background:Canvas;box-shadow:0 12px 40px rgba(0,0,0,.25);color-scheme:light dark';

        const text = (content: string, css: string) => {
            const element = document.createElement('p');
            element.textContent = content;
            element.style.cssText = `margin:0;padding:8px 12px 4px;text-align:center;${css}`;
            dialog.append(element);
        };
        const button = (label: string, css: string, index: number | null) => {
            const element = document.createElement('button');
            element.type = 'button';
            element.textContent = label;
            element.style.cssText = `display:block;width:100%;margin:4px 0 0;padding:10px 12px;border:none;border-radius:10px;background:color-mix(in srgb,CanvasText 6%,transparent);font:inherit;cursor:pointer;${css}`;
            element.addEventListener('click', () => {
                chosen = index;
                dialog.close();
            });
            dialog.append(element);
        };

        if (options.title) {
            text(options.title, 'font-weight:600');
        }

        if (options.message) {
            text(options.message, 'opacity:.7;font-size:13px');
        }

        actions.forEach((action, index) => button(action.label, action.destructive ? 'color:#dc2626' : 'color:inherit', index));
        button(options.cancelLabel ?? 'Cancel', 'color:inherit;font-weight:600;margin-top:8px', null);
        // A click on the backdrop lands on the dialog itself, and cancels, as Escape does.
        dialog.addEventListener('click', (event) => event.target === dialog && dialog.close());
        dialog.addEventListener('close', () => {
            dialog.remove();
            resolve(chosen);
        });
        document.body.append(dialog);
        dialog.showModal();
    });
}

export interface ToastOptions {
    /** How long it stays: `'short'` (the default, about 2 seconds) or `'long'` (about 3.5). */
    duration?: 'short' | 'long';
}

/** A toast at the bottom of the page, where there is no native one. */
function toastInPage(message: string, seconds: number): void {
    if (typeof document === 'undefined') {
        return;
    }

    document.querySelector('[data-lairport-toast]')?.remove();
    const toast = document.createElement('div');
    toast.setAttribute('role', 'status');
    toast.setAttribute('data-lairport-toast', '');
    toast.textContent = message;
    toast.style.cssText =
        'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);max-width:calc(100% - 32px);padding:12px 20px;border-radius:12px;background:rgba(24,24,27,.92);color:#fafafa;font:14px/1.4 system-ui,sans-serif;box-shadow:0 4px 16px rgba(0,0,0,.2);z-index:2147483647;pointer-events:none;opacity:0;transition:opacity .2s';
    document.body.append(toast);
    requestAnimationFrame(() => (toast.style.opacity = '1'));
    setTimeout(() => {
        toast.style.opacity = '0';
        setTimeout(() => toast.remove(), 250);
    }, seconds * 1000);
}

/** The ways the app turns, as `native.screen.lock` takes them. */
export type ScreenOrientation = 'portrait' | 'landscape';

/** Whether the page asked to keep the screen on, and the wake lock that does so outside the phone app. */
let awake = false;
let wakeLock: WakeLockSentinel | undefined;

/** Takes the page's wake lock, where there is one. The system may refuse it, such as on a low battery. */
async function takeWakeLock(): Promise<void> {
    try {
        const lock = await navigator.wakeLock.request('screen');

        // `allowSleep` came first.
        if (!awake) {
            await lock.release();

            return;
        }

        const earlier = wakeLock;
        wakeLock = lock;
        await earlier?.release();
    } catch {
        // The screen sleeps as usual.
    }
}

/** The system drops the wake lock of a hidden page, so takes it again once the page is back. */
function wakeOnReturn(): void {
    if (document.visibilityState === 'visible') {
        void takeWakeLock();
    }
}

/** iOS lets the screen sleep when the page goes, so asks again once WebKit takes the page back from its cache. */
function wakeOnPageShow(event: PageTransitionEvent): void {
    if (event.persisted && awake) {
        tellApp('plugin:lairport|keep_awake', { on: true });
    }
}

/**
 * Which way the screen turns, and whether it sleeps. Locks stay within `orientation` under [app] in
 * lairport.toml, and last until `unlock()` or the app restarts. A browser and the desktop app don't
 * turn, and an app older than these commands doesn't have them, so there they do nothing.
 */
const screen = {
    /** Keeps the app upright or on its side, such as for a video, until `unlock()`. */
    async lock(orientation: ScreenOrientation): Promise<void> {
        await callExtra('plugin:lairport|lock_orientation', { orientation });
    },

    /** Lets the app turn the ways lairport.toml allows again. */
    async unlock(): Promise<void> {
        await callExtra('plugin:lairport|lock_orientation', {}, 'screen.unlock');
    },

    /**
     * Keeps the screen on, such as while a recipe or a ticket shows, until `allowSleep()`. Call it
     * when the page mounts: a full page load lets the screen sleep again, and an Inertia visit
     * doesn't. A browser and the desktop app do the same where they can.
     *
     *     onMounted(() => native.screen.keepAwake());
     *     onUnmounted(() => native.screen.allowSleep());
     */
    async keepAwake(): Promise<void> {
        if (phone()) {
            awake = true;
            window.addEventListener?.('pageshow', wakeOnPageShow);
            await callExtra('plugin:lairport|keep_awake', { on: true });

            return;
        }

        if (typeof navigator === 'undefined' || !navigator.wakeLock) {
            return;
        }

        awake = true;
        document.addEventListener('visibilitychange', wakeOnReturn);
        await takeWakeLock();
    },

    /** Lets the screen sleep again after `keepAwake()`. */
    async allowSleep(): Promise<void> {
        if (phone()) {
            awake = false;
            window.removeEventListener?.('pageshow', wakeOnPageShow);
            await callExtra('plugin:lairport|keep_awake', { on: false }, 'screen.allowSleep');

            return;
        }

        if (!awake) {
            return;
        }

        awake = false;
        document.removeEventListener('visibilitychange', wakeOnReturn);
        const lock = wakeLock;
        wakeLock = undefined;
        await lock?.release();
    },
};

/** Calls `callback` each time the app leaves the screen or comes back to it. */
function onLifecycle(event: 'pause' | 'resume', callback: () => void): () => void {
    if (phone()) {
        const { stop, ready } = listen('lairport', event, () => callback(), { keep: true });
        ready.catch((error) => warnOfFailure(failureOf(event === 'pause' ? 'app.onPause' : 'app.onResume', error)));

        return stop;
    }

    if (typeof document === 'undefined') {
        return () => {};
    }

    // A browser and the desktop app have no app to leave, so the page's own visibility stands in.
    const turned = () => {
        if ((document.visibilityState === 'hidden') === (event === 'pause')) {
            callback();
        }
    };
    document.addEventListener('visibilitychange', turned);

    return () => document.removeEventListener('visibilitychange', turned);
}

const backHandlers: (() => boolean | void)[] = [];

/** Asks the page's Back handlers, the last added first, until one takes the Back. */
function handleBack(): boolean {
    for (const handler of [...backHandlers].reverse()) {
        try {
            if (handler() === true) {
                return true;
            }
        } catch (error) {
            console.error(error);
        }
    }

    return false;
}

/** The installed app, as `native.app.info()` describes it. */
export interface AppInfo {
    platform: Exclude<Platform, 'web'>;
    /** The app's own version, such as `'1.2.0'`. */
    version: string | null;
    /** The Lairport version the app was built with, or `null` in an app from before 0.14. */
    lairport: string | null;
    /** The keys of its plugins under [plugins], or `null` in an app from before 0.14. */
    plugins: string[] | null;
}

/**
 * The installed app, its lifecycle, and the Back button. A browser and the desktop app have no app
 * lifecycle, so there `onPause` and `onResume` follow the page's visibility, and `onBack` never
 * calls back.
 */
const app = {
    /** The installed app's platform, versions, and plugins, such as for a support form. `null` in a browser. */
    info(): AppInfo | null {
        if (!native.isNative()) {
            return null;
        }

        const { version, lairport, plugins } = appDetails() ?? {};

        return {
            platform: nativePlatform() as AppInfo['platform'],
            version: version ?? markedVersion(),
            lairport: lairport ?? null,
            plugins: plugins ? [...plugins] : null,
        };
    },

    /**
     * Whether the installed app is `version` or newer, such as to ask people to update. It works in
     * every app you have released. `false` in a browser. To check for one feature, use
     * `native.supports()`.
     *
     * ```ts
     * const outdated = native.isNative() && !native.app.atLeast('1.4.0');
     * ```
     */
    atLeast(version: string): boolean {
        return isAtLeast(markedVersion(), version);
    },

    /** Calls `callback` each time the app leaves the screen. Returns a function that stops calling it. */
    onPause(callback: () => void): () => void {
        return onLifecycle('pause', callback);
    },

    /** Calls `callback` each time the app comes back to the screen. Returns a function that stops calling it. */
    onResume(callback: () => void): () => void {
        return onLifecycle('resume', callback);
    },

    /**
     * Calls `handler` when the user presses Back: Android's Back button or gesture, or the header's
     * Back on either phone. Return `true` to take the Back yourself, such as to close a menu, and
     * the app stays on the page; return nothing to let the app go back. The handler added last
     * goes first. On Android, Back closes an open `<dialog>` or popover before it asks. Returns a
     * function that removes the handler, which a page should call as it leaves.
     */
    onBack(handler: () => boolean | void): () => void {
        backHandlers.push(handler);

        if (typeof window !== 'undefined') {
            (window as unknown as { __lairportBack?: () => boolean }).__lairportBack = handleBack;
        }

        return () => {
            const at = backHandlers.lastIndexOf(handler);

            if (at !== -1) {
                backHandlers.splice(at, 1);
            }
        };
    },
};

/** Whether Back loads a page again after a form, or a function that says so for each page. */
let refreshesOnBack: boolean | ((page: BackPage) => boolean) = true;

/** The page that Back goes to, as Inertia keeps it. */
type BackPage = Pick<InertiaPage, 'component' | 'url' | 'props'>;

/** The history that the app's tab bar and Back keep. */
const navigation = {
    /**
     * Has the app forget where each tab was, so a tab opens its own page again. The app does this
     * by itself when your pages share `auth.user` with its `id` and the user changes. If they
     * don't, call it on the first page after a login or logout. Does nothing in a browser, the
     * desktop app, or an app without it.
     */
    async reset(): Promise<void> {
        await callExtra('plugin:lairport|reset_navigation');
    },

    /**
     * Whether Back in the app asks your server for a page again when a form was sent since that page
     * came, so a list doesn't show a note that the user just deleted. It does unless you pass `false`.
     * To leave out single pages, such as one with a long list, pass a function that gets the page
     * and returns whether to ask for it again:
     *
     * ```ts
     * native.navigation.refreshOnBack((page) => page.component !== 'Notes/Index');
     * ```
     *
     * A page load turns it on again, so call it in `app.tsx` or `app.ts`. It works in every app, also
     * on the desktop. Does nothing in a browser, where Back stays as Inertia has it.
     */
    refreshOnBack(refresh: boolean | ((page: BackPage) => boolean)): void {
        refreshesOnBack = refresh;
    },
};

/** Opens links in the app that handles them, outside your app. Every app has it. */
const opener = {
    /**
     * Opens an `http`, `https`, `mailto:`, or `tel:` link in the browser, mail, or phone app. A
     * browser opens web pages in a new tab and the others in their app.
     */
    async open(url: string): Promise<void> {
        if (internals()) {
            await call('plugin:opener|open_url', { url });

            return;
        }

        if (typeof window === 'undefined') {
            return;
        }

        if (/^https?:/i.test(url)) {
            window.open(url, '_blank', 'noopener');
        } else {
            window.location.href = url;
        }
    },
};

interface OsInternals {
    version?: string;
    arch?: string;
}

function osInternals(): OsInternals | undefined {
    return typeof window === 'undefined'
        ? undefined
        : (window as unknown as { __TAURI_OS_PLUGIN_INTERNALS__?: OsInternals }).__TAURI_OS_PLUGIN_INTERNALS__;
}

/**
 * The device's operating system. Every app has it. Outside the app, `version` and `arch` are `null`.
 */
const os = {
    /** The operating system's version in three parts, such as `'18.2.0'` on iOS or `'14.0.0'` on Android. */
    version(): string | null {
        return osInternals()?.version || null;
    },

    /** The processor architecture, such as `'aarch64'` or `'x86_64'`. */
    arch(): string | null {
        return osInternals()?.arch || null;
    },

    /** The user's language and region, such as `'en-US'`. A browser reports its own language. */
    async locale(): Promise<string | null> {
        if (internals()) {
            return (await call<string | null>('plugin:os|locale')) ?? null;
        }

        return typeof navigator === 'undefined' ? null : navigator.language || null;
    },
};

/** The phone's maker and model, as `native.device.model()` reports them. */
export interface DeviceModel {
    /** Such as `'Google'`, `'Samsung'`, or `'Apple'`. */
    manufacturer: string;
    /** Such as `'Pixel 8'` on Android, or the model identifier `'iPhone16,1'` on iOS. */
    model: string;
    /** Whether the app runs in the iOS simulator or an Android emulator. */
    simulator: boolean;
}

/** The battery, as `native.device.battery()` reports it. */
export interface BatteryState {
    /** How full it is, from 0 to 1, or `null` when the device can't say, as in the iOS simulator. */
    level: number | null;
    /** Whether it's plugged in and charging, or full. */
    charging: boolean;
}

const INSTALL_ID = 'lairport.installId';

/**
 * The device the app runs on. Needs `device = true` under [plugins]. Alpha. In a browser and the
 * desktop app, `installId` is kept in the browser's storage, `battery` uses the browser's battery
 * API where it has one, and the rest do nothing.
 */
const device = {
    /**
     * A random ID for this install of the app, the same on every launch. Reinstalling the app, or
     * restoring a backup onto a new phone, gives a new one, so it names an install, not a person.
     */
    async installId(): Promise<string> {
        const saved = await callPhone<{ id: string }>('plugin:device|install_id');

        if (saved) {
            return saved.id;
        }

        const storage = webStorage();
        const id = storage?.getItem(INSTALL_ID) ?? requestId();
        storage?.setItem(INSTALL_ID, id);

        return id;
    },

    /** The phone's maker and model, or `null` in a browser and the desktop app. */
    async model(): Promise<DeviceModel | null> {
        return (await callPhone<DeviceModel>('plugin:device|model')) ?? null;
    },

    /** The battery's level and whether it's charging, or `null` when there is no way to tell. */
    async battery(): Promise<BatteryState | null> {
        const battery = await callPhone<BatteryState>('plugin:device|battery');

        if (battery) {
            return battery;
        }

        const browser = typeof navigator === 'undefined' ? undefined : (navigator as { getBattery?: () => Promise<{ level: number; charging: boolean }> }).getBattery;

        if (!browser) {
            return null;
        }

        const { level, charging } = await browser.call(navigator);

        return { level, charging };
    },

    /**
     * Turns the flashlight on or off, resolving whether the phone has one. It needs no permission.
     * Resolves `false` in a browser, the desktop app, and the simulators.
     */
    async flashlight(on: boolean): Promise<boolean> {
        return (await callPhone<{ available: boolean }>('plugin:device|flashlight', { on }))?.available ?? false;
    },

    /**
     * Opens the app's own page in the phone's Settings, where your user turns a permission back on
     * after refusing it. Does nothing in a browser or the desktop app.
     */
    async openSettings(): Promise<void> {
        await callPhone('plugin:device|open_settings');
    },
};

/**
 * The store's own review prompt. Needs `review = true` under [plugins]. Alpha. Does nothing in a
 * browser or the desktop app.
 */
const review = {
    /**
     * Asks the store to show its review prompt: Google Play's review card on Android, and
     * StoreKit's prompt on iOS. Both stores limit how often it shows, and neither says whether it
     * did, so this resolves once the app has asked. Call it after a good moment, such as a
     * finished order, never from a button.
     */
    async request(): Promise<void> {
        await callPhone('plugin:review|request');
    },
};

const clipboard = {
    /** Copies `text`, resolving whether it was copied. */
    async copy(text: string): Promise<boolean> {
        if (internals()) {
            await call('plugin:clipboard-manager|write_text', { text });

            return true;
        }

        try {
            await navigator.clipboard.writeText(text);

            return true;
        } catch {
            return false;
        }
    },

    /** The text on the clipboard, or `null` when there is none or it cannot be read. */
    async read(): Promise<string | null> {
        if (internals()) {
            try {
                return (await call<string>('plugin:clipboard-manager|read_text')) ?? null;
            } catch (error) {
                if (unreachable(error)) {
                    throw error;
                }

                return null;
            }
        }

        try {
            return await navigator.clipboard.readText();
        } catch {
            return null;
        }
    },
};

const geolocation = {
    /**
     * Where the device is now, asking the user first if needed. Resolves `null` when they say no,
     * location is off, or there is no location, including during server-side rendering.
     */
    async current(): Promise<Coordinates | null> {
        if (phone()) {
            try {
                if (!(await locationAllowed())) {
                    return null;
                }

                const position = await call<{ coords: Coordinates }>('plugin:geolocation|get_current_position', {
                    options: LOCATION_OPTIONS,
                });

                return position ? pick(position.coords) : null;
            } catch (error) {
                if (unreachable(error)) {
                    throw error;
                }

                return null;
            }
        }

        if (typeof navigator === 'undefined' || !navigator.geolocation) {
            return null;
        }

        return new Promise((resolve) => {
            navigator.geolocation.getCurrentPosition(
                (position) => resolve(pick(position.coords)),
                () => resolve(null),
                { enableHighAccuracy: true, timeout: 10000 },
            );
        });
    },

    /**
     * Calls `callback` with the device's location each time it moves, asking the user first if
     * needed. Returns a function that stops watching. When the user says no, or there is no
     * location, it never calls back.
     *
     *     onMounted(() => (stop = native.location.watch((here) => (position.value = here))));
     *     onUnmounted(() => stop());
     */
    watch(callback: (coordinates: Coordinates) => void): () => void {
        let watching = true;
        let stop = () => {};

        if (phone()) {
            watchOnPhone(
                (coordinates) => watching && callback(coordinates),
                () => watching,
                (clear) => (stop = clear),
            ).catch((error) => {
                if (unreachable(error)) {
                    console.error(error.message);
                }
            });
        } else if (typeof navigator !== 'undefined' && navigator.geolocation) {
            const id = navigator.geolocation.watchPosition(
                (position) => watching && callback(pick(position.coords)),
                () => {},
                { enableHighAccuracy: true },
            );
            stop = () => navigator.geolocation.clearWatch(id);
        }

        return () => {
            watching = false;
            stop();
        };
    },
};

const LOCATION_OPTIONS = { enableHighAccuracy: true, timeout: 10000, maximumAge: 0 };

/** Whether the app may read the location, asking the user if they haven't said yet. */
async function locationAllowed(): Promise<boolean> {
    const status = await call<{ location: string }>('plugin:geolocation|check_permissions');

    if (status?.location === 'granted') {
        return true;
    }

    const asked = await call<{ location: string }>('plugin:geolocation|request_permissions', {
        permissions: ['location'],
    });

    return asked?.location === 'granted';
}

/**
 * Starts the geolocation plugin's watch, unless the page stopped `watching` while the user was
 * asked. The plugin sends each position down a channel, and errors, which are skipped. `started`
 * gets the function that clears the watch before the plugin answers, as an older one never does.
 */
async function watchOnPhone(
    callback: (coordinates: Coordinates) => void,
    watching: () => boolean,
    started: (clear: () => void) => void,
): Promise<void> {
    const tauri = internals();

    if (!tauri?.transformCallback || !(await locationAllowed()) || !watching()) {
        return;
    }

    const channel = tauri.transformCallback((raw) => {
        const message = raw as ChannelMessage;
        const position = (message && typeof message === 'object' && 'index' in message ? message.message : raw) as
            | { coords?: Coordinates }
            | undefined;

        if (position && typeof position === 'object' && position.coords) {
            callback(pick(position.coords));
        }
    });

    const clear = () => void call('plugin:geolocation|clear_watch', { channelId: channel }).catch(() => {});
    const watch = call('plugin:geolocation|watch_position', { options: LOCATION_OPTIONS, channel: `__CHANNEL__:${channel}` });
    started(clear);
    await watch;

    // The page's clear may have come before the plugin had the watch.
    if (!watching()) {
        clear();
    }
}

function pick({ latitude, longitude, accuracy }: Coordinates): Coordinates {
    return { latitude, longitude, accuracy };
}

/** Whether the app may use the camera to scan, asking for it if the user hasn't answered yet. */
async function scannerAllowed(): Promise<boolean> {
    const status = await call<{ camera: string }>('plugin:barcode-scanner|check_permissions');

    if (status?.camera === 'granted') {
        return true;
    }

    const asked = await call<{ camera: string }>('plugin:barcode-scanner|request_permissions');

    return asked?.camera === 'granted';
}

/** Ends the scan in progress with `null`, without waiting for the plugin. */
let endScan: (() => void) | undefined;

const scanner = {
    /**
     * Opens the camera and resolves the first barcode or QR code it reads, or `null` when the
     * user cancels, `timeout` passes, another scan starts, or there is no camera scanner, as in a
     * browser. On iOS the camera covers the page, with a Cancel button. On Android it shows behind
     * the page, which needs its own.
     */
    async scan(options: ScanOptions = {}): Promise<string | null> {
        if (!phone()) {
            return null;
        }

        // The plugin never answers a scan that another one replaces.
        endScan?.();
        let end = () => {};
        const ended = new Promise<null>((resolve) => (end = () => resolve(null)));
        endScan = end;
        const over = () => endScan !== end;

        let timer: ReturnType<typeof setTimeout> | undefined;
        let button = false;

        const read = async (): Promise<string | null> => {
            // The plugin does not ask for the camera itself; without it, its scan fails at once.
            if (!(await scannerAllowed()) || over()) {
                return null;
            }

            if (options.timeout !== undefined) {
                timer = setTimeout(() => void scanner.cancel().catch(() => {}), options.timeout);
            }

            let windowed = options.windowed ?? native.platform() !== 'ios';

            if (!windowed && native.platform() === 'ios') {
                (window as unknown as { __lairportScannerCancel?: () => Promise<void> }).__lairportScannerCancel = scanner.cancel;
                button = true;
                button = await call('plugin:lairport|scanner_cancel_button', { visible: true }).then(
                    () => true,
                    () => false,
                );

                if (over()) {
                    return null;
                }

                // Without the button, the user has no way out of a camera that covers the page.
                windowed = !button && options.windowed === undefined;
            }

            const scanned = await call<{ content: string }>('plugin:barcode-scanner|scan', {
                windowed,
                cameraDirection: options.camera ?? 'back',
            });

            return scanned?.content ?? null;
        };

        try {
            return await Promise.race([read(), ended]);
        } catch (error) {
            if (unreachable(error)) {
                throw error;
            }

            return null;
        } finally {
            clearTimeout(timer);

            if (button) {
                call('plugin:lairport|scanner_cancel_button', { visible: false }).catch(() => {});
            }

            if (!over()) {
                endScan = undefined;
            }
        }
    },

    /** Closes the camera, resolving a pending `scan()` with `null` at once. */
    async cancel(): Promise<void> {
        endScan?.();
        endScan = undefined;
        await callPhone('plugin:barcode-scanner|cancel');
    },
};

const network = {
    /** Whether the device has a network connection. `true` during server-side rendering. */
    online(): boolean {
        return typeof navigator === 'undefined' || navigator.onLine !== false;
    },

    /** Calls `callback` with `true` or `false` whenever the connection comes or goes. Returns a function that stops listening. */
    onChange(callback: (online: boolean) => void): () => void {
        if (typeof window === 'undefined' || typeof window.addEventListener !== 'function') {
            return () => {};
        }

        const online = () => callback(true);
        const offline = () => callback(false);
        window.addEventListener('online', online);
        window.addEventListener('offline', offline);

        return () => {
            window.removeEventListener('online', online);
            window.removeEventListener('offline', offline);
        };
    },
};

/**
 * Whether notifications go through the push plugin: on a phone with push notifications, which
 * has no web `Notification` for the `notification` plugin to stand in for.
 */
function throughPush(): boolean {
    return typeof Notification === 'undefined' && phone() !== undefined;
}

let pushAllowed = false;

/** Reads whether the user allows notifications from the push plugin, which remembers it between launches. */
async function readPushPermission(): Promise<boolean> {
    pushAllowed = (await call<boolean | null>('plugin:notifications|is_permission_granted').catch(() => null)) === true;

    return pushAllowed;
}

const notifications = {
    /** Whether the user allows notifications. Right after launch on a phone with push notifications, this may be `false` for a moment while the app checks. */
    granted(): boolean {
        if (throughPush()) {
            return pushAllowed;
        }

        return typeof Notification !== 'undefined' && Notification.permission === 'granted';
    },

    /** Asks the user to allow notifications, resolving whether they did. */
    async requestPermission(): Promise<boolean> {
        if (throughPush()) {
            pushAllowed =
                (await call<boolean | null>('plugin:notifications|is_permission_granted')) === true ||
                (await call<string>('plugin:notifications|request_permission')) === 'granted';

            return pushAllowed;
        }

        if (typeof Notification === 'undefined') {
            return false;
        }

        return (await Notification.requestPermission()) === 'granted';
    },

    /** Shows a notification now, if the user allows notifications. */
    send(title: string, options: NotificationOptions = {}): void {
        if (throughPush()) {
            // Asks the plugin, so a notification sent right after launch isn't lost.
            void readPushPermission().then((allowed) => {
                if (allowed) {
                    // `lairport sync` draws Android's small icon from the app icon under this name.
                    call('plugin:notifications|notify', { options: { title, body: options.body, icon: 'ic_notification' } }).catch(warnOfFailure);
                }
            });

            return;
        }

        if (notifications.granted()) {
            new Notification(title, options);
        }
    },
};

/** A device's push token, which your server sends notifications to. */
export interface PushToken {
    /** The FCM registration token on Android, or the APNs device token on iOS. */
    token: string;
    /** Which service the token is for. */
    platform: 'ios' | 'android';
}

/** Why the phone could not register for push notifications, as `PushError`'s `code` says it. */
export type PushErrorCode = 'timeout';

/**
 * The phone could not register for push notifications. `code` is `timeout` when Apple's or Google's
 * push service gave no token within 15 seconds, such as on a network that blocks it.
 */
export class PushError extends NativeError {
    declare readonly code: PushErrorCode;

    constructor(message: string, code: PushErrorCode, cause?: unknown) {
        super(message, code, 'push-notifications', cause);
        this.name = 'PushError';
    }
}

interface ChannelMessage {
    message?: unknown;
    index?: number;
    end?: boolean;
}

/** One event of a native plugin, with everything on the page that hears it. */
interface NativeListener {
    callbacks: Set<(payload: unknown) => void>;
    /** The channel's ID, once the app has registered it. Empty before the first try and after a failed one. */
    channel?: Promise<number | undefined>;
}

const nativeListeners = new Map<string, NativeListener>();

interface NativeEventOptions {
    /** Keeps the native listener for the life of the page, for a plugin that may not remove one. */
    keep?: boolean;
}

/**
 * Calls `callback` with each `event` of a native plugin, through one native listener for all its
 * callbacks. Returns a function that stops calling it. Does nothing in a browser and the desktop
 * app. When the app refuses, it warns once, and the next call for the event tries again.
 */
function onNativeEvent<T>(plugin: string, event: string, callback: (payload: T) => void, options?: NativeEventOptions): () => void {
    const { stop, ready } = listen(plugin, event, callback, options);
    ready.catch(warnOfFailure);

    return stop;
}

/** Listens as `onNativeEvent` does, for a caller that waits until the app has the listener. */
function listen<T>(
    plugin: string,
    event: string,
    callback: (payload: T) => void,
    { keep = false }: NativeEventOptions = {},
): { stop: () => void; ready: Promise<unknown> } {
    if (!phone()) {
        return { stop: () => {}, ready: Promise.resolve() };
    }

    const key = `${plugin}|${event}`;
    const listener: NativeListener = nativeListeners.get(key) ?? { callbacks: new Set() };
    // Its own function, so a callback added twice is called twice, and stops one at a time.
    const hear = (payload: unknown) => callback(payload as T);
    nativeListeners.set(key, listener);
    listener.callbacks.add(hear);
    const ready = (listener.channel ??= register(plugin, event, listener));

    const stop = () => {
        if (!listener.callbacks.delete(hear) || listener.callbacks.size > 0 || keep) {
            return;
        }

        nativeListeners.delete(key);
        listener.channel?.then((channel) => unregister(plugin, event, channel)).catch(() => {});
    };

    return { stop, ready };
}

/** Has the app send `event` to the listener's callbacks, resolving the channel's ID. */
async function register(plugin: string, event: string, listener: NativeListener): Promise<number | undefined> {
    const tauri = internals();
    const channel = tauri?.transformCallback?.((raw) => {
        const message = raw as ChannelMessage;
        const wrapped = message && typeof message === 'object' && 'index' in message;

        if (wrapped && message.end) {
            return;
        }

        callEach(listener.callbacks, wrapped ? message.message : raw);
    });

    if (channel === undefined) {
        return undefined;
    }

    try {
        await call(`plugin:${plugin}|register_listener`, { event, handler: `__CHANNEL__:${channel}` });
    } catch (error) {
        listener.channel = undefined;
        tauri?.unregisterCallback?.(channel);

        throw error;
    }

    return channel;
}

/** Has the app stop sending `event` to the channel. An app that refuses goes on, so its callback stays. */
async function unregister(plugin: string, event: string, channel: number | undefined): Promise<void> {
    if (channel !== undefined) {
        await call(`plugin:${plugin}|remove_listener`, { event, channelId: channel });
        internals()?.unregisterCallback?.(channel);
    }
}

/**
 * Links that open the app, such as `acme://receipts/42`. The app opens each link's page itself;
 * `onOpen` tells the page that is open when one arrives. Needs `[deep_links]` in lairport.toml.
 * Alpha.
 */
const deepLink = {
    /**
     * Calls `callback` with each link that opens the app while this page is open, before the
     * app opens the link's page. Links to `<scheme>://lairport/`, which the app's own plugins
     * use, are left out. Returns a function that stops calling it. In a browser, it never calls
     * back.
     */
    onOpen(callback: (url: string) => void): () => void {
        const tauri = internals();
        let listening = true;
        let stop = () => {};

        if (tauri?.transformCallback) {
            const event = 'deep-link://new-url';
            const handler = tauri.transformCallback((raw) => {
                const urls = (raw as { payload?: unknown } | undefined)?.payload;

                for (const url of Array.isArray(urls) ? urls : []) {
                    if (listening && typeof url === 'string' && !/^[a-z][a-z0-9+.-]*:\/\/lairport(\/|$)/i.test(url)) {
                        callback(url);
                    }
                }
            });
            tauri
                .invoke<number>('plugin:event|listen', { event, target: { kind: 'Any' }, handler })
                .then((eventId) => {
                    stop = () => void tauri.invoke('plugin:event|unlisten', { event, eventId }).catch(() => {});

                    if (!listening) {
                        stop();
                    }
                })
                .catch(() => {});
        }

        return () => {
            listening = false;
            stop();
        };
    },
};

/** The on-screen keyboard, as `native.keyboard.onChange` reports it. */
export interface KeyboardState {
    open: boolean;
    /** The keyboard's height in CSS pixels, or 0 when it's closed. */
    height: number;
}

/**
 * The on-screen keyboard. Needs `keyboard = true` under [plugins]. Alpha. In a browser and the
 * desktop app, `hide` takes the focus off the field and `onChange` never calls back.
 */
const keyboard = {
    /** Closes the keyboard, leaving the field as it is. */
    async hide(): Promise<void> {
        if (phone()) {
            await call('plugin:keyboard|hide');

            return;
        }

        if (typeof document !== 'undefined') {
            (document.activeElement as HTMLElement | null)?.blur?.();
        }
    },

    /**
     * Calls `callback` each time the keyboard opens, closes, or changes height. Returns a function
     * that stops calling it.
     */
    onChange(callback: (keyboard: KeyboardState) => void): () => void {
        return onNativeEvent('keyboard', 'change', callback);
    },

    /** Shows or hides the bar of arrows and Done above the keyboard on iOS. Android has none. */
    async accessoryBar(visible: boolean): Promise<void> {
        if (native.platform() === 'ios') {
            await call('plugin:keyboard|accessory_bar', { visible });
        }
    },
};

/** A push notification the phone received, or the one the user tapped. */
export interface PushNotification {
    /** The notification's title, when it has one. */
    title?: string;
    /** The notification's text, when it has one. */
    body?: string;
    /** The values your server sent with it, such as the `url` from `PushMessage::url`. */
    data: Record<string, string>;
}

interface PushPayload {
    title?: string;
    body?: string;
    data?: Record<string, string>;
    extra?: Record<string, string>;
    source?: string;
}

function pushNotification(payload: PushPayload | undefined): PushNotification {
    return { title: payload?.title, body: payload?.body, data: payload?.data ?? payload?.extra ?? {} };
}

const tapCallbacks = new Set<(notification: PushNotification) => void>();
let tapsReady: Promise<void> | undefined;

/**
 * The phone's push token. The plugin may never answer on iOS when Apple's service doesn't, so this
 * stops waiting after 15 seconds.
 *
 * Upstream: https://github.com/Choochmeque/tauri-plugin-notifications/pull/283. Remove when the
 * plugin's own timeout always answers.
 */
async function pushToken(): Promise<string | undefined> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<never>((_, reject) => {
        timer = setTimeout(
            () =>
                reject(
                    new PushError(
                        "The push service gave this phone no token within 15 seconds. Check the phone's connection, and call `native.push.register()` again, such as on the next page.",
                        'timeout',
                    ),
                ),
            15_000,
        );
    });

    try {
        return await Promise.race([call<string>('plugin:notifications|register_for_push_notifications'), timeout]);
    } finally {
        clearTimeout(timer);
    }
}

const push = {
    /**
     * Asks the user to allow notifications, then registers the phone for push notifications.
     * Resolves the token to send to your server, or `null` when the user says no or the page is
     * not in the phone app. Call it on every launch, such as after login: tokens change. Rejects
     * with a `PushError` when the push service doesn't answer within 15 seconds.
     *
     * Tapping a notification whose data has a `url`, such as `/orders/42`, opens that page.
     */
    async register(): Promise<PushToken | null> {
        if (!phone()) {
            return null;
        }

        // Ask only when not yet allowed: on Android 13+ the plugin never answers a request for a
        // permission the user already granted.
        const granted = await call<boolean | null>('plugin:notifications|is_permission_granted');

        if (granted !== true && (await call<string>('plugin:notifications|request_permission')) !== 'granted') {
            return null;
        }

        await listenForTaps();
        const token = await pushToken();

        return token ? { token, platform: native.platform() as 'ios' | 'android' } : null;
    },

    /**
     * Registers the phone as `register` does, and posts `{ token, platform }` to `url`, a route of
     * your app, with the user's session. Resolves the token once your server has it, or `null` when
     * the user says no or the page is not in the phone app. A refusal rejects with a `NativeError`
     * whose code is `refused`, so you can try again on the next page.
     *
     *     await native.push.registerWith('/devices');
     */
    async registerWith(url: string): Promise<PushToken | null> {
        const device = await push.register();

        if (!device) {
            return null;
        }

        const response = await deliver({ method: 'POST', url, data: device }, false);

        if (!response.ok) {
            const redirected = outcome(response) === 'redirected';

            throw new NativeError(
                `The server answered POST ${url} with ${redirected ? 'a redirect' : response.status}, so it may not have this phone's push token. Check the route that stores it${redirected ? ', which should answer without a redirect, such as with `NoContent`' : ''}.`,
                'refused',
                'push-notifications',
            );
        }

        return device;
    },

    /** Stops push notifications to this phone, such as when the user logs out. */
    async unregister(): Promise<void> {
        await callPhone('plugin:notifications|unregister_for_push_notifications');
    },

    /**
     * Calls `callback` when the user taps a notification, including the tap that launched the
     * app, instead of opening its `url`. Returns a function that stops listening.
     *
     *     native.push.onTap(({ data }) => router.visit(data.url ?? '/inbox'));
     */
    onTap(callback: (notification: PushNotification) => void): () => void {
        tapCallbacks.add(callback);
        listenForTaps().catch(warnOfFailure);

        return () => tapCallbacks.delete(callback);
    },

    /**
     * Calls `callback` when a push notification arrives while the app is open, such as to
     * refresh the page with `router.reload()`. Returns a function that stops listening.
     */
    onReceive(callback: (notification: PushNotification) => void): () => void {
        // Android names the event `push-message`; iOS shows a push in the open app as `notification`.
        const event = native.platform() === 'android' ? 'push-message' : 'notification';
        const received = (payload: PushPayload) => {
            if (payload?.source !== 'local') {
                callback(pushNotification(payload));
            }
        };

        return onNativeEvent('notifications', event, received, { keep: true });
    },
};

/**
 * Hands each tapped notification, including the tap that launched the app, to `push.onTap`'s
 * callbacks, or opens the page its data's `url` names when there are none. Resolves once the app
 * sends them. After a failure, the next call tries again.
 */
async function listenForTaps(): Promise<void> {
    if (!phone()) {
        return;
    }

    tapsReady ??= (async () => {
        const { stop, ready } = listen('notifications', 'notificationClicked', openTapped, { keep: true });

        try {
            await ready;
            await call('plugin:notifications|set_click_listener_active', { active: true });
        } catch (error) {
            stop();
            tapsReady = undefined;

            throw error;
        }
    })();

    await tapsReady;
}

function openTapped(tapped: PushPayload): void {
    if (tapCallbacks.size > 0) {
        callEach(tapCallbacks, pushNotification(tapped));

        return;
    }

    const url = tapped?.data?.url;

    if (url && new URL(url, location.href).origin === location.origin) {
        location.assign(url);
    }
}

/** Calls a paid plugin's command, saying how to install or upgrade the plugin when the app lacks it. */
async function callPaid<T>(name: string, command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await callPhone<T>(command, args);
    } catch (error) {
        if (error instanceof UnsupportedError && !pluginInstalled(error.feature, error.cause)) {
            const plugin = error.feature;
            const add = `${name} is a paid plugin. Add \`${plugin} = true\` under [plugins] in lairport.toml`;

            // An app from before 0.14 doesn't list its plugins, so there it may have an old version of this one.
            throw new UnsupportedError(
                appDetails()?.plugins
                    ? `${add}, then run \`lairport sync\` and rebuild the app.`
                    : `${add} and run \`lairport sync\`. If it is already there, this app may have an older version of it, so run \`lairport upgrade\`. Then release a new build.`,
                plugin,
                plugin,
                error.cause,
            );
        }

        throw error;
    }
}

/**
 * Secrets the app keeps on this phone, such as an API token: in the iOS Keychain, and on Android
 * encrypted with a key in the Keystore. They never leave the device, not even in backups, and
 * are gone when the app is deleted. Values are JSON, like `native.storage`.
 *
 * Every script on your pages can read these values, without asking the user, and so can a script
 * someone injects. Keep long-lived tokens, such as refresh tokens, on your server.
 *
 * On Android, `get` and `put` can reject with the code `keystore_unavailable`, when the Keystore
 * fails for a moment. The stored secret is kept, so try again, and don't treat the user as signed out.
 *
 * A paid plugin: enable it with `secure-storage = true` under [plugins]. A browser and the
 * desktop app have nowhere safe to keep them, so there `get` returns the fallback and `put`
 * stores nothing.
 */
const secureStorage = {
    /** The secret stored under `key`, or `fallback` when there is none. */
    async get<T>(key: string, fallback?: T): Promise<T | undefined> {
        const stored = await callPaid<{ value?: string }>('Secure storage', 'plugin:secure-storage|get', { key });

        if (stored?.value === undefined) {
            return fallback;
        }

        // A value cut short, or one stored by other native code, isn't JSON; it reads as missing.
        try {
            return JSON.parse(stored.value) as T;
        } catch {
            return fallback;
        }
    },

    /** Stores `value`, which must be JSON, under `key`. Resolves `false` where nothing is stored, as in a browser. */
    async put(key: string, value: unknown): Promise<boolean> {
        if (!phone()) {
            return false;
        }

        await callPaid('Secure storage', 'plugin:secure-storage|put', { key, value: JSON.stringify(value) });

        return true;
    },

    /** Whether a secret is stored under `key`. */
    async has(key: string): Promise<boolean> {
        return (await secureStorage.get(key)) !== undefined;
    },

    /** Removes the secret stored under `key`. */
    async forget(key: string): Promise<void> {
        await callPaid('Secure storage', 'plugin:secure-storage|forget', { key });
    },
};

export interface BiometricLoginOptions {
    /** The prompt's title on Android. Defaults to "Verify it's you". */
    title?: string;
    /** For `enable`: whose login this is, such as an email address. `account()` answers it. */
    account?: string;
    /**
     * For `login`: a page of your app that needs a login, such as `'/dashboard'`. `login` fetches
     * it to check that your server still accepts the login, and forgets the login on a `401`.
     */
    verify?: string;
}

/**
 * Why a biometric login did not go through: the user `cancelled`, no login is protected on this
 * phone (`notEnabled`), it has no biometrics enrolled (`notAvailable`), too many tries failed
 * (`lockedOut`), your server no longer accepts the login (`rejected`), or anything else (`failed`).
 */
export type BiometricLoginReason = 'cancelled' | 'notEnabled' | 'notAvailable' | 'lockedOut' | 'rejected' | 'failed';

/** What `enableResult` and `loginResult` of `native.biometricLogin` answer. */
export interface BiometricLoginResult {
    ok: boolean;
    /** Why it did not go through. */
    reason?: BiometricLoginReason;
    /** The phone's own text about it, in the user's language, when it gives one. */
    message?: string;
}

/** The reasons the plugin sends. Before 0.2, it sent the phone's text in place of the others. */
const PLUGIN_REASONS: readonly string[] = ['cancelled', 'notEnabled', 'notAvailable', 'lockedOut', 'failed'];

/** Asks the plugin to `enable` or `restore` the login. */
async function askBiometricLogin(command: string, args: Record<string, unknown>): Promise<BiometricLoginResult> {
    if (!phone()) {
        return { ok: false, reason: 'notAvailable' };
    }

    const result = await callPaid<{ ok: boolean; reason?: string; message?: string }>('Biometric login', command, args);

    if (result?.ok) {
        return { ok: true };
    }

    const known = PLUGIN_REASONS.includes(result?.reason ?? '');
    const message = result?.message ?? (known ? undefined : result?.reason);

    return {
        ok: false,
        reason: known ? (result?.reason as BiometricLoginReason) : 'failed',
        ...(message ? { message } : {}),
    };
}

/** Whether the server answers `page` with a `401`. Without an answer, the login may still be good. */
async function rejectsLogin(page: string): Promise<boolean> {
    try {
        const response = await fetchAnswer(
            absolute(page),
            { credentials: 'same-origin', headers: { Accept: 'application/json' }, redirect: 'manual', cache: 'no-store' },
            true,
        );

        return response.status === 401;
    } catch {
        return false;
    }
}

/**
 * Keeps users logged in for weeks behind Face ID, Touch ID, or a fingerprint. After a "remember
 * me" login, `enable()` moves Laravel's remember cookie out of the WebView into the Keychain or
 * the Android Keystore, where only the biometrics enrolled now can read it. When the session
 * ends, `login()` puts it back for one request, and Laravel's guard logs the user in.
 *
 * ```ts
 * // On the login page:
 * if (await native.biometricLogin.login('Log in to Acme', { verify: '/dashboard' })) {
 *     router.visit('/dashboard');
 * }
 * ```
 *
 * A paid plugin: enable it with `biometric-login = true` under [plugins]. Outside the phone app
 * nothing is stored: `account()` resolves `null`, `enableResult()` and `loginResult()` give the
 * reason `notAvailable`, and the others resolve `false`.
 */
const biometricLogin = {
    /**
     * Whether the phone has Face ID, Touch ID, or a fingerprint enrolled. A phone with only a PIN
     * or passcode answers `false`, because the login is bound to the enrolled biometrics, so hide
     * the option when this is `false`.
     */
    async available(): Promise<boolean> {
        return (await callPaid<{ available: boolean }>('Biometric login', 'plugin:biometric-login|status'))?.available ?? false;
    },

    /** Whether a login is protected by biometrics on this phone. */
    async enabled(): Promise<boolean> {
        return (await callPaid<{ enabled: boolean }>('Biometric login', 'plugin:biometric-login|status'))?.enabled ?? false;
    },

    /** The `account` given to `enable`, to show whose login it is, or `null` when there is none. */
    async account(): Promise<string | null> {
        return (await callPaid<{ account?: string }>('Biometric login', 'plugin:biometric-login|status'))?.account ?? null;
    },

    /**
     * Protects the current login with biometrics, once the user confirms. Call it after a login
     * with remember me. Resolves `false` when they cancel or the phone has no biometrics. Pass
     * `account` to say whose login it is.
     *
     * Rejects with the code `cookie_remains` when the phone could not take the remember cookie out
     * of the WebView. The login is then not stored.
     */
    async enable(reason: string, options: BiometricLoginOptions = {}): Promise<boolean> {
        return (await biometricLogin.enableResult(reason, options)).ok;
    },

    /**
     * Does what `enable` does, and says why when it did not go through. Rejects with the code
     * `cookie_remains` as `enable` does.
     */
    async enableResult(reason: string, { title, account }: BiometricLoginOptions = {}): Promise<BiometricLoginResult> {
        return askBiometricLogin('plugin:biometric-login|enable', { reason, title, account });
    },

    /**
     * Logs the user back in once they confirm with biometrics. Resolves `true` when the next
     * request will be logged in, and `false` when they cancel or biometric login is not enabled.
     *
     * Logging out on another device can end this login too, and the phone can't know. Pass
     * `verify` with a page that needs a login to check it with your server: on a `401` the login
     * is forgotten and this resolves `false`. Without an answer, such as offline, it is kept.
     */
    async login(reason: string, options: BiometricLoginOptions = {}): Promise<boolean> {
        return (await biometricLogin.loginResult(reason, options)).ok;
    },

    /** Does what `login` does, and says why when it did not go through. */
    async loginResult(reason: string, { title, verify }: BiometricLoginOptions = {}): Promise<BiometricLoginResult> {
        loginsRunning++;

        try {
            const result = await askBiometricLogin('plugin:biometric-login|restore', { reason, title });

            if (result.ok && verify !== undefined && (await rejectsLogin(verify))) {
                await biometricLogin.disable();

                return { ok: false, reason: 'rejected' };
            }

            // The next request logs in, and only the page it brings says who that is.
            awaitingUser ||= result.ok;

            return result;
        } finally {
            loginsRunning--;
            resumeSync();
        }
    },

    /** Forgets the protected login. Call it when the user logs out. */
    async disable(): Promise<void> {
        await callPaid('Biometric login', 'plugin:biometric-login|disable');
    },
};

/** What the privacy screen is doing on this phone. */
export interface PrivacyScreenState {
    /**
     * Whether `enable()` is on, which hides the app in the app switcher, and on Android in
     * screenshots. It can be `false` while a lock hides the app too.
     */
    enabled: boolean;
    /** Seconds away before the app locks, or `0` when it never locks. */
    lockAfter: number;
    /** Seconds without a touch or a keystroke, while the app is open, before it locks, or `0`. */
    lockAfterIdle: number;
    /** Whether the app is locked now. */
    locked: boolean;
}

/**
 * Keeps what's on screen private. `enable()` hides the app's pages in the app switcher, and on
 * Android also in screenshots and screen recordings. `lockAfter(seconds)` locks the app when it
 * comes back after that long away, including after a restart, and `lockAfterIdle(seconds)` locks
 * it after that long untouched while it stays open: the app stays covered until the user unlocks
 * it with Face ID, a fingerprint, or the phone's passcode. The settings stay on until you change
 * them, so call them once, such as after login.
 *
 * Either lock also hides the app in the app switcher, and on Android in screenshots, without
 * `enable()`. A locked app stays locked after a force quit, and turning both locks off doesn't
 * unlock it. A lock needs a PIN or passcode on the phone, and without one the app opens unasked.
 *
 * ```ts
 * await native.privacyScreen.enable();
 * await native.privacyScreen.lockAfter(5 * 60);
 * await native.privacyScreen.lockAfterIdle(10 * 60);
 *
 * // With biometric login, sign back in if the session ended while the app was locked:
 * native.privacyScreen.onUnlock(() => native.biometricLogin.login('Log in to Acme'));
 * ```
 *
 * A paid plugin: enable it with `privacy-screen = true` under [plugins]. Outside the phone app
 * it does nothing.
 */
const privacyScreen = {
    /** Hides the app in the app switcher, and on Android in screenshots. */
    async enable(): Promise<void> {
        await callPaid('Privacy screen', 'plugin:privacy-screen|configure', { enabled: true });
    },

    /** Shows the app in the app switcher again, unless a lock is on. */
    async disable(): Promise<void> {
        await callPaid('Privacy screen', 'plugin:privacy-screen|configure', { enabled: false });
    },

    /** Locks the app after `seconds` away; `null` or `0` turns the lock off. */
    async lockAfter(seconds: number | null): Promise<void> {
        await callPaid('Privacy screen', 'plugin:privacy-screen|configure', { lockAfter: Math.max(0, Math.round(seconds ?? 0)) });
    },

    /**
     * Locks the app after `seconds` without a touch or a keystroke while it stays open, and when it
     * comes back after that long since the last one; `null` or `0` turns this lock off.
     */
    async lockAfterIdle(seconds: number | null): Promise<void> {
        await callPaid('Privacy screen', 'plugin:privacy-screen|configure', { lockAfterIdle: Math.max(0, Math.round(seconds ?? 0)) });
    },

    /** Whether the screen is hidden, when the app locks, and whether it is locked now. */
    async status(): Promise<PrivacyScreenState> {
        return (
            (await callPaid<PrivacyScreenState>('Privacy screen', 'plugin:privacy-screen|status')) ?? {
                enabled: false,
                lockAfter: 0,
                lockAfterIdle: 0,
                locked: false,
            }
        );
    },

    /**
     * Asks for Face ID, a fingerprint, or the passcode, and unlocks the app. The app asks by itself
     * when it locks, and again when the user taps the cover, so you rarely need this. Resolves
     * `true` once the app is unlocked, or when it wasn't locked.
     */
    async unlock(reason?: string): Promise<boolean> {
        const result = await callPaid<{ unlocked: boolean }>('Privacy screen', 'plugin:privacy-screen|unlock', { reason });

        return result?.unlocked ?? true;
    },

    /** Calls `callback` each time the app locks, after time away or idle. Returns a function that stops listening. */
    onLock(callback: (state: PrivacyScreenState) => void): () => void {
        return onNativeEvent('privacy-screen', 'lock', callback, { keep: true });
    },

    /** Calls `callback` each time the user unlocks the app. Returns a function that stops listening. */
    onUnlock(callback: (state: PrivacyScreenState) => void): () => void {
        return onNativeEvent('privacy-screen', 'unlock', callback, { keep: true });
    },
};

/** An OAuth provider for `native.oauth`, from its dashboard, with the app registered as a native or public client. */
export interface OAuthProvider {
    /** The provider's authorization endpoint, such as `https://acme.us.auth0.com/authorize`. */
    authorizeUrl: string;
    /** The provider's token endpoint, such as `https://acme.us.auth0.com/oauth/token`. */
    tokenUrl: string;
    clientId: string;
    /** Such as `['openid', 'profile', 'email', 'offline_access']`. */
    scopes?: string[];
    /** Extra authorization parameters, such as Auth0's `audience` or `prompt: 'login'`. */
    params?: Record<string, string>;
    /** iOS: sign in without the browser's cookies, so the provider always asks. */
    ephemeral?: boolean;
    /**
     * Where the provider sends people back to. Defaults to the app's scheme address, such as
     * `acme://lairport/oauth`. For a provider that only takes https, use the address that
     * `native.oauth.redirectUri({ https: true })` gives.
     */
    redirectUri?: string;
}

/** What `native.oauth.signOut` ends: the refresh token, the provider's own session, or both. */
export interface OAuthSignOut {
    clientId: string;
    /** The provider's revocation endpoint, such as `https://acme.us.auth0.com/oauth/revoke`. Needs `refreshToken`. */
    revocationUrl?: string;
    /** The refresh token to revoke. */
    refreshToken?: string;
    /** The provider's logout page, such as `https://acme.us.auth0.com/oidc/logout`. It opens in the sign-in sheet. */
    endSessionUrl?: string;
    /** The ID token from the sign-in, so that the logout page knows who is leaving. */
    idToken?: string;
    /** Where the logout page sends people back to, as in `signIn`. Add it to the provider's allowed logout URLs. */
    redirectUri?: string;
}

/** The tokens the provider returns. Send the ID token to your server, which must verify it before it logs anyone in. */
export interface OAuthTokens {
    accessToken: string;
    tokenType: string;
    idToken?: string;
    refreshToken?: string;
    /** Seconds until the access token expires. */
    expiresIn?: number;
    scope?: string;
}

/** The provider's token response, as the plugin passes it on. */
interface TokenResponse {
    access_token: string;
    token_type?: string;
    id_token?: string;
    refresh_token?: string;
    expires_in?: number | string;
    scope?: string;
}

function oauthTokens(response: TokenResponse): OAuthTokens {
    const tokens: OAuthTokens = { accessToken: response.access_token, tokenType: response.token_type ?? 'Bearer' };
    if (response.id_token) tokens.idToken = response.id_token;
    if (response.refresh_token) tokens.refreshToken = response.refresh_token;
    if (response.expires_in !== undefined) tokens.expiresIn = Number(response.expires_in);
    if (response.scope) tokens.scope = response.scope;

    return tokens;
}

/**
 * The address to come back to, or `null` outside the phone app. An https one still asks the app,
 * because an older plugin would open the sheet and never come back from it.
 */
async function redirectFor({ redirectUri }: { redirectUri?: string }): Promise<string | null> {
    try {
        const own = await oauth.redirectUri({ https: redirectUri?.startsWith('https://') });

        return own && (redirectUri ?? own);
    } catch (error) {
        // The app has no address of its own to give, such as with only wildcard hosts. The plugin
        // checks the page's address itself.
        if (redirectUri && !(error instanceof UnsupportedError)) {
            return redirectUri;
        }

        throw error;
    }
}

/**
 * Sign-in with an OAuth provider, such as Auth0, Cognito, or Entra ID, in the system's sign-in
 * sheet (ASWebAuthenticationSession on iOS, Custom Tabs on Android), with PKCE. The provider
 * sends people back to `native.oauth.redirectUri()`, such as `acme://lairport/oauth`, which you
 * add to its allowed callback URLs.
 *
 * ```ts
 * const tokens = await native.oauth.signIn({
 *     authorizeUrl: 'https://acme.us.auth0.com/authorize',
 *     tokenUrl: 'https://acme.us.auth0.com/oauth/token',
 *     clientId: 'k3Yb…',
 *     scopes: ['openid', 'profile', 'email'],
 *     params: { nonce: props.nonce },
 * });
 *
 * if (tokens) {
 *     router.post('/auth/mobile', { id_token: tokens.idToken });
 * }
 * ```
 *
 * Your server must verify the ID token, with `lairport::oauth::IdTokenVerifier`. A token that is
 * only decoded lets anyone log in as anyone.
 *
 * A paid plugin: enable it with `oauth = true` under [plugins], and a scheme under [deep_links].
 * Outside the phone app `signIn` resolves `null`, so the page can fall back to signing in on the web.
 */
const oauth = {
    /**
     * The URL the provider sends people back to, for its allowed callback URLs; `null` outside the
     * phone app. With `https: true` it is `https://acme.com/lairport/oauth`, for a provider that
     * doesn't take the app's own scheme. It is on the first of your `deep_links.hosts` that has no
     * wildcard, and rejects when there is none. That needs iOS 17.4.
     */
    async redirectUri(options: { https?: boolean } = {}): Promise<string | null> {
        const https = options.https ?? false;
        const address = (await callPaid<string>('OAuth sign-in', 'plugin:oauth|redirect_uri', { https })) ?? null;

        // A plugin from before the option ignores it, and answers the scheme address.
        if (https && address !== null && !address.startsWith('https://')) {
            throw new UnsupportedError(
                'This app has an older version of `oauth`, which can\'t come back to an https address. Run `lairport upgrade`, and release a new build.',
                'oauth',
                'oauth',
            );
        }

        return address;
    },

    /**
     * Signs in, and resolves the provider's tokens, or `null` when the user closes the sheet.
     *
     * Your server must verify the ID token's signature, issuer, audience, expiry, and nonce before
     * it logs anyone in. A token that is only decoded lets anyone log in as anyone. Make the nonce
     * on the server, keep it in the session until a sign-in uses it, and pass it from the page's
     * props as `params: { nonce }`. A nonce that the page makes itself proves nothing.
     *
     * Rejects with the code `invalid_redirect` when `redirectUri` doesn't open this app, and
     * `https_redirect_unsupported` for an https one on iOS before 17.4.
     */
    async signIn(provider: OAuthProvider): Promise<OAuthTokens | null> {
        const redirectUri = await redirectFor(provider);
        if (!redirectUri) {
            return null;
        }
        const result = await callPaid<{ tokens?: TokenResponse }>('OAuth sign-in', 'plugin:oauth|sign_in', {
            ...provider,
            scopes: provider.scopes ?? [],
            params: provider.params ?? {},
            ephemeral: provider.ephemeral ?? false,
            redirectUri,
        });

        return result?.tokens ? oauthTokens(result.tokens) : null;
    },

    /**
     * The tokens of a sign-in that finished after Android restarted the app, once, and `null` when
     * there is none. Android can close the app while the user is in the browser, and the page that
     * called `signIn` is then gone. Call this when your login page mounts, and send the tokens to
     * your server as after `signIn`. Rejects once if that sign-in failed, with the codes of
     * `signIn`. Always `null` on iOS.
     */
    async pendingResult(): Promise<OAuthTokens | null> {
        const result = await orElse(
            callPaid<{ tokens?: TokenResponse }>('OAuth sign-in', 'plugin:oauth|pending_result'),
            () => undefined,
        );

        return result?.tokens ? oauthTokens(result.tokens) : null;
    },

    /**
     * Signs out at the provider: revokes `refreshToken` at `revocationUrl`, then opens the logout
     * page at `endSessionUrl`. Pass either one or both. Resolves `true` once done, and `false` when
     * the user closes the sheet, or outside the phone app. A token revoked before that stays revoked.
     *
     * Rejects when the token could not be revoked, and the logout page then doesn't open. The code
     * is the provider's own, or `revocation_failed` when it gives none. The code is `missing_url`
     * without an `endSessionUrl` or a `revocationUrl` with its `refreshToken`, and
     * `invalid_redirect` or `https_redirect_unsupported` as in `signIn`.
     *
     * This doesn't log the user out of your own app, so post to your logout route too. On a shared
     * phone, also sign in with `params: { prompt: 'login' }`, so the provider asks for the password.
     */
    async signOut(options: OAuthSignOut): Promise<boolean> {
        const redirectUri = await redirectFor(options);
        if (!redirectUri) {
            return false;
        }
        const result = await callPaid<{ signedOut: boolean }>('OAuth sign-in', 'plugin:oauth|sign_out', { ...options, redirectUri });

        return result?.signedOut ?? false;
    },

    /** Trades a refresh token for new tokens, without showing anything. */
    async refresh(provider: Pick<OAuthProvider, 'tokenUrl' | 'clientId'>, refreshToken: string): Promise<OAuthTokens | null> {
        const result = await callPaid<{ tokens: TokenResponse }>('OAuth sign-in', 'plugin:oauth|refresh', {
            tokenUrl: provider.tokenUrl,
            clientId: provider.clientId,
            refreshToken,
        });

        return result ? oauthTokens(result.tokens) : null;
    },
};

/** Values for a query's placeholders: an array for `?`, or an object for named ones such as `:email`. */
export type Bindings = unknown[] | Record<string, unknown>;

interface Outcome {
    changes: number;
    lastInsertId: number;
}

/** The phone's database has migrations that the page's list lacks: a newer release has run on it. */
export class NewerSchemaError extends NativeError {
    constructor(
        /** The names of those migrations. */
        public readonly migrations: string[],
    ) {
        super(
            `The database on this phone has migrations that this page doesn't: ${migrations.map((name) => `\`${name}\``).join(', ')}. A newer release of your app added them. Reload the page to get that release, or deploy one that has these migrations.`,
            'newer_schema',
            'sqlite',
        );
        this.name = 'NewerSchemaError';
    }
}

/** Calls the database plugin, which only the phone app has. */
async function database<T>(command: string, args: Record<string, unknown>): Promise<T> {
    if (!phone()) {
        throw new Error('native.db needs the phone app, where the database lives. Check native.isNative() first.');
    }

    return (await callPaid<T>('SQLite', `plugin:sqlite|${command}`, args)) as T;
}

/** Refuses a name that could lead out of the app's folder. The app refuses it too. */
function refuseUnsafeName(kind: 'database' | 'vault', name: string): void {
    if (typeof name !== 'string' || !/^[A-Za-z0-9_-]+$/.test(name)) {
        throw new Error(`A ${kind} name may have letters, digits, dashes, and underscores, not \`${name}\`.`);
    }
}

/** The migrations recorded in the current database. A new one has no table for them yet. */
async function recordedMigrations(): Promise<string[]> {
    try {
        return (await db.select<{ migration: string }>('SELECT migration FROM migrations')).map(({ migration }) => migration);
    } catch (error) {
        if (error instanceof NativeError && error.message.startsWith('no such table: migrations')) {
            return [];
        }

        throw error;
    }
}

/**
 * A SQLite database on the phone, like Laravel's `DB` facade: rows the app keeps between
 * launches and while offline, such as drafts. It lives in the app's data folder and goes with
 * the app's backups.
 *
 * The database file is not encrypted, and every script on your pages can read its rows. Keep
 * long-lived tokens on your server, and other secrets in `native.secureStorage`.
 *
 * ```ts
 * await native.db.migrate({
 *     '2026_12_04_000000_create_drafts': 'CREATE TABLE drafts (id INTEGER PRIMARY KEY, title TEXT NOT NULL)',
 * });
 *
 * const id = await native.db.insert('INSERT INTO drafts (title) VALUES (?)', ['Lunch']);
 * const drafts = await native.db.select<Draft>('SELECT * FROM drafts WHERE id = :id', { id });
 * ```
 *
 * A paid plugin: enable it with `sqlite = true` under [plugins]. In a browser and the desktop
 * app every method throws, because there is no database there.
 */
const db = {
    /** The rows a query returns, each an object keyed by column name. */
    async select<T = Record<string, unknown>>(sql: string, bindings?: Bindings): Promise<T[]> {
        return database<T[]>('select', { sql, bindings });
    },

    /** The first row a query returns, or `null`. */
    async selectOne<T = Record<string, unknown>>(sql: string, bindings?: Bindings): Promise<T | null> {
        return (await db.select<T>(sql, bindings))[0] ?? null;
    },

    /** Runs an insert, resolving the new row's ID. */
    async insert(sql: string, bindings?: Bindings): Promise<number> {
        return (await database<Outcome>('execute', { sql, bindings })).lastInsertId;
    },

    /** Runs an update, resolving how many rows it changed. */
    async update(sql: string, bindings?: Bindings): Promise<number> {
        return (await database<Outcome>('execute', { sql, bindings })).changes;
    },

    /** Runs a delete, resolving how many rows it removed. */
    async delete(sql: string, bindings?: Bindings): Promise<number> {
        return (await database<Outcome>('execute', { sql, bindings })).changes;
    },

    /** Runs any other statement, such as `CREATE INDEX`. */
    async statement(sql: string, bindings?: Bindings): Promise<void> {
        await database<Outcome>('execute', { sql, bindings });
    },

    /** Runs every query or none of them: if one fails, the ones before it are rolled back. */
    async transaction(queries: Array<[sql: string, bindings?: Bindings]>): Promise<void> {
        await database('transaction', { queries: queries.map(([sql, bindings]) => ({ sql, bindings })) });
    },

    /**
     * Runs the migrations that have not run yet on this phone, in the order given, and records
     * them in the `migrations` table, as `migrate` does in Laravel. Name them like Laravel's
     * migration files, so new ones sort last. Resolves the names it ran.
     *
     * After you roll back a web release, a phone can have migrations that the page's list lacks.
     * By default they are ignored, with a warning in the console. With `{ newer: 'throw' }` it
     * rejects with a `NewerSchemaError` before anything runs, so you can ask the user to reload.
     */
    async migrate(migrations: Record<string, string>, { newer = 'ignore' }: { newer?: 'ignore' | 'throw' } = {}): Promise<string[]> {
        const unknown = (await recordedMigrations()).filter((name) => !Object.keys(migrations).includes(name));

        if (unknown.length) {
            const error = new NewerSchemaError(unknown);

            if (newer === 'throw') {
                throw error;
            }

            warnOfFailure(error);
        }

        return database<string[]>('migrate', {
            migrations: Object.entries(migrations).map(([name, sql]) => ({ name, sql })),
        });
    },

    /**
     * Changes to the database called `name`, such as one for each person who shares the phone, or
     * back to the default one with `null`. A name may have letters, digits, `-`, and `_`. Migrate
     * each database: a new one is empty.
     *
     * The choice lasts until the app closes, even after a logout, so call this on each page load,
     * before any query. When it rejects, such as with an `UnsupportedError` in an older app, the
     * database from before is still in use. Don't run queries then, or people share their rows.
     *
     * ```ts
     * await native.db.use(`user-${user.id}`);
     * await native.db.migrate(migrations);
     * ```
     */
    async use(name: string | null): Promise<void> {
        if (name !== null && typeof name !== 'string') {
            throw new Error(
                `A database name must be a string, such as \`user-1\`, or null for the default database, not \`${name}\`.`,
            );
        }

        if (name !== null) {
            refuseUnsafeName('database', name);
        }

        await database('use_database', { name });
    },

    /**
     * Deletes the current database with all its rows, such as at logout. The next query opens a
     * new, empty one, so migrate again before it. An older app rejects with an `UnsupportedError`
     * and keeps the rows.
     */
    async wipe(): Promise<void> {
        await database('wipe', {});
    },
};

/** What a statement on a `SqlDatabase` did. */
export interface SqlResult {
    rowsAffected: number;
    /** The ID of the row last inserted. */
    lastInsertId: number;
}

/** A database that `native.sql.open` opened. */
export interface SqlDatabase {
    /** The rows a query returns, each an object keyed by column name. */
    select<T = Record<string, unknown>>(sql: string, bindings?: unknown[]): Promise<T[]>;
    /** Runs any other statement, such as an insert or `CREATE TABLE`. */
    execute(sql: string, bindings?: unknown[]): Promise<SqlResult>;
    /** Closes the database, for everyone on the page who opened it. Open it again before the next query. */
    close(): Promise<void>;
}

/** The values as SQLite keeps them. The plugin would store `true` as the text "true". */
function sqlValues(bindings: unknown[]): unknown[] {
    return bindings.map((value) => (typeof value === 'boolean' ? Number(value) : value));
}

/**
 * SQLite databases in the app's own folder, on phones and the desktop, through Tauri's SQL plugin.
 * `native.db` is the paid one for phones, with migrations and transactions.
 *
 * The database file is not encrypted, and every script on your pages can read its rows. The app
 * refuses `ATTACH` and `VACUUM`, which can reach other files.
 *
 * ```ts
 * const notes = await native.sql.open('notes');
 *
 * await notes.execute('CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL)');
 * await notes.execute('INSERT INTO notes (title) VALUES (?)', ['Lunch']);
 * const rows = await notes.select<Note>('SELECT * FROM notes');
 * ```
 *
 * Needs `sql = true` under [plugins]. In a browser it throws an `UnsupportedError`.
 */
const sql = {
    /**
     * Opens the database called `name`, creating it the first time. A name may have letters,
     * digits, `-`, and `_`, and `notes` is kept in `notes.db`.
     */
    async open(name: string): Promise<SqlDatabase> {
        refuseUnsafeName('database', name);

        if (!internals()) {
            throw needsApp('sql.open', 'sql');
        }

        const db = `sqlite:${name}.db`;
        await call('plugin:sql|load', { db });

        return {
            async select<T>(query: string, bindings: unknown[] = []): Promise<T[]> {
                return (await call<T[]>('plugin:sql|select', { db, query, values: sqlValues(bindings) })) as T[];
            },

            async execute(query: string, bindings: unknown[] = []): Promise<SqlResult> {
                const [rowsAffected, lastInsertId] = (await call<[number, number]>('plugin:sql|execute', {
                    db,
                    query,
                    values: sqlValues(bindings),
                })) as [number, number];

                return { rowsAffected, lastInsertId };
            },

            async close(): Promise<void> {
                await call('plugin:sql|close', { db });
            },
        };
    },
};

/** A vault that `native.vault.open` opened. */
export interface Vault {
    /** The value stored under `key`, or `undefined` when there is none. */
    get<T>(key: string): Promise<T | undefined>;
    /** Stores `value`, which must be JSON, under `key`. It reaches the disk with `save`. */
    put(key: string, value: unknown): Promise<void>;
    /** Removes `key`. It leaves the disk with `save`. */
    forget(key: string): Promise<void>;
    /** Writes the vault to the disk, encrypted. */
    save(): Promise<void>;
}

/** Tauri's number for the app's local data folder, the only one where the app opens a vault. */
const LOCAL_DATA_DIRECTORY = 15;

/** The part of the vault's file that holds the page's values. */
const VAULT_CLIENT = 'lairport';

/** The last vault to open. The next waits for it, to see whether its vault is open by then. */
let vaultOpening: Promise<unknown> = Promise.resolve();

/**
 * The password of each vault that is open on this page, by its file. The plugin keeps one vault for
 * a file, and unlocking it again would drop what the page put in the first one.
 */
const vaultPasswords = new Map<string, string>();

/** Unlocks the vault called `name`, in the file at `snapshotPath`, or starts a new one. */
async function unlockVault(name: string, snapshotPath: string, password: string): Promise<void> {
    try {
        await call('plugin:stronghold|initialize', { snapshotPath, password });
    } catch (error) {
        // The plugin has no code for this. These are the names that the crate which decrypts the
        // file gives its errors for a wrong password.
        if (error instanceof NativeError && /\b(BadFileKey|BadHeaderMac)\b/.test(error.message)) {
            throw new NativeError(`Wrong password for the vault \`${name}\`. Check the password and try again.`, 'wrongPassword', 'stronghold', error.cause);
        }

        throw error;
    }

    try {
        await call('plugin:stronghold|load_client', { snapshotPath, client: VAULT_CLIENT });
    } catch (error) {
        // Only a new vault has no data. After any other error, starting one would replace what is there.
        if (!(error instanceof NativeError && error.message.startsWith('error loading client data; no data present'))) {
            throw error;
        }

        await call('plugin:stronghold|create_client', { snapshotPath, client: VAULT_CLIENT });
    }
}

/**
 * Encrypted files of small values, on phones and the desktop, through Tauri's Stronghold plugin.
 * Values are JSON, like `native.storage`.
 *
 * Your page supplies the password, so a vault protects what is on a lost or copied disk. It does
 * not protect against a script on your pages, which can read the password as your page does, and
 * every value while the vault is open. Ask the user for the password, and don't write it in your
 * page's code. A forgotten password can't be reset.
 *
 * ```ts
 * const vault = await native.vault.open('secrets', password);
 *
 * await vault.put('recovery_codes', codes);
 * await vault.save();
 * ```
 *
 * Needs `stronghold = true` under [plugins]. In a browser it throws an `UnsupportedError`.
 */
const vault = {
    /**
     * Opens the vault called `name`, starting an empty one the first time. A name may have
     * letters, digits, `-`, and `_`. Rejects with a `NativeError` whose `code` is `wrongPassword`
     * when the password is wrong. Until the page reloads, opening a vault again with the same
     * password gives the same vault, with the values that you didn't `save` yet. A reload drops those.
     */
    async open(name: string, password: string): Promise<Vault> {
        refuseUnsafeName('vault', name);

        if (!internals()) {
            throw needsApp('vault.open', 'stronghold');
        }

        // The plugin opens the path as given, so it has to be a full one.
        const snapshotPath = (await call<string>('plugin:path|resolve_directory', {
            directory: LOCAL_DATA_DIRECTORY,
            path: `${name}.hold`,
        })) as string;
        const opened = vaultOpening.then(async () => {
            if (!vaultPasswords.has(snapshotPath)) {
                await unlockVault(name, snapshotPath, password);
                vaultPasswords.set(snapshotPath, password);
            } else if (vaultPasswords.get(snapshotPath) !== password) {
                throw new NativeError(`The vault \`${name}\` is already open on this page with another password.`, 'wrongPassword', 'stronghold');
            }
        });
        vaultOpening = opened.catch(() => {});
        await opened;

        return {
            async get<T>(key: string): Promise<T | undefined> {
                const bytes = await call<number[] | null>('plugin:stronghold|get_store_record', { snapshotPath, client: VAULT_CLIENT, key });

                if (!bytes) {
                    return undefined;
                }

                // A value stored by other native code may not be JSON; it reads as missing.
                try {
                    return JSON.parse(new TextDecoder().decode(Uint8Array.from(bytes))) as T;
                } catch {
                    return undefined;
                }
            },

            async put(key: string, value: unknown): Promise<void> {
                const bytes = Array.from(new TextEncoder().encode(JSON.stringify(value)));
                await call('plugin:stronghold|save_store_record', { snapshotPath, client: VAULT_CLIENT, key, value: bytes });
            },

            async forget(key: string): Promise<void> {
                await call('plugin:stronghold|remove_store_record', { snapshotPath, client: VAULT_CLIENT, key });
            },

            async save(): Promise<void> {
                await call('plugin:stronghold|save', { snapshotPath });
            },
        };
    },
};

/** The user a page shares as `auth.user`. `id` is `null` when the page shares a user without one. */
interface PageUser {
    id: string | null;
}

/** Where the app keeps the last page's user, for a page that shares none, such as an error page. */
const PAGE_USER = 'lairport.user';

/** The user of the last page that shared one: `null` when nobody is signed in, `undefined` before any did. */
let pageUser: PageUser | null | undefined;

/** The user the page shares: `null` when nobody is signed in, `undefined` when it doesn't say. */
function sharedUser(page: InertiaPage): PageUser | null | undefined {
    const auth = page.props.auth as { user?: { id?: unknown } | null } | null | undefined;

    if (typeof auth !== 'object' || auth === null || !('user' in auth)) {
        return undefined;
    }

    if (auth.user == null) {
        return null;
    }

    const id = auth.user.id;

    return { id: typeof id === 'number' || (typeof id === 'string' && id !== '') ? String(id) : null };
}

/** The user an earlier page of this session shared. */
function savedPageUser(): PageUser | null | undefined {
    try {
        return JSON.parse(window.sessionStorage.getItem(PAGE_USER) ?? 'null')?.user;
    } catch {
        return undefined;
    }
}

function savePageUser(user: PageUser | null): void {
    if (!internals()) {
        return;
    }

    try {
        window.sessionStorage.setItem(PAGE_USER, JSON.stringify({ user }));
    } catch {
        // Without storage, only this page remembers the user.
    }
}

/** The user given to `native.offline.as()`, which wins over the page's. */
let namedOwner: string | null | undefined;
/** Who seems to be signed in, while no page object has said so. */
let guessedUser: PageUser | null | undefined;
let routerConnected = false;
let ownerSettled = false;
const ownerWaiters: (() => void)[] = [];

/** Whose offline requests this page queues and sends: the signed-in user's ID, or `null` for nobody's. */
function currentOwner(): string | null {
    return namedOwner === undefined ? (knownUser()?.id ?? null) : namedOwner;
}

function knownUser(): PageUser | null | undefined {
    return pageUser === undefined ? guessedUser : pageUser;
}

function settleOwner(): void {
    ownerSettled = true;
    ownerWaiters.splice(0).forEach((resolve) => resolve());
}

/**
 * Waits until the page knows who is signed in: from the first page object or `native.offline.as()`.
 * Without Inertia's router no page object comes, so then it waits only for the page to load.
 */
async function ownerKnown(): Promise<void> {
    if (!ownerSettled && !routerConnected && (typeof document === 'undefined' || document.readyState === 'complete')) {
        settleOwner();
    }

    if (!ownerSettled) {
        await new Promise<void>((resolve) => {
            ownerWaiters.push(resolve);
            window.addEventListener('load', () => routerConnected || settleOwner(), { once: true });
        });
    }
}

/** How long a loaded page may take to start Inertia before the owner is guessed, in milliseconds. */
const FIRST_PAGE_LIMIT = 3_000;

/** The page object the document came with: in a script since Inertia 3, in an attribute before. */
function documentPage(): InertiaPage | undefined {
    try {
        const element = document.querySelector('[data-page]');
        const page = JSON.parse((element?.tagName === 'SCRIPT' ? element.textContent : element?.getAttribute('data-page')) ?? 'null');

        return page?.props ? page : undefined;
    } catch {
        return undefined;
    }
}

/** The page object Inertia keeps in the history. An encrypted one can't be read. After a reload it can be an old one. */
function historyPage(): InertiaPage | undefined {
    const page = (window.history?.state as { page?: Partial<InertiaPage> } | null | undefined)?.page;

    return page?.props ? (page as InertiaPage) : undefined;
}

/** Whether Back or Forward loaded this page in full, so Inertia took its page object from the history. */
function loadedByGoingBack(): boolean {
    const [load] = window.performance?.getEntriesByType?.('navigation') ?? [];

    return (load as PerformanceNavigationTiming | undefined)?.type === 'back_forward';
}

/**
 * Settles the owner on a loaded page that got no page object, because the router was connected after
 * Inertia's first page event, or Inertia is slow to start. When the page objects at hand don't agree
 * on the user, requests are kept as the likeliest user's, and wait for the next page object.
 */
function guessOwner(waited = false): void {
    if (ownerSettled || !phone()) {
        return;
    }

    const pages = [historyPage(), documentPage()];
    const saved = savedPageUser();
    const users = [...pages.map((page) => page && sharedUser(page)), saved];
    const [first, ...others] = (saved === undefined ? users.slice(0, 2) : users).map((user) => JSON.stringify(user));
    const certain = pages.every(Boolean) && others.every((user) => user === first);

    if (!certain && !waited) {
        setTimeout(() => guessOwner(true), FIRST_PAGE_LIMIT);

        return;
    }

    guessedUser = users.find((user) => user !== undefined);
    awaitingUser ||= !certain;
    settleOwner();
}

/**
 * Tells the app that Inertia has a page object. With `native.offline.as()`, `owner` says whose
 * requests a form on the page's saved copy is.
 */
function tellPage(page: InertiaPage, userChanged = false): void {
    tellApp('plugin:lairport|page', {
        signedOut: sharedUser(page) === null,
        userChanged,
        ...(namedOwner !== undefined && { owner: namedOwner }),
    });
}

/** The page object that was open when `native.forgetPages()` deleted the saved ones. */
let forgottenPage: unknown;

/** Runs `change`, then sends what waits for the user it brings. */
function changeOwner(change: () => void): void {
    const before = currentOwner();
    change();

    if (!ownerSettled) {
        settleOwner();
    } else if (listening && currentOwner() !== before) {
        syncAgain = true;
    }

    resumeSync();
}

/**
 * Takes the user from a page object the server just sent. Returns whether a signed-in user left or
 * another one took over, also since the last full load. A user without an ID can't be told apart.
 */
function readPageUser(user: PageUser | null | undefined): boolean {
    const last = pageUser === undefined ? savedPageUser() : pageUser;

    changeOwner(() => {
        awaitingUser = false;

        if (user !== undefined) {
            pageUser = user;
            savePageUser(user);
        } else if (pageUser === undefined) {
            pageUser = savedPageUser();
        }
    });

    if (!last || user === undefined) {
        return false;
    }

    return user === null || (last.id !== null && user.id !== null && user.id !== last.id);
}

/** Warns once when neither the pages nor `native.offline.as()` say who is signed in. */
function warnOfUnknownOwner(): void {
    const user = knownUser();

    if (namedOwner === undefined && (user === undefined || user?.id === null)) {
        warnOfFailure(
            "native.offline doesn't know who is signed in, so requests queued on a shared phone could be sent as the next user. Share `auth.user` with your pages, or call native.offline.as(user.id).",
        );
    }
}

/** The ID of a request that belongs to `owner`: `<uuid>_<hex of the owner>`, or only `<uuid>` for nobody's. */
function ownedId(uuid: string, owner: string | null): string {
    if (owner === null) {
        return uuid;
    }

    const bytes = new TextEncoder().encode(owner);

    if (bytes.length > 100) {
        throw new Error("The owner of an offline request can be at most 100 bytes, such as a user's ID.");
    }

    return `${uuid}_${Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')}`;
}

/** Whose request the ID belongs to. IDs from before 0.14 name nobody. */
function ownerOf(id: string): string | null {
    const [, hex] = id.split('_');

    return hex === undefined ? null : new TextDecoder().decode(Uint8Array.from(hex.match(/../g) ?? [], (byte) => parseInt(byte, 16)));
}

/** A request waiting in the offline outbox. */
export interface OfflineRequest {
    /** Its idempotency key, sent as `Idempotency-Key` with every attempt. */
    id: string;
    /** The ID of the user who made it, or `null` when the page didn't know who was signed in. */
    owner: string | null;
    method: string;
    url: string;
    data: unknown;
    /** When it was queued, in milliseconds since 1970. */
    queuedAt: number;
    attempts: number;
    /**
     * `pending` until it is sent; `failed` when the server refused it, such as with validation
     * errors. A request with no owner is `failed` too while a user is signed in: only `retry()`
     * sends it, as that user's.
     */
    status: 'pending' | 'failed';
    /**
     * The server's last answer, such as `{ status: 422, body: { errors } }`. While the server fails
     * with errors of its own, such as a `500`, `failures` counts them in a row, and `failingSince`
     * is when the first came, in milliseconds since 1970. A `status` of 0 is an answer the page
     * never got to read: a redirect, or a handler that took longer than 15 seconds.
     */
    response: { status: number; body: unknown; failures?: number; failingSince?: number } | null;
}

/**
 * Why a request waits on the phone:
 *
 * - `offline`: the phone has no connection, or the server gave no answer.
 * - `signed-out`: the session ended, so the user has to log in again first.
 * - `server`: the server can't take it now, such as during maintenance or with an error of its own.
 * - `waiting`: earlier requests go first, or a login runs and the next page says who is signed in.
 */
export type OfflineReason = 'offline' | 'signed-out' | 'server' | 'waiting';

/**
 * What `native.offline.post()` and the other methods did. `sent` means the server gave its final
 * answer, which can be a refusal, such as a `422`: check `response.ok`.
 */
export type OfflineResult = { status: 'sent'; response: Response } | { status: 'queued'; id: string; reason: OfflineReason };

/** What a sync did, and how many requests still wait. */
export interface SyncSummary {
    sent: number;
    failed: number;
    pending: number;
    /** The request that stopped the sync, which the others wait for, or `null` when none did. */
    blocked: OfflineRequest | null;
}

const syncListeners = new Set<(summary: SyncSummary) => void>();
let syncing: Promise<SyncSummary> | undefined;
let listening = false;
/** Inertia form visits and biometric logins now running, which may change who is signed in. */
let loginsRunning = 0;
/** Whether the user may have changed and no page has said yet who is signed in. */
let awaitingUser = false;
/** Whether the Inertia visit about to finish never reached the server. */
let visitLost = false;
/** Whether to sync once nothing pauses it. */
let syncAgain = false;
/** Whether a sync was asked for since the running one last read the queue. */
let syncAsked = false;
/** Whether the page itself called `sync()`, so `onSync()` hears of it even when it did nothing. */
let syncReported = false;

/** Whether the session's cookie may already belong to another user than the page knows. */
function syncPaused(): boolean {
    return loginsRunning > 0 || awaitingUser;
}

/** Whether a request of `owner` may go out now. Asked again before each attempt. */
function allowedFor(owner: string | null): () => boolean {
    return () => currentOwner() === owner && !syncPaused();
}

/** Notes an Inertia visit that got no answer, so it can't have changed the user. */
function noteLostVisit(error: unknown): void {
    // Inertia also reports a next page whose own code fails to load, after the server answered.
    const { name, code } = (error ?? {}) as { name?: unknown; code?: unknown };
    visitLost = name === 'HttpNetworkError' || code === 'ERR_NETWORK';
}

/** Runs the sync that is due, unless one runs already or a login pauses it. */
function resumeSync(): void {
    if (syncAgain && !syncing && !syncPaused()) {
        syncAgain = false;
        runSync().catch(() => {});
    }
}

/** Syncs whenever the connection or the app comes back. Listens once per page. */
function keepSyncing(): void {
    if (listening || !phone() || typeof window.addEventListener !== 'function') {
        return;
    }

    listening = true;
    const back = () => {
        retryDelay = FIRST_RETRY;
        runSync().catch(() => {});
    };
    window.addEventListener('online', back);
    onLifecycle('resume', back);
}

/**
 * Sends what an earlier launch queued, in an app with the plugin. Apps from before 0.14 don't say
 * which plugins they have, so there it asks the outbox.
 */
async function startSyncing(): Promise<void> {
    if (!phone()) {
        return;
    }

    const listed = appDetails()?.plugins?.includes('offline');

    if (listed ?? (await orElse(callPaid('Offline support', 'plugin:offline|entries').then(() => true), () => false))) {
        await runSync();
    }
}

/** Starts a sync, or joins the running one. */
function runSync(): Promise<SyncSummary> {
    keepSyncing();
    syncAsked = true;
    syncing ??= flush()
        .catch((error) => {
            retryLater();

            throw error;
        })
        .finally(() => {
            syncing = undefined;
            syncReported = false;
            resumeSync();
        });

    return syncing;
}

/** How long to wait before requests that still wait are sent again, in milliseconds. It doubles each time. */
const FIRST_RETRY = 5_000;
const LONGEST_RETRY = 300_000;
/** The longest `Retry-After` to follow. */
const LONGEST_ASKED = 86_400_000;

let retryDelay = FIRST_RETRY;
let retryTimer: ReturnType<typeof setTimeout> | undefined;

/** Syncs again in a while, or when the server's `response` asks for it. */
function retryLater(response?: Response): void {
    const asked = retryAfter(response);

    if (retryTimer !== undefined && asked === undefined) {
        return;
    }

    clearTimeout(retryTimer);
    retryTimer = setTimeout(() => {
        retryTimer = undefined;
        syncAgain = true;
        resumeSync();
    }, asked ?? retryDelay);

    if (asked === undefined) {
        retryDelay = Math.min(retryDelay * 2, LONGEST_RETRY);
    }
}

/** The answer's `Retry-After`, seconds or a date, in milliseconds from now. At least a second. */
function retryAfter(response?: Response): number | undefined {
    const value = response?.headers.get('Retry-After')?.trim();

    if (!value) {
        return undefined;
    }

    const wait = /^\d+$/.test(value) ? Number(value) * 1000 : Date.parse(value) - Date.now();

    return Number.isNaN(wait) ? undefined : Math.min(Math.max(wait, 1000), LONGEST_ASKED);
}

/**
 * A random UUID, for idempotency keys and the browser's install ID. `randomUUID` needs a secure
 * context, which a page served over plain http on the local network under `lairport dev` isn't,
 * so it falls back to the same UUID built from `getRandomValues`.
 */
function requestId(): string {
    if (typeof globalThis.crypto?.randomUUID === 'function') {
        return globalThis.crypto.randomUUID();
    }

    const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');

    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** The CSRF token Laravel keeps in the `XSRF-TOKEN` cookie, read when the request is sent. */
function xsrfToken(): string | undefined {
    if (typeof document === 'undefined') {
        return undefined;
    }

    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]*)/);

    return match ? decodeURIComponent(match[1]) : undefined;
}

function absolute(url: string): string {
    return typeof location === 'undefined' ? url : new URL(url, location.href).href;
}

/** Whether the URL is on this page's origin, the only one that gets the session's CSRF token. */
function sameOrigin(url: string): boolean {
    return typeof location !== 'undefined' && new URL(url, location.href).origin === location.origin;
}

/** A request on its way to the server. `id` is its idempotency key. */
type OutgoingRequest = Pick<OfflineRequest, 'id' | 'method' | 'url' | 'data'>;

/** A request to send. One without an `id`, such as a push token, goes without the offline headers. */
type Delivery = Omit<OutgoingRequest, 'id'> & { id?: string };

/** How long a request the phone holds may wait for its answer, in milliseconds. */
const ANSWER_LIMIT = 15_000;

/**
 * Sends a request as Inertia would, with the session cookie, CSRF token, and any idempotency key.
 * When the session's CSRF token has changed, it loads a page to get the new one, and sends the
 * request once more. A login changes the token too, so it asks `stillAllowed` before that.
 * Only a request `held` in the outbox has a time limit, because any other would be lost.
 */
async function deliver(request: Delivery, held: boolean, stillAllowed = () => true): Promise<Response> {
    const response = await attempt(request, held);

    if (!tokenMismatch(response) || !sameOrigin(request.url) || !stillAllowed()) {
        return response;
    }

    // Any page of the app sets a fresh XSRF-TOKEN cookie.
    await fetchAnswer(new URL('/', location.href).href, { method: 'GET', credentials: 'same-origin', redirect: 'manual', cache: 'no-store' }, held);

    return stillAllowed() ? attempt(request, held) : response;
}

/** Fetches `url`, giving up after `ANSWER_LIMIT` when `limited`. Older WebViews lack `AbortSignal.timeout`. */
async function fetchAnswer(url: string, init: RequestInit, limited: boolean): Promise<Response> {
    if (!limited) {
        return fetch(url, init);
    }

    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), ANSWER_LIMIT);

    try {
        return await fetch(url, { ...init, signal: controller.signal });
    } finally {
        clearTimeout(timer);
    }
}

/** Whether `fetch` rejected because no answer came: no connection, or `ANSWER_LIMIT` passed. */
function unanswered(error: unknown): boolean {
    return error instanceof TypeError || (error as { name?: unknown } | null)?.name === 'AbortError';
}

/** The answers that say the server is away, not that it fails this request. */
const AWAY = [502, 503, 504];

/**
 * Whether the server of `url` answers a page load, asked after a request ran into `ANSWER_LIMIT`.
 * If so, the connection works, and the request's own handler is too slow. It sends no cookies, so
 * it can't touch the session.
 */
async function serverAnswers(url: string): Promise<boolean> {
    try {
        const { status } = await fetchAnswer(new URL('/', absolute(url)).href, { method: 'GET', mode: 'no-cors', credentials: 'omit', cache: 'no-store' }, true);

        return !AWAY.includes(status);
    } catch {
        return false;
    }
}

/**
 * Whether the server refused the CSRF token: `419` before laravel-rust 0.3, then `403` with an
 * `X-CSRF-Error: token-mismatch` header.
 */
function tokenMismatch(response: Response): boolean {
    return response.status === 419 || response.headers.get('X-CSRF-Error') === 'token-mismatch';
}

async function attempt({ id, method, url, data }: Delivery, held: boolean): Promise<Response> {
    const ownServer = sameOrigin(url);
    const token = ownServer ? xsrfToken() : undefined;

    return fetchAnswer(
        url,
        {
            method,
            credentials: 'same-origin',
            redirect: 'manual',
            headers: {
                Accept: 'application/json',
                'Content-Type': 'application/json',
                'X-Requested-With': 'XMLHttpRequest',
                ...(id === undefined ? {} : { 'Idempotency-Key': id }),
                // Asks `lairport::idempotent` to answer a redirect with a 204, which the page can read.
                ...(id !== undefined && ownServer ? { 'X-Lairport-Offline': '1' } : {}),
                ...(token ? { 'X-XSRF-TOKEN': token } : {}),
            },
            body: data == null ? undefined : JSON.stringify(data),
        },
        held,
    );
}

/**
 * What the server's answer means for a request. `signed-out` and `server` wait and are sent again.
 * The others are final. A `redirected` request probably ran, so it is never sent again by itself.
 */
function outcome(response: Response): 'sent' | 'signed-out' | 'server' | 'redirected' | 'refused' {
    if (response.type === 'opaqueredirect' || (response.status >= 300 && response.status < 400)) {
        return 'redirected';
    }

    if (response.ok) {
        return 'sent';
    }

    if (response.status === 401 || tokenMismatch(response)) {
        return 'signed-out';
    }

    // The first attempt still runs (409), the app is too old (426), or the user is rate limited (429).
    // `flush()` gives an error response for a handler that is too slow.
    return response.type === 'error' || [409, 426, 429].includes(response.status) || response.status >= 500 ? 'server' : 'refused';
}

/** The result of a request with a final answer. */
function sentResult({ method, url }: OutgoingRequest, response: Response): OfflineResult {
    if (outcome(response) === 'redirected') {
        warnOfFailure(
            `${method} ${url} answered with a redirect, which the page can't read. Add \`lairport::idempotent\` to your \`web\` middleware, or answer with JSON.`,
        );
    }

    return { status: 'sent', response };
}

/** The answer as the outbox keeps it. A body that stalls is left out, so it can't hold up a sync. */
async function answer(response: Response): Promise<{ status: number; body: unknown }> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stalled = new Promise<string>((resolve) => (timer = setTimeout(() => resolve(''), ANSWER_LIMIT)));
    const text = await Promise.race([response.text().catch(() => ''), stalled]);
    clearTimeout(timer);

    try {
        return { status: response.status, body: JSON.parse(text) };
    } catch {
        return { status: response.status, body: text };
    }
}

/** Refuses data that holds a file or bytes, which JSON would turn into `{}` without a word. */
function refuseFiles(data: unknown, path = '', seen = new Set<object>()): void {
    if (typeof data !== 'object' || data === null || seen.has(data)) {
        return;
    }

    seen.add(data);

    if (data instanceof Blob || data instanceof FormData || data instanceof ArrayBuffer || ArrayBuffer.isView(data)) {
        throw new Error(
            path === ''
                ? "native.offline sends JSON, so it can't send a file or a `FormData`. Pass an object, and upload files with native.files.upload while the phone is online."
                : `native.offline sends JSON, so it can't send the file in \`${path}\`. Upload it with native.files.upload while the phone is online.`,
        );
    }

    // An object with its own `toJSON`, such as a date, decides itself what is sent.
    if (typeof (data as { toJSON?: unknown }).toJSON !== 'function') {
        Object.entries(data).forEach(([key, value]) => refuseFiles(value, path === '' ? key : `${path}.${key}`, seen));
    }
}

/** The IDs of the requests `send()` is sending for the first time. The outbox holds them already. */
const sending = new Set<string>();

/** The signed-in user's pending requests, oldest first, without those `send()` is sending now. */
async function waitingRequests(): Promise<OfflineRequest[]> {
    // One that finishes while the outbox is read is still in what the outbox answers.
    const before = new Set(sending);

    return (await offline.queued()).filter(({ id, status }) => status === 'pending' && !before.has(id) && !sending.has(id));
}

/**
 * Sends a request now if it can. On a phone the outbox holds it from before the first attempt until
 * the final answer, so it survives the app closing during a slow send.
 */
async function send(method: string, url: string, data?: unknown): Promise<OfflineResult> {
    refuseFiles(data);

    if (!phone()) {
        const request = { id: requestId(), method, url, data };

        return sentResult(request, await deliver(request, false, allowedFor(currentOwner())));
    }

    keepSyncing();
    await ownerKnown();
    const owner = currentOwner();
    const request = { id: ownedId(requestId(), owner), method, url, data };
    const entry = { ...request, url: absolute(url), data: data ?? null };
    let result: OfflineResult;
    sending.add(request.id);

    try {
        result = await sendHeld(request, entry, allowedFor(owner));
    } finally {
        sending.delete(request.id);
    }

    if (result.status === 'queued' && result.reason === 'waiting') {
        if (syncPaused()) {
            syncAgain = true;
        } else {
            runSync().catch(() => {});
        }
    }

    return result;
}

/** Writes `entry` to the outbox, sends it, and removes it on a final answer. */
async function sendHeld(request: OutgoingRequest, entry: OutgoingRequest, stillAllowed: () => boolean): Promise<OfflineResult> {
    const { id } = request;
    const queued = (reason: OfflineReason): OfflineResult => ({ status: 'queued', id, reason });
    let waiting = false;
    let held = false;

    try {
        waiting = (await waitingRequests()).length > 0;
        held = await orElse(callPaid('Offline support', 'plugin:offline|queue', { entry }).then(() => true), () => false);
    } catch (error) {
        warnOfFailure(error);
    }

    if (!held) {
        return sentResult(request, await deliver(request, false, stillAllowed));
    }

    if (!native.network.online()) {
        return queued('offline');
    }

    if (!stillAllowed()) {
        if (ownerOf(id) === currentOwner()) {
            return queued('waiting');
        }

        retryLater();

        return queued('signed-out');
    }

    // Requests already waiting go first, so the server sees them in order.
    if (waiting) {
        return queued('waiting');
    }

    let response: Response;

    try {
        response = await deliver(request, true, stillAllowed);
    } catch (error) {
        if (unanswered(error)) {
            retryLater();

            return queued('offline');
        }

        await offline.forget(id).catch(warnOfFailure);

        throw error;
    }

    const result = outcome(response);

    // The server has answered, so an outbox that fails now must not turn that into an error.
    if (result === 'signed-out' || result === 'server') {
        await recordAnswer(id, 'pending', response, countFailures(response)).catch(warnOfFailure);
        retryLater(response);

        // The login that runs changed the token or the session, so the user has nothing to do.
        return queued(result === 'signed-out' && syncPaused() ? 'waiting' : result);
    }

    await offline.forget(id).catch(warnOfFailure);

    return sentResult(request, response);
}

/** How often in a row the server failed a request with an error of its own, and since when. */
interface Failures {
    failures: number;
    failingSince: number;
}

/**
 * Adds the answer to the request's failures so far. A `502`, `503`, or `504` says that the server is
 * away, not that it fails this request, so like any other answer it starts the count again.
 */
function countFailures({ status, type }: Response, last?: OfflineRequest['response']): Failures | undefined {
    if (type !== 'error' && (status < 500 || AWAY.includes(status))) {
        return undefined;
    }

    return { failures: (last?.failures ?? 0) + 1, failingSince: last?.failingSince ?? Date.now() };
}

/** Whether the server failed a request so often, over at least an hour, that the others go first. */
function keepsFailing(failures: Failures | undefined): boolean {
    return failures !== undefined && failures.failures >= 8 && Date.now() - failures.failingSince >= 3_600_000;
}

/** Keeps the server's answer with a queued request. */
async function recordAnswer(id: string, status: OfflineRequest['status'], response: Response, failures?: Failures): Promise<void> {
    await callPaid('Offline support', 'plugin:offline|record', { id, status, response: { ...(await answer(response)), ...failures } });
}

/**
 * Sends the signed-in user's pending requests in order, stopping at the first that has to wait
 * longer, and while a login runs. It reads the queue again before each request, so one that was
 * forgotten meanwhile, or belongs to a user who just left, is not sent, and one that came in
 * meanwhile is. Requests that still wait are sent again later.
 */
async function flush(): Promise<SyncSummary> {
    let sent = 0;
    let failed = 0;
    let stopped: { id: string; response?: Response } | undefined;
    let waiting: OfflineRequest[];
    let blocked: OfflineRequest | null;
    clearTimeout(retryTimer);
    retryTimer = undefined;

    for (;;) {
        syncAsked = false;
        waiting = await waitingRequests();
        blocked = waiting.find(({ id }) => id === stopped?.id) ?? null;
        const [request] = waiting;

        if (blocked || syncPaused()) {
            break;
        }

        if (!request) {
            // A request that `send()` queued during the read isn't in it.
            if (syncAsked) {
                continue;
            }

            break;
        }

        const stillAllowed = allowedFor(request.owner);

        if (!stillAllowed()) {
            continue;
        }

        let response: Response;

        try {
            response = await deliver(request, true, stillAllowed);
        } catch (error) {
            if (!unanswered(error)) {
                throw error;
            }

            // Without a connection it waits as long as it takes. A handler that is always too slow
            // would run again and again, so that counts like a `500`.
            if (error instanceof TypeError || !(await serverAnswers(request.url))) {
                stopped = { id: request.id };
                continue;
            }

            response = Response.error();
        }

        const result = outcome(response);

        if (result === 'sent') {
            await offline.forget(request.id);
            retryDelay = FIRST_RETRY;
            sent++;
            continue;
        }

        const failures = countFailures(response, request.response);

        if (result === 'signed-out' || (result === 'server' && !keepsFailing(failures))) {
            await recordAnswer(request.id, 'pending', response, failures);
            stopped = { id: request.id, response };
            continue;
        }

        await recordAnswer(request.id, 'failed', response, failures);
        failed++;
    }

    const pending = waiting.length;

    if (pending === 0) {
        retryDelay = FIRST_RETRY;
    } else if (syncPaused()) {
        syncAgain = true;
    } else {
        retryLater(stopped?.response);
    }

    const summary = { sent, failed, pending, blocked };

    // A page often reloads after a sync, and a reload without a connection shows the offline page.
    if (syncReported || sent > 0 || failed > 0) {
        callEach(syncListeners, summary);
    }

    return summary;
}

export interface PhotoOptions {
    /** Which camera opens first. Defaults to `'back'`. */
    camera?: 'back' | 'front';
    /** The longest side in pixels; larger photos are scaled down and saved as JPEG. Full size by default. */
    maxSize?: number;
    /**
     * The JPEG quality from 0 to 1 when the photo is saved as a new JPEG. Defaults to `0.8` with
     * `maxSize`, and `1` without it.
     */
    quality?: number;
    /**
     * Whether the photo keeps the location the camera app wrote in it. Defaults to `false`. With
     * `maxSize`, and always on iOS, the photo has no location to keep. An app from before 0.14
     * ignores this and may leave the location in.
     */
    keepLocation?: boolean;
}

export interface VideoOptions {
    /** Which camera opens first. Defaults to `'back'`. */
    camera?: 'back' | 'front';
    /** The longest the recording may run, in seconds. */
    maxDuration?: number;
}

export interface PickOptions {
    /** What the picker shows: `'image'` (the default), `'video'`, or `'any'`. */
    type?: 'image' | 'video' | 'any';
    /** The largest number of items the user may pick. Unlimited by default. */
    limit?: number;
    /** The longest side of each photo in pixels; larger photos are scaled down and saved as JPEG. */
    maxSize?: number;
    /**
     * The JPEG quality from 0 to 1 when a photo is saved as a new JPEG. Defaults to `0.8` with
     * `maxSize`, and `1` without it.
     */
    quality?: number;
    /**
     * Whether photos keep the location they were taken at. Defaults to `false`. A photo saved as a
     * new JPEG, with `maxSize` or from HEIC, has none left to keep. Videos always keep theirs. An
     * app from before 0.14 ignores this and may leave the location in.
     */
    keepLocation?: boolean;
    /**
     * Called once, before `pick` resolves, with the photos and videos that could not be saved or
     * read, when others could. When none could, `pick` throws a `CameraError` with the code
     * `unreadable` instead.
     */
    onFailed?: (failed: FailedFile[]) => void;
}

/** A photo or video the user picked that could not be saved or read. */
export interface FailedFile {
    name: string;
    /** Why, as a sentence that names the file. */
    message: string;
}

/**
 * A photo or video on the phone, which `as: 'path'` gives in place of a `File`. Pass it whole to
 * `native.share` or `native.gallery.save`, which keep its `name`.
 */
export interface MediaFile {
    /** Where it is, to pass to `native.files.upload`. It lasts until the app next starts, and its last part isn't the `name`. */
    path: string;
    /** Its name, such as `tour.mp4`. */
    name: string;
    /** Its MIME type, such as `video/mp4`. */
    type: string;
    /** Its size in bytes. */
    size: number;
}

/** Resolves a `File`, with the photo or video in memory. This is the default. */
export interface AsFile {
    as?: 'file';
}

/** Resolves a `MediaFile`, and leaves the photo or video on the phone. Best for videos. */
export interface AsPath {
    as: 'path';
}

/**
 * Whether the user allows the camera. `prompt` means the phone asks the next time you open it.
 * Android may still ask after `denied` too, so call `requestPermissions` before you send your user
 * to Settings.
 */
export interface CameraPermissions {
    camera: 'granted' | 'denied' | 'prompt';
}

/** Why the camera or the photo library refused, as `CameraError`'s `code` says it. */
export type CameraErrorCode =
    | 'busy'
    | 'closed'
    | 'invalidOption'
    | 'noReason'
    | 'permissionDenied'
    | 'unavailable'
    | 'unreadable'
    | 'unsupported';

/**
 * The camera, the picker, or the photo library refused. `code` says why: `permissionDenied` when
 * the user doesn't allow it, `noReason` when lairport.toml gives no reason for it under
 * [permissions], `busy` while the camera, the picker, or another plugin's screen is already open,
 * `closed` when the app's screen closed behind it, `invalidOption` for an option out of range,
 * `unavailable` when the phone has no camera or can't open it, `unreadable` for a photo or video
 * that can't be read, and `unsupported` when `save` gets a file that is neither.
 */
export class CameraError extends NativeError {
    declare readonly code: CameraErrorCode;

    constructor(message: string, code: CameraErrorCode, cause?: unknown) {
        super(message, code, 'camera', cause);
        this.name = 'CameraError';
    }
}

/** Calls the camera plugin on a phone, turning its refusals into a `CameraError`. */
async function callCamera<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await callPhone<T>(command, args);
    } catch (error) {
        if (error instanceof NativeError && !unreachable(error) && pluginCode(error.cause)) {
            throw new CameraError(error.message, error.code as CameraErrorCode, error.cause);
        }

        throw error;
    }
}

/** A photo or video the plugin saved for the page, which may read or keep it once. */
interface SavedMedia {
    id: string;
    name: string;
    type: string;
}

/** A photo or video the plugin could not save, which it lists only for a page that sends `failures`. */
interface FailedMedia {
    name: string;
    error: string;
}

/**
 * Runs a camera plugin command, resolving each file it saved. Outside the phone app, opens the
 * browser's file chooser instead, with the camera when `capture` is set.
 */
async function media(
    command: string,
    { as, onFailed, ...options }: { as?: 'file' | 'path' } & Pick<PickOptions, 'onFailed'>,
    browser: { accept: string; capture?: string; multiple?: boolean; limit?: number },
): Promise<(File | MediaFile)[]> {
    for (const [name, value] of Object.entries(options)) {
        if (['maxSize', 'limit', 'maxDuration'].includes(name) && value !== undefined && !((value as number) >= 1)) {
            throw new CameraError(`The ${name} option must be at least 1, but it was ${value}.`, 'invalidOption');
        }
    }

    if (as === 'path') {
        needsPaths();
    }

    if (!phone()) {
        const files = await chooseFiles(browser.accept, browser.capture, browser.multiple ?? false);

        return browser.limit ? files.slice(0, browser.limit) : files;
    }

    const list = (await callCamera<(SavedMedia | FailedMedia)[]>(command, { options: { ...options, failures: true } })) ?? [];
    const failed = list.filter((item) => 'error' in item).map(({ name, error }) => ({ name, message: error }));
    const files = await savedMedia(
        list.filter((item) => 'id' in item),
        as,
        failed,
    );

    if (failed.length > 0) {
        onFailed?.(failed);
    }

    return files;
}

/**
 * Throws where nothing can give the path of a photo or video. An app from before 0.14 finds out
 * only after the user has recorded a video, which would then be lost.
 */
function needsPaths(): void {
    if (!phone()) {
        throw new UnsupportedError("`as: 'path'` needs the app on a phone. Leave `as` out to get a `File` here.", 'camera', 'camera');
    }

    if (!appDetails()?.lairport) {
        throw new UnsupportedError(
            "This app is too old for `as: 'path'`. Leave `as` out to get a `File`, or run `lairport upgrade`, and release a new build.",
            'camera',
            'camera',
        );
    }
}

/**
 * The files the plugin saved, as `File`s, or by their paths. Adds those that can't be read to
 * `failed`, and throws only when none can.
 */
async function savedMedia(saved: SavedMedia[], as?: 'file' | 'path', failed: FailedFile[] = []): Promise<(File | MediaFile)[]> {
    const files: (File | MediaFile)[] = [];
    const errors: unknown[] = [];

    // One at a time, so memory holds a second copy of one file only.
    for (const { id, name, type } of saved) {
        try {
            if (as === 'path') {
                files.push((await callCamera<MediaFile>('plugin:camera|keep', { id }))!);
            } else {
                // An ArrayBuffer, or a list of numbers where the WebView can't send raw bytes.
                const bytes = await callCamera<ArrayBuffer | number[]>('plugin:camera|read', { id });

                files.push(new File([new Uint8Array(bytes ?? [])], name, { type }));
            }
        } catch (error) {
            const reason = error instanceof Error ? error.message : String(error);

            errors.push(error);
            failed.push({ name, message: `"${name}" could not be opened. ${reason}` });
        }
    }

    if (errors.length > 0 && files.length === 0) {
        throw errors[0];
    }

    return files;
}

/** Opens the browser's file chooser, resolving the chosen files, or none when the user cancels. */
function chooseFiles(accept: string, capture: string | undefined, multiple: boolean): Promise<File[]> {
    if (typeof document === 'undefined') {
        return Promise.resolve([]);
    }

    return new Promise((resolve) => {
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = accept;
        input.multiple = multiple;
        input.hidden = true;

        if (capture) {
            input.setAttribute('capture', capture);
        }

        // Some mobile browsers only report the choice for an input that is on the page.
        const chosen = (files: File[]) => {
            input.remove();
            resolve(files);
        };
        input.addEventListener('change', () => chosen(Array.from(input.files ?? [])));
        input.addEventListener('cancel', () => chosen([]));
        document.body.append(input);
        input.click();
    });
}

/** The `capture` attribute that opens the camera the page asked for. */
function facing(options: { camera?: 'back' | 'front' }): string {
    return options.camera === 'front' ? 'user' : 'environment';
}

/** Opens the camera to take a photo. */
function takePhoto(options?: PhotoOptions & AsFile): Promise<File | null>;
/** Opens the camera to take a photo, resolving its path on the phone. Throws an `UnsupportedError` in a browser and the desktop app. */
function takePhoto(options: PhotoOptions & AsPath): Promise<MediaFile | null>;
async function takePhoto(options: PhotoOptions & { as?: 'file' | 'path' } = {}): Promise<File | MediaFile | null> {
    const [photo] = await media('plugin:camera|take_photo', options, { accept: 'image/*', capture: facing(options) });

    return photo ?? null;
}

/**
 * Opens the camera to record a video. On iOS, also needs `[permissions] microphone`. Pass
 * `as: 'path'` for a long one, as a `File` holds the whole video in memory.
 */
function recordVideo(options?: VideoOptions & AsFile): Promise<File | null>;
/**
 * Opens the camera to record a video, resolving its path on the phone. On iOS, also needs
 * `[permissions] microphone`. Throws an `UnsupportedError` in a browser and the desktop app.
 *
 * ```ts
 * const video = await native.camera.recordVideo({ as: 'path' });
 *
 * if (video) {
 *     await native.files.upload(url, video.path);
 * }
 * ```
 */
function recordVideo(options: VideoOptions & AsPath): Promise<MediaFile | null>;
async function recordVideo(options: VideoOptions & { as?: 'file' | 'path' } = {}): Promise<File | MediaFile | null> {
    const [video] = await media('plugin:camera|record_video', options, { accept: 'video/*', capture: facing(options) });

    return video ?? null;
}

/**
 * The photo or video the camera took while the app was closed, or `null` when there is none.
 * Android can end your app while the camera is open, so call this when your page loads. It gives
 * each one once, with the options you opened the camera with, except `as`: pass `as: 'path'` here
 * too, as a `File` holds a whole video in memory. Always `null` on iOS, in a browser, in the
 * desktop app, and in an app from before 0.14.
 */
function restored(options?: AsFile): Promise<File | null>;
/** The path of the photo or video the camera took while the app was closed, or `null` when there is none. */
function restored(options: AsPath): Promise<MediaFile | null>;
async function restored({ as }: { as?: 'file' | 'path' } = {}): Promise<File | MediaFile | null> {
    const saved = await orElse(callCamera<SavedMedia[]>('plugin:camera|restored'), () => []);
    const [file] = await savedMedia(saved ?? [], as);

    return file ?? null;
}

/**
 * The phone's camera. Each method resolves a `File` you may upload with an Inertia form, or a
 * `MediaFile` with `as: 'path'`, and `null` when the user cancels. A refusal throws a
 * `CameraError`, with the code `permissionDenied` when your user doesn't allow the camera. An app
 * from before 0.14 gives `null` then too. In a browser and the desktop app, it opens the file
 * chooser instead, which on a phone's browser offers the camera. Call it from a tap, as browsers
 * only open the chooser for one.
 *
 * Enable it with `camera = true` under [plugins], and say why in `[permissions] camera`.
 */
const camera = {
    takePhoto,
    recordVideo,
    restored,

    /**
     * Whether the user allows the camera, without asking them. Always `prompt` in a browser and
     * the desktop app. An app from before 0.14 throws an `UnsupportedError`.
     */
    async checkPermissions(): Promise<CameraPermissions> {
        return (await callCamera<CameraPermissions>('plugin:camera|check_permissions')) ?? { camera: 'prompt' };
    },

    /**
     * Asks for the camera without opening it. `takePhoto` and `recordVideo` ask by themselves.
     * Always `prompt` in a browser and the desktop app, which ask nothing here. An app from before
     * 0.14 throws an `UnsupportedError`.
     */
    async requestPermissions(): Promise<CameraPermissions> {
        return (await callCamera<CameraPermissions>('plugin:camera|request_permissions')) ?? { camera: 'prompt' };
    },
};

/** A photo or video `native.gallery.save` put in the photo library. */
export interface SavedToGallery {
    /** Where it went: a `content://` URI on Android and the asset's identifier on iOS. `null` in a browser and the desktop app. */
    id: string | null;
    /** Its name, such as `receipt.jpg`. */
    name: string;
}

/** The last part of a path, such as `tour.mp4`. */
function baseName(path: string): string {
    return path.split(/[/\\]/).pop() ?? path;
}

/** Hands a file to the browser's own downloads. */
function downloadFile(file: Blob, name: string): void {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(file);
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

/** The `accept` attribute for a picker type. */
const ACCEPT = { image: 'image/*', video: 'video/*', any: 'image/*,video/*' } as const;

/** Lets the user pick one photo or video. Resolves `null` when they cancel. */
function pickOneMedia(options?: Omit<PickOptions, 'limit' | 'onFailed'> & AsFile): Promise<File | null>;
/** Lets the user pick one photo or video, resolving its path on the phone. Throws an `UnsupportedError` in a browser and the desktop app. */
function pickOneMedia(options: Omit<PickOptions, 'limit' | 'onFailed'> & AsPath): Promise<MediaFile | null>;
async function pickOneMedia(
    options: Omit<PickOptions, 'limit' | 'onFailed'> & { as?: 'file' | 'path' } = {},
): Promise<File | MediaFile | null> {
    const sent = { ...options, multiple: false };
    const [file] = await media('plugin:camera|pick', sent, { accept: ACCEPT[options.type ?? 'image'] });

    return file ?? null;
}

/** Lets the user pick several photos or videos, in the order they picked them. Resolves `[]` when they cancel. */
function pickMedia(options?: PickOptions & AsFile): Promise<File[]>;
/** Lets the user pick several photos or videos, resolving their paths on the phone. Throws an `UnsupportedError` in a browser and the desktop app. */
function pickMedia(options: PickOptions & AsPath): Promise<MediaFile[]>;
async function pickMedia(options: PickOptions & { as?: 'file' | 'path' } = {}): Promise<(File | MediaFile)[]> {
    const sent = { ...options, multiple: true };

    return media('plugin:camera|pick', sent, { accept: ACCEPT[options.type ?? 'image'], multiple: true, limit: options.limit });
}

/**
 * The phone's photo library. Picking goes through the system picker, which needs no permission
 * because the app only sees what the user picks. In a browser and the desktop app, it opens the
 * file chooser, and `save` downloads the file instead. A refusal throws a `CameraError`.
 *
 * Enable it with `camera = true` under [plugins]. Saving also needs `[permissions] save_photos`.
 */
const gallery = {
    pickOne: pickOneMedia,
    pick: pickMedia,

    /**
     * Saves a photo or video to the photo library, in an album named after the app on Android.
     * Takes a `File` or `Blob`, such as one from `native.camera` or a canvas, the `MediaFile` that
     * `as: 'path'` gave, which keeps its `name`, or the path of a file in the app's own folders,
     * such as one from `native.files.download`.
     * Resolves where it went. When your user doesn't allow the photo library, it throws a
     * `CameraError` with the code `permissionDenied`, and an app from before 0.14 gives `null`.
     * Anything but a photo or video is refused.
     */
    async save(file: Blob | MediaFile | string): Promise<SavedToGallery | null> {
        const name = typeof file === 'string' ? baseName(file) : 'name' in file ? file.name : '';

        if (!phone()) {
            // Only a Blob has bytes to download. A path is a file the desktop app already saved to Downloads.
            if (!(file instanceof Blob) || typeof document === 'undefined') {
                return { id: null, name };
            }

            const [kind, format = 'jpeg'] = file.type.split('/');
            const named = name || `${kind === 'video' ? 'video' : 'photo'}.${format.replace('quicktime', 'mov').replace('jpeg', 'jpg')}`;
            downloadFile(file, named);

            return { id: null, name: named };
        }

        let sent: Record<string, string>;

        if (typeof file === 'string') {
            sent = { path: file };
        } else if (file instanceof Blob) {
            sent = { name, type: file.type, data: await base64(file) };
        } else {
            sent = { path: file.path, name };
        }

        return (await callCamera<SavedToGallery | null>('plugin:camera|save', { file: sent })) ?? null;
    },
};

/** How far an upload, download, or update has got, as `onProgress` hears it. */
export interface TransferProgress {
    /** The bytes sent or received so far. */
    loaded: number;
    /** The whole size in bytes, or `null` when the server doesn't say. */
    total: number | null;
}

export interface DownloadOptions {
    /**
     * The file's name on the device. Defaults to the last part of the URL, such as `report.pdf`.
     * When the user's Downloads has a file of that name, the desktop app saves `report (1).pdf`.
     */
    name?: string;
    /** Headers to send, such as an `Authorization` token. */
    headers?: Record<string, string>;
    /** Called as the file arrives, at most every 100 ms, and with the whole size before the promise resolves. */
    onProgress?: (progress: TransferProgress) => void;
    /**
     * Cancels the download, which rejects with an `AbortError` and leaves no file. Once the app has
     * the whole file it is too late to cancel, and the download resolves. In an app from before
     * 0.14 it rejects at once, but the app goes on with the download.
     */
    signal?: AbortSignal;
    /**
     * Replaces a file of the same name. Defaults to `true` on phones and `false` on the desktop,
     * where `true` is refused when the user's Downloads has a file of that name that this app
     * didn't save. An app from before 0.14 and a browser ignore it.
     */
    overwrite?: boolean;
    /**
     * Keeps what arrived when the connection is lost, so the next download of the same `url` and
     * name fetches only the rest. The server must send an `ETag` and accept `Range` requests, or
     * the download starts again. Defaults to `false`. An app from before 0.14 and a browser ignore it.
     */
    resume?: boolean;
}

/** A file `native.files.download` saved. */
export interface DownloadedFile {
    /**
     * Where the app saved it, to pass to `native.files.upload`. It is good for this launch only, as
     * iOS can move the app's folder in an update, so store the `name`. `null` in a browser, which
     * saves it to its own downloads.
     */
    path: string | null;
    /** The name the app saved it under, which can be `report (1).pdf`. */
    name: string;
    /** Its size in bytes. */
    size: number;
}

/** A file or folder `native.files.list` found. */
export interface ListedFile {
    name: string;
    /** Its full path, to pass to `native.files.move`, `.copy`, `.upload`, or `.delete`. */
    path: string;
    /** Its size in bytes. */
    size: number;
    /** Whether it's a folder. */
    folder: boolean;
    /** When it last changed, in milliseconds since 1970, as `Date.now()` counts. */
    modified: number;
}

export interface MoveOptions {
    /** Replaces a file already at the destination. Defaults to `false`, which refuses. */
    overwrite?: boolean;
}

/** Calls the app's own files plugin, which only the phone and desktop apps have. */
async function callFiles<T>(command: string, args: Record<string, unknown>): Promise<T> {
    if (!internals()) {
        throw new Error('Only the app has files of its own. In a browser, native.files.download saves to the downloads instead.');
    }

    return (await call<T>(`plugin:lairport-files|${command}`, args)) as T;
}

/** Tauri's number for the app's data folder. */
const APP_DATA_DIRECTORY = 14;

function isFullPath(path: string): boolean {
    return /^([a-z]:)?[/\\]/i.test(path);
}

/** `path` as the fs plugin takes it: a full path as it is, and any other in the app's own `lairport-files` folder. */
function appFile(method: string, path: string): { path: string; options: { baseDir?: number } } {
    if (!internals()) {
        throw needsApp(method, 'fs');
    }

    // Without this, null would be a file named `null`.
    if (!path) {
        throw new Error(`\`native.${method}\` needs a path. The file pickers resolve null when your user cancels.`);
    }

    // One letter before the colon is a Windows drive.
    if (/^([a-z][a-z\d+.-]+:\/|(blob|data|file):)/i.test(path)) {
        throw new Error(
            `\`native.${method}\` takes a path, not a URL. Save a file from the web with \`native.files.download\` first, and on a phone let the user pick one with a file input.`,
        );
    }

    return isFullPath(path)
        ? { path, options: {} }
        : { path: `lairport-files/${path}`, options: { baseDir: APP_DATA_DIRECTORY } };
}

/** Calls an fs command for `native.<method>`. */
async function callFs<T>(method: string, command: string, path: string, extra: Record<string, unknown> = {}): Promise<T> {
    const file = appFile(method, path);

    return (await call<T>(command, { path: file.path, options: { ...file.options, ...extra } })) as T;
}

/**
 * Sends `bytes` to an fs command as they are, with the path and options in headers, which hold only
 * ASCII. Resolves the file's full path, as the app's other plugins look for a bare name elsewhere.
 */
async function writeFs(method: string, command: string, path: string, bytes: Uint8Array): Promise<string> {
    const file = appFile(method, path);

    await call(command, bytes, { path: encodeURIComponent(file.path), options: JSON.stringify(file.options) });

    return file.options.baseDir === undefined ? path : resolvePath(file.options.baseDir, file.path);
}

/** The full path of `path` in one of Tauri's folders. */
async function resolvePath(directory: number, path: string): Promise<string> {
    return (await call<string>('plugin:path|resolve_directory', { directory, path })) as string;
}

export interface UploadOptions {
    /** `'POST'` (the default), `'PUT'`, or `'PATCH'`. A `File` is always posted, with `_method` set for the others, as Inertia does. */
    method?: 'POST' | 'PUT' | 'PATCH';
    /** The form field a `File` is sent in. Defaults to `'file'`. */
    field?: string;
    /** Other form fields sent with a `File`, such as `{ album: '4' }`. */
    data?: Record<string, string | Blob>;
    /** Headers to send. */
    headers?: Record<string, string>;
    /** Called as the file goes, at most every 100 ms, and with the whole size before the promise resolves. */
    onProgress?: (progress: TransferProgress) => void;
    /**
     * Cancels the upload, which rejects with an `AbortError`. Once the server has answered it is too
     * late to cancel, and an upload by path resolves. In an app from before 0.14, an upload by path
     * rejects at once, but the app goes on with it.
     */
    signal?: AbortSignal;
}

/** A transfer the server refused. `status` and `body` are its answer, such as `422` and the validation errors, and `code` is `refused`. */
export class TransferError extends NativeError {
    constructor(
        message: string,
        public readonly status: number,
        public readonly body: string,
        cause?: unknown,
    ) {
        super(message, 'refused', 'transfer', cause);
        this.name = 'TransferError';
    }
}

/** The name a download is saved under, which can't leave the folder. */
function downloadName(url: string, name?: string): string {
    const last = name ?? decodeURIComponent(new URL(url, 'http://localhost').pathname.split('/').pop() ?? '');
    const safe = last.replace(/[/\\]/g, '-').trim();

    return safe === '' || safe === '.' || safe === '..' ? 'download' : safe;
}

/** A channel on which a plugin sends the page messages, to pass as an argument. */
function channel(hear: (message: unknown) => void): string {
    const tauri = internals() as TauriInternals & { transformCallback(callback: (raw: unknown) => void): number };
    const id = tauri.transformCallback((raw) => hear(raw && typeof raw === 'object' && 'index' in raw ? (raw as ChannelMessage).message : raw));

    return `__CHANNEL__:${id}`;
}

/** Tells the page how far a transfer is, until it is aborted. */
function progressReport({ onProgress, signal }: DownloadOptions | UploadOptions) {
    let latest: TransferProgress | undefined;
    let told: TransferProgress | undefined;
    let toldAt = -Infinity;
    let ended = false;

    const tell = () => {
        if (latest && latest !== told && !signal?.aborted) {
            told = latest;
            toldAt = performance.now();

            // A page that throws, such as after it closed, must not fail a transfer that worked.
            try {
                onProgress?.(latest);
            } catch (error) {
                console.error(error);
            }
        }
    };

    return {
        /** Passes `progress` on, unless the last was less than `interval` milliseconds ago. */
        hear(progress: TransferProgress, interval = 100): void {
            // Messages may arrive out of order, or after the answer; progress only moves forward.
            if (ended || (latest && progress.loaded <= latest.loaded)) {
                return;
            }

            latest = progress;

            if (progress.loaded === progress.total || performance.now() - toldAt >= interval) {
                tell();
            }
        },

        /** Reports the end of a transfer of `size` bytes, or of all that was announced, and returns its size. */
        finish(size = Math.max(latest?.total ?? 0, latest?.loaded ?? 0)): number {
            if (latest ? latest.loaded !== size : size > 0) {
                latest = { loaded: size, total: latest ? latest.total : size };
            }

            tell();
            ended = true;

            return size;
        },
    };
}

type ProgressReport = ReturnType<typeof progressReport>;

/** A channel for the progress of the upload plugin, which sends a message for each chunk. */
function chunkChannel(report: ProgressReport): string {
    return channel((raw) => {
        const message = raw as { progressTotal?: number; total?: number } | undefined;

        if (typeof message?.progressTotal === 'number') {
            report.hear({ loaded: message.progressTotal, total: message.total || null });
        }
    });
}

/**
 * Runs a command of `lairport-transfer`, which `options.signal` cancels. An app from before 0.14
 * doesn't have that plugin, and gets `older` instead.
 */
async function transfer<T>(
    command: string,
    url: string,
    args: Record<string, unknown>,
    options: DownloadOptions | UploadOptions,
    report: ProgressReport,
    older: () => Promise<T>,
): Promise<T> {
    const { headers = {}, signal } = options;
    const id = requestId();
    const cancel = () => void call('plugin:lairport-transfer|cancel', { id }).catch(() => {});
    // A cancel that came before the transfer had its id did nothing, so progress asks again. The
    // plugin already waits 100 ms between two messages.
    const onProgress = channel((message) => {
        const progress = message as TransferProgress | undefined;

        // The channel's last message, which says that it closed, has none.
        if (typeof progress?.loaded !== 'number') {
            return;
        }

        if (signal?.aborted) {
            cancel();
        } else {
            report.hear(progress, 0);
        }
    });
    signal?.addEventListener('abort', cancel, { once: true });

    try {
        // An answer after an abort means that the cancel came too late. The page gets it, as the file
        // is already on the device or the server.
        return (await call<T>(command, { id, url: absolute(url), headers, ...args, onProgress })) as T;
    } catch (error) {
        throwIfAborted(signal);

        if (!(error instanceof UnsupportedError)) {
            throw transferError(error, url);
        }
    } finally {
        signal?.removeEventListener('abort', cancel);
    }

    return older();
}

/** Waits for a transfer of the upload plugin, which can't be cancelled, so an abort only stops the waiting. */
function untilAborted<T>(work: Promise<T>, signal?: AbortSignal): Promise<T> {
    return new Promise((resolve, reject) => {
        const abort = () => reject(abortReason(signal as AbortSignal));
        signal?.addEventListener('abort', abort, { once: true });
        work.then(resolve, reject).finally(() => signal?.removeEventListener('abort', abort));
    });
}

/** What a transfer plugin refused with, as a `TransferError` when it was the server that refused. */
function transferError(error: unknown, url: string): unknown {
    if (!(error instanceof NativeError)) {
        return error;
    }

    if (error.code === 'http') {
        const { status, body } = error.cause as { status: number; body: string };

        return new TransferError(`The server answered ${url} with ${status}.`, status, body, error.cause);
    }

    // The upload plugin says only "request failed with status code 422: {...}".
    const match = error.message.match(/status code (\d+): ([\s\S]*)$/);

    return match ? new TransferError(`The server answered ${url} with ${match[1]}.`, Number(match[1]), match[2], error.cause) : error;
}

/** Posts `file` as a Laravel form would, with the session cookie and CSRF token, reporting progress. */
function postForm(url: string, file: File, options: UploadOptions): Promise<string> {
    return new Promise((resolve, reject) => {
        const form = new FormData();
        const method = options.method ?? 'POST';

        for (const [name, value] of Object.entries(options.data ?? {})) {
            form.append(name, value);
        }

        if (method !== 'POST') {
            form.append('_method', method);
        }

        form.append(options.field ?? 'file', file, file.name);

        const request = new XMLHttpRequest();
        const report = progressReport(options);
        const { signal } = options;
        const abort = () => {
            request.abort();
            reject(abortReason(signal as AbortSignal));
        };
        const token = sameOrigin(url) ? xsrfToken() : undefined;
        request.open('POST', url);
        request.setRequestHeader('Accept', 'application/json');
        request.setRequestHeader('X-Requested-With', 'XMLHttpRequest');

        if (token) {
            request.setRequestHeader('X-XSRF-TOKEN', token);
        }

        for (const [name, value] of Object.entries(options.headers ?? {})) {
            request.setRequestHeader(name, value);
        }

        request.upload.onprogress = (event) => report.hear({ loaded: event.loaded, total: event.lengthComputable ? event.total : null });
        request.onloadend = () => signal?.removeEventListener('abort', abort);
        request.onload = () => {
            if (request.status >= 200 && request.status < 300) {
                report.finish();
                resolve(request.responseText);
            } else {
                reject(new TransferError(`The server answered ${url} with ${request.status}.`, request.status, request.responseText));
            }
        };
        request.onerror = () => reject(new Error(`The upload to ${url} failed, as the server couldn't be reached.`));
        signal?.addEventListener('abort', abort, { once: true });
        request.send(form);
    });
}

/** Downloads in a browser, then hands the file to the browser's own downloads. */
async function downloadInBrowser(url: string, name: string, options: DownloadOptions): Promise<DownloadedFile> {
    const response = await fetch(url, { headers: options.headers, credentials: 'same-origin', signal: options.signal });

    if (!response.ok) {
        throw new TransferError(`The server answered ${url} with ${response.status}.`, response.status, await response.text());
    }

    const total = Number(response.headers.get('Content-Length')) || null;
    const report = progressReport(options);
    const chunks: BlobPart[] = [];
    const reader = response.body?.getReader();
    let loaded = 0;

    while (reader) {
        const { done, value } = await reader.read();

        if (done) {
            break;
        }

        chunks.push(value);
        loaded += value.length;
        report.hear({ loaded, total });
    }

    const blob = reader ? new Blob(chunks, { type: response.headers.get('Content-Type') ?? '' }) : await response.blob();
    downloadFile(blob, name);
    report.finish(blob.size);

    return { path: null, name, size: blob.size };
}

/** Downloads with the upload plugin of an app from before 0.14, which reports no size of its own. */
async function downloadInOlderApp(url: string, name: string, options: DownloadOptions, report: ProgressReport): Promise<DownloadedFile> {
    const path = await resolvePath(native.isDesktop() ? DOWNLOAD_DIRECTORY : DOCUMENT_DIRECTORY, name);
    throwIfAborted(options.signal);

    try {
        await call('plugin:upload|download', {
            url: absolute(url),
            filePath: path,
            headers: options.headers ?? {},
            onProgress: chunkChannel(report),
        });
    } catch (error) {
        throw transferError(error, url);
    }

    return { path, name: baseName(path), size: report.finish() };
}

/** Uploads with the upload plugin of an app from before 0.14, which takes only full paths. */
async function uploadInOlderApp(url: string, file: string, options: UploadOptions, report: ProgressReport): Promise<string> {
    const inFolder = () =>
        native.isDesktop() ? resolvePath(APP_DATA_DIRECTORY, `lairport-files/${file}`) : resolvePath(DOCUMENT_DIRECTORY, file);
    const filePath = isFullPath(file) ? file : await inFolder();
    throwIfAborted(options.signal);

    try {
        return (await call<string>('plugin:upload|upload', {
            url: absolute(url),
            filePath,
            headers: options.headers ?? {},
            method: options.method ?? 'POST',
            onProgress: chunkChannel(report),
        })) as string;
    } catch (error) {
        throw transferError(error, url);
    }
}

/**
 * The app's own files. Downloads and uploads show progress, for files too big to wait on without a
 * progress bar, and need `transfer = true` under [plugins]. Moving, copying, listing, and deleting
 * work in every app. Alpha.
 *
 * The app reaches only files of its own, and refuses every other path. On a phone they are in its
 * documents folder and in the microphone's recordings. On the desktop they are the files this app
 * saved in the user's Downloads. Everywhere, they are also in a `lairport-files` folder in the
 * app's data and one in its cache, but the rest of its data and cache is out of reach.
 *
 * Reading and writing need `fs = true` under [plugins], and throw an `UnsupportedError` in a
 * browser. They take a bare name, such as `notes.txt`, for a file in the app's own
 * `lairport-files` folder, or a full path, such as one from `list`, from `download` on a phone,
 * or from `native.dialog.pickFile` on the desktop. Every script on your pages can read these files.
 *
 * On a phone, a bare name in `upload`, `move`, `copy`, and `delete` is in the documents folder
 * instead. To pass them a file that `write` or `writeText` saved, use the path it resolves:
 *
 * ```ts
 * const path = await native.files.writeText('notes.txt', notes);
 * await native.files.upload(url, path, { method: 'PUT' });
 * ```
 *
 * To show how far a download is:
 *
 * ```ts
 * const report = await native.files.download(signedUrl, {
 *     onProgress: ({ loaded, total }) => setProgress(total ? loaded / total : null),
 * });
 * ```
 */
const files = {
    /**
     * Downloads `url` into the app's own documents folder (Downloads on the desktop), resolving
     * where it saved the file. On a phone it replaces a file of the same name, and on the desktop
     * it takes a free name, such as `report (1).pdf`, unless you pass `overwrite`. The app sends no
     * session cookie, so download your own routes through a signed URL, as you would link from an
     * email. In a browser, the file goes to the browser's downloads.
     *
     * A refusal by the server throws a `TransferError` with its status and answer. Any other failure
     * throws a `NativeError`, whose `code` is `network` or `timeout` when the connection was lost,
     * `incomplete` when only part of the file came, and `notAllowed` when the app refused, or could
     * not create the file or its folder. A name can be up to 240 bytes long. To let your user
     * cancel, pass a `signal`:
     *
     * ```ts
     * const cancel = new AbortController();
     * const report = await native.files.download(signedUrl, { signal: cancel.signal });
     * ```
     *
     * `read` and `write` don't reach Downloads. To read a download on the desktop, move it into
     * the app's own folder first:
     *
     * ```ts
     * const { path, name } = await native.files.download(signedUrl);
     *
     * // `path` is null in a browser.
     * if (path) {
     *     const report = native.isDesktop() ? await native.files.move(path, name, { overwrite: true }) : path;
     *     const text = await native.files.readText(report);
     * }
     * ```
     */
    async download(url: string, options: DownloadOptions = {}): Promise<DownloadedFile> {
        throwIfAborted(options.signal);
        const name = downloadName(url, options.name);

        if (!internals()) {
            return downloadInBrowser(url, name, options);
        }

        const { overwrite, resume, signal } = options;
        const report = progressReport(options);
        const saved = await transfer<DownloadedFile>(
            'plugin:lairport-transfer|download',
            url,
            { name, overwrite, resume },
            options,
            report,
            () => untilAborted(downloadInOlderApp(url, name, options, report), signal),
        );
        report.finish(saved.size);

        return saved;
    },

    /**
     * Uploads a file, resolving the server's answer as text. A `File`, such as a photo from
     * `native.camera`, is posted as a form with your session, as an Inertia form is, so a
     * handler takes it as an `UploadedFile`. A `path` from `native.files.download`, or from the
     * camera with `as: 'path'`, is sent by the app itself as the request's body, which suits
     * `storage::temporary_upload_url`. So is a bare name, such as `report.pdf`, in the documents
     * folder on a phone and in the app's own `lairport-files` folder on the desktop. It fails as
     * `download` does, and takes a `signal` too.
     */
    async upload(url: string, file: File | string, options: UploadOptions = {}): Promise<string> {
        if (!file) {
            throw new Error('There is no file to upload. The camera and the photo library resolve null when your user cancels.');
        }

        throwIfAborted(options.signal);

        if (typeof file !== 'string') {
            return postForm(url, file, options);
        }

        if (!internals()) {
            throw new Error('Only the app can upload a file by its path. In a browser, pass a File instead.');
        }

        const { method = 'POST', signal } = options;
        const report = progressReport(options);
        const answer = await transfer<string>(
            'plugin:lairport-transfer|upload',
            url,
            { path: file, method },
            options,
            report,
            () => untilAborted(uploadInOlderApp(url, file, options, report), signal),
        );
        report.finish();

        return answer;
    },

    /**
     * Moves a file, resolving its new path. `from` and `to` are paths from `native.files`, or
     * bare names such as `report.pdf`, in the documents folder on a phone and in the app's own
     * `lairport-files` folder on the desktop. A file already at `to` is kept unless you pass
     * `{ overwrite: true }`, and one in Downloads that this app didn't save is always kept.
     */
    async move(from: string, to: string, options: MoveOptions = {}): Promise<string> {
        return callFiles<string>('move_file', { from, to, overwrite: options.overwrite ?? false });
    },

    /** Copies a file, resolving the copy's path. Takes the same paths and options as `move`. */
    async copy(from: string, to: string, options: MoveOptions = {}): Promise<string> {
        return callFiles<string>('copy_file', { from, to, overwrite: options.overwrite ?? false });
    },

    /**
     * Lists a folder's files and folders by name. Without a `folder`, that is the documents folder
     * on a phone, and on the desktop the app's own `lairport-files` folder with the files this app
     * saved in Downloads. `folder` can be another of the app's folders, but not Downloads.
     * Resolves `[]` in a browser, which has none.
     */
    async list(folder?: string): Promise<ListedFile[]> {
        if (!internals()) {
            return [];
        }

        return callFiles<ListedFile[]>('list', folder === undefined ? {} : { folder });
    },

    /**
     * Deletes a file, by a path from `native.files` or a bare name, as `move` takes it. Rejects when
     * there is no such file, and for a folder.
     */
    async delete(path: string): Promise<void> {
        await callFiles<void>('delete_file', { path });
    },

    /** Reads a file's bytes. Rejects when there is no such file. */
    async read(path: string): Promise<Uint8Array> {
        // Android answers with a list of numbers, and the others with an `ArrayBuffer`.
        return new Uint8Array(await callFs<ArrayBuffer | number[]>('files.read', 'plugin:fs|read_file', path));
    },

    /** Reads a file as UTF-8 text. Rejects when there is no such file. */
    async readText(path: string): Promise<string> {
        const bytes = await callFs<ArrayBuffer | number[]>('files.readText', 'plugin:fs|read_text_file', path);

        return new TextDecoder().decode(new Uint8Array(bytes));
    },

    /** Writes `bytes` to a file, replacing what it had, and resolves its full path. Its folder must exist. */
    async write(path: string, bytes: Uint8Array): Promise<string> {
        return writeFs('files.write', 'plugin:fs|write_file', path, bytes);
    },

    /**
     * Writes `text` to a file as UTF-8, replacing what it had, and resolves its full path. Its
     * folder must exist.
     *
     * ```ts
     * await native.files.makeFolder('drafts');
     * await native.files.writeText('drafts/42.txt', draft);
     * ```
     */
    async writeText(path: string, text: string): Promise<string> {
        return writeFs('files.writeText', 'plugin:fs|write_text_file', path, new TextEncoder().encode(text));
    },

    /** Whether there is a file or folder at `path`. */
    async exists(path: string): Promise<boolean> {
        return callFs('files.exists', 'plugin:fs|exists', path);
    },

    /** Makes a folder, and the folders it is in. Does nothing when it exists. */
    async makeFolder(path: string): Promise<void> {
        await callFs('files.makeFolder', 'plugin:fs|mkdir', path, { recursive: true });
    },
};

/** A recording from `native.microphone.stop()` or `native.microphone.recordings()`. */
export interface Recording {
    /**
     * Where the app keeps it, to pass to `native.files.upload`, until you `delete` it. Ask for
     * `recordings()` again at each start rather than store it, as iOS may move the app's files in an
     * update. `null` in a browser, which keeps the recording in memory.
     */
    path: string | null;
    /** Its name, such as `recording-20261216-142501.m4a`. */
    name: string;
    /** Its MIME type: `audio/mp4` in the app, and what the browser records in a browser, such as `audio/webm`. */
    type: string;
    /** Seconds of sound, leaving out the time it was paused. */
    duration: number;
    /** Its size in bytes. */
    size: number;
    /** The recording as a `File`, to post with an Inertia form. */
    file(): Promise<File>;
}

/** Why the microphone refused, as `MicrophoneError`'s `code` says it. */
export type MicrophoneErrorCode =
    | 'permissionDenied'
    | 'noReason'
    | 'busy'
    | 'notRecording'
    | 'unavailable'
    | 'tooShort'
    | 'notSaved'
    | 'notFound'
    | 'unsupported';

/**
 * The microphone refused. `code` says why: `permissionDenied` when the user doesn't allow it,
 * `unavailable` while a phone call or another app has it, `busy` when a recording is already
 * running, `notRecording` when there is none, `tooShort` when it stopped before any sound,
 * `notSaved` when the recording could not be written, such as on a full phone, and the next
 * `recordings()` tries again, `notFound` when no recording has the path, `noReason` when
 * `[permissions] microphone` is missing, and `unsupported` in a browser that can't record.
 */
export class MicrophoneError extends NativeError {
    declare readonly code: MicrophoneErrorCode;

    constructor(message: string, code: MicrophoneErrorCode, cause?: unknown) {
        super(message, code, 'microphone', cause);
        this.name = 'MicrophoneError';
    }
}

/** Calls the microphone plugin, turning its refusals into a `MicrophoneError`. */
async function callMicrophone<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await call<T>(command, args);
    } catch (error) {
        if (error instanceof NativeError && !unreachable(error) && pluginCode(error.cause)) {
            throw new MicrophoneError(error.message, error.code as MicrophoneErrorCode, error.cause);
        }

        throw error;
    }
}

/** A recording as the plugin gives it. */
type SavedRecording = Omit<Recording, 'file'> & { path: string };

/** The recording with `file()`, which reads it from the phone. */
function onPhone(saved: SavedRecording): Recording {
    return {
        ...saved,
        async file() {
            // An ArrayBuffer, or a list of numbers where the WebView can't send raw bytes.
            const bytes = await callMicrophone<ArrayBuffer | number[]>('plugin:microphone|read', { path: saved.path });

            return new File([new Uint8Array(bytes ?? [])], saved.name, { type: saved.type });
        },
    };
}

/** What the browser is recording, when the page isn't in the phone app. */
interface BrowserRecording {
    recorder: MediaRecorder;
    stream: MediaStream;
    chunks: Blob[];
    context?: AudioContext;
    meter: ReturnType<typeof setInterval>;
    since: number;
    recorded: number;
}

let browserRecording: BrowserRecording | undefined;
const levelListeners = new Set<(level: number) => void>();
const interruptListeners = new Set<() => void>();

/** The browser's best format a Laravel upload knows: MP4 audio where it can, as Safari records, else WebM. */
function browserAudioType(): string {
    const types = ['audio/mp4', 'audio/webm;codecs=opus', 'audio/webm'];

    return types.find((type) => MediaRecorder.isTypeSupported?.(type)) ?? '';
}

/** Records in a browser and the desktop app with `getUserMedia` and the web's `MediaRecorder`. */
async function startInBrowser(): Promise<void> {
    if (browserRecording) {
        throw new MicrophoneError('A recording is already running. Stop it before you start another.', 'busy');
    }

    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined') {
        throw new MicrophoneError(
            "This browser can't record here. Browsers only record on https:// pages and on localhost.",
            'unsupported',
        );
    }

    let stream: MediaStream;

    try {
        stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (error) {
        const denied = error instanceof Error && /NotAllowed|Security/.test(error.name);

        throw new MicrophoneError(
            denied
                ? "The microphone isn't allowed. Your user can allow it in the browser's site settings."
                : `The microphone could not start: ${error instanceof Error ? error.message : String(error)}`,
            denied ? 'permissionDenied' : 'unavailable',
        );
    }

    const type = browserAudioType();
    const recorder = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
    const chunks: Blob[] = [];
    recorder.ondataavailable = (event) => event.data.size > 0 && chunks.push(event.data);

    // The level meter, from the sound's loudness on the same 60 dB scale as the phones.
    let context: AudioContext | undefined;
    let read = () => 0;

    if (typeof AudioContext !== 'undefined') {
        context = new AudioContext();
        const analyser = context.createAnalyser();
        const samples = new Float32Array(analyser.fftSize);
        context.createMediaStreamSource(stream).connect(analyser);
        read = () => {
            analyser.getFloatTimeDomainData(samples);
            const power = samples.reduce((sum, sample) => sum + sample * sample, 0) / samples.length;

            return power > 0 ? Math.min(1, Math.max(0, (10 * Math.log10(power) + 60) / 60)) : 0;
        };
    }

    const meter = setInterval(() => {
        if (recorder.state === 'recording') {
            const level = read();
            levelListeners.forEach((listener) => listener(level));
        }
    }, 100);

    // The system took the microphone, such as for a phone call, or it was unplugged.
    for (const track of stream.getAudioTracks()) {
        track.addEventListener('mute', () => interruptInBrowser());
        track.addEventListener('ended', () => interruptInBrowser());
    }

    recorder.start(1000);
    browserRecording = { recorder, stream, chunks, context, meter, since: Date.now(), recorded: 0 };
}

function pauseInBrowser(recording: BrowserRecording): void {
    if (recording.recorder.state === 'recording') {
        recording.recorder.pause();
        recording.recorded += Date.now() - recording.since;
    }
}

function interruptInBrowser(): void {
    if (browserRecording?.recorder.state === 'recording') {
        pauseInBrowser(browserRecording);
        interruptListeners.forEach((listener) => listener());
    }
}

async function stopInBrowser(recording: BrowserRecording): Promise<Recording> {
    pauseInBrowser(recording);
    browserRecording = undefined;
    clearInterval(recording.meter);
    const stopped = new Promise((resolve) => recording.recorder.addEventListener('stop', resolve, { once: true }));
    recording.recorder.stop();
    await stopped;
    recording.stream.getTracks().forEach((track) => track.stop());
    void recording.context?.close();

    const type = recording.recorder.mimeType || recording.chunks[0]?.type || 'audio/webm';
    const extension = type.startsWith('audio/mp4') ? 'm4a' : type.startsWith('audio/ogg') ? 'ogg' : 'webm';
    const name = `${recordingName()}.${extension}`;
    const file = new File(recording.chunks, name, { type: type.split(';')[0] });

    return { path: null, name, type: file.type, duration: recording.recorded / 1000, size: file.size, file: async () => file };
}

/** A name like `recording-20261216-142501`, as the phones name theirs. */
function recordingName(): string {
    const now = new Date();
    const two = (value: number) => String(value).padStart(2, '0');

    return `recording-${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
}

function noBrowserRecording(): never {
    throw new MicrophoneError('There is no recording. Start one with native.microphone.start() first.', 'notRecording');
}

/**
 * Records from the microphone, with pause, resume, and the sound's level for a meter. Needs
 * `microphone = true` under [plugins] and a reason in `[permissions] microphone`. Alpha.
 *
 * ```ts
 * const stop = native.microphone.onLevel((level) => setLevel(level));
 * await native.microphone.start();
 * // ...
 * const recording = await native.microphone.stop();
 * stop();
 * router.post('/notes', { audio: await recording.file() }, {
 *     onSuccess: () => native.microphone.delete(recording.path),
 * });
 * ```
 *
 * In the app it records AAC in an `.m4a` file. In a browser and the desktop app it records with
 * the web's `MediaRecorder`, which needs an https:// page or localhost. A refusal throws a
 * `MicrophoneError` whose `code` says why.
 */
const microphone = {
    /** Asks for the microphone the first time, then starts recording. */
    async start(): Promise<void> {
        if (phone()) {
            await callMicrophone('plugin:microphone|start');

            return;
        }

        await startInBrowser();
    },

    /** Pauses the recording, which `resume` carries on in the same file. */
    async pause(): Promise<void> {
        if (phone()) {
            await callMicrophone('plugin:microphone|pause');

            return;
        }

        pauseInBrowser(browserRecording ?? noBrowserRecording());
    },

    /**
     * Carries on a paused recording, such as after a phone call. Throws a `MicrophoneError` with
     * code `unavailable` while the call still holds the microphone.
     */
    async resume(): Promise<void> {
        if (phone()) {
            await callMicrophone('plugin:microphone|resume');

            return;
        }

        const recording = browserRecording ?? noBrowserRecording();

        if (recording.recorder.state === 'paused') {
            recording.recorder.resume();
            recording.since = Date.now();
        }
    },

    /**
     * Stops recording, resolving the saved recording, to upload with `native.files.upload` or a
     * form. The phone keeps it until you `delete` it, so do that once it is uploaded.
     */
    async stop(): Promise<Recording> {
        if (!phone()) {
            return stopInBrowser(browserRecording ?? noBrowserRecording());
        }

        return onPhone((await callMicrophone<SavedRecording>('plugin:microphone|stop'))!);
    },

    /**
     * The recordings the phone still has, newest first. One that was running or paused when the
     * app closed is among them, so call this when your app starts and offer it to your user.
     * `[]` in a browser, in the desktop app, and in an app from before 0.14.
     */
    async recordings(): Promise<Recording[]> {
        if (!phone()) {
            return [];
        }

        const saved = await orElse(callMicrophone<SavedRecording[]>('plugin:microphone|recordings'), () => []);

        return (saved ?? []).map(onPhone);
    },

    /**
     * Deletes a recording from the phone, by its `path`. Call it once your app has uploaded the
     * recording, because the phone doesn't clear recordings itself. Does nothing for the `null` path
     * of a browser's recording, and in an app from before 0.14, whose recordings the phone may clear.
     */
    async delete(path: string | null): Promise<void> {
        if (phone() && path !== null) {
            await orElse(callMicrophone('plugin:microphone|delete', { path }), () => undefined);
        }
    },

    /**
     * Calls `callback` about ten times a second while recording, with the sound's level from
     * 0 (silence) to 1 (as loud as the microphone hears), for a meter. Returns a function that
     * stops calling it.
     */
    onLevel(callback: (level: number) => void): () => void {
        if (phone()) {
            return onNativeEvent<{ level: number }>('microphone', 'level', ({ level }) => callback(level));
        }

        levelListeners.add(callback);

        return () => void levelListeners.delete(callback);
    },

    /**
     * Calls `callback` when a phone call, another app, or the app leaving the screen pauses the
     * recording. Show a way to `resume()` it. Returns a function that stops calling it.
     */
    onInterrupt(callback: () => void): () => void {
        if (phone()) {
            return onNativeEvent('microphone', 'interrupted', () => callback());
        }

        interruptListeners.add(callback);

        return () => void interruptListeners.delete(callback);
    },
};

/** What `native.media.play()` plays, and what the lock screen and notification show while it plays. */
export interface MediaItem {
    /**
     * An https:// address, or a path on your app's server such as `/storage/episodes/42.mp3`. The
     * app also plays http:// on localhost and on your app's own server, and files in its own
     * folders, such as a recording's `path` or a download. The phone's player sends no session
     * cookie, so play private audio through a signed URL.
     */
    url: string;
    title: string;
    artist?: string;
    album?: string;
    /** The address of a square image, such as the show's cover. */
    artwork?: string;
}

/** Where playback is, as `native.media.state()` resolves it. */
export interface MediaState {
    playing: boolean;
    /** Seconds from the start. */
    position: number;
    /** Seconds long, or `null` until it is known and for a live stream. */
    duration: number | null;
    /** The address that is playing or paused, or `null` when nothing is. */
    url: string | null;
}

/**
 * What the player did: `position` arrives about once a second while it plays and after a seek,
 * and `interrupted` when a phone call, another app, or unplugged headphones pause it.
 */
export type MediaEvent = 'playing' | 'paused' | 'ended' | 'position' | 'interrupted' | 'stopped' | 'error';

/** A change `native.media.onChange()` hears, with where playback is now. */
export interface MediaChange extends MediaState {
    event: MediaEvent;
    /** Why it could not play, with `error`. */
    message?: string;
}

/** Why the player refused, as `MediaError`'s `code` says it. */
export type MediaErrorCode = 'notAllowed' | 'notPlaying' | 'unavailable' | 'unsupported';

/**
 * The player refused. `code` says why: `notAllowed` for an address it won't play, such as plain
 * http:// to another server, or before the user has tapped the page in a browser; `notPlaying`
 * when nothing is playing or paused; and `unavailable` while a phone call holds the audio, and on
 * iOS also during a recording with `native.microphone`, running or paused.
 */
export class MediaError extends NativeError {
    declare readonly code: MediaErrorCode;

    constructor(message: string, code: MediaErrorCode, cause?: unknown) {
        super(message, code, 'media', cause);
        this.name = 'MediaError';
    }
}

/** Calls the media plugin, turning its refusals into a `MediaError`. */
async function callMedia<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await call<T>(`plugin:media|${command}`, args);
    } catch (error) {
        if (error instanceof NativeError && !unreachable(error) && pluginCode(error.cause)) {
            throw new MediaError(error.message, error.code as MediaErrorCode, error.cause);
        }

        throw error;
    }
}

/** The `<audio>` element that plays in a browser and the desktop app, and what it plays. */
let audio: HTMLAudioElement | undefined;
let audioItem: MediaItem | undefined;
const mediaListeners = new Set<(change: MediaChange) => void>();

function browserMediaState(): MediaState {
    if (!audio || !audioItem) {
        return { playing: false, position: 0, duration: null, url: null };
    }

    const duration = Number.isFinite(audio.duration) ? audio.duration : null;

    return { playing: !audio.paused && !audio.ended, position: audio.currentTime, duration, url: audioItem.url };
}

function reportInBrowser(event: MediaEvent, message?: string): void {
    const change: MediaChange = { ...browserMediaState(), event, ...(message ? { message } : {}) };
    mediaListeners.forEach((listener) => listener(change));

    // The position bar on the lock screen and in the browser's own controls.
    if (change.duration !== null) {
        try {
            navigator.mediaSession?.setPositionState?.({
                duration: change.duration,
                position: Math.min(change.position, change.duration),
                playbackRate: 1,
            });
        } catch {
            // Browsers refuse a position state they can't show.
        }
    }
}

function audioElement(): HTMLAudioElement {
    if (audio) {
        return audio;
    }

    if (typeof Audio === 'undefined') {
        throw new MediaError("This browser can't play audio here.", 'unsupported');
    }

    const element = new Audio();
    element.preload = 'auto';
    let ticked = 0;
    element.addEventListener('playing', () => reportInBrowser('playing'));
    element.addEventListener('pause', () => audioItem && !element.ended && reportInBrowser('paused'));
    element.addEventListener('ended', () => reportInBrowser('ended'));
    element.addEventListener('seeked', () => reportInBrowser('position'));
    element.addEventListener('timeupdate', () => {
        if (!element.paused && Date.now() - ticked >= 1000) {
            ticked = Date.now();
            reportInBrowser('position');
        }
    });
    element.addEventListener('error', () => {
        if (audioItem) {
            reportInBrowser('error', `The audio could not play: ${element.error?.message || "the browser can't play this address."}`);
        }
    });
    audio = element;

    return element;
}

/** The address to play in a browser: https://, a blob: URL, or http:// on localhost or this page's server. */
function playableInBrowser(address: string): string {
    const page = typeof location === 'undefined' ? undefined : location;
    let url: URL;

    try {
        url = new URL(address, page?.href);
    } catch {
        throw new MediaError(`"${address}" can't be played. Play an https:// address.`, 'notAllowed');
    }

    const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname) || url.hostname === page?.hostname;

    if (url.protocol === 'https:' || url.protocol === 'blob:' || (url.protocol === 'http:' && local)) {
        return url.href;
    }

    throw new MediaError(
        `"${address}" can't be played over ${url.protocol}//. Play it from an https:// address, or from localhost while you develop.`,
        'notAllowed',
    );
}

function seekInBrowser(element: HTMLAudioElement, seconds: number): void {
    const end = Number.isFinite(element.duration) ? element.duration : Infinity;
    element.currentTime = Math.min(end, Math.max(0, seconds));
}

async function playInBrowser(item: MediaItem): Promise<void> {
    const element = audioElement();
    const url = playableInBrowser(item.url);
    audioItem = item;
    element.src = url;

    const session = typeof navigator === 'undefined' ? undefined : navigator.mediaSession;

    if (session) {
        session.metadata =
            typeof MediaMetadata === 'undefined'
                ? null
                : new MediaMetadata({
                      title: item.title,
                      artist: item.artist ?? '',
                      album: item.album ?? '',
                      artwork: item.artwork ? [{ src: item.artwork }] : [],
                  });
        const actions: [MediaSessionAction, MediaSessionActionHandler][] = [
            ['play', () => void element.play().catch(() => {})],
            ['pause', () => element.pause()],
            ['stop', () => void mediaPlayer.stop()],
            ['seekbackward', (details) => seekInBrowser(element, element.currentTime - (details.seekOffset ?? 15))],
            ['seekforward', (details) => seekInBrowser(element, element.currentTime + (details.seekOffset ?? 15))],
            ['seekto', (details) => seekInBrowser(element, details.seekTime ?? element.currentTime)],
        ];

        for (const [action, handler] of actions) {
            try {
                session.setActionHandler(action, handler);
            } catch {
                // Older browsers don't know every action.
            }
        }
    }

    await playElement(element);
}

async function playElement(element: HTMLAudioElement): Promise<void> {
    try {
        await element.play();
    } catch (error) {
        const name = error instanceof Error ? error.name : '';

        // Another play() replaced this one before it started.
        if (name === 'AbortError') {
            return;
        }

        throw new MediaError(
            name === 'NotAllowedError'
                ? "The browser won't play audio until the user taps the page. Call native.media.play() from a tap."
                : `The audio could not play: ${error instanceof Error ? error.message : String(error)}`,
            name === 'NotAllowedError' ? 'notAllowed' : 'unavailable',
        );
    }
}

function browserAudio(): HTMLAudioElement {
    if (!audio || !audioItem) {
        throw new MediaError('Nothing is playing. Start something with native.media.play() first.', 'notPlaying');
    }

    return audio;
}

/**
 * Plays audio that keeps playing in the background, such as podcasts, music, and audiobooks,
 * with play, pause, and seek on the lock screen and in the notification. A phone call, another
 * app, or unplugged headphones pause it. Needs `media = true` under [plugins]. Alpha.
 *
 * ```ts
 * const stop = native.media.onChange((change) => setPosition(change.position));
 *
 * await native.media.play({
 *     url: 'https://cdn.acme.com/episodes/42.mp3',
 *     title: 'Episode 42',
 *     artist: 'The Acme Show',
 *     artwork: 'https://cdn.acme.com/covers/acme.jpg',
 * });
 * ```
 *
 * In a browser and the desktop app it plays with an `<audio>` element and shows the browser's
 * own media controls through the Media Session API. A refusal throws a `MediaError` whose `code`
 * says why. For video, use a `<video>` element, which plays full screen in the app.
 */
const mediaPlayer = {
    /** Starts playing `item`, replacing what was playing. */
    async play(item: MediaItem): Promise<void> {
        if (phone()) {
            await callMedia('play', { item });

            return;
        }

        await playInBrowser(item);
    },

    async pause(): Promise<void> {
        if (phone()) {
            await callMedia('pause');

            return;
        }

        browserAudio().pause();
    },

    /** Carries on from where it paused, or from the start once it ended. */
    async resume(): Promise<void> {
        if (phone()) {
            await callMedia('resume');

            return;
        }

        const element = browserAudio();

        if (element.ended) {
            element.currentTime = 0;
        }

        await playElement(element);
    },

    /** Stops playing, and takes the controls off the lock screen and the notification. */
    async stop(): Promise<void> {
        if (phone()) {
            await callMedia('stop');

            return;
        }

        if (!audio || !audioItem) {
            return;
        }

        audioItem = undefined;
        audio.pause();
        audio.removeAttribute('src');
        audio.load();

        if (typeof navigator !== 'undefined' && navigator.mediaSession) {
            navigator.mediaSession.metadata = null;
        }

        reportInBrowser('stopped');
    },

    /** Moves to `seconds` from the start. */
    async seek(seconds: number): Promise<void> {
        if (phone()) {
            await callMedia('seek', { seconds });

            return;
        }

        seekInBrowser(browserAudio(), seconds);
    },

    /** Where playback is: whether it plays, its position and duration in seconds, and its address. */
    async state(): Promise<MediaState> {
        if (phone()) {
            return (await callMedia<MediaState>('state'))!;
        }

        return browserMediaState();
    },

    /**
     * Calls `callback` with each thing the player does, including from the lock screen: when it
     * plays, pauses, ends, is interrupted, or stops, and its position about once a second while
     * it plays. Returns a function that stops calling it.
     */
    onChange(callback: (change: MediaChange) => void): () => void {
        if (phone()) {
            return onNativeEvent('media', 'change', callback);
        }

        mediaListeners.add(callback);

        return () => void mediaListeners.delete(callback);
    },
};

/** Tauri's `BaseDirectory` values: the user's documents, which on a phone are the app's own, and downloads. */
const DOCUMENT_DIRECTORY = 6;
const DOWNLOAD_DIRECTORY = 7;

/**
 * Requests that keep working offline. `post`, `put`, `patch`, and `delete` send a JSON request
 * right away when they can, with the session cookie and CSRF token as Inertia does. When the
 * phone is offline, the session has ended, or the server can't take the request now, it waits on
 * the phone instead, where it survives the app closing, and a later sync sends it, in order. Each
 * request carries an `Idempotency-Key` header, the same on every attempt; add
 * `lairport::idempotent` to your `web` middleware, and a request resent after a lost response runs
 * once. The middleware also lets a handler answer a signed-in user with a redirect. Without it, a
 * redirect tells the page nothing, so answer with JSON.
 *
 * ```ts
 * const result = await native.offline.post('/drafts', { title: 'Lunch' });
 *
 * if (result.status === 'queued') {
 *     toast(result.reason === 'signed-out' ? 'Saved. Log in again to send it.' : 'Saved. It will be sent later.');
 * } else if (!result.response.ok) {
 *     toast('The server refused the draft.');
 * }
 * ```
 *
 * The data is sent as JSON, so a file in it is refused: use `native.files.upload` for that.
 *
 * A request belongs to the user who made it, from the `auth.user.id` your pages share, and is
 * only listed and sent while that user is signed in. If your pages share the user another way,
 * call `native.offline.as(user.id)` on each page load, and after each login and logout.
 *
 * Queued requests go out by themselves: when the app starts or comes back to the screen, when the
 * connection returns, and while they wait, first after 5 seconds, then less and less often, up to
 * every 5 minutes, or when the server's `Retry-After` header says. An app without Inertia calls
 * `native.offline.sync()` once when it starts. The first request that has to wait holds up the
 * ones after it, and `sync()` and `onSync()` name it as `blocked`. When the server answers one with
 * a `500` 8 times in a row, over at least an hour, it is marked `failed` and the next ones go out.
 *
 * A server that refuses a queued request, such as with validation errors, marks it `failed`, and
 * `queued()` keeps it with the server's answer until you `retry()` or `forget()` it. A paid
 * plugin: enable it with `offline = true` under [plugins]. In a browser, and in an app without
 * the plugin, the requests are sent right away and never queued.
 */
const offline = {
    post(url: string, data?: unknown): Promise<OfflineResult> {
        return send('POST', url, data);
    },

    put(url: string, data?: unknown): Promise<OfflineResult> {
        return send('PUT', url, data);
    },

    patch(url: string, data?: unknown): Promise<OfflineResult> {
        return send('PATCH', url, data);
    },

    delete(url: string, data?: unknown): Promise<OfflineResult> {
        return send('DELETE', url, data);
    },

    /**
     * Sets whose requests these are, for an app whose pages don't share `auth.user`: the signed-in
     * user's ID, or `null` for nobody. It wins over `auth.user` until the next full page load.
     *
     * When you log in or out with your own `fetch`, call it with `null` before, and after it with
     * the new user, or `null` again. In between, requests wait on the phone.
     */
    as(user: string | number | null): void {
        const owner = user == null ? null : String(user);

        if (owner === '') {
            throw new Error("The owner of an offline request can't be empty. Pass the signed-in user's ID, or null when nobody is signed in.");
        }

        // Refuses an owner that is too long here, before a request needs it.
        ownedId('', owner);
        const first = namedOwner === undefined;
        changeOwner(() => {
            // The user is about to leave or has just left, so the cookie may still be theirs.
            awaitingUser = owner === null && currentOwner() !== null;
            namedOwner = owner;
        });

        // The app heard of this page before it had the owner. A page that another owner was named for
        // stays theirs, and the app would keep one again that `forgetPages()` deleted.
        const page = typeof window === 'undefined' ? undefined : (window as RouterWindow).__lairportPage;

        if (first && page && page !== forgottenPage) {
            tellPage(page as InertiaPage);
        }
    },

    /**
     * The signed-in user's queued requests, oldest first, including failed ones. Requests with no
     * owner, such as from before Lairport 0.14, are listed as `failed` while a user is signed in.
     * A request is listed as `pending` during its first attempt too. Empty without the plugin.
     */
    async queued(): Promise<OfflineRequest[]> {
        if (!phone()) {
            return [];
        }

        await ownerKnown();
        const entries = callPaid<Omit<OfflineRequest, 'owner'>[]>('Offline support', 'plugin:offline|entries');
        const requests = await orElse(entries, () => undefined);

        if (!requests) {
            return [];
        }

        warnOfUnknownOwner();
        const current = currentOwner();

        return requests
            .map((request) => ({ ...request, owner: ownerOf(request.id) }))
            .filter(({ owner }) => owner === null || owner === current)
            .map((request) => (request.owner === current ? request : { ...request, status: 'failed' }));
    },

    /**
     * Sends the pending requests now, in order. Resolves what it did. Requests also go out by
     * themselves, so call it only for something like a "Send now" button.
     */
    async sync(): Promise<SyncSummary> {
        if (!phone()) {
            return { sent: 0, failed: 0, pending: 0, blocked: null };
        }

        syncReported = true;

        return runSync();
    },

    /**
     * Calls `callback` after each `sync()`, and after each sync that ran by itself and sent a
     * request or marked one `failed`. Returns a function that stops listening.
     */
    onSync(callback: (summary: SyncSummary) => void): () => void {
        keepSyncing();
        syncListeners.add(callback);

        return () => {
            syncListeners.delete(callback);
        };
    },

    /** Removes a queued request, such as a failed one the user dismissed. */
    async forget(id: string): Promise<void> {
        await callPaid('Offline support', 'plugin:offline|forget', { id });
    },

    /**
     * Puts a failed request back in the queue as the signed-in user's, and starts a sync. The
     * server may have run a request it answered with a redirect, so let the user decide.
     */
    async retry(id: string): Promise<void> {
        const request = (await offline.queued()).find((request) => request.id === id);

        if (!request) {
            return;
        }

        const owner = currentOwner();

        if (request.owner === owner) {
            await callPaid('Offline support', 'plugin:offline|record', { id, status: 'pending', response: null });
        } else {
            // The new ID follows from the old one, so a second tap can't queue the request twice.
            const { method, url, data } = request;
            await callPaid('Offline support', 'plugin:offline|queue', { entry: { id: ownedId(id, owner), method, url, data } });
            await offline.forget(id);
        }

        syncAgain = true;
        resumeSync();
    },

    /**
     * Removes the signed-in user's queued requests and those with no owner, such as when they log
     * out and don't want them sent. Call it before the logout request. Requests of other users stay.
     */
    async clear(): Promise<void> {
        for (const request of await offline.queued()) {
            await offline.forget(request.id);
        }
    },
};

/** A native screen's form, as JSON. */
type FormValue = string | number | boolean | null | FormValue[] | { [key: string]: FormValue };

/** How a native screen sends its form, as its route takes it, such as `patch` for an update. */
type FormMethod = 'post' | 'put' | 'patch' | 'delete';

/** A file in a native screen's form, with its contents in base64. */
interface FormFile {
    field: string;
    name: string;
    type: string;
    data: string;
}

/** The most that the files of one native form may hold: 10 MB. Larger ones would stall the page. */
const LARGEST_FORM_FILES = 10 * 1024 * 1024;

/**
 * The options native screens use for a visit. Inertia 3 has them all, and Inertia 2 ignores those it
 * lacks. `screenRouter()` calls `onHttpException` and `onNetworkError` for it.
 */
interface InertiaVisitOptions {
    method?: FormMethod;
    data?: Record<string, FormValue | File>;
    replace?: boolean;
    preserveState?: boolean;
    preserveScroll?: boolean;
    preserveUrl?: boolean;
    preserveErrors?: boolean;
    only?: string[];
    reset?: string[];
    headers?: Record<string, string>;
    forceFormData?: boolean;
    onCancelToken?: (token: { cancel(): void }) => void;
    onStart?: (visit: InertiaVisit) => void;
    onProgress?: (progress?: { percentage?: number }) => void;
    onSuccess?: () => void;
    onError?: () => void;
    onFinish?: () => void;
    /**
     * For each answer of 400 or more. `false` leaves the page as it is. Inertia 2 opens an answer that
     * is an Inertia page, whatever its status, so there it isn't called for one.
     */
    onHttpException?: (response: InertiaResponse) => false | void;
    /** When no answer came. `false` stops Inertia's own `networkError` event. */
    onNetworkError?: (error: Error) => false | void;
}

/** The parts of a failed response the app reads. Inertia gives header names in lower case. */
interface InertiaResponse {
    status: number;
    headers: Record<string, string>;
    /** Only in Inertia 2, which sends its requests with Axios. */
    config?: SentRequest;
}

/** The parts of an Axios request that tell which visit sent it. */
interface SentRequest {
    headers?: Record<string, unknown>;
}

/** The parts of Inertia's router that the app's tab bar, sheets, and native screens use. */
interface InertiaRouter {
    visit(url: string, options?: InertiaVisitOptions): unknown;
    reload(options?: InertiaVisitOptions): unknown;
    remember(data: unknown, key: string): void;
    restore(key: string): unknown;
    on(event: 'before', callback: (event: CustomEvent<{ visit: PendingVisit }>) => void): unknown;
    on(event: 'start' | 'finish', callback: (event: CustomEvent<{ visit: InertiaVisit }>) => void): unknown;
    on(event: 'clientVisit', callback: () => void): unknown;
    on(event: 'networkError', callback: (event: CustomEvent<{ error: unknown }>) => void): unknown;
    on(event: 'exception', callback: (event: CustomEvent<{ exception: Error & { config?: SentRequest } }>) => void): unknown;
    on(event: 'invalid', callback: (event: CustomEvent<{ response: InertiaResponse }>) => void): unknown;
    on(event: 'beforeUpdate', callback: (event: CustomEvent<{ page: InertiaPage }>) => void): unknown;
    on(event: 'navigate', callback: (event: CustomEvent<{ page: InertiaPage; type?: string }>) => void): unknown;
    on(event: 'success', callback: (event: CustomEvent<{ page: InertiaPage; visitId?: string }>) => void): unknown;
    on(event: 'error', callback: (event: CustomEvent<{ errors: Record<string, unknown>; page?: InertiaPage; visitId?: string }>) => void): unknown;
}

/** The parts of an Inertia page object the app reads. */
interface InertiaPage {
    component: string;
    url: string;
    props: Record<string, unknown>;
    scrollProps?: Record<string, { pageName: string; nextPage: string | number | null }>;
    deferredProps?: Record<string, string[]>;
}

/** The parts of an Inertia visit about to start that the app reads. Older Inertia versions lack some. */
interface PendingVisit {
    url: URL;
    method: string;
    replace?: boolean;
    only?: string[];
    except?: string[];
    async?: boolean;
    prefetch?: boolean;
    viewTransition?: unknown;
}

/** The parts of an Inertia visit the app reads. */
interface InertiaVisit {
    /** Older Inertia versions have none. */
    id?: string;
    url: URL;
    method: string;
    only?: string[];
    except?: string[];
    headers?: Record<string, string>;
    cancelled?: boolean;
    interrupted?: boolean;
    /** Called with the page of its answer, just before the `beforeUpdate` event. */
    onBeforeUpdate?: (page: InertiaPage) => unknown;
}

interface RouterWindow {
    __lairportVisit?: (url: string, options?: Pick<InertiaVisitOptions, 'replace' | 'preserveState' | 'preserveScroll'>) => void;
    /**
     * Returns `true` when the form starts, and `false` when another one runs or its files are too large.
     * With `replace`, the page that answers it takes the form's place in the history, so Back skips the
     * form. Apps from before 0.14 send no options.
     */
    __lairportPost?: (url: string, data: Record<string, FormValue>, files?: FormFile[], options?: Pick<InertiaVisitOptions, 'replace'>) => boolean;
    __lairportReload?: (only?: string[]) => void;
    __lairportMore?: (prop: string) => void;
    __lairportPage?: unknown;
    /** Shows the app's own messages on the desktop, which has no native toast. */
    __lairportToast?: (text: string) => void;
    /** Runs the item of `<NativeHeader>` that the user tapped. */
    __lairportHeaderAction?: (id: string) => void;
}

/** The items of one mounted `<NativeHeader>`, with the ID that each keeps while its label stays. */
interface MountedHeader extends Required<HeaderItems> {
    /** The URL of the page it was rendered for, when it's known. */
    page?: string;
    ids: Map<string, string>;
}

/** The mounted headers whose buttons the app draws. The last one wins. */
const headers: MountedHeader[] = [];
/** The items the app shows now, by ID, for `__lairportHeaderAction`. */
let headerItems = new Map<string, HeaderItem>();
const NO_HEADER_ITEMS = JSON.stringify({ actions: [], menu: [] });
let sentHeaderItems = NO_HEADER_ITEMS;
let sentHeaderUrl: string | undefined;
let lastHeaderItemId = 0;

/**
 * Sends the app the last header's items when they or the URL changed, or with `again` when the app
 * may have dropped them. The app shows them only at the URL they came with.
 */
function sendHeaderItems(again = false): void {
    const { actions = [], menu = [], ids = new Map<string, string>() } = headers.at(-1) ?? {};
    const labels = new Map<string, number>();
    headerItems = new Map();
    // A tap can arrive just after the items change, so an ID never moves to an item with another label.
    const described = (item: HeaderItem) => {
        const { label, icon, disabled = false, destructive = false } = item;
        const count = (labels.get(label) ?? 0) + 1;
        labels.set(label, count);
        const name = `${count} ${label}`;
        const id = ids.get(name) ?? String(++lastHeaderItemId);
        ids.set(name, id);
        headerItems.set(id, item);

        return { id, label, ...(icon && { icon }), disabled, destructive };
    };
    const items = { actions: actions.map(described), menu: menu.map(described) };
    const json = JSON.stringify(items);

    if (json === sentHeaderItems && (json === NO_HEADER_ITEMS || (!again && window.location.href === sentHeaderUrl))) {
        return;
    }

    sentHeaderItems = json;
    sentHeaderUrl = window.location.href;
    tellApp('plugin:lairport|header_actions', { url: sentHeaderUrl, ...items });
}

/**
 * The part of `<NativeHeader>` that React and Vue share: `show` puts the page's items in the app's
 * native header, and `remove` takes them out. `page` is the URL of the page they were rendered for.
 */
export function headerButtons(): { show(items: HeaderItems, page?: string): void; remove(): void } {
    const header: MountedHeader = { actions: [], menu: [], ids: new Map() };

    return {
        show({ actions = [], menu = [] }, page) {
            Object.assign(header, { actions, menu, page });

            if (!headers.includes(header)) {
                headers.push(header);
            }

            if (headers.length > 1) {
                warnOnce('NativeHeader', 'This page has more than one `<NativeHeader>`, and the app shows only the last one. Put all the buttons in one.');
            }

            sendHeaderItems();
        },

        remove() {
            const index = headers.indexOf(header);

            if (index !== -1) {
                headers.splice(index, 1);
                sendHeaderItems();
            }
        },
    };
}

/** Whether a native screen covers the page, which then can't show an error of its own. */
function screenShown(): boolean {
    return typeof document !== 'undefined' && document.documentElement?.dataset?.lairportScreen !== undefined;
}

/** Tells the app that a visit of a native screen started or ended, so the screen can show it. */
function tellProgress(kind: 'page' | 'form' | 'more', running: boolean, percent?: number): void {
    tellApp('plugin:lairport|visit_progress', { kind, running, ...(percent !== undefined && { percent }) });
}

/** Has the app say that a visit of a native screen failed. A `status` of 0 means that no answer came. */
function tellFailure(visit: string, status: number, reason?: 'expired'): void {
    if (status > 0) {
        console.error(`${visit} failed with status ${status}.${status >= 500 ? " The server's log has the error." : ''}`);
    }

    tellApp('plugin:lairport|visit_failed', { status, ...(reason && { reason }) });
}

/** Names the visit of a native screen that sent a request, in Inertia 2. */
const VISIT_HEADER = 'X-Lairport-Visit';

/**
 * Inertia's router for the visits of native screens. Inertia 2 has no `onHttpException` and
 * `onNetworkError`, only an event for every visit of the page, so this finds the visit that sent
 * the request. Inertia 3 calls both itself and fires neither event.
 */
function screenRouter(router: InertiaRouter): Pick<InertiaRouter, 'visit' | 'reload'> {
    const running = new Map<string, InertiaVisitOptions>();
    let lastId = 0;
    const tracked = (options: InertiaVisitOptions): InertiaVisitOptions => {
        const id = String(++lastId);

        return {
            ...options,
            onStart: (visit) => {
                // The page can ask for the same URL, such as with a poll, so the request says whose it
                // is. In the options, the header would keep Inertia 3 from using a prefetched page.
                if (visit.id === undefined) {
                    visit.headers = { ...visit.headers, [VISIT_HEADER]: id };
                    running.set(id, options);
                }

                options.onStart?.(visit);
            },
            onFinish: () => {
                running.delete(id);
                options.onFinish?.();
            },
        };
    };
    const optionsOf = (request?: SentRequest) => running.get(String(request?.headers?.[VISIT_HEADER]));
    router.on('invalid', (event) => {
        const { response } = event.detail;

        if (optionsOf(response.config)?.onHttpException?.(response) === false) {
            event.preventDefault();
        }
    });
    router.on('exception', (event) => {
        const { exception } = event.detail;

        if (optionsOf(exception?.config)?.onNetworkError?.(exception) === false) {
            event.preventDefault();
        }
    });

    return {
        visit: (url, options = {}) => router.visit(url, tracked(options)),
        reload: (options = {}) => router.reload(tracked(options)),
    };
}

/** Keeps the native screen, and what was typed into it, when `visit` fails. */
function keepScreen(visit: string): Pick<InertiaVisitOptions, 'onHttpException' | 'onNetworkError'> {
    return {
        onHttpException: ({ status }) => {
            if (screenShown()) {
                tellFailure(visit, status);

                return false;
            }
        },
        onNetworkError: (error) => {
            // Inertia fires no event when this returns `false`.
            noteLostVisit(error);

            if (screenShown()) {
                // Inertia also ends here when the next page's own code fails to load.
                console.error(`${visit} got no answer.`, error);
                tellFailure(visit, 0);

                return false;
            }
        },
    };
}

/** Whether the server refused a form's CSRF token. Laravel Rust sends a 403 with a header, and before 0.3 a 419. */
function isExpired({ status, headers }: InertiaResponse): boolean {
    return status === 419 || (status === 403 && headers['x-csrf-error'] !== undefined);
}

/** Decodes a form's file. Not with `fetch('data:')`, which a Content Security Policy can refuse. */
function formFile({ name, type, data }: FormFile): File {
    const text = atob(data);
    const bytes = new Uint8Array(text.length);

    for (let index = 0; index < text.length; index++) {
        bytes[index] = text.charCodeAt(index);
    }

    return new File([bytes], name, { type });
}

/** Sends the forms of native screens, one at a time. */
function formSender(router: InertiaRouter, screen: Pick<InertiaRouter, 'visit' | 'reload'>): NonNullable<RouterWindow['__lairportPost']> {
    let running = false;
    // The last form until a page arrives. Sent again after a lost connection, it keeps its key, so
    // `lairport::idempotent` can tell that it's the same one.
    let unanswered: { form: string; key: string } | undefined;
    const answered = () => {
        unanswered = undefined;
    };
    router.on('navigate', answered);

    return (url, { _method, ...data }, files = [], { replace = false } = {}) => {
        if (running) {
            return false;
        }

        const visit = `The form for ${url}`;
        const uploads = files.map((file) => [file.field, formFile(file)] as const);

        if (uploads.reduce((size, [, file]) => size + file.size, 0) > LARGEST_FORM_FILES) {
            console.error(`${visit} has more than 10 MB of files. Upload larger ones from a web page with \`native.files.upload()\`.`);
            tellApp('plugin:lairport|visit_failed', { status: 413 });

            return false;
        }

        // `_method` in a screen's form picks its method, such as `patch`, as in a Laravel form.
        const method = typeof _method === 'string' ? (_method.toLowerCase() as FormMethod) : 'post';
        const form = JSON.stringify([url, method, data, files]);
        const key = unanswered?.form === form ? unanswered.key : requestId();
        unanswered = { form, key };

        const kept = keepScreen(visit);
        let expired: number | undefined;
        let sent: number | undefined;
        const finish = () => {
            running = false;
            tellProgress('form', false);
        };

        screen.visit(url, {
            // The server reads files only from a POST, and looks for `_method` in its first field.
            ...(uploads.length > 0
                ? { method: 'post', data: { ...(method !== 'post' && { _method: method }), ...data, ...Object.fromEntries(uploads) }, forceFormData: true }
                : { method, data }),
            headers: { 'Idempotency-Key': key },
            ...(replace && { replace }),
            ...kept,
            onStart: () => {
                running = true;
                tellProgress('form', true);
            },
            onProgress: (progress) => {
                const percent = progress?.percentage;

                if (percent !== undefined && percent !== sent) {
                    sent = percent;
                    tellProgress('form', true, percent);
                }
            },
            onSuccess: answered,
            onError: answered,
            onHttpException: (response) => {
                if (screenShown() && isExpired(response)) {
                    expired = response.status;

                    return false;
                }

                return kept.onHttpException?.(response);
            },
            onFinish: () => {
                if (expired === undefined) {
                    return finish();
                }

                // The page's props bring a new token, so the form waits for them before the user tries again.
                const status = expired;
                expired = undefined;
                let reloading = false;
                const refreshed = () => {
                    finish();
                    tellFailure(visit, status, 'expired');
                };
                screen.reload({
                    onStart: () => {
                        reloading = true;
                    },
                    onHttpException: () => false,
                    onNetworkError: () => false,
                    onFinish: refreshed,
                });

                // A `before` listener of the page can stop the reload.
                if (!reloading) {
                    refreshed();
                }
            },
        });

        // Inertia starts a visit at once, unless a `before` listener of the page stops it.
        return running;
    };
}

/** Where a page in the history keeps which form was the last one before it came. */
const LAST_FORM = 'lairport.last_form';

/**
 * Loads a page again on Back when a form was sent since it came. Inertia shows a page of the history
 * the way the user left it, so after a form that deleted a note, the list would still have it.
 */
function refreshAfterForms(router: InertiaRouter, screen: Pick<InertiaRouter, 'reload'>): void {
    // A full load forgets the forms before it, so the pages from before it load again too.
    let lastForm = Date.now();
    let keeping: ReturnType<typeof setTimeout> | undefined;
    // Not in the event itself. `remember` makes a new page object, and `connectRouter` compares the
    // ones of `navigate` and `success`. Inertia can also leave what it should write until later, and
    // then writes it over the page that the user went back to.
    const keepLastForm = () => {
        const last = lastForm;
        clearTimeout(keeping);
        keeping = setTimeout(() => {
            if (router.restore(LAST_FORM) !== last) {
                router.remember(last, LAST_FORM);
            }
        });
    };
    // Inertia 2 doesn't say which pages come from the history.
    let wentBack = loadedByGoingBack();
    window.addEventListener?.('popstate', ({ state }) => {
        clearTimeout(keeping);
        wentBack = Boolean(state?.page);
    });
    router.on('start', (event) => {
        // Inertia 3 reads a page with `query` when its search is too long for a URL.
        if (!['get', 'query'].includes(event.detail.visit.method)) {
            lastForm = Math.max(Date.now(), lastForm + 1);
        }
    });
    router.on('success', keepLastForm);
    let failed = false;
    const refreshes = (page: InertiaPage): boolean => {
        if (typeof refreshesOnBack !== 'function') {
            return refreshesOnBack;
        }

        try {
            return refreshesOnBack(page);
        } catch (error) {
            if (!failed) {
                failed = true;
                console.error('The function you passed to `native.navigation.refreshOnBack` failed, so Back loads the page again.', error);
            }

            return true;
        }
    };
    // Only the first page has no `success`.
    let first = true;
    router.on('navigate', (event) => {
        const { page, type = wentBack ? 'history' : first ? 'initial' : 'visit' } = event.detail;
        wentBack = false;
        first = false;

        if (type === 'initial') {
            keepLastForm();
        } else if (type === 'history' && router.restore(LAST_FORM) !== lastForm && refreshes(page)) {
            // The user didn't ask for this visit. So when it fails, the page stays as it was, without
            // Inertia's error dialog or the offline page. Your app's own error page still shows.
            screen.reload({
                // A list with more rows than its first page loads them again, a page at a time.
                reset: Object.keys(page.scrollProps ?? {}),
                onHttpException: ({ status, headers }) => {
                    if (headers['x-inertia'] === undefined) {
                        console.error(`Loading ${page.url} again on Back failed with status ${status}.`);

                        return false;
                    }
                },
                onNetworkError: (error) => {
                    noteLostVisit(error);

                    return false;
                },
            });
        }
    });
}

/**
 * Connects the app to Inertia's router: its tab bar opens pages as Inertia visits, so a tab tap
 * keeps the page's layout and state the way a `<Link>` does, and a page that opens in a sheet
 * slides up over the page it leaves. A native screen gets each page object from here, and sends
 * its visits and forms through the router, so the session, redirects, and validation errors work
 * as they do for the page. `@lairport/core/react` and `@lairport/core/vue` call it; without it, a
 * tab tap loads the page in full.
 *
 * It works with Inertia 2 and 3. Inertia 2 opens every Inertia page the server answers with, so there
 * your app's own error page takes the place of a native screen whose form or reload failed.
 */
export function connectRouter(router: InertiaRouter): void {
    if (typeof window === 'undefined') {
        return;
    }

    routerConnected = true;
    const shell = window as unknown as RouterWindow;
    const screen = screenRouter(router);
    // Native screens and the tab bar of a web page both visit through here. A web page has Inertia's
    // own progress bar and error dialog, so the app hears only about the visits of a screen.
    // The tab bar gives no options, and a tab switch is no step forward, so it doesn't move the page.
    let switchingTab = false;
    shell.__lairportVisit = (url, options) => {
        let told = false;
        switchingTab = options === undefined;
        screen.visit(url, {
            ...options,
            onStart: () => {
                told = screenShown();
                if (told) {
                    tellProgress('page', true);
                }
            },
            onFinish: () => {
                if (told) {
                    tellProgress('page', false);
                }
            },
            // Your app's own error page shows as any page does. Without a connection, the app's
            // script opens the offline page.
            onHttpException: ({ status, headers }) => {
                if (screenShown() && headers['x-inertia'] === undefined) {
                    tellFailure(`The visit to ${url}`, status);

                    return false;
                }
            },
        });
        switchingTab = false;
    };
    shell.__lairportPost = formSender(router, screen);
    // A native screen's pull to refresh asks for the page's props again, keeping its state. A list
    // starts again from its first page, which Inertia would otherwise add to the rows it has.
    shell.__lairportReload = (only = []) => {
        const { scrollProps = {} } = (shell.__lairportPage ?? {}) as Partial<InertiaPage>;
        const reset = only.filter((prop) => prop in scrollProps);
        screen.reload({ ...(only.length > 0 && { only }), ...(reset.length > 0 && { reset }), ...keepScreen('The reload of the page') });
    };
    // Adds the next page of a list to its rows, as Inertia's `<InfiniteScroll>` does.
    let loadingMore: { prop: string; list: string; cancel(): void } | undefined;
    // Which list the next page follows: another search can have the same next page, at another URL.
    const listOf = (page: InertiaPage | undefined, prop: string) => JSON.stringify([page?.url.split('#')[0], page?.scrollProps?.[prop]?.nextPage]);
    shell.__lairportMore = (prop) => {
        const page = shell.__lairportPage as InertiaPage | undefined;
        const scroll = page?.scrollProps?.[prop];

        if (loadingMore || !scroll || scroll.nextPage === null) {
            return;
        }

        screen.reload({
            data: { [scroll.pageName]: scroll.nextPage },
            only: [prop],
            preserveUrl: true,
            preserveErrors: true,
            headers: { 'X-Inertia-Infinite-Scroll-Merge-Intent': 'append' },
            ...keepScreen(`Loading more of ${prop}`),
            onCancelToken: ({ cancel }) => {
                loadingMore = { prop, list: listOf(page, prop), cancel };
            },
            onStart: () => {
                tellProgress('more', true);
            },
            onFinish: () => {
                loadingMore = undefined;
                tellProgress('more', false);
            },
        });
    };
    shell.__lairportToast = (text) => toastInPage(text, 3.5);
    shell.__lairportHeaderAction = (id) => {
        const item = headerItems.get(id);

        if (!item || item.disabled) {
            return;
        }

        if (item.href !== undefined) {
            router.visit(item.href);
        } else {
            item.onClick?.();
        }
    };
    // Only a visit that opens a page for the user counts, not a prefetch, a form, or a reload.
    router.on('before', (event) => {
        const { url, method, replace, only, except, async, prefetch, viewTransition } = event.detail.visit;

        if (method !== 'get' || prefetch || async || only?.length || except?.length) {
            return;
        }

        const animate = !switchingTab && !replace && !viewTransition && url.pathname !== window.location.pathname;
        tellApp('plugin:lairport|visiting', { url: url.href, animate });
    });
    // The page object before the one in `__lairportPage`.
    let pageBefore: InertiaPage | undefined;
    // `navigate` is each new page, `success` also a form that comes back to the same URL, and
    // `error` a form that comes back with validation errors, which Inertia 2 sends without the page.
    // The app reads the page object itself only for a native screen.
    // The app forgets the native pages it kept for offline once their user is gone, as they show that
    // user's data. `userChanged` says once that a user left or another took over. `signedOut` says
    // that the shared `auth.user` is empty, as after logging out. The app then deletes a user's
    // pages, and keeps a guest's own.
    const changed = (page: InertiaPage, userChanged = false) => {
        const last = shell.__lairportPage as InertiaPage | undefined;

        if (page !== last) {
            pageBefore = last;
        }

        shell.__lairportPage = page;

        // A reload, a form or a search can start the list again while more of it loads. Those rows
        // would then follow the wrong page, so their answer is dropped.
        if (loadingMore && listOf(page, loadingMore.prop) !== loadingMore.list) {
            loadingMore.cancel();
        }

        tellPage(page, userChanged);
        // `navigate` is not fired for a visit with `replace`. Before 2.2.19, Inertia for React fires it
        // while the last page still shows, and then the items go out when the new one has rendered.
        const rendered = headers.at(-1)?.page;

        if (rendered === undefined || rendered.split('#')[0] === page.url.split('#')[0]) {
            sendHeaderItems();
        }
    };
    // The visits that run now, by their ID. Inertia 2 gives them none.
    const visits = new Map<string | InertiaVisit, InertiaVisit>();
    // The page of the answer that is about to show, which the `error` event of Inertia 2 lacks, and
    // the visit it answers.
    let arriving: { page: InertiaPage; visit?: InertiaVisit } | undefined;
    let answering: InertiaVisit | undefined;
    router.on('beforeUpdate', (event) => {
        arriving = { page: event.detail.page, visit: answering };
        answering = undefined;
    });
    // The visits that an answer can belong to: one, unless Inertia is older than 2.2. By the time
    // Inertia 2 tells of a page, the reloads for its deferred props run too, and they didn't bring it.
    const answeredBy = (page?: InertiaPage, visitId?: string): InertiaVisit[] => {
        const visit = visitId === undefined ? arriving?.visit : visits.get(visitId);

        if (visit || visitId !== undefined) {
            return visit ? [visit] : [];
        }

        const deferred = Object.values(page?.deferredProps ?? {}).map(String);

        return [...visits.values()].filter(({ only = [] }) => !deferred.includes(String(only)));
    };
    // The forms that no page object has answered yet. When an answer can belong to one of several
    // visits, a form still counts as unanswered, so offline requests wait for one more page.
    const unanswered = new Set<string | InertiaVisit>();
    // Reads the user from an answer, unless it's a partial one that left the user out. Inertia fills
    // such a page up with the props it had, which after going back can name a user who has left.
    const readAnswer = (page: InertiaPage | undefined, visitId?: string) => {
        const sources = answeredBy(page, visitId);
        arriving = undefined;

        if (sources.length === 1) {
            unanswered.delete(sources[0].id ?? sources[0]);
        }

        if (!page) {
            return false;
        }

        const names = (props: string[]) => props.some((prop) => ['auth', 'auth.user', 'auth.user.id'].includes(prop));
        const asksUser = ({ only = [], except = [] }: InertiaVisit) => (only.length === 0 || names(only)) && !names(except);
        const asked = sources.every(asksUser);

        // The server can still send the user, such as with the login page after the session ended.
        const last = page === shell.__lairportPage ? pageBefore : (shell.__lairportPage as InertiaPage | undefined);
        const sent = last !== undefined && JSON.stringify(sharedUser(page)) !== JSON.stringify(sharedUser(last));

        return (asked || sent) && readPageUser(sharedUser(page));
    };
    router.on('navigate', (event) => {
        const { page } = event.detail;
        // Inertia 2 gives no type.
        const { type = loadedByGoingBack() ? 'history' : undefined } = event.detail;
        let userChanged = false;

        // Going back shows an old page object, which can name a user who has left. So only the first
        // page counts here, and later ones when `success` or `error` says the server sent them.
        if (pageUser === undefined) {
            const [known] = type === 'history' ? [savedPageUser(), guessedUser].filter((user) => user !== undefined) : [];
            userChanged = readPageUser(known === undefined ? sharedUser(page) : known);
        }

        changed(page, userChanged);
    });
    // `router.replace()` changes the page without the server, and fires only this.
    router.on('clientVisit', () => sendHeaderItems());
    // The app dropped the buttons when it left the page, and Inertia says nothing when WebKit takes
    // the page back from its cache.
    window.addEventListener?.('pageshow', (event) => {
        if (event.persisted) {
            sendHeaderItems(true);
        }
    });
    router.on('success', (event) => {
        const { page, visitId } = event.detail;
        changed(page, readAnswer(page, visitId));
    });
    router.on('error', (event) => {
        const answer = event.detail.page ?? arriving?.page;
        const userChanged = readAnswer(answer, event.detail.visitId);
        const last = shell.__lairportPage as InertiaPage | undefined;
        const page = answer ?? (last && { ...last, props: { ...last.props, errors: event.detail.errors } });
        if (page) {
            changed(page, userChanged);
        }
    });
    // A form may log a user in or out, and the cookie changes before the page does, so offline
    // requests wait for it. After a form that brought no page object, such as one that was cut off
    // or answered with `Inertia::location`, only the next page says who is signed in.
    router.on('start', (event) => {
        const { visit } = event.detail;
        visits.set(visit.id ?? visit, visit);

        if (visit.id === undefined) {
            const { onBeforeUpdate } = visit;
            visit.onBeforeUpdate = (page) => {
                answering = visit;

                return onBeforeUpdate?.(page);
            };
        }

        if (visit.method !== 'get') {
            loginsRunning++;
            unanswered.add(visit.id ?? visit);
        }
    });
    router.on('networkError', (event) => noteLostVisit(event.detail.error));
    // The name of the same event in Inertia 2.
    router.on('exception', (event) => noteLostVisit(event.detail.exception));
    router.on('finish', (event) => {
        const { visit } = event.detail;
        const { method, cancelled, interrupted } = visit;
        const lost = visitLost;
        visitLost = false;
        visits.delete(visit.id ?? visit);

        // The page of its answer never showed, such as when its code failed to load.
        if (arriving?.visit === visit) {
            arriving = undefined;
        }

        if (method !== 'get') {
            loginsRunning = Math.max(0, loginsRunning - 1);
            const noPage = unanswered.delete(visit.id ?? visit) && !lost;
            awaitingUser ||= noPage || Boolean(cancelled || interrupted);
            resumeSync();
        }
    });

    // A browser keeps Inertia's own Back.
    if (native.isNative()) {
        refreshAfterForms(router, screen);
    }

    if (typeof document === 'undefined' || document.readyState === 'complete') {
        guessOwner();
    } else {
        window.addEventListener?.('load', () => guessOwner(), { once: true });
    }

    startSyncing().catch(() => {});
}

/** A newer version of the desktop app, which `native.updates.check` found. */
export interface AppUpdate {
    /** The new version, such as `1.1.0`. */
    version: string;
    /** The release's notes, or `null` when it has none. */
    notes: string | null;
    /**
     * Downloads the update, checks its signature, and installs it. On Windows the installer closes
     * the app and opens the new one. On macOS and Linux the new version runs from the next start,
     * such as after `native.process.restart()`.
     */
    install(onProgress?: (progress: TransferProgress) => void): Promise<void>;
}

/** How long a check for an update waits for your server, in milliseconds. The download has no limit. */
const UPDATE_CHECK_TIMEOUT = 30_000;

/** What the updater reports as it downloads. It gives the size of each chunk, not the sum. */
interface UpdateMessage {
    event?: 'Started' | 'Progress' | 'Finished';
    data?: { contentLength?: number | null; chunkLength?: number };
}

/**
 * Updates for the desktop app, from the address in your app's `[updater]` settings. Phones get
 * theirs from the App Store and Google Play.
 *
 * ```ts
 * const update = native.supports('updater') ? await native.updates.check() : null;
 *
 * if (update && (await native.dialog.confirm(`Install version ${update.version}?`))) {
 *     await update.install(({ loaded, total }) => setProgress(total ? loaded / total : null));
 * }
 * ```
 *
 * Needs `updater = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const updates = {
    /** The update waiting for this app, or `null` when it has the newest version. Rejects when your server doesn't answer. */
    async check(): Promise<AppUpdate | null> {
        if (!native.isDesktop()) {
            throw needsApp('updates.check', 'updater', 'desktop app');
        }

        const found = await call<{ rid: number; version: string; body: string | null } | null>('plugin:updater|check', {
            timeout: UPDATE_CHECK_TIMEOUT,
        });

        if (!found) {
            return null;
        }

        return {
            version: found.version,
            notes: found.body ?? null,

            async install(onProgress?: (progress: TransferProgress) => void): Promise<void> {
                let loaded = 0;
                let total: number | null = null;
                const onEvent = channel((raw) => {
                    const { event, data } = (raw ?? {}) as UpdateMessage;

                    if (event === 'Started') {
                        total = data?.contentLength || null;
                    } else if (event === 'Progress') {
                        loaded += data?.chunkLength ?? 0;
                        onProgress?.({ loaded, total });
                    }
                });

                await call('plugin:updater|download_and_install', { rid: found.rid, onEvent });
            },
        };
    },
};

/** The levels of Tauri's log plugin, and where each goes without it. */
const LOG_LEVELS = {
    trace: { level: 1, print: 'debug' },
    debug: { level: 2, print: 'debug' },
    info: { level: 3, print: 'info' },
    warn: { level: 4, print: 'warn' },
    error: { level: 5, print: 'error' },
} as const;

/** Writes to the app's log, or to the console where there is none. A log line must not break the page. */
async function writeLog(name: keyof typeof LOG_LEVELS, message: string): Promise<void> {
    const { level, print } = LOG_LEVELS[name];

    if (internals()) {
        try {
            await call('plugin:log|log', { level, message });

            return;
        } catch {
            // The console still has it.
        }
    }

    console[print](message);
}

/**
 * The app's log, which keeps what your pages report on the user's device, beside what the app
 * itself logs. Never rejects, so you don't have to wait for it.
 *
 * ```ts
 * native.log.info('Synced 12 receipts.');
 * ```
 *
 * Needs `log = true` under [plugins]. In a browser, and in an app without the plugin, it writes to
 * the console.
 */
const log = {
    /** The finest detail, such as each step of a sync. */
    async trace(message: string): Promise<void> {
        await writeLog('trace', message);
    },

    /** Something that helps while you look for a fault. */
    async debug(message: string): Promise<void> {
        await writeLog('debug', message);
    },

    /** Something worth knowing later, such as a finished sync. */
    async info(message: string): Promise<void> {
        await writeLog('info', message);
    },

    /** Something that went wrong, but that the page got past. */
    async warn(message: string): Promise<void> {
        await writeLog('warn', message);
    },

    /** Something that failed. */
    async error(message: string): Promise<void> {
        await writeLog('error', message);
    },
};

/** One record on an NFC tag. */
export interface NfcRecord {
    /** The text, when it is a text record. */
    text?: string;
    /** The address, when it is a link. */
    url?: string;
    /** The record's content as the tag keeps it, for any other kind. */
    bytes: Uint8Array;
}

/** A tag that `native.nfc.scan` read. */
export interface NfcTag {
    /** The tag's own number in hexadecimal, such as `04a2ff1b`, or `null` when it gives none. Some tags give a new one each time. */
    id: string | null;
    /** What the phone calls this kind of tag: `['MiFare']` on iOS, or a list such as `['android.nfc.tech.NfcA']` on Android. */
    kind: string[];
    /** What is written on the tag. Empty for a blank one. */
    records: NfcRecord[];
}

/** What `native.nfc.write` puts on a tag. */
export type NewNfcRecord = { text: string } | { url: string };

/** The types of a text and a link record: the letters T and U. */
const [NFC_TEXT, NFC_URL] = [0x54, 0x55];

/** The starts of an address that a link record keeps as one byte: their places in this list. */
const URL_STARTS = [
    '',
    'http://www.',
    'https://www.',
    'http://',
    'https://',
    'tel:',
    'mailto:',
    'ftp://anonymous:anonymous@',
    'ftp://ftp.',
    'ftps://',
    'sftp://',
    'smb://',
    'nfs://',
    'ftp://',
    'dav://',
    'news:',
    'telnet://',
    'imap:',
    'rtsp://',
    'urn:',
    'pop:',
    'sip:',
    'sips:',
    'tftp:',
    'btspp://',
    'btl2cap://',
    'btgoep://',
    'tcpobex://',
    'irdaobex://',
    'file://',
    'urn:epc:id:',
    'urn:epc:tag:',
    'urn:epc:pat:',
    'urn:epc:raw:',
    'urn:epc:',
    'urn:nfc:',
];

/** A record as the plugin sends it. Android's bytes run from -128 to 127. */
interface RawNfcRecord {
    /** How to read `kind`: 1 for the types of the NFC Forum, 3 when `kind` is itself an address. */
    tnf: number;
    kind: number[];
    payload: number[];
}

/** A tag as the plugin sends it. iOS leaves out the ID of some. */
interface RawNfcTag {
    id?: number[];
    kind?: string[];
    records: RawNfcRecord[];
}

function readRecord({ tnf, kind, payload }: RawNfcRecord): NfcRecord {
    const bytes = Uint8Array.from(payload);

    if (tnf === 3) {
        return { url: new TextDecoder().decode(Uint8Array.from(kind)), bytes };
    }

    if (tnf !== 1 || kind.length !== 1 || bytes.length === 0) {
        return { bytes };
    }

    if (kind[0] === NFC_URL) {
        return { url: (URL_STARTS[bytes[0]] ?? '') + new TextDecoder().decode(bytes.subarray(1)), bytes };
    }

    if (kind[0] === NFC_TEXT) {
        // The first byte has the length of the language code, and whether the text is UTF-16.
        const text = bytes.subarray(1 + (bytes[0] & 0x3f));
        const littleEndian = text[0] === 0xff && text[1] === 0xfe;
        const encoding = bytes[0] & 0x80 ? (littleEndian ? 'utf-16le' : 'utf-16be') : 'utf-8';

        return { text: new TextDecoder(encoding).decode(text), bytes };
    }

    return { bytes };
}

function writtenRecord(record: NewNfcRecord) {
    const encode = (text: string) => Array.from(new TextEncoder().encode(text));

    if ('text' in record) {
        return { format: 1, kind: [NFC_TEXT], id: [], payload: [2, ...encode(`en${record.text}`)] };
    }

    const start = URL_STARTS.reduce((longest, next) => (record.url.startsWith(next) && next.length > longest.length ? next : longest));

    return { format: 1, kind: [NFC_URL], id: [], payload: [URL_STARTS.indexOf(start), ...encode(record.url.slice(start.length))] };
}

/**
 * NFC tags, on phones. iOS shows its own sheet while it waits for a tag. Android shows nothing, so
 * have your page ask for the tag.
 *
 * ```ts
 * if (await native.nfc.available()) {
 *     const { records } = await native.nfc.scan({ message: 'Hold your phone to the pump.' });
 *     const url = records.find((record) => record.url)?.url;
 * }
 * ```
 *
 * Needs `nfc = true` under [plugins] and `permissions.nfc`. In a browser and the desktop app,
 * `scan` and `write` throw an `UnsupportedError`.
 */
const nfc = {
    /** Whether this phone can read tags now. `false` without NFC, while it is off in Android's settings, and outside the phone app. */
    async available(): Promise<boolean> {
        try {
            return (await callPhone<{ available: boolean }>('plugin:nfc|is_available'))?.available ?? false;
        } catch {
            return false;
        }
    },

    /**
     * Waits for a tag and reads it. `message` is what the sheet on iOS says. An iPhone finds tags
     * that are formatted for records (NDEF), blank ones too, and Android finds every tag. Rejects
     * when the user closes the sheet, or NFC is off.
     */
    async scan(options: { message?: string } = {}): Promise<NfcTag> {
        if (!phone()) {
            throw needsApp('nfc.scan', 'nfc', 'phone app');
        }

        // Android never matches `ndef` without a filter, and iOS skips some tags with `tag`.
        const kind = native.platform() === 'android' ? { tag: {} } : { ndef: {} };
        const tag = (await call<RawNfcTag>('plugin:nfc|scan', { kind, message: options.message })) as RawNfcTag;
        const id = Array.from(Uint8Array.from(tag.id ?? []), (byte) => byte.toString(16).padStart(2, '0')).join('');

        return { id: id || null, kind: tag.kind ?? [], records: tag.records.map(readRecord) };
    },

    /** Waits for a tag and writes `records` on it, in place of what it had. Rejects when the tag is read-only or too small. */
    async write(records: NewNfcRecord[]): Promise<void> {
        if (!records.length || !records.every((record) => 'text' in record || 'url' in record)) {
            throw new Error(
                "Pass at least one record to write, each like `{ text: 'Pump 7' }` or `{ url: 'https://acme.com/pumps/7' }`.",
            );
        }

        if (!phone()) {
            throw needsApp('nfc.write', 'nfc', 'phone app');
        }

        // By itself, a write on Android stays armed, and puts the same records on every later tag.
        if (native.platform() === 'android') {
            await call('plugin:nfc|scan', { kind: { tag: {} }, keepSessionAlive: true });
        }

        await call('plugin:nfc|write', { records: records.map(writtenRecord) });
    },
};

/*
 * `httpBody`, `httpResponse`, and `http.fetch` come from the guest code of tauri-plugin-http
 * 2.10.0, with changes. The MIT text is in this package's LICENSE.
 *
 * Copyright 2019-2023 Tauri Programme within The Commons Conservancy
 * SPDX-License-Identifier: Apache-2.0
 * SPDX-License-Identifier: MIT
 */

/** What the app says of an answer, before its body. */
interface HttpAnswer {
    status: number;
    statusText: string;
    /** The address that answered, after any redirects. */
    url: string;
    headers: [string, string][];
    /** The app's number for the body. */
    rid: number;
}

/** Ends the connection behind each body that the page dropped without reading it to the end. */
const unreadBodies =
    typeof FinalizationRegistry !== 'undefined' && typeof WeakRef !== 'undefined'
        ? new FinalizationRegistry<() => Promise<void>>((drop) => void drop())
        : undefined;

/** Why `signal` was aborted. Safari before 15.4 doesn't say. */
function abortReason(signal: AbortSignal): unknown {
    return signal.reason ?? new DOMException('The request was aborted.', 'AbortError');
}

function throwIfAborted(signal?: AbortSignal): void {
    if (signal?.aborted) {
        throw abortReason(signal);
    }
}

/** The body the app holds as `rid`, read a part at a time as the page asks for it. */
function httpBody(rid: number, signal?: AbortSignal): ReadableStream<Uint8Array<ArrayBuffer>> {
    // Held weakly, or a signal that lives on would keep a body the page dropped.
    let body: { deref(): ReadableStreamDefaultController | undefined } | undefined;
    let ended = false;
    const token = {};

    const end = () => {
        ended = true;
        unreadBodies?.unregister(token);
        signal?.removeEventListener('abort', abort);
    };
    const drop = async () => {
        if (!ended) {
            end();
            await call('plugin:http|fetch_cancel_body', { rid }).catch(() => {});
        }
    };
    const abort = () => {
        body?.deref()?.error(abortReason(signal as AbortSignal));
        void drop();
    };

    const source: UnderlyingDefaultSource<Uint8Array<ArrayBuffer>> = {
        start(controller) {
            body = unreadBodies ? new WeakRef(controller) : { deref: () => controller };
            signal?.addEventListener('abort', abort, { once: true });
        },
        async pull(controller) {
            try {
                const part = new Uint8Array((await call<ArrayBuffer | number[]>('plugin:http|fetch_read_body', { rid })) as ArrayBuffer);

                if (ended) {
                    return;
                }

                // The last byte says whether this is the end, which has no bytes of its own.
                if (part[part.length - 1] === 1) {
                    end();
                    controller.close();
                } else {
                    controller.enqueue(part.slice(0, -1));
                }
            } catch (error) {
                if (!ended) {
                    controller.error(error);
                    void drop();
                }
            }
        },
        cancel: drop,
    };

    unreadBodies?.register(source, drop, token);

    return new ReadableStream(source);
}

/** `response` with what its constructor can't set: the address, and every header the server sent. */
function httpResponse(response: Response, url: string, headers: [string, string][]): Response {
    return Object.defineProperties(response, {
        url: { value: url },
        headers: { value: new Headers(headers) },
        clone: {
            value(this: Response) {
                return httpResponse(Response.prototype.clone.call(this), url, headers);
            },
        },
    });
}

/**
 * Requests that the app sends itself, so a server needs no CORS headers to answer your page. The
 * app reaches your own server and the `hosts` under [network] in lairport.toml, and no other.
 * Every script on your pages can reach them too.
 *
 * ```ts
 * const response = await native.http.fetch('https://api.acme.com/reports', { signal });
 * const reports = await response.json();
 * ```
 *
 * Needs `http = true` under [plugins]. In a browser it is `window.fetch`, where CORS applies.
 */
const http = {
    /**
     * Works as `window.fetch` does, and resolves a `Response` whose body arrives as the server
     * sends it. An abort through `signal` rejects with the signal's reason.
     *
     * The app has its own cookies, so a request to your server is not signed in as the page is. Use
     * `fetch` or Inertia for your own routes. It follows redirects to allowed hosts, whatever
     * `init.redirect` says.
     */
    async fetch(url: string | URL, init?: RequestInit): Promise<Response> {
        if (!internals()) {
            return fetch(url, init);
        }

        const signal = init?.signal ?? undefined;
        const request = new Request(url, init);
        const headers = new Headers(init?.headers);
        // What the page adds by itself, such as the content type of a form.
        request.headers.forEach((value, name) => {
            if (!headers.has(name)) {
                headers.set(name, value);
            }
        });
        const body = new Uint8Array(await request.arrayBuffer());

        if (signal?.aborted) {
            throw abortReason(signal);
        }

        // Nothing else of `init`. The app refuses `proxy` and `danger`, which could leave the allowed hosts.
        const config = { method: request.method, url: request.url, headers: [...headers.entries()] };
        const rid = (await call<number>('plugin:http|fetch', body, {
            'client-config': encodeURIComponent(JSON.stringify(config)),
        })) as number;
        const cancel = () => void call('plugin:http|fetch_cancel', { rid }).catch(() => {});

        if (signal?.aborted) {
            cancel();
            throw abortReason(signal);
        }

        signal?.addEventListener('abort', cancel, { once: true });
        let answer: HttpAnswer;

        try {
            answer = (await call<HttpAnswer>('plugin:http|fetch_send', { rid })) as HttpAnswer;
        } catch (error) {
            throw signal?.aborted ? abortReason(signal) : error;
        } finally {
            signal?.removeEventListener('abort', cancel);
        }

        // Aborted just as the answer came, and cancelled by the listener.
        if (signal?.aborted) {
            throw abortReason(signal);
        }

        const { status, statusText } = answer;
        const empty = request.method === 'HEAD' || [204, 205, 304].includes(status);

        return httpResponse(new Response(empty ? null : httpBody(answer.rid, signal), { status, statusText }), answer.url, answer.headers);
    },
};

/** How a `NativeWebSocket` closed, with the codes of a browser's `CloseEvent`. */
export interface SocketClosed {
    /** The server's code, such as `1000`, `1005` when it gave none, or `1006` when the connection broke. */
    code: number;
    /** The server's reason, or what broke the connection. Often empty. */
    reason: string;
}

/** A connection that `native.websocket.connect` opened. */
export interface NativeWebSocket {
    /** Sends text, or bytes. Rejects once the socket is closed. */
    send(message: string | Uint8Array): Promise<void>;
    /**
     * Calls `callback` with each message, text or bytes, and returns a function that stops it.
     * Messages that arrive before the first callback wait for it.
     */
    onMessage(callback: (message: string | Uint8Array) => void): () => void;
    /**
     * Calls `callback` when the socket closes, by either side or because the connection broke.
     * After `close()` it waits 3 seconds at most for the server's answer, then says `1006`. Connect
     * again there. Returns a function that stops it.
     */
    onClose(callback: (closed: SocketClosed) => void): () => void;
    /** Closes the socket. Does nothing once it is closed. */
    close(): Promise<void>;
}

/** Callbacks of the page, and what to tell them. What comes before the first callback waits for it. */
function audience<T>(): { tell(value: T): void; listen(callback: (value: T) => void): () => void } {
    const callbacks = new Set<(value: T) => void>();
    let early: T[] | undefined = [];

    const tell = (value: T) => {
        if (early) {
            early.push(value);

            return;
        }

        callEach(callbacks, value);
    };

    return {
        tell,
        listen(callback) {
            // Its own function, so a callback added twice is called twice, and stops one at a time.
            const hear = (value: T) => callback(value);
            callbacks.add(hear);
            // Later, so the page has the function that stops it before the first call.
            queueMicrotask(() => {
                const waiting = early ?? [];
                early = undefined;
                waiting.forEach(tell);
            });

            return () => void callbacks.delete(hear);
        },
    };
}

/**
 * A channel that keeps the order in which the app sent its messages. Tauri sends a long one another
 * way, so a short one may overtake it. Calls `ended` when the app sends no more.
 */
function orderedChannel(hear: (message: unknown) => void, ended: () => void): { argument: string; forget(): void } {
    const tauri = internals() as TauriInternals & { transformCallback(callback: (raw: unknown) => void): number };
    const waiting = new Map<number, ChannelMessage>();
    let next = 0;

    const id = tauri.transformCallback((raw) => {
        const arrived = raw as ChannelMessage & { index: number };
        waiting.set(arrived.index, arrived);

        for (let message = waiting.get(next); message; message = waiting.get(next)) {
            waiting.delete(next);
            next += 1;

            if (message.end) {
                forget();
                ended();
            } else {
                hear(message.message);
            }
        }
    });
    const forget = () => tauri.unregisterCallback?.(id);

    return { argument: `__CHANNEL__:${id}`, forget };
}

/** How long `close()` waits for the server's answer. The plugin itself waits for as long as the connection lives. */
const SOCKET_CLOSE_MS = 3000;

/** What the websocket plugin sends the page: a message, or text that says what broke the connection. */
type SocketMessage =
    | string
    | { type: 'Text'; data: string }
    | { type: 'Binary' | 'Ping' | 'Pong'; data: number[] }
    | { type: 'Close'; data: SocketClosed | null };

/**
 * WebSockets that the app opens itself, for a server that needs headers a browser can't send. The
 * app reaches your own server and the `hosts` under [network] in lairport.toml, and no other.
 * Every script on your pages can reach them too.
 *
 * ```ts
 * const socket = await native.websocket.connect('wss://ws.acme.com', { headers: { Authorization: `Bearer ${token}` } });
 *
 * socket.onMessage((message) => console.log(message));
 * await socket.send('Hello');
 * ```
 *
 * Needs `websocket = true` under [plugins]. In a browser it throws an `UnsupportedError`: use
 * `new WebSocket(url)` there.
 */
const websocket = {
    /** Opens a connection to `url`, and resolves once the server accepts it. Close it when your page is done with it. */
    async connect(url: string | URL, options: { headers?: HeadersInit } = {}): Promise<NativeWebSocket> {
        if (!internals()) {
            throw new UnsupportedError(
                '`native.websocket.connect` needs the app. In a browser, use `new WebSocket(url)`.',
                'websocket',
                'websocket',
            );
        }

        const messages = audience<string | Uint8Array>();
        const closes = audience<SocketClosed>();
        let closing = false;
        let closed = false;
        let deadline: ReturnType<typeof setTimeout> | undefined;

        const close = (how: SocketClosed) => {
            if (!closed) {
                closed = true;
                clearTimeout(deadline);
                closes.tell(how);
            }
        };
        const hear = (raw: unknown) => {
            const message = raw as SocketMessage;

            // The connection may outlive a close() that the server didn't answer.
            if (closed) {
                return;
            }

            if (typeof message === 'string') {
                close({ code: 1006, reason: message });
            } else if (message.type === 'Text') {
                messages.tell(message.data);
            } else if (message.type === 'Binary') {
                messages.tell(new Uint8Array(message.data));
            } else if (message.type === 'Close') {
                close(message.data ?? { code: 1005, reason: '' });
            }
        };
        const channel = orderedChannel(hear, () => close({ code: 1006, reason: '' }));
        let id: number;

        try {
            id = (await call<number>('plugin:websocket|connect', {
                url: String(url),
                onMessage: channel.argument,
                ...(options.headers && { config: { headers: [...new Headers(options.headers).entries()] } }),
            })) as number;
        } catch (error) {
            channel.forget();

            throw error;
        }

        return {
            async send(message) {
                if (closing || closed) {
                    throw new NativeError('This socket is closed. Open a new one with `native.websocket.connect`.', 'closed', 'websocket');
                }

                await call('plugin:websocket|send', {
                    id,
                    message: typeof message === 'string' ? { type: 'Text', data: message } : { type: 'Binary', data: Array.from(message) },
                });
            },

            onMessage: messages.listen,
            onClose: closes.listen,

            async close() {
                if (closing || closed) {
                    return;
                }

                closing = true;
                await new Promise<void>((resolve) => {
                    deadline = setTimeout(() => {
                        close({ code: 1006, reason: '' });
                        resolve();
                    }, SOCKET_CLOSE_MS);

                    // Fails when the connection is already gone, which is what the page wants.
                    call('plugin:websocket|send', {
                        id,
                        message: { type: 'Close', data: { code: 1000, reason: 'Disconnected by client' } },
                    }).then(
                        () => resolve(),
                        () => resolve(),
                    );
                });
            },
        };
    },
};

/** Calls a plugin that only the desktop app has, for `native.<method>`. */
async function callDesktop<T>(method: string, plugin: string, command: string, args?: Record<string, unknown>): Promise<T> {
    if (!native.isDesktop()) {
        throw needsApp(method, plugin, 'desktop app');
    }

    return (await call<T>(command, args)) as T;
}

/**
 * Opens the desktop app when the user logs in to the computer. Ask the user first.
 *
 * Needs `autostart = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const autostart = {
    /** Opens the app at each login from now on. */
    async enable(): Promise<void> {
        await callDesktop('autostart.enable', 'autostart', 'plugin:autostart|enable');
    },

    /** Stops opening the app at login. */
    async disable(): Promise<void> {
        await callDesktop('autostart.disable', 'autostart', 'plugin:autostart|disable');
    },

    /** Whether the app opens at login. */
    async enabled(): Promise<boolean> {
        return callDesktop('autostart.enabled', 'autostart', 'plugin:autostart|is_enabled');
    },
};

/**
 * Quits or restarts the desktop app.
 *
 * Needs `process = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const appProcess = {
    /** Quits the app. Save the user's work first, since the page gets no warning. */
    async exit(): Promise<void> {
        await callDesktop('process.exit', 'process', 'plugin:process|exit', { code: 0 });
    },

    /** Closes the app and opens it again, such as after `native.updates` installed a new version. */
    async restart(): Promise<void> {
        await callDesktop('process.restart', 'process', 'plugin:process|restart');
    },
};

/** The places for `native.window.moveTo`, in the order of the positioner plugin's numbers. */
const WINDOW_POSITIONS = [
    'top-left',
    'top-right',
    'bottom-left',
    'bottom-right',
    'top-center',
    'bottom-center',
    'left-center',
    'right-center',
    'center',
] as const;

/** A place on the screen for the desktop app's window. */
export type WindowPosition = (typeof WINDOW_POSITIONS)[number];

/**
 * The desktop app's window.
 *
 * Needs `positioner = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const appWindow = {
    /** Moves the window to a corner, an edge, or the center of the screen it is on. */
    async moveTo(position: WindowPosition): Promise<void> {
        const number = WINDOW_POSITIONS.indexOf(position);

        if (number === -1) {
            const names = WINDOW_POSITIONS.map((name) => `\`${name}\``);

            throw new Error(`The window has no place \`${position}\`. Use ${names.slice(0, -1).join(', ')}, or ${names.at(-1)}.`);
        }

        await callDesktop('window.moveTo', 'positioner', 'plugin:positioner|move_window', { position: number });
    },
};

/** The argument `lairport sync` adds, as Windows and Linux open the app with a deep link as one. */
const DEEP_LINK_ARGUMENT = 'deep-link';

/**
 * The arguments the desktop app was opened with, from `[[cli.args]]` in lairport.toml.
 *
 * Needs `cli = true` under [plugins]. On a phone and in a browser it throws an `UnsupportedError`.
 */
const cli = {
    /**
     * Each argument by its name: its value, a list for one that may repeat, or whether a flag was
     * given. An argument with a value that wasn't given is left out, and so is a deep link,
     * whose page the app opens itself. Rejects when the app was
     * opened with an argument it doesn't know.
     *
     * ```ts
     * const { open } = await native.cli.matches();
     * ```
     */
    async matches(): Promise<Record<string, string | string[] | boolean>> {
        const { args } = await callDesktop<{ args: Record<string, { value: string | string[] | boolean | null }> }>(
            'cli.matches',
            'cli',
            'plugin:cli|cli_matches',
        );

        return Object.fromEntries(
            Object.entries(args).flatMap(([name, { value }]) => (value === null || name === DEEP_LINK_ARGUMENT ? [] : [[name, value]])),
        );
    },
};

/** What a command that `native.shell.run` ran left behind. */
export interface ShellOutput {
    /** The exit code, where `0` means it worked. `null` when a signal ended the command. */
    code: number | null;
    stdout: string;
    stderr: string;
}

/**
 * The programs that `[shell.commands]` in lairport.toml names, on the desktop. Pages can run no
 * other, but every script on your pages can run these.
 *
 * Needs `shell = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const shell = {
    /**
     * Runs the command called `name` and waits for it to end. `args` has a value for each of the
     * command's `args`, in order. Rejects when one doesn't match its pattern. A command that fails
     * still resolves, so check `code`. Output is read as UTF-8, with `\uFFFD` for bytes that aren't.
     *
     * ```ts
     * const { code, stderr } = await native.shell.run('convert', ['-i', 'holiday.mov']);
     * ```
     */
    async run(name: string, args: string[] = []): Promise<ShellOutput> {
        // Without an encoding, one byte that isn't UTF-8 rejects a command that already ran. The app
        // refuses every other option, even as null.
        const { code, stdout, stderr } = await callDesktop<ShellOutput>('shell.run', 'shell', 'plugin:shell|execute', {
            program: name,
            args,
            options: { encoding: 'utf-8' },
        });

        return { code, stdout, stderr };
    },
};

/** A shortcut of this page, with everything that hears it. */
interface PageShortcut {
    /** As the page wrote it first. */
    shortcut: string;
    callbacks: Set<() => void>;
    ready: Promise<void>;
}

/** This page's shortcuts, by their `shortcutKey`. */
const pageShortcuts = new Map<string, PageShortcut>();

/** The app's other names for a modifier or a key. */
const SHORTCUT_ALIASES: Record<string, string> = {
    CTRL: 'CONTROL',
    OPTION: 'ALT',
    CMD: 'SUPER',
    COMMAND: 'SUPER',
    ESC: 'ESCAPE',
    PAUSEBREAK: 'PAUSE',
    MEDIATRACKPREVIOUS: 'MEDIATRACKPREV',
    NUMPADPLUS: 'NUMPADADD',
    '`': 'BACKQUOTE',
    '\\': 'BACKSLASH',
    '[': 'BRACKETLEFT',
    ']': 'BRACKETRIGHT',
    ',': 'COMMA',
    '=': 'EQUAL',
    '-': 'MINUS',
    '.': 'PERIOD',
    "'": 'QUOTE',
    ';': 'SEMICOLON',
    '/': 'SLASH',
};

/** One text for every way to write a shortcut, as the app takes `Ctrl+Shift+K` and `shift+control+KeyK` for the same. */
function shortcutKey(shortcut: string): string {
    const parts = shortcut.split('+').map((part) => {
        const name = part
            .trim()
            .toUpperCase()
            .replace(/^(COMMAND|CMD)OR(CONTROL|CTRL)$/, native.platform() === 'macos' ? 'SUPER' : 'CONTROL')
            .replace(/^KEY(?=[A-Z]$)|^DIGIT(?=\d$)|^ARROW(?=(UP|DOWN|LEFT|RIGHT)$)|^AUDIO(?=VOLUME)/, '')
            .replace(/^NUM(?!PAD|LOCK)/, 'NUMPAD');

        return Object.prototype.hasOwnProperty.call(SHORTCUT_ALIASES, name) ? SHORTCUT_ALIASES[name] : name;
    });
    const key = parts.pop();

    return [...new Set(parts)].sort().concat(key ?? '').join('+');
}

/** The last change to the app's shortcuts. The next waits for it, so they apply in order. */
let shortcutChange: Promise<unknown> = Promise.resolve();

function changeShortcuts(change: () => Promise<void>): Promise<void> {
    const changed = shortcutChange.then(change);
    shortcutChange = changed.catch(() => {});

    return changed;
}

/** Has the app call `callbacks` at each press of `shortcut`. */
async function claimShortcut(shortcut: string, callbacks: Set<() => void>): Promise<void> {
    // The app keeps the shortcuts of a page that loaded again, and would refuse to add them twice.
    if (await call<boolean>('plugin:global-shortcut|is_registered', { shortcut })) {
        await call('plugin:global-shortcut|unregister', { shortcuts: [shortcut] });
    }

    const handler = channel((event) => {
        if ((event as { state?: string } | undefined)?.state === 'Pressed') {
            callEach(callbacks, undefined);
        }
    });
    await call('plugin:global-shortcut|register', { shortcuts: [shortcut], handler });
}

let releasesShortcuts = false;

/** Gives the page's shortcuts back when it goes away, as the app would keep them from every other app. */
function releaseShortcutsWithPage(): void {
    if (releasesShortcuts) {
        return;
    }

    releasesShortcuts = true;
    window.addEventListener?.('pagehide', () => {
        // Sent at once, as a page that goes away gets no answers to wait for. One call each, as
        // Windows stops at the first shortcut it doesn't have.
        for (const { shortcut } of pageShortcuts.values()) {
            call('plugin:global-shortcut|unregister', { shortcuts: [shortcut] }).catch(() => {});
        }
    });
    window.addEventListener?.('pageshow', (event) => {
        // The back button can bring the page back as it was.
        if (event.persisted) {
            for (const entry of pageShortcuts.values()) {
                entry.ready = changeShortcuts(() => claimShortcut(entry.shortcut, entry.callbacks));
                entry.ready.catch(warnOfFailure);
            }
        }
    });
}

/**
 * Keyboard shortcuts that reach the desktop app while another app is in front.
 *
 * Needs `global-shortcut = true` under [plugins]. On a phone and in a browser it throws an
 * `UnsupportedError`.
 */
const shortcuts = {
    /**
     * Calls `callback` each time the user presses `shortcut`, and resolves a function that removes
     * it. So does leaving the page with a full page load. A shortcut needs Ctrl, Alt, Cmd, or Super, or a function or media key.
     * `CommandOrControl` is Cmd on a Mac and Ctrl elsewhere. Rejects when another app has the
     * shortcut.
     *
     * ```ts
     * const stop = await native.shortcuts.register('CommandOrControl+Shift+K', () => router.visit('/search'));
     * ```
     */
    async register(shortcut: string, callback: () => void): Promise<() => void> {
        if (!native.isDesktop()) {
            throw needsApp('shortcuts.register', 'global-shortcut', 'desktop app');
        }

        releaseShortcutsWithPage();

        const key = shortcutKey(shortcut);
        let entry = pageShortcuts.get(key);

        if (!entry) {
            const callbacks = new Set<() => void>();
            entry = { shortcut, callbacks, ready: changeShortcuts(() => claimShortcut(shortcut, callbacks)) };
            pageShortcuts.set(key, entry);
        }

        const { callbacks, ready } = entry;
        // Its own function, so a callback added twice is called twice, and stops one at a time.
        const hear = () => callback();
        callbacks.add(hear);

        const forget = () => {
            if (pageShortcuts.get(key)?.callbacks === callbacks) {
                pageShortcuts.delete(key);
            }
        };

        try {
            await ready;
        } catch (error) {
            forget();

            throw error;
        }

        return () => {
            if (!callbacks.delete(hear) || callbacks.size > 0) {
                return;
            }

            forget();
            changeShortcuts(async () => {
                await call('plugin:global-shortcut|unregister', { shortcuts: [shortcut] });
            }).catch(warnOfFailure);
        };
    },
};

export const native = {
    /** Whether this page is running inside the native app, on a phone or the desktop. */
    isNative(): boolean {
        return internals() !== undefined;
    },

    /** The platform this page is running on: a phone's, the desktop app's, or `'web'` in a browser. */
    platform(): Platform {
        return native.isNative() ? nativePlatform() : 'web';
    },

    /** Whether this page is running in the desktop app on macOS, Windows, or Linux. */
    isDesktop(): boolean {
        return DESKTOPS.includes(native.platform());
    },

    /** Whether this page is running in the app on an iPhone, iPad, or Android device. */
    isMobile(): boolean {
        const platform = native.platform();

        return platform === 'ios' || platform === 'android';
    },

    /**
     * Whether the installed app has `feature`: a plugin's key under [plugins], a method of
     * `native`, or one of your own commands. Your pages change with each deploy, but an app keeps
     * the plugins it was built with, so check before you use one you added later. `false` in a
     * browser, and in an app built before Lairport 0.14, which doesn't say what it has.
     *
     * ```ts
     * native.supports('camera');
     * native.supports('gallery.save');
     * native.supports('check_amount');
     * ```
     */
    supports(feature: string): boolean {
        const { lairport, plugins = [], commands = [] } = (native.isNative() && appDetails()) || {};

        // Every app has a few plugins, so an empty list means this address may not call native code.
        if (!lairport || plugins.length === 0) {
            return false;
        }

        if (plugins.includes(feature)) {
            return true;
        }

        if (Object.prototype.hasOwnProperty.call(METHODS, feature)) {
            const { plugin, since, desktop } = METHODS[feature];

            return (
                (!plugin || [plugin].flat().some((key) => plugins.includes(key))) &&
                (!since || isAtLeast(lairport, since)) &&
                (!desktop || native.isDesktop())
            );
        }

        if (commands.includes(feature)) {
            return true;
        }

        if (!KNOWN_PLUGINS.has(feature)) {
            warnOnce(
                feature,
                `This app has no plugin, method, or command named \`${feature}\`. Pass \`native.supports()\` a key under [plugins] such as \`camera\`, a method such as \`gallery.save\`, or the name of your own command.`,
            );
        }

        return false;
    },

    /**
     * Makes the app's native header, tab bar, and status bar follow your app's own Appearance
     * setting instead of the phone's: `'light'`, `'dark'`, or `'system'` to follow the phone
     * again. The app remembers it for the next launch. Call it whenever the setting changes and
     * as each page loads. Does nothing in a browser, the desktop app, or an app without it.
     */
    async setTheme(theme: 'light' | 'dark' | 'system'): Promise<void> {
        await callExtra('plugin:lairport|set_theme', { theme });
    },

    /**
     * Shows `message` briefly without interrupting the user, such as "Receipt saved": a Snackbar
     * on Android and a banner at the top on iOS, which need no plugin. The desktop app, a
     * browser, and an app older than this command show it at the bottom of the page.
     */
    async toast(message: string, options: ToastOptions = {}): Promise<void> {
        const duration = options.duration ?? 'short';

        const inPage = () => toastInPage(message, duration === 'long' ? 3.5 : 2);

        if (native.isMobile()) {
            await orElse<void>(call('plugin:lairport|toast', { message, duration }), inPage);

            return;
        }

        inPage();
    },

    /**
     * Deletes the pages the app keeps on the phone so their native screens open without a
     * connection, those with `save_offline = true` under [[rules]] in lairport.toml. The app does
     * this by itself on a page whose shared `auth.user` is empty. If your pages don't share it,
     * call this when the user logs out. Does nothing in a browser, the desktop app, or an app
     * without it.
     */
    async forgetPages(): Promise<void> {
        forgottenPage = typeof window === 'undefined' ? undefined : (window as RouterWindow).__lairportPage;
        await callExtra('plugin:lairport|forget_pages');
    },

    app,
    navigation,
    screen,
    haptics,
    biometrics,
    browser,
    deepLink,
    device,
    files,
    keyboard,
    media: mediaPlayer,
    microphone,
    notifications,
    push,
    review,
    storage,
    clipboard,
    dialog,
    opener,
    os,
    location: geolocation,
    scanner,
    camera,
    gallery,
    network,
    secureStorage,
    biometricLogin,
    privacyScreen,
    oauth,
    db,
    sql,
    vault,
    updates,
    log,
    nfc,
    http,
    websocket,
    autostart,
    process: appProcess,
    window: appWindow,
    cli,
    shell,
    shortcuts,
    offline,

    /**
     * Opens the system share sheet. Resolves `true` once the user shares, and `false` when they
     * cancel or there is no share sheet, as in most desktop browsers and the desktop app on Linux,
     * so you can fall back to copying a link. With `share = true` under [plugins], it shares
     * files too; without it, on Android it resolves `true` once the sheet opens. On a phone a
     * refusal throws a `ShareError`, such as `nothingToShare` without any text, link, or files.
     */
    async share(data: ShareData): Promise<boolean> {
        if (phone()) {
            // An empty string is nothing to share, such as a note without a link.
            data = Object.fromEntries(Object.entries(data).filter(([, value]) => value !== ''));

            if (!data.text && !data.url && !data.files?.length) {
                throw new ShareError('Pass text, a url, or files to share.', 'nothingToShare');
            }

            const shared = await shareOnPhone(data);

            if (shared !== undefined) {
                return shared;
            }
        } else if (data.files?.some(isOnPhone)) {
            throw new UnsupportedError('Sharing a file by its path needs the app on a phone. Pass a `File` here.', 'share', 'share');
        }

        // Without the share plugin, Android's WebView has no Web Share API, so the app's own
        // plugin opens the system sheet for text and links.
        if (native.platform() === 'android') {
            try {
                await call('plugin:lairport|share', { ...data });

                return true;
            } catch {
                return false;
            }
        }

        if (typeof navigator === 'undefined' || typeof navigator.share !== 'function') {
            return false;
        }

        const web = data as ShareData & { files?: File[] };

        // A browser that can't share these files would refuse the whole share.
        if (web.files?.length && navigator.canShare?.({ files: web.files }) === false) {
            return false;
        }

        try {
            await navigator.share(web);

            return true;
        } catch {
            return false;
        }
    },

    /**
     * Calls one of your own Tauri commands from `apps/native/src/lib.rs`. Throws outside the
     * native app, because there is nothing to call. Rejects with a `NativeError`, whose `cause` is
     * what your command returned, or an `UnsupportedError` in an app without the command.
     */
    async invoke<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T> {
        const tauri = internals();

        if (!tauri) {
            throw new Error(`Cannot invoke "${command}" outside the native app. Check native.isNative() first.`);
        }

        try {
            return await sendCommand<T>(tauri, command, args);
        } catch (error) {
            const key = error instanceof UnsupportedError ? error.plugin : null;

            // An app that lists its plugins knows Lairport's own by their new names.
            if (key && RENAMED.has(key) && command.startsWith(`plugin:${key}|`) && appDetails()?.plugins?.includes(key)) {
                const renamed = command.replace(`plugin:${key}|`, `plugin:lairport-${key}|`);

                throw new UnsupportedError(
                    `This app knows the \`${key}\` plugin as \`lairport-${key}\`. Call \`${renamed}\` instead of \`${command}\`.`,
                    key,
                    key,
                    (error as UnsupportedError).cause,
                );
            }

            throw error;
        }
    },
};

export type Native = typeof native;

// The privacy screen's idle lock counts typing as use, which only the page sees: the keyboard
// isn't part of the app.
if (typeof document !== 'undefined' && typeof performance !== 'undefined') {
    let typedAt: number | null = null;
    const typed = () => (typedAt = performance.now());
    document.addEventListener('keydown', typed, { capture: true, passive: true });
    document.addEventListener('input', typed, { capture: true, passive: true });
    (window as unknown as { __lairportSinceInput?: () => number | null }).__lairportSinceInput = () =>
        typedAt === null ? null : Math.round(performance.now() - typedAt);
}

// The answer the user gave on an earlier launch, so `notifications.granted()` knows it without asking again.
if (throughPush()) {
    void readPushPermission();
}
