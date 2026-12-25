/**
 * A released app as a page meets it, and a call of every method. `record.mjs` runs a release's own
 * page in it to write `<minor>.json`, and `compat.test.ts` runs today's page in each of those apps.
 * Node loads this file as it is, so keep it to types that Node can strip.
 */

export const PLATFORMS = ['android', 'ios', 'macos'] as const;
export type Platform = (typeof PLATFORMS)[number];

/** A command that the app's pages may call. */
export interface Command {
    platforms: Platform[];
    /**
     * The type of each argument by its path, such as `options.title?` or `files[].name`. A `?` marks
     * one that some calls left out, and one that the release doesn't know can be here with it, as its
     * page passes options on. Missing when that page never sent the command.
     */
    arguments?: Record<string, string>;
}

/** What `<minor>.json` says about a release. */
export interface Release {
    version: string;
    /** The keys under [plugins], with the platforms that have each. */
    plugins: Record<string, Platform[]>;
    commands: Record<string, Command>;
    /** The commands that each method of the release's own page sent, by platform. */
    methods: Record<string, Partial<Record<Platform, string[]>>>;
}

type Page = typeof import('../../src/index');
type Args = Record<string, unknown>;
type Answers = Record<string, unknown>;

/** One call of a method, with what the app answers when that differs from `answers()`. */
interface Sample {
    run: (page: Page) => unknown;
    /** A function, so that each run starts with its own. */
    answers?: () => Answers;
    /** A plugin that this app was built without, by its key. */
    without?: string;
}

/** The error of a call that never ended. */
export const UNFINISHED = 'The method did not finish.';

/** What a call sent, and how it ended. */
export interface Outcome {
    accepted: { command: string; args: Args }[];
    refused: string[];
    value?: unknown;
    error?: Error;
}

const agents: Record<Platform, string> = {
    android: 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv',
    ios: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15',
    macos: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15',
};

const photo = { id: '1', name: 'photo.jpg', type: 'image/jpeg' };
const recording = { path: '/data/a.m4a', name: 'a.m4a', type: 'audio/mp4', duration: 1, size: 3 };
const tokens = { tokens: { access_token: 'token' } };
const coords = { latitude: 1, longitude: 2, accuracy: 3 };
const waiting = { id: '1', method: 'POST', url: 'https://acme.test/notes', data: { text: 'Hi' }, queuedAt: 1, attempts: 0, status: 'pending', response: null };

/** What the app answers to each command, by its plugin's key. A function gets the arguments that the release knows. */
function answers(): Answers {
    let queue: Record<string, unknown>[] = [];

    return {
        'event|listen': 1,
        'path|resolve_directory': ({ path }: Args) => `/data/${path}`,
        'lairport|device_secure': { secure: true },
        'lairport|action_sheet': { index: 0 },
        'lairport|message_dialog': { ok: true },
        'lairport-files|move_file': '/data/b.pdf',
        'lairport-files|copy_file': '/data/b.pdf',
        'lairport-files|list': [],
        'lairport-transfer|download': { path: '/data/a.pdf', name: 'a.pdf', size: 3 },
        'lairport-transfer|upload': 'Stored',
        'upload|upload': 'Stored',
        'autostart|is_enabled': true,
        'barcode-scanner|check_permissions': { camera: 'prompt' },
        'barcode-scanner|request_permissions': { camera: 'granted' },
        'barcode-scanner|scan': { content: '4006381333931' },
        'biometric|status': { isAvailable: true, biometryType: 1 },
        'biometric-login|status': { available: true, enabled: true, account: 'ada@acme.test' },
        'biometric-login|enable': { ok: true },
        'biometric-login|restore': { ok: true },
        'browser|close': true,
        'camera|take_photo': [photo],
        'camera|record_video': [photo],
        'camera|pick': [photo],
        'camera|restored': [photo],
        'camera|read': [1, 2, 3],
        'camera|keep': { path: '/data/photo.jpg', name: 'photo.jpg', type: 'image/jpeg', size: 3 },
        'camera|save': { id: '1', name: 'photo.jpg' },
        'camera|check_permissions': { camera: 'granted' },
        'camera|request_permissions': { camera: 'granted' },
        'cli|cli_matches': { args: {} },
        'clipboard-manager|read_text': 'Hi',
        'device|install_id': { id: 'install-1' },
        'device|model': { manufacturer: 'Google', model: 'Pixel 8', simulator: false },
        'device|battery': { level: 1, charging: false },
        'device|flashlight': { available: true },
        'dialog|message': 'Ok',
        'dialog|open': null,
        'dialog|save': null,
        'fs|read_file': [1, 2, 3],
        'fs|read_text_file': [72, 105],
        'fs|exists': true,
        'geolocation|check_permissions': { location: 'prompt' },
        'geolocation|request_permissions': { location: 'granted' },
        'geolocation|get_current_position': { coords },
        'global-shortcut|is_registered': true,
        'http|fetch': 1,
        'http|fetch_send': { status: 200, statusText: 'OK', url: 'https://api.acme.test/', headers: [], rid: 2 },
        // A last byte of 1 ends the body.
        'http|fetch_read_body': [1],
        'media|state': { playing: false, position: 0, duration: null, url: null },
        'microphone|stop': recording,
        'microphone|recordings': [recording],
        'microphone|read': [1, 2, 3],
        'nfc|is_available': { available: true },
        'nfc|scan': { id: [1], kind: [], records: [] },
        'notifications|is_permission_granted': false,
        'notifications|request_permission': 'granted',
        'notifications|register_for_push_notifications': 'push-token',
        'oauth|redirect_uri': ({ https }: Args) => (https ? 'https://acme.test/lairport/oauth' : 'acme://lairport/oauth'),
        'oauth|sign_in': tokens,
        'oauth|refresh': tokens,
        'oauth|pending_result': tokens,
        'oauth|sign_out': { signedOut: true },
        'offline|entries': () => queue,
        'offline|queue': ({ entry }: Args) => void queue.push({ ...waiting, ...(entry as object) }),
        'offline|record': ({ id, ...change }: Args) => void (queue = queue.map((entry) => (entry.id === id ? { ...entry, ...change } : entry))),
        'offline|forget': ({ id }: Args) => void (queue = queue.filter((entry) => entry.id !== id)),
        'os|locale': 'en-US',
        'privacy-screen|status': { enabled: true, lockAfter: 0, lockAfterIdle: 0, locked: false },
        'privacy-screen|unlock': { unlocked: true },
        'secure-storage|get': { value: '"secret"' },
        'share|share': { shared: true },
        'shell|execute': { code: 0, stdout: '', stderr: '' },
        'sql|execute': [1, 1],
        'sql|select': [],
        'sqlite|select': [],
        'sqlite|execute': { changes: 1, lastInsertId: 1 },
        'sqlite|migrate': [],
        'store|load': 1,
        'store|get': ['home', true],
        'updater|check': { rid: 1, version: '1.1.0', body: null },
        'websocket|connect': 1,
    };
}

const onThePhone = { path: '/data/a.mp4', name: 'a.mp4', type: 'video/mp4', size: 3 };
const file = () => new File(['abc'], 'a.txt', { type: 'text/plain' });
const provider = { authorizeUrl: 'https://id.acme.test/authorize', tokenUrl: 'https://id.acme.test/token', clientId: 'acme' };
const nothing = () => {};

/** An Inertia router that makes one visit, and shows a page. */
function visit({ connectRouter }: Page): void {
    const listeners: Record<string, ((event: unknown) => void)[]> = {};
    const page = { url: '/orders', props: { auth: { user: { id: 1 } } } };
    const router = {
        on: (event: string, listener: (event: unknown) => void) => void (listeners[event] ??= []).push(listener),
        visit(_url: string, options: Record<string, ((value?: unknown) => void) | undefined>) {
            options.onStart?.({ headers: {} });
            options.onProgress?.({ percentage: 50 });
            options.onHttpException?.({ status: 500, headers: {} });
            options.onFinish?.();
        },
        reload: nothing,
        remember: nothing,
        restore: nothing,
    };
    const fire = (event: string, detail: object) => listeners[event]?.forEach((listener) => listener({ detail, preventDefault: nothing }));

    connectRouter(router as never);
    fire('before', { visit: { url: new URL('https://acme.test/orders'), method: 'get' } });
    fire('navigate', { page });
    // The native form of a screen, which only an app that draws screens sends.
    (window as unknown as { __lairportPost?: (url: string, data: object) => void }).__lairportPost?.('/orders', { note: 'Hi' });
}

/** A lone function is a call without answers of its own. */
type Call = Sample | Sample['run'];

const allowed = (): Answers => ({ 'notifications|is_permission_granted': true });
const queued = (): Answers => {
    let queue: object[] = [waiting];

    return { 'offline|entries': () => queue, 'offline|forget': () => void (queue = []), 'offline|record': () => void (queue = []) };
};

/**
 * A call of every method, first with only what it needs and then with every option. Add a line with
 * each new method, and a call with each new option.
 */
export const samples: Record<string, Call[]> = {
    isNative: [({ native }) => native.isNative()],
    platform: [({ native }) => native.platform()],
    isDesktop: [({ native }) => native.isDesktop()],
    isMobile: [({ native }) => native.isMobile()],
    supports: [({ native }) => native.supports('camera')],
    invoke: [({ native }) => native.invoke('plugin:opener|open_url', { url: 'https://acme.com' })],
    setTheme: [({ native }) => native.setTheme('dark')],
    toast: [({ native }) => native.toast('Saved'), ({ native }) => native.toast('Saved', { duration: 'long' })],
    share: [
        ({ native }) => native.share({ url: 'https://acme.com' }),
        ({ native }) => native.share({ title: 'Acme', text: 'Hi', url: 'https://acme.com' }),
        ({ native }) => native.share({ files: [file()] }),
        ({ native }) => native.share({ files: [onThePhone, '/data/a.pdf'] }),
        { run: ({ native }) => native.share({ title: 'Acme', text: 'Hi', url: 'https://acme.com' }), without: 'share' },
    ],
    forgetPages: [({ native }) => native.forgetPages()],
    'navigation.reset': [({ native }) => native.navigation.reset()],
    'navigation.refreshOnBack': [({ native }) => native.navigation.refreshOnBack(false)],
    'app.info': [({ native }) => native.app.info()],
    'app.atLeast': [({ native }) => native.app.atLeast('1.0.0')],
    'app.onPause': [({ native }) => native.app.onPause(nothing)],
    'app.onResume': [({ native }) => native.app.onResume(nothing)],
    'app.onBack': [({ native }) => native.app.onBack(nothing)],
    'screen.lock': [({ native }) => native.screen.lock('landscape')],
    'screen.unlock': [({ native }) => native.screen.unlock()],
    'screen.keepAwake': [({ native }) => native.screen.keepAwake()],
    'screen.allowSleep': [({ native }) => native.screen.allowSleep()],
    'haptics.impact': [({ native }) => native.haptics.impact('heavy')],
    'haptics.success': [({ native }) => native.haptics.success()],
    'haptics.warning': [({ native }) => native.haptics.warning()],
    'haptics.error': [({ native }) => native.haptics.error()],
    'haptics.selection': [({ native }) => native.haptics.selection()],
    'haptics.vibrate': [({ native }) => native.haptics.vibrate(200)],
    'biometrics.method': [
        ({ native }) => native.biometrics.method(),
        { run: ({ native }) => native.biometrics.method(), answers: () => ({ 'biometric|status': { isAvailable: false } }) },
    ],
    'biometrics.available': [({ native }) => native.biometrics.available()],
    'biometrics.authenticate': [
        ({ native }) => native.biometrics.authenticate('Unlock'),
        ({ native }) => native.biometrics.authenticate('Unlock', { title: 'Acme', allowDeviceCredential: false, cancelTitle: 'Back' }),
    ],
    'biometrics.verify': [({ native }) => native.biometrics.verify('Unlock')],
    'browser.open': [
        ({ native }) => native.browser.open('https://acme.com/terms'),
        ({ native }) => native.browser.open('https://acme.com/terms', { toolbarColor: '#111827', colorScheme: 'dark' }),
    ],
    'browser.close': [({ native }) => native.browser.close()],
    'deepLink.onOpen': [({ native }) => native.deepLink.onOpen(nothing)],
    'device.installId': [({ native }) => native.device.installId()],
    'device.model': [({ native }) => native.device.model()],
    'device.battery': [({ native }) => native.device.battery()],
    'device.flashlight': [({ native }) => native.device.flashlight(true)],
    'device.openSettings': [({ native }) => native.device.openSettings()],
    'files.download': [
        ({ native }) => native.files.download('/a.pdf'),
        ({ native }) =>
            native.files.download('/a.pdf', { name: 'b.pdf', headers: { Accept: 'application/pdf' }, onProgress: nothing, overwrite: true, resume: true }),
        async ({ native }) => {
            await native.files.download('/a.pdf');
            await aborted((signal) => native.files.download('/a.pdf', { signal }));
        },
    ],
    'files.upload': [
        ({ native }) => native.files.upload('/files', '/data/a.pdf'),
        ({ native }) => native.files.upload('/files', 'a.pdf', { method: 'PUT', headers: { Accept: 'text/plain' }, onProgress: nothing }),
    ],
    'files.move': [({ native }) => native.files.move('a.pdf', 'b.pdf'), ({ native }) => native.files.move('a.pdf', 'b.pdf', { overwrite: true })],
    'files.copy': [({ native }) => native.files.copy('a.pdf', 'b.pdf'), ({ native }) => native.files.copy('a.pdf', 'b.pdf', { overwrite: true })],
    'files.list': [({ native }) => native.files.list(), ({ native }) => native.files.list('receipts')],
    'files.delete': [({ native }) => native.files.delete('a.pdf')],
    'files.read': [({ native }) => native.files.read('a.pdf')],
    'files.readText': [({ native }) => native.files.readText('a.txt')],
    'files.write': [({ native }) => native.files.write('a.pdf', new Uint8Array([1]))],
    'files.writeText': [({ native }) => native.files.writeText('a.txt', 'Hi')],
    'files.exists': [({ native }) => native.files.exists('a.pdf')],
    'files.makeFolder': [({ native }) => native.files.makeFolder('receipts')],
    'keyboard.hide': [({ native }) => native.keyboard.hide()],
    'keyboard.onChange': [({ native }) => native.keyboard.onChange(nothing)],
    'keyboard.accessoryBar': [({ native }) => native.keyboard.accessoryBar(false)],
    'media.play': [
        ({ native }) => native.media.play({ url: 'https://acme.test/a.mp3', title: 'One' }),
        ({ native }) =>
            native.media.play({ url: 'https://acme.test/a.mp3', title: 'One', artist: 'Ada', album: 'First', artwork: 'https://acme.test/a.png' }),
    ],
    'media.pause': [({ native }) => native.media.pause()],
    'media.resume': [({ native }) => native.media.resume()],
    'media.stop': [({ native }) => native.media.stop()],
    'media.seek': [({ native }) => native.media.seek(10)],
    'media.state': [({ native }) => native.media.state()],
    'media.onChange': [({ native }) => native.media.onChange(nothing)],
    'microphone.start': [({ native }) => native.microphone.start()],
    'microphone.pause': [({ native }) => native.microphone.pause()],
    'microphone.resume': [({ native }) => native.microphone.resume()],
    'microphone.stop': [async ({ native }) => (await native.microphone.stop()).file()],
    'microphone.recordings': [({ native }) => native.microphone.recordings()],
    'microphone.delete': [({ native }) => native.microphone.delete('/data/a.m4a')],
    'microphone.onLevel': [({ native }) => native.microphone.onLevel(nothing)],
    'microphone.onInterrupt': [({ native }) => native.microphone.onInterrupt(nothing)],
    'notifications.granted': [({ native }) => native.notifications.granted()],
    'notifications.requestPermission': [({ native }) => native.notifications.requestPermission()],
    'notifications.send': [
        { run: ({ native }) => native.notifications.send('Hi'), answers: allowed },
        { run: ({ native }) => native.notifications.send('Hi', { body: 'There' }), answers: allowed },
    ],
    'push.register': [({ native }) => native.push.register()],
    'push.registerWith': [({ native }) => native.push.registerWith('/devices')],
    'push.unregister': [({ native }) => native.push.unregister()],
    'push.onTap': [({ native }) => native.push.onTap(nothing)],
    'push.onReceive': [({ native }) => native.push.onReceive(nothing)],
    'review.request': [({ native }) => native.review.request()],
    'storage.get': [({ native }) => native.storage.get('tab')],
    'storage.put': [({ native }) => native.storage.put('tab', 'home')],
    'storage.has': [({ native }) => native.storage.has('tab')],
    'storage.forget': [({ native }) => native.storage.forget('tab')],
    'clipboard.copy': [({ native }) => native.clipboard.copy('Hi')],
    'clipboard.read': [({ native }) => native.clipboard.read()],
    'dialog.alert': [({ native }) => native.dialog.alert('Hi'), ({ native }) => native.dialog.alert('Hi', { title: 'Acme', kind: 'warning' })],
    'dialog.confirm': [
        ({ native }) => native.dialog.confirm('Sure?'),
        ({ native }) => native.dialog.confirm('Sure?', { title: 'Acme', kind: 'warning', okLabel: 'Delete', cancelLabel: 'Keep' }),
    ],
    'dialog.pickFile': [
        ({ native }) => native.dialog.pickFile(),
        ({ native }) => native.dialog.pickFile({ filters: [{ name: 'Images', extensions: ['png'] }] }),
    ],
    'dialog.pickFiles': [({ native }) => native.dialog.pickFiles()],
    'dialog.saveFile': [({ native }) => native.dialog.saveFile(), ({ native }) => native.dialog.saveFile({ name: 'a.csv' })],
    'dialog.actionSheet': [
        ({ native }) => native.dialog.actionSheet({ actions: ['Share'] }),
        ({ native }) =>
            native.dialog.actionSheet({ title: 'Receipt', message: 'Pick', actions: [{ label: 'Delete', destructive: true }], cancelLabel: 'Back' }),
    ],
    'opener.open': [({ native }) => native.opener.open('https://acme.com')],
    'os.version': [({ native }) => native.os.version()],
    'os.arch': [({ native }) => native.os.arch()],
    'os.locale': [({ native }) => native.os.locale()],
    'location.current': [({ native }) => native.location.current()],
    'location.watch': [({ native }) => native.location.watch(nothing)],
    'scanner.scan': [
        ({ native }) => native.scanner.scan(),
        ({ native }) => native.scanner.scan({ windowed: false, camera: 'front', timeout: 10_000 }),
    ],
    'scanner.cancel': [({ native }) => native.scanner.cancel()],
    'camera.takePhoto': [
        ({ native }) => native.camera.takePhoto(),
        ({ native }) => native.camera.takePhoto({ camera: 'front', maxSize: 1000, quality: 0.5, keepLocation: true }),
        ({ native }) => native.camera.takePhoto({ as: 'path' }),
    ],
    'camera.recordVideo': [
        ({ native }) => native.camera.recordVideo(),
        ({ native }) => native.camera.recordVideo({ camera: 'front', maxDuration: 30 }),
    ],
    'camera.checkPermissions': [({ native }) => native.camera.checkPermissions()],
    'camera.requestPermissions': [({ native }) => native.camera.requestPermissions()],
    'camera.restored': [({ native }) => native.camera.restored()],
    'gallery.pickOne': [
        ({ native }) => native.gallery.pickOne(),
        ({ native }) => native.gallery.pickOne({ type: 'any', maxSize: 1000, quality: 0.5, keepLocation: true }),
    ],
    'gallery.pick': [
        ({ native }) => native.gallery.pick(),
        ({ native }) => native.gallery.pick({ type: 'any', limit: 2, maxSize: 1000, quality: 0.5, keepLocation: true, onFailed: nothing }),
    ],
    'gallery.save': [({ native }) => native.gallery.save(file()), ({ native }) => native.gallery.save('/data/a.jpg'), ({ native }) => native.gallery.save(onThePhone)],
    'network.online': [({ native }) => native.network.online()],
    'network.onChange': [({ native }) => native.network.onChange(nothing)],
    'secureStorage.get': [({ native }) => native.secureStorage.get('token')],
    'secureStorage.put': [({ native }) => native.secureStorage.put('token', 'secret')],
    'secureStorage.has': [({ native }) => native.secureStorage.has('token')],
    'secureStorage.forget': [({ native }) => native.secureStorage.forget('token')],
    'biometricLogin.available': [({ native }) => native.biometricLogin.available()],
    'biometricLogin.enabled': [({ native }) => native.biometricLogin.enabled()],
    'biometricLogin.account': [({ native }) => native.biometricLogin.account()],
    'biometricLogin.enable': [
        ({ native }) => native.biometricLogin.enable('Log in'),
        ({ native }) => native.biometricLogin.enable('Log in', { title: 'Acme', account: 'ada@acme.test' }),
    ],
    'biometricLogin.enableResult': [({ native }) => native.biometricLogin.enableResult('Log in')],
    'biometricLogin.login': [
        ({ native }) => native.biometricLogin.login('Log in'),
        ({ native }) => native.biometricLogin.login('Log in', { title: 'Acme', verify: '/dashboard' }),
    ],
    'biometricLogin.loginResult': [({ native }) => native.biometricLogin.loginResult('Log in')],
    'biometricLogin.disable': [({ native }) => native.biometricLogin.disable()],
    'privacyScreen.enable': [({ native }) => native.privacyScreen.enable()],
    'privacyScreen.disable': [({ native }) => native.privacyScreen.disable()],
    'privacyScreen.lockAfter': [({ native }) => native.privacyScreen.lockAfter(60)],
    'privacyScreen.lockAfterIdle': [({ native }) => native.privacyScreen.lockAfterIdle(60)],
    'privacyScreen.status': [({ native }) => native.privacyScreen.status()],
    'privacyScreen.unlock': [({ native }) => native.privacyScreen.unlock(), ({ native }) => native.privacyScreen.unlock('Unlock')],
    'privacyScreen.onLock': [({ native }) => native.privacyScreen.onLock(nothing)],
    'privacyScreen.onUnlock': [({ native }) => native.privacyScreen.onUnlock(nothing)],
    'oauth.redirectUri': [({ native }) => native.oauth.redirectUri(), ({ native }) => native.oauth.redirectUri({ https: true })],
    'oauth.signIn': [
        ({ native }) => native.oauth.signIn(provider),
        ({ native }) => native.oauth.signIn({ ...provider, scopes: ['openid'], params: { prompt: 'login' }, ephemeral: true }),
    ],
    'oauth.refresh': [({ native }) => native.oauth.refresh(provider, 'refresh-token')],
    'oauth.pendingResult': [({ native }) => native.oauth.pendingResult()],
    'oauth.signOut': [({ native }) => native.oauth.signOut({ clientId: 'acme', endSessionUrl: 'https://id.acme.test/logout' })],
    'db.select': [({ native }) => native.db.select('SELECT 1'), ({ native }) => native.db.select('SELECT ?', [1])],
    'db.selectOne': [({ native }) => native.db.selectOne('SELECT 1')],
    'db.insert': [({ native }) => native.db.insert('INSERT INTO notes DEFAULT VALUES')],
    'db.update': [({ native }) => native.db.update('UPDATE notes SET done = 1')],
    'db.delete': [({ native }) => native.db.delete('DELETE FROM notes')],
    'db.statement': [({ native }) => native.db.statement('VACUUM')],
    'db.transaction': [({ native }) => native.db.transaction([['DELETE FROM notes'], ['DELETE FROM tags WHERE id = ?', [1]]])],
    'db.migrate': [({ native }) => native.db.migrate({ create_notes: 'CREATE TABLE notes (id INTEGER)' })],
    'db.use': [({ native }) => native.db.use('user-1'), ({ native }) => native.db.use(null)],
    'db.wipe': [({ native }) => native.db.wipe()],
    'sql.open': [
        async ({ native }) => {
            const database = await native.sql.open('notes');
            await database.select('SELECT ?', [1]);
            await database.execute('DELETE FROM notes');
            await database.close();
        },
    ],
    'vault.open': [
        async ({ native }) => {
            const vault = await native.vault.open('notes', 'password');
            await vault.get('token');
            await vault.put('token', 'secret');
            await vault.forget('token');
            await vault.save();
        },
        {
            run: ({ native }) => native.vault.open('new', 'password').then(nothing),
            answers: () => ({ 'stronghold|load_client': () => Promise.reject('error loading client data; no data present') }),
        },
    ],
    'updates.check': [async ({ native }) => (await native.updates.check())?.install()],
    'log.trace': [({ native }) => native.log.trace('Hi')],
    'log.debug': [({ native }) => native.log.debug('Hi')],
    'log.info': [({ native }) => native.log.info('Hi')],
    'log.warn': [({ native }) => native.log.warn('Hi')],
    'log.error': [({ native }) => native.log.error('Hi')],
    'nfc.available': [({ native }) => native.nfc.available()],
    'nfc.scan': [({ native }) => native.nfc.scan(), ({ native }) => native.nfc.scan({ message: 'Hold it here' })],
    'nfc.write': [({ native }) => native.nfc.write([{ text: 'Hi' }, { url: 'https://acme.com' }])],
    'http.fetch': [
        async ({ native }) => (await native.http.fetch('https://api.acme.test/')).text(),
        async ({ native }) => {
            await (await native.http.fetch('https://api.acme.test/')).body?.cancel();
            await aborted((signal) => native.http.fetch('https://api.acme.test/', { signal }));
        },
    ],
    'websocket.connect': [
        async ({ native }) => {
            const socket = await native.websocket.connect('wss://acme.test');
            await socket.send('Hi');
            await socket.close();
        },
        ({ native }) => native.websocket.connect('wss://acme.test', { headers: { Origin: 'https://acme.test' } }).then(nothing),
    ],
    'autostart.enable': [({ native }) => native.autostart.enable()],
    'autostart.disable': [({ native }) => native.autostart.disable()],
    'autostart.enabled': [({ native }) => native.autostart.enabled()],
    'process.exit': [({ native }) => native.process.exit()],
    'process.restart': [({ native }) => native.process.restart()],
    'window.moveTo': [({ native }) => native.window.moveTo('center')],
    'cli.matches': [({ native }) => native.cli.matches()],
    'shell.run': [({ native }) => native.shell.run('git', ['status'])],
    'shortcuts.register': [({ native }) => native.shortcuts.register('Ctrl+K', nothing)],
    'offline.post': [({ native }) => native.offline.post('/notes'), offline('post', { text: 'Hi' }), offline('post')],
    'offline.put': [offline('put', { text: 'Hi' })],
    'offline.patch': [offline('patch', { text: 'Hi' })],
    'offline.delete': [offline('delete')],
    'offline.queued': [({ native }) => native.offline.queued()],
    'offline.sync': [
        { run: ({ native }) => native.offline.sync(), answers: queued },
        { run: ({ native }) => (answerWith(422), native.offline.sync()), answers: queued },
    ],
    'offline.onSync': [({ native }) => native.offline.onSync(nothing)],
    'offline.forget': [({ native }) => native.offline.forget('1')],
    'offline.retry': [{ run: ({ native }) => native.offline.retry('1'), answers: () => ({ 'offline|entries': [{ ...waiting, status: 'failed' }] }) }],
    'offline.clear': [{ run: ({ native }) => native.offline.clear(), answers: queued }],
    'offline.as': [({ native }) => native.offline.as(1)],
    // Not methods of `native`, but what `useNative()` and `<NativeHeader>` send.
    connectRouter: [visit],
    headerButtons: [({ headerButtons }) => headerButtons().show({ actions: [{ label: 'Add', icon: 'plus', onClick: nothing }] })],
};

/** A request that the phone has to queue, as the server can't be reached. */
function offline(method: 'post' | 'put' | 'patch' | 'delete', data?: object): Sample['run'] {
    return ({ native }) => {
        (navigator as { onLine: boolean }).onLine = false;

        return native.offline[method]('/notes', data);
    };
}

/** Runs `call` and aborts it once the app has it. */
async function aborted(call: (signal: AbortSignal) => Promise<unknown>): Promise<void> {
    const controller = new AbortController();
    const ended = call(controller.signal).catch(nothing);

    // Without a timer, since the page may need a few turns to send the command.
    for (let turn = 0; turn < 20; turn++) {
        await Promise.resolve();
    }

    controller.abort();
    await ended;
}

function answerWith(status: number): void {
    globalThis.fetch = async () => new Response('{}', { status });
}

/** The names of all methods of `native`, such as `toast` and `camera.takePhoto`. */
export function methodsOf(native: object): string[] {
    return Object.entries(native).flatMap(([name, value]) =>
        typeof value === 'function' ? [name] : Object.keys(value).map((method) => `${name}.${method}`),
    );
}

/** As much of a page's document as the package needs, with no picker, dialog, or form that a user could answer. */
function pageDocument(): object {
    const element = () => {
        const listeners: Record<string, () => void> = {};

        return {
            style: {},
            setAttribute: nothing,
            append: nothing,
            remove: nothing,
            addEventListener: (event: string, listener: () => void) => void (listeners[event] = listener),
            // A file input that the user closes.
            click: () => listeners.cancel?.(),
        };
    };

    return {
        cookie: '',
        readyState: 'complete',
        visibilityState: 'visible',
        // An app that draws screens marks the page with this.
        documentElement: { dataset: { lairportScreen: '' } },
        body: { append: nothing },
        createElement: element,
        querySelector: () => null,
        addEventListener: nothing,
        removeEventListener: nothing,
    };
}

/** What the app says about itself. Apps from before 0.14 name only their platform. */
function details({ version, plugins }: Pick<Release, 'version' | 'plugins'>, platform: Platform): object {
    const [major, minor] = version.split('.').map(Number);

    if (major === 0 && minor < 14) {
        return { platform };
    }

    const keys = Object.keys(plugins).filter((key) => plugins[key].includes(platform));

    return { platform, version: '1.0.0', lairport: version, plugins: keys, commands: [], debug: false };
}

/** Lets everything that the page started go on until it waits for a timer or the app. */
async function settle(later: typeof setTimeout): Promise<void> {
    for (let turn = 0; turn < 5; turn++) {
        await new Promise((resolve) => later(resolve));
    }
}

/**
 * Runs `call` on a new page in the app of `release`, which refuses a command that it lacks as a
 * release build of Tauri does. `load` gives a fresh copy of the package, as a page load does.
 */
export async function runIn(
    release: Pick<Release, 'version' | 'plugins' | 'commands'>,
    platform: Platform,
    load: () => Promise<unknown>,
    call: Call,
): Promise<Outcome> {
    const { run, answers: own, without }: Sample = typeof call === 'function' ? { run: call } : call;
    const replies = { ...answers(), ...own?.() };
    const outcome: Outcome = { accepted: [], refused: [] };
    const invoke = async (command: string, sent: Args | Uint8Array = {}, options?: { headers: Record<string, string> }) => {
        const args: Args = sent instanceof Uint8Array ? { body: sent, headers: options?.headers } : sent;
        const known = release.commands[command];
        const name = command.replace(/^plugin:/, '');
        const byKey = name.replace(/^lairport-/, '');

        if (!known?.platforms.includes(platform) || byKey.split('|')[0] === without) {
            outcome.refused.push(command);

            throw `Command ${command} not allowed by ACL`;
        }

        outcome.accepted.push({ command, args });
        const reply = replies[name] ?? replies[byKey];
        // An app ignores an argument that it doesn't know.
        const read = Object.entries(args).filter(([key]) => !known.arguments || key in known.arguments || `${key}?` in known.arguments);

        return typeof reply === 'function' ? reply(Object.fromEntries(read)) : reply;
    };

    const location = new URL('https://acme.test/');
    const later = globalThis.setTimeout;
    const every = globalThis.setInterval;
    const timers: ReturnType<typeof setTimeout>[] = [];
    const stubs: Record<string, unknown> = {
        location,
        document: pageDocument(),
        navigator: { userAgent: `${agents[platform]} Lairport/1.0.0 (${platform}; header; tabs)`, onLine: true },
        window: {
            __TAURI_INTERNALS__: { invoke, transformCallback: () => 1, unregisterCallback: nothing },
            __TAURI_OS_PLUGIN_INTERNALS__: { version: '15.0.0', arch: 'aarch64' },
            __LAIRPORT__: Object.freeze(details(release, platform)),
            location,
            addEventListener: nothing,
            removeEventListener: nothing,
        },
        localStorage: undefined,
        fetch: async () => new Response('{}'),
        requestAnimationFrame: nothing,
        console: { ...console, debug: nothing, info: nothing, warn: nothing, error: nothing },
        // The page is gone before a timer of its own ends.
        setTimeout: (...args: Parameters<typeof setTimeout>) => timers[timers.push(later(...args)) - 1],
        setInterval: (...args: Parameters<typeof setInterval>) => timers[timers.push(every(...args)) - 1],
    };
    const before = Object.keys(stubs).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const);

    for (const [name, value] of Object.entries(stubs)) {
        Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    }

    try {
        const page = (await load()) as Page;
        // Loading the package reads the push permission, which isn't the method's own call.
        await settle(later);
        outcome.accepted.length = 0;
        outcome.refused.length = 0;

        try {
            const tooLong = new Promise((_, reject) => timers.push(later(() => reject(new Error(UNFINISHED)), 3000)));
            outcome.value = await Promise.race([run(page), tooLong]);
        } catch (error) {
            outcome.error = error as Error;
        }

        await settle(later);

        // The function that stops a listener.
        if (typeof outcome.value === 'function') {
            outcome.value();
            await settle(later);
        }
    } finally {
        timers.forEach(clearTimeout);

        for (const [name, descriptor] of before) {
            if (descriptor) {
                Object.defineProperty(globalThis, name, descriptor);
            } else {
                delete (globalThis as Record<string, unknown>)[name];
            }
        }
    }

    return outcome;
}

function typeOf(value: unknown): string {
    if (value === null) {
        return 'null';
    }

    return Array.isArray(value) ? 'array' : value instanceof Uint8Array ? 'bytes' : typeof value;
}

/** Calls `visit` with each object in `value`, and with each value in those and in lists. */
function walk(value: unknown, path: string, visit: { object(path: string, keys: string[]): void; value(path: string, type: string): void }): void {
    const type = typeOf(value);

    if (path !== '') {
        visit.value(path, type);
    }

    if (type === 'array') {
        (value as unknown[]).forEach((item) => walk(item, `${path}[]`, visit));
    } else if (type === 'object') {
        // JSON leaves these out.
        const entries = Object.entries(value as object).filter(([, item]) => item !== undefined && typeof item !== 'function');
        visit.object(path, entries.map(([key]) => key));
        entries.forEach(([key, item]) => walk(item, path === '' ? key : `${path}.${key}`, visit));
    }
}

/** The arguments that all `calls` of one command had, as `Command.arguments` lists them. */
export function describeArguments(calls: Args[]): Record<string, string> {
    const objects = new Map<string, number>();
    const fields = new Map<string, number>();
    const types = new Map<string, Set<string>>();
    const add = (counts: Map<string, number>, key: string) => counts.set(key, (counts.get(key) ?? 0) + 1);

    for (const args of calls) {
        walk(args, '', {
            object(path, keys) {
                add(objects, path);
                keys.forEach((key) => add(fields, path === '' ? key : `${path}.${key}`));
            },
            value: (path, type) => types.set(path, (types.get(path) ?? new Set()).add(type)),
        });
    }

    const parent = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('.')));
    const optional = (path: string) => fields.has(path) && fields.get(path)! < objects.get(parent(path))!;

    return Object.fromEntries(
        [...types.keys()].sort().map((path) => [`${path}${optional(path) ? '?' : ''}`, [...types.get(path)!].sort().join(' | ')]),
    );
}

/** What is wrong with `args` for an app that takes the arguments in `known`. */
export function argumentProblems(args: Args, known: Record<string, string>): string[] {
    const problems = new Set<string>();

    walk(args, '', {
        object(path, keys) {
            const start = path === '' ? '' : `${path}.`;

            for (const name of Object.keys(known)) {
                const field = name.slice(start.length);

                if (name.startsWith(start) && /^[^.[?]+$/.test(field) && !keys.includes(field)) {
                    problems.add(`lacks \`${name}\``);
                }
            }
        },
        value(path, type) {
            const optional = known[`${path}?`];
            const types = (known[path] ?? optional)?.split(' | ');

            // Rust reads `null` as an argument that was left out.
            if (types && !types.includes(type) && !(type === 'null' && optional)) {
                problems.add(`sends \`${path}\` as ${type}, not ${types.join(' or ')}`);
            }
        },
    });

    return [...problems];
}
