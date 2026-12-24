// Drives an app's native screens the way a person does: it finds a control by its name, taps it,
// types in it, and reads what the screen shows. A name is a control's test name (`testTag` on
// Android, `accessibilityIdentifier` on iOS), or else its text.

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
const decode = (text) => text.replace(/&(?:#x([\da-f]+)|#(\d+)|(\w+));/gi, (entity, hex, number, name) =>
    hex ? String.fromCodePoint(parseInt(hex, 16)) : number ? String.fromCodePoint(Number(number)) : (ENTITIES[name] ?? entity));

// The nodes of a `uiautomator` dump, in order. `web` marks those in the WebView, whose page is
// still there under a native screen. A node in a disabled control is disabled too.
export function parseDump(xml) {
    const nodes = [];
    const parents = [];
    for (const [tag, attributes, closed] of xml.matchAll(/<\/node>|<node((?:\s+[\w:-]+="[^"]*")*)\s*(\/?)>/g)) {
        if (tag === '</node>') {
            parents.pop();
            continue;
        }
        const values = Object.fromEntries([...attributes.matchAll(/([\w:-]+)="([^"]*)"/g)].map(([, name, value]) => [name, decode(value)]));
        const parent = parents.at(-1);
        const [left, top, right, bottom] = (values.bounds?.match(/-?\d+/g) ?? [0, 0, 0, 0]).map(Number);
        const node = {
            id: values['resource-id'] ?? '',
            text: values.text ?? '',
            description: values['content-desc'] ?? '',
            selected: values.selected === 'true',
            password: values.password === 'true',
            enabled: values.enabled !== 'false' && (parent?.enabled ?? true),
            tappable: values.clickable === 'true' || (parent?.tappable ?? false),
            web: values.class === 'android.webkit.WebView' || (parent?.web ?? false),
            bounds: { left, top, right, bottom },
        };
        nodes.push(node);
        if (!closed) parents.push(node);
    }
    return nodes;
}

// The control with this ID, or else with this text. Of two with the same text, such as a title and
// a button, the one that can be tapped.
export function findNode(nodes, name) {
    const native = nodes.filter(({ web, bounds }) => !web && bounds.right > bounds.left && bounds.bottom > bounds.top);
    const named = native.filter((node) => node.text === name || node.description === name);
    return native.find((node) => node.id === name || node.id.endsWith(`:id/${name}`)) ?? named.find((node) => node.tappable) ?? named[0] ?? null;
}

// The arguments that make `adb shell input text` type this value. The device's shell reads them, so
// they are quoted, and `input` types a space for `%s`, so a value with its own `%s` takes two.
export function inputTexts(value) {
    const odd = /[^ -~]/u.exec(value)?.[0];
    if (odd) throw new Error(`adb can't type ${JSON.stringify(odd)}. Use letters, digits, and symbols from a US keyboard.`);
    return value.split(/(?<=%)(?=s)/).filter(Boolean).map((part) => `'${part.replaceAll(' ', '%s').replaceAll("'", "'\\''")}'`);
}

const FILE = '/sdcard/lairport-ui.xml';

// `adb` runs one adb command and returns its result, as spawnSync does.
export function androidDriver({ adb, sleep }) {
    // The nodes on screen, or null when no dump could be made. `uiautomator` refuses while something
    // moves, such as a spinner, and then leaves the last dump in place, so that is deleted first.
    async function nodes(tries = 5) {
        for (let left = tries; left > 0; left--) {
            const dump = adb('shell', `rm -f ${FILE}; uiautomator dump ${FILE} >/dev/null 2>&1; cat ${FILE}; rm -f ${FILE}`).stdout ?? '';
            if (dump.includes('</hierarchy>')) return parseDump(dump);
            if (left > 1) await sleep(1000);
        }
        return null;
    }
    // A screen draws a moment after its page, and a button is off while a form is on its way.
    async function find(name) {
        let node = null;
        for (let tries = 0; tries < 10; tries++) {
            node = findNode((await nodes()) ?? [], name);
            if (node?.enabled) return node;
            await sleep(1000);
        }
        throw new Error(node ? `${name} is on the native screen, but it is disabled.` : `No ${name} on the native screen.`);
    }
    const touch = ({ bounds }) => adb('shell', 'input', 'tap', String((bounds.left + bounds.right) >> 1), String((bounds.top + bounds.bottom) >> 1));

    return {
        nodes,
        // What the native views show, without the page under them, or null when it can't be read.
        async text() {
            const shown = await nodes();
            return shown && shown.filter((node) => !node.web).flatMap((node) => [node.text, node.description]).filter(Boolean).join(' | ');
        },
        async tap(name) {
            touch(await find(name));
        },
        // Types a value in place of the field's own, then hides the keyboard.
        async fill(name, value) {
            const texts = inputTexts(value);
            const field = await find(name);
            touch(field);
            await sleep(500);
            // A password field may not tell its length.
            const length = Math.max(field.text.length, field.password ? 64 : 0);
            if (length) adb('shell', 'input', 'keyevent', 'KEYCODE_MOVE_END', ...Array(length).fill('KEYCODE_DEL'));
            for (const text of texts) adb('shell', 'input', 'text', text);
            // Back hides the keyboard. With no keyboard it would leave the page.
            for (let tries = 0; tries < 4; tries++) {
                if (adb('shell', 'dumpsys', 'input_method').stdout?.includes('mInputShown=true')) {
                    adb('shell', 'input', 'keyevent', 'KEYCODE_BACK');
                    break;
                }
                await sleep(300);
            }
            await sleep(500);
        },
        // Scrolls down until the control is on screen.
        async scrollTo(name) {
            for (let swipes = 0; swipes <= 10; swipes++) {
                const shown = (await nodes()) ?? [];
                if (findNode(shown, name)) return;
                const { right = 0, bottom = 0 } = shown[0]?.bounds ?? {};
                const middle = String(right >> 1);
                if (bottom) adb('shell', 'input', 'swipe', middle, String(Math.round(bottom * 0.7)), middle, String(Math.round(bottom * 0.35)), '400');
                await sleep(1000);
            }
            throw new Error(`No ${name} on the native screen after scrolling down.`);
        },
    };
}

// `axe` runs one AXe command on the simulator and returns its result, as spawnSync does.
export function iosDriver({ axe, sleep, log }) {
    // The app's accessibility tree, which leaves out the page under a screen, as a flat list.
    function nodes() {
        const described = axe('describe-ui');
        if (!described.stdout) {
            log(`axe describe-ui: ${(described.stderr || described.error?.message || 'no output').trim()}`);
            return [];
        }
        const walk = (node) => [node, ...(node.children ?? []).flatMap(walk)];
        return [JSON.parse(described.stdout)].flat().flatMap(walk);
    }
    async function tap(name) {
        let last;
        for (let tries = 0; tries < 10; tries++) {
            for (const selector of ['--id', '--label']) {
                last = axe('tap', selector, name);
                if (last.status === 0) return;
            }
            await sleep(1000);
        }
        throw new Error(`No ${name} to tap on the native screen: ${(last.stderr || last.stdout || last.error?.message || '').trim()}`);
    }
    const must = (...list) => {
        const result = axe(...list);
        if (result.status !== 0) throw new Error(`axe ${list[0]} failed: ${(result.stderr || result.stdout || result.error?.message || '').trim()}`);
    };

    return {
        // What the app shows, or null while the tree is empty, as it can be until it settles.
        async text() {
            return nodes().flatMap((node) => [node.AXLabel, node.AXValue]).filter((text) => typeof text === 'string' && text).join(' | ') || null;
        },
        tap,
        async fill(name, value) {
            await tap(name);
            await sleep(500);
            // Command and A select the field's own value, and Backspace deletes it.
            must('key-combo', '--modifiers', '227', '--key', '4');
            must('key', '42');
            if (value) must('type', value);
            await sleep(500);
        },
        async scrollTo(name) {
            const shown = nodes();
            const { width, height } = shown[0]?.frame ?? {};
            if (!width) throw new Error('The native screen could not be read.');
            const until = shown.some((node) => node.AXUniqueId === name) ? '--until-id' : '--until-label';
            const middle = String(Math.round(width / 2));
            must('swipe', '--start-x', middle, '--start-y', String(Math.round(height * 0.7)), '--end-x', middle, '--end-y', String(Math.round(height * 0.35)), until, name);
        },
    };
}

// The overlay that makes Android build the activity again: a display cutout.
export const CUTOUT_OVERLAY = 'com.android.internal.display.cutout.emulation.corner';

// Reads the settings the check changes, and returns the function that puts them back. It runs as
// the process exits, so it waits for nothing.
export function saveAndroidSettings(adb, appId) {
    const read = (...list) => (adb('shell', ...list).stdout ?? '').trim();
    const settings = [['system', 'font_scale'], ['secure', 'show_ime_with_hard_keyboard'], ['global', 'hide_error_dialogs'], ['global', 'sysui_demo_allowed']]
        .map(([table, name]) => ({ table, name, value: read('settings', 'get', table, name) }));
    const night = /Night mode: (\w+)/.exec(read('cmd', 'uimode', 'night'))?.[1];
    const overlay = /\[(x| )\]/.exec(read('cmd', 'overlay', 'list').split('\n').find((line) => line.trim().endsWith(CUTOUT_OVERLAY)) ?? '')?.[1];
    // Android 12 and older have no language per app, and an app not installed yet has none set.
    const locales = /are \[([^\]]*)\]/.exec(read('cmd', 'locale', 'get-app-locales', appId))?.[1] ?? '';

    let restored = false;
    return () => {
        if (restored) return;
        restored = true;
        // The status bar listens for this only while demo mode is allowed.
        adb('shell', 'am', 'broadcast', '-a', 'com.android.systemui.demo', '-e', 'command', 'exit');
        for (const { table, name, value } of settings) {
            // `settings get` says null for one that was never set.
            if (value === 'null') adb('shell', 'settings', 'delete', table, name);
            else if (value) adb('shell', 'settings', 'put', table, name, value);
        }
        if (night && night !== 'unknown') adb('shell', 'cmd', 'uimode', 'night', night);
        if (overlay) adb('shell', 'cmd', 'overlay', overlay === 'x' ? 'enable' : 'disable', CUTOUT_OVERLAY);
        adb('shell', 'cmd', 'locale', 'set-app-locales', appId, ...(locales ? ['--locales', locales] : []));
    };
}
