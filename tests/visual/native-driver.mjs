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
            // Android passes no layout's state on, such as the pull to refresh that is off under a
            // native screen.
            enabled: values.enabled !== 'false' && (parent?.tappable ? parent.enabled : true),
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
    async function nodes(tries = 5, ...options) {
        for (let left = tries; left > 0; left--) {
            const dump = adb('shell', `rm -f ${FILE}; uiautomator dump ${[...options, FILE].join(' ')} >/dev/null 2>&1; cat ${FILE}; rm -f ${FILE}`).stdout ?? '';
            if (dump.includes('</hierarchy>')) return parseDump(dump);
            if (left > 1) await sleep(1000);
        }
        return null;
    }
    // A screen draws a moment after its page, and a button is off while a form is on its way.
    async function find(...names) {
        let node = null;
        for (let tries = 0; tries < 10; tries++) {
            const shown = (await nodes()) ?? [];
            node = names.map((name) => findNode(shown, name)).find(Boolean);
            if (node?.enabled) return node;
            await sleep(1000);
        }
        throw new Error(node ? `${names[0]} is on the native screen, but it is disabled.` : `No ${names.join(' or ')} on the native screen.`);
    }
    const touch = ({ bounds }) => adb('shell', 'input', 'tap', String((bounds.left + bounds.right) >> 1), String((bounds.top + bounds.bottom) >> 1));
    // Scrolls down until the control is on screen. With `tappable`, a heading with the same text is not
    // the control.
    async function scrollTo(name, { tappable = false } = {}) {
        for (let swipes = 0; swipes <= 10; swipes++) {
            const shown = (await nodes()) ?? [];
            const node = findNode(shown, name);
            if (node && (node.tappable || !tappable)) return;
            const { right = 0, bottom = 0 } = shown[0]?.bounds ?? {};
            const middle = String(right >> 1);
            if (bottom) adb('shell', 'input', 'swipe', middle, String(Math.round(bottom * 0.7)), middle, String(Math.round(bottom * 0.35)), '400');
            await sleep(1000);
        }
        throw new Error(`No ${name} on the native screen after scrolling down.`);
    }
    const named = (list) => [...new Set(list.filter((node) => !node.web).flatMap((node) => [node.text, node.description]).filter(Boolean))];

    return {
        nodes,
        // The tab the tab bar shows as selected, in a list that is empty without a tab bar, or null
        // when the screen can't be read.
        async selected() {
            const shown = await nodes();
            return shown && named(shown.filter((node) => node.selected));
        },
        // The names a screen reader finds outside the page. The plain dump may also list views that
        // are hidden from it.
        async names() {
            const shown = await nodes(5, '--compressed');
            return shown && named(shown);
        },
        async back() {
            adb('shell', 'input', 'keyevent', 'KEYCODE_BACK');
        },
        // Pulls the page down from near its top.
        async pull() {
            const { right = 0, bottom = 0 } = (await nodes())?.[0]?.bounds ?? {};
            if (!bottom) throw new Error('The screen could not be read.');
            const middle = String(right >> 1);
            adb('shell', 'input', 'swipe', middle, String(Math.round(bottom * 0.3)), middle, String(Math.round(bottom * 0.75)), '600');
        },
        // Taps an item of the header's menu, or its button when the header has room for one.
        async menu(name) {
            const first = await find(name, 'More options');
            touch(first);
            if (![first.text, first.description].includes(name)) touch(await find(name));
        },
        // What the native views show, without the page under them, or null when it can't be read.
        async text() {
            const shown = await nodes();
            return shown && shown.filter((node) => !node.web).flatMap((node) => [node.text, node.description]).filter(Boolean).join(' | ');
        },
        async tap(name) {
            touch(await find(name));
        },
        // Both taps in one command, so the second comes before a form's answer.
        async tapTwice(name) {
            const { left, top, right, bottom } = (await find(name)).bounds;
            const tap = `input tap ${(left + right) >> 1} ${(top + bottom) >> 1}`;
            adb('shell', `${tap}; ${tap}`);
        },
        // Types a value in place of the field's own, then hides the keyboard. The last fields of a
        // long form start below the screen.
        async fill(name, value) {
            const texts = inputTexts(value);
            for (let looks = 0; !findNode((await nodes()) ?? [], name); looks++) {
                if (looks === 3) {
                    await scrollTo(name);
                    break;
                }
                await sleep(1000);
            }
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
        scrollTo,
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
    // SwiftUI joins the texts of a row into one label, so a note's title is the start of its row's.
    const rowOf = (shown, name) => shown.find((node) => node.AXLabel?.startsWith(`${name}, `));
    async function tap(name) {
        let last;
        for (let tries = 0; tries < 10; tries++) {
            for (const selector of ['--id', '--label']) {
                last = axe('tap', selector, name);
                if (last.status === 0) return;
            }
            const row = rowOf(nodes(), name);
            if (row && axe('tap', '--label', row.AXLabel).status === 0) return;
            await sleep(1000);
        }
        throw new Error(`No ${name} to tap on the native screen: ${(last.stderr || last.stdout || last.error?.message || '').trim()}`);
    }
    const must = (...list) => {
        const result = axe(...list);
        if (result.status !== 0) throw new Error(`axe ${list[0]} failed: ${(result.stderr || result.stdout || result.error?.message || '').trim()}`);
    };

    // Moves a finger between two points, given as shares of the screen's width and height.
    function swipe([startX, startY], [endX, endY], seconds) {
        const { width, height } = nodes()[0]?.frame ?? {};
        if (!width) throw new Error('The screen could not be read.');
        // Every point stays on the screen.
        const x = (share) => String(Math.min(Math.max(Math.round(width * share), 1), width - 1));
        const y = (share) => String(Math.round(height * share));
        must('swipe', '--start-x', x(startX), '--start-y', y(startY), '--end-x', x(endX), '--end-y', y(endY), '--duration', String(seconds));
    }

    // Whether the control is on the screen. A list can keep a row above or below it in the tree, and
    // the tab bar floats over the screen's bottom, where a tap reaches the bar.
    function onScreen(shown, name) {
        const node = shown.find((node) => node.AXUniqueId === name) ?? shown.find((node) => node.AXLabel === name) ?? rowOf(shown, name);
        if (!node?.frame) return Boolean(node);
        const middle = node.frame.y + node.frame.height / 2;
        const bar = shown.find((node) => node.AXLabel === 'Tab Bar')?.frame?.y ?? Infinity;
        return middle > 0 && middle < Math.min(shown[0].frame.height * 0.9, bar);
    }
    // Scrolls down until the control is on screen.
    async function scrollTo(name) {
        for (let swipes = 0; swipes <= 10; swipes++) {
            if (onScreen(nodes(), name)) return;
            swipe([0.5, 0.7], [0.5, 0.35], 0.4);
            await sleep(1000);
        }
        throw new Error(`No ${name} on the native screen after scrolling down.`);
    }

    return {
        // The tab the tab bar shows as selected, in a list that is empty without a tab bar, or null
        // when the screen can't be read. A selected tab has the value 1: the string '1' on iPhone,
        // the number 1 on iPad, where the tab bar is a row of radio buttons.
        async selected() {
            const shown = nodes();
            return shown.length ? shown.filter((node) => String(node.AXValue) === '1' && node.AXLabel).map((node) => node.AXLabel) : null;
        },
        async names() {
            const shown = nodes();
            return shown.length ? shown.map((node) => node.AXLabel).filter(Boolean) : null;
        },
        async back() {
            await tap('Back');
        },
        async pull() {
            swipe([0.5, 0.3], [0.5, 0.75], 0.6);
        },
        // Closes a sheet: from its bar, at the height of its Close button, to the bottom.
        async swipeDown() {
            const shown = nodes();
            const close = shown.find((node) => node.AXLabel === 'Close')?.frame;
            if (!close) throw new Error('No sheet with a Close button is open.');
            swipe([0.5, (close.y + close.height / 2) / shown[0].frame.height], [0.5, 0.95], 0.3);
        },
        async menu(name) {
            await tap('Menu');
            await tap(name);
        },
        // What the app shows, or null while the tree is empty, as it can be until it settles.
        async text() {
            return nodes().flatMap((node) => [node.AXLabel, node.AXValue]).filter((text) => typeof text === 'string' && text).join(' | ') || null;
        },
        tap,
        // The second tap finds the button off, or gone.
        async tapTwice(name) {
            await tap(name);
            axe('tap', '--id', name);
        },
        // Types in the field, and fails unless the field then holds the value: a sheet of iOS's own,
        // which AXe can't see, may have taken the keys.
        async fill(name, value) {
            if (!onScreen(nodes(), name)) await scrollTo(name);
            await tap(name);
            await sleep(500);
            // Command and A select the field's own value, and Backspace deletes it.
            must('key-combo', '--modifiers', '227', '--key', '4');
            must('key', '42');
            // A TextEditor loses keys that come faster than anyone types, and AXe sends one every 6
            // ms, so the text goes in four letters at a time.
            const letters = [...value];
            for (let at = 0; at < letters.length; at += 4) {
                must('type', letters.slice(at, at + 4).join(''));
                await sleep(150);
            }
            // AXe returns before iOS has taken every key, so a long text takes a moment to arrive.
            // iOS may capitalize its first letter, and a password field holds a dot for each one.
            const holds = (text) => text.toLowerCase() === value.toLowerCase() || (/^•+$/.test(text) && [...text].length === [...value].length);
            let held = [];
            for (let reads = 0; reads < 10; reads++) {
                await sleep(500);
                // A screen behind this one can keep a field of the same name in the tree.
                held = nodes().filter((node) => node.AXUniqueId === name).map((node) => node.AXValue ?? '');
                if (held.some(holds)) return;
            }
            throw new Error(`The ${name} field held ${held.map((text) => JSON.stringify(text)).join(' or ') || 'nothing'} after typing.`);
        },
        scrollTo,
    };
}

// The Inertia components of the pages that a debug build of the app keeps on the phone for offline.
export function savedPages(adb, appId) {
    const kept = `cd no_backup/lairport-pages 2>/dev/null && for page in *; do [ -f "$page" ] && cat "$page" && echo; done; echo end`;
    const { stdout, stderr } = adb('shell', `run-as ${appId} sh -c '${kept}'`);
    const lines = (stdout ?? '').split('\n').map((line) => line.trim()).filter(Boolean);
    if (lines.pop() !== 'end') throw new Error(`The app's files could not be read: ${(stdout || stderr || 'no output').trim()}`);
    return lines.map((line) => JSON.parse(line).component);
}

// The overlay that makes Android build the activity again: a display cutout.
export const CUTOUT_OVERLAY = 'com.android.internal.display.cutout.emulation.corner';

// How long Android keeps a short message on screen, in milliseconds: Accessibility › Time to take action.
export const MESSAGE_TIME = 'accessibility_non_interactive_ui_timeout_ms';

// Reads the settings the check changes, and returns the function that puts them back. It runs as
// the process exits, so it waits for nothing.
export function saveAndroidSettings(adb, appId) {
    const read = (...list) => (adb('shell', ...list).stdout ?? '').trim();
    const settings = [['system', 'font_scale'], ['secure', 'show_ime_with_hard_keyboard'], ['secure', MESSAGE_TIME], ['global', 'hide_error_dialogs'], ['global', 'sysui_demo_allowed']]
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
