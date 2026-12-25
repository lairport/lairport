import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { androidDriver, CUTOUT_OVERLAY, findNode, inputTexts, iosDriver, parseDump, saveAndroidSettings, savedPages } from './native-driver.mjs';
import { plans } from './plans.mjs';
import { startProxy } from './proxy.mjs';
import { linkTo, plain, recreateActivity, serverCommand, stepsBefore, sameColor, textGrew } from './runner.mjs';

const node = (attributes, children = '') => {
    const all = { text: '', 'resource-id': '', class: 'android.view.View', 'content-desc': '', clickable: 'false', enabled: 'true', password: 'false', selected: 'false', bounds: '[0,0][1080,2400]', ...attributes };
    return `<node ${Object.entries(all).map(([name, value]) => `${name}="${value}"`).join(' ')}${children ? `>${children}</node>` : ' />'}`;
};
const dump = (...nodes) => `<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0">${node({ class: 'android.widget.FrameLayout' }, nodes.join(''))}</hierarchy>`;

// The login screen over its web page, which has the same words, and a tab bar.
const login = ({ submit = 'true', email = '' } = {}) => dump(
    node({ class: 'android.webkit.WebView' }, node({ text: 'Log in', clickable: 'true', bounds: '[0,0][100,100]' }) + node({ 'resource-id': 'email', bounds: '[0,100][100,200]' })),
    node({ class: 'androidx.compose.ui.platform.ComposeView' },
        node({ text: 'Log in', bounds: '[40,200][400,260]' })
        + node({ class: 'android.widget.EditText', 'resource-id': 'email', text: email, clickable: 'true', bounds: '[40,300][1040,460]' }, node({ text: 'Email address' }))
        + node({ class: 'android.widget.EditText', 'resource-id': 'password', password: 'true', clickable: 'true', bounds: '[40,500][1040,660]' })
        + node({ 'resource-id': 'submit', clickable: 'true', enabled: submit, bounds: '[40,700][1040,820]' }, node({ text: 'Log in', bounds: '[480,740][600,780]' }))),
    node({ 'resource-id': 'com.acme.app:id/home', 'content-desc': 'Home', selected: 'true', clickable: 'true', bounds: '[0,2200][360,2400]' }),
);

test('a dump becomes nodes with their ID, text, description, selected state, and bounds', () => {
    const nodes = parseDump(login({ email: 'O&apos;Brien &amp; &lt;Co&gt; &quot;x&quot; &#10;&#x1F600;' }));
    const email = nodes.findLast(({ id }) => id === 'email');
    assert.equal(email.text, 'O\'Brien & <Co> "x" \n😀');
    assert.deepEqual(email.bounds, { left: 40, top: 300, right: 1040, bottom: 460 });
    const home = nodes.at(-1);
    assert.deepEqual([home.description, home.selected, home.web], ['Home', true, false]);
    assert.equal(email.selected, false);
    assert.equal(nodes.filter(({ web }) => web).length, 3);
    assert.deepEqual(parseDump('ERROR: could not get idle state.'), []);
});

test('a control is found by its ID, then its text, and never on the web page', () => {
    const nodes = parseDump(login());
    assert.equal(findNode(nodes, 'email').bounds.top, 300);
    assert.equal(findNode(nodes, 'home').description, 'Home');
    assert.equal(findNode(nodes, 'Home').id, 'com.acme.app:id/home');
    assert.equal(findNode(nodes, 'Log in').bounds.left, 480, 'the button, not the title');
    assert.equal(findNode(nodes, 'Email'), null);
    assert.equal(findNode(parseDump(dump(node({ 'resource-id': 'submit', bounds: '[0,0][0,0]' }))), 'submit'), null, 'off screen');
});

test('a control is disabled by itself or the control it is in, not by a layout around it', () => {
    // A native screen sits in the app's pull to refresh, which is off while the screen shows.
    const screen = node({ class: 'androidx.swiperefreshlayout.widget.SwipeRefreshLayout', enabled: 'false' },
        node({ class: 'android.widget.EditText', 'resource-id': 'email', clickable: 'true', bounds: '[40,300][1040,460]' })
        + node({ 'resource-id': 'submit', clickable: 'true', enabled: 'false', bounds: '[40,700][1040,820]' }, node({ text: 'Log in', bounds: '[480,740][600,780]' })));
    const nodes = parseDump(dump(screen));
    assert.equal(findNode(nodes, 'email').enabled, true);
    assert.equal(findNode(nodes, 'Log in').enabled, false);
});

test('typed text is escaped for the shell and for `input`', () => {
    assert.deepEqual(inputTexts('ada@example.com'), ["'ada@example.com'"]);
    assert.deepEqual(inputTexts('Ada King'), ["'Ada%sKing'"]);
    assert.deepEqual(inputTexts('it\'s $5 & "more"; `x` \\'), ["'it'\\''s%s$5%s&%s\"more\";%s`x`%s\\'"]);
    assert.deepEqual(inputTexts('100%sure'), ["'100%'", "'sure'"]);
    assert.deepEqual(inputTexts(''), []);
    assert.throws(() => inputTexts('Zoë'), /can't type "ë"/);
});

const sleep = async () => {};
// Stands in for adb: answers each dump with the next one, the last again and again.
const phone = (dumps, answers = {}) => {
    const calls = [];
    const adb = (...list) => {
        const line = list.join(' ');
        calls.push(line);
        if (line.includes('uiautomator dump')) return { stdout: dumps.length > 1 ? dumps.shift() : dumps[0] };
        return { stdout: Object.entries(answers).find(([start]) => line.startsWith(start))?.[1] ?? '' };
    };
    return { adb, calls, actions: () => calls.filter((line) => line.startsWith('shell input')) };
};

test('a tap lands in the middle of the control, once a dump works and the control is on', async () => {
    const { adb, actions } = phone(['', login({ submit: 'false' }), login()]);
    await androidDriver({ adb, sleep }).tap('submit');
    assert.deepEqual(actions(), ['shell input tap 540 760']);

    const off = phone([login({ submit: 'false' })]);
    await assert.rejects(androidDriver({ adb: off.adb, sleep }).tap('submit'), /submit is on the native screen, but it is disabled/);
    await assert.rejects(androidDriver({ adb: off.adb, sleep }).tap('Sign up'), /No Sign up on the native screen/);
    assert.deepEqual(off.actions(), []);
});

test('filling a field replaces its text and hides the keyboard, only when there is one', async () => {
    const open = phone([login({ email: 'ab' })], { 'shell dumpsys input_method': '  mInputShown=true' });
    await androidDriver({ adb: open.adb, sleep }).fill('email', 'a b');
    assert.deepEqual(open.actions(), [
        'shell input tap 540 380',
        'shell input keyevent KEYCODE_MOVE_END KEYCODE_DEL KEYCODE_DEL',
        "shell input text 'a%sb'",
        'shell input keyevent KEYCODE_BACK',
    ]);
    const closed = phone([login()], { 'shell dumpsys input_method': '  mInputShown=false' });
    await androidDriver({ adb: closed.adb, sleep }).fill('password', 'x');
    assert.ok(!closed.actions().some((line) => line.includes('KEYCODE_BACK')));
    assert.ok(closed.actions()[1].includes('KEYCODE_DEL'), 'a password that hides its length is deleted too');
});

test('the text read is the native views\', and a screen that can\'t be read is null, not empty', async () => {
    const text = await androidDriver({ adb: phone([login()]).adb, sleep }).text();
    assert.equal(text, 'Log in | Email address | Log in | Home');
    assert.equal(await androidDriver({ adb: phone(['']).adb, sleep }).text(), null);
});

test('scrolling stops when the control is on screen', async () => {
    const { adb, actions } = phone([dump(), dump(), login()]);
    await androidDriver({ adb, sleep }).scrollTo('submit');
    assert.deepEqual(actions(), Array(2).fill('shell input swipe 540 1680 540 840 400'));
    await assert.rejects(androidDriver({ adb: phone([dump()]).adb, sleep }).scrollTo('submit'), /No submit on the native screen/);
});

// The bars around a page: a header with an overflow menu, and three tabs.
const bars = ({ about = false, menu = '' } = {}) => dump(
    node({ text: 'All notes', bounds: '[40,100][400,200]' }),
    about ? node({ 'content-desc': 'About', clickable: 'true', bounds: '[700,100][800,200]' }) : '',
    node({ 'content-desc': 'More options', clickable: 'true', bounds: '[900,100][1000,200]' }),
    node({ class: 'android.webkit.WebView' }, node({ text: 'Notes', selected: 'true', bounds: '[0,300][100,400]' })),
    node({ 'content-desc': 'Home', clickable: 'true', bounds: '[0,2200][360,2400]' }, node({ text: 'Home', bounds: '[100,2300][200,2400]' })),
    node({ 'content-desc': 'Notes', selected: 'true', bounds: '[360,2200][720,2400]' }, node({ text: 'Notes', selected: 'true', bounds: '[460,2300][560,2400]' })),
    menu,
);

test('the selected tab is read from the tab bar, not from the page', async () => {
    const { adb, actions } = phone([bars()]);
    const android = androidDriver({ adb, sleep });
    assert.deepEqual(await android.selected(), ['Notes']);
    assert.deepEqual(await androidDriver({ adb: phone([dump()]).adb, sleep }).selected(), [], 'no tab bar');
    assert.equal(await androidDriver({ adb: phone(['']).adb, sleep }).selected(), null, 'no dump');
    // The dump says that the selected tab can't be tapped, but a tap on it does go through.
    await android.tap('Notes');
    assert.deepEqual(actions(), ['shell input tap 540 2300']);
});

test('the names a screen reader finds come from the compressed dump', async () => {
    const { adb, calls } = phone([bars()]);
    assert.deepEqual(await androidDriver({ adb, sleep }).names(), ['All notes', 'More options', 'Home', 'Notes']);
    assert.match(calls[0], /uiautomator dump --compressed \/sdcard/);
    assert.equal(await androidDriver({ adb: phone(['']).adb, sleep }).names(), null);
});

test('a menu item is tapped in the header, or in the menu once that is open', async () => {
    const inHeader = phone([bars({ about: true })]);
    await androidDriver({ adb: inHeader.adb, sleep }).menu('About');
    assert.deepEqual(inHeader.actions(), ['shell input tap 750 150']);
    const inMenu = phone([bars(), dump(node({ clickable: 'true', bounds: '[600,100][1000,240]' }, node({ text: 'About', bounds: '[640,140][800,200]' })))]);
    await androidDriver({ adb: inMenu.adb, sleep }).menu('About');
    assert.deepEqual(inMenu.actions(), ['shell input tap 950 150', 'shell input tap 720 170']);
});

test('Android goes back with its own button and pulls the page down', async () => {
    const { adb, actions } = phone([bars()]);
    const android = androidDriver({ adb, sleep });
    await android.back();
    await android.pull();
    assert.deepEqual(actions(), ['shell input keyevent KEYCODE_BACK', 'shell input swipe 540 720 540 1800 600']);
});

test('iOS swipes from the edges, from the bar of a sheet, and down the page', async () => {
    const calls = [];
    let shown = [];
    const axe = (...list) => {
        if (list[0] === 'describe-ui') return { status: 0, stdout: JSON.stringify([{ AXLabel: 'Chrome', frame: { width: 400, height: 800 }, children: shown }]) };
        calls.push(list.join(' '));
        return { status: list.includes('--id') ? 1 : 0 };
    };
    const ios = iosDriver({ axe, sleep, log() {} });
    await ios.edgeSwipe('left');
    await ios.edgeSwipe('right');
    await ios.pull();
    await assert.rejects(ios.swipeDown(), /No sheet/);
    shown = [{ AXLabel: 'Close', frame: { x: 10, y: 70, width: 40, height: 20 } }, { AXLabel: 'Notes', AXValue: '1' }, { AXLabel: 'Home', AXValue: null }];
    await ios.swipeDown();
    assert.deepEqual(calls, [
        'swipe --start-x 1 --start-y 400 --end-x 320 --end-y 400 --duration 0.4',
        'swipe --start-x 399 --start-y 400 --end-x 80 --end-y 400 --duration 0.4',
        'swipe --start-x 200 --start-y 240 --end-x 200 --end-y 600 --duration 0.6',
        'swipe --start-x 200 --start-y 80 --end-x 200 --end-y 760 --duration 0.3',
    ]);
    assert.deepEqual(await ios.selected(), ['Notes']);
    assert.deepEqual(await ios.names(), ['Chrome', 'Close', 'Notes', 'Home']);
    shown = [{ AXLabel: 'Notes', AXValue: 0 }, { AXLabel: 'Home', AXValue: 1 }];
    assert.deepEqual(await ios.selected(), ['Home']);
    calls.length = 0;
    await ios.back();
    await ios.menu('About');
    assert.deepEqual(calls.filter((line) => line.includes('--label')), ['tap --label Back', 'tap --label Menu', 'tap --label About']);
});

test('iOS taps by ID, then by label, and types over the old text', async () => {
    const calls = [];
    // What the field holds after typing: what was typed, or a sheet's leftover.
    let holds = (typed) => typed;
    let value;
    const axe = (...list) => {
        calls.push(list.join(' '));
        if (list[0] === 'type') value = holds(list[1]);
        if (list[0] === 'describe-ui') return { status: 0, stdout: JSON.stringify([{ AXLabel: 'Acme', frame: { width: 400, height: 800 }, children: [{ AXUniqueId: 'submit', AXLabel: 'Log in', AXValue: null }, { AXUniqueId: 'email', AXValue: value }] }]) };
        return { status: list.includes('--id') && list.includes('Log in') ? 1 : 0 };
    };
    const ios = iosDriver({ axe, sleep, log() {} });
    await ios.tap('Log in');
    await ios.fill('email', 'a b');
    assert.equal(await ios.text(), 'Acme | Log in | a b');
    assert.deepEqual(calls, [
        'tap --id Log in', 'tap --label Log in',
        'describe-ui', 'tap --id email', 'key-combo --modifiers 227 --key 4', 'key 42', 'type a b', 'describe-ui',
        'describe-ui',
    ]);
    // A password field shows a dot for each character, and one that lost keys has fewer.
    holds = (typed) => '•'.repeat(typed.length);
    await ios.fill('email', 'secret');
    holds = () => '•';
    await assert.rejects(ios.fill('email', 'secret'), /The email field held "•" after typing/);
    assert.equal(await iosDriver({ axe: () => ({ status: 0, stdout: '[]' }), sleep, log() {} }).text(), null);
});

// Stands in for AXe on a page of rows, which each swipe moves up by 280 points.
const longPage = (rows) => {
    const calls = [];
    let top = 0;
    // A field holds what was typed after a tap on it.
    const values = {};
    let tapped;
    const axe = (...list) => {
        if (list[0] === 'type') values[tapped] = list[1];
        if (list[0] === 'tap') tapped = list[2];
        if (list[0] === 'describe-ui') {
            const children = rows.map(([name, y]) => ({ AXUniqueId: name, AXLabel: name, AXValue: values[name], frame: { x: 0, y: y - top, width: 400, height: 40 } }));
            return { status: 0, stdout: JSON.stringify([{ AXLabel: 'Acme', frame: { x: 0, y: 0, width: 400, height: 800 }, children }]) };
        }
        calls.push(list.join(' '));
        if (list[0] === 'swipe') top += 280;
        return { status: list[0] === 'tap' && !rows.some(([name]) => name === list[2]) ? 1 : 0 };
    };
    return { calls, ios: iosDriver({ axe, sleep, log() {} }) };
};

test('iOS scrolls to a control that is in the tree but below the screen', async () => {
    const swipe = 'swipe --start-x 200 --start-y 560 --end-x 200 --end-y 280 --duration 0.4';
    const { calls, ios } = longPage([['Name', 100], ['password', 900]]);
    await ios.scrollTo('Name');
    assert.deepEqual(calls, []);
    await ios.fill('password', 'x');
    assert.deepEqual(calls.slice(0, 2), [swipe, 'tap --id password']);
    await assert.rejects(ios.scrollTo('Sign up'), /No Sign up on the native screen after scrolling down/);
});

test('iOS finds a row by its title, though its label has all its texts', async () => {
    const { calls, ios } = longPage([['Row 30, The text of a note.', 100], ['Row 3, The text of a note.', 200]]);
    await ios.scrollTo('Row 3');
    await ios.tap('Row 3');
    assert.equal(calls.at(-1), 'tap --label Row 3, The text of a note.');
});

test('two taps go out together on Android, and at once on iOS', async () => {
    const { adb, calls } = phone([login()]);
    await androidDriver({ adb, sleep }).tapTwice('submit');
    assert.equal(calls.at(-1), 'shell input tap 540 760; input tap 540 760');
    const { calls: taps, ios } = longPage([['submit', 100]]);
    await ios.tapTwice('submit');
    assert.deepEqual(taps, ['tap --id submit', 'tap --id submit']);
});

test('a button is scrolled to past a heading with its text', async () => {
    const heading = node({ text: 'Delete account', bounds: '[40,2000][400,2100]' });
    const button = node({ clickable: 'true', bounds: '[40,2200][400,2300]' }, node({ text: 'Delete account', bounds: '[60,2210][300,2290]' }));
    const shown = () => [dump(heading), dump(heading, button)];
    const plainly = phone(shown());
    await androidDriver({ adb: plainly.adb, sleep }).scrollTo('Delete account');
    assert.equal(plainly.actions().length, 0);
    const tappable = phone(shown());
    await androidDriver({ adb: tappable.adb, sleep }).scrollTo('Delete account', { tappable: true });
    assert.equal(tappable.actions().length, 1);
});

test('a field below the screen is scrolled to and then filled', async () => {
    const { adb, actions } = phone([dump(), dump(), dump(), dump(), dump(), login()]);
    await androidDriver({ adb, sleep }).fill('password', 'x');
    assert.match(actions()[0], /^shell input swipe/);
    assert.ok(actions().includes("shell input text 'x'"));
});

test('the saved pages are read by component, and an app that can\'t be read is an error', () => {
    const answer = (stdout) => savedPages(phone([''], { 'shell run-as com.acme.app': stdout }).adb, 'com.acme.app');
    assert.deepEqual(answer('{"component":"Dashboard","props":{}}\n\nend\n'), ['Dashboard']);
    assert.deepEqual(answer('end\n'), []);
    assert.throws(() => answer('run-as: package not debuggable: com.acme.app'), /could not be read: run-as/);
});

test('the last emailed link under a path is found in the server\'s log', () => {
    const log = 'GET http://127.0.0.1:8000/reset-password/old?email=a\n'
        + 'Reset password: http://127.0.0.1:8000/reset-password/n3w-_?email=ada%40example.com&amp;x=1\\n\\nThis link http://[ and `https://acme.test`.';
    assert.equal(linkTo('/reset-password', log), '/reset-password/n3w-_?email=ada%40example.com&x=1');
    assert.equal(linkTo('/verify-email', log), null);
});

test('an address is compared without its encoding, and a color without the profile of the screen', () => {
    assert.equal(plain('/dashboard?filter=a%7Cb%7Bc%7D%5Ed'), '/dashboard?filter=a|b{c}^d');
    assert.equal(plain('/notes?search=100%'), '/notes?search=100%');
    assert.ok(sameColor('#2563eb', '#3462e4'));
    assert.ok(!sameColor('#2563eb', '#ffffff'));
});

test('a page that keeps its text size fails the large text check', () => {
    assert.ok(textGrew(52.6, 62.6), 'iOS makes body text 1.19 times as large');
    assert.ok(textGrew(52.6, 68.4), 'Android 1.3 times');
    assert.ok(!textGrew(52.6, 52.6));
    assert.ok(!textGrew(undefined, 62.6));
    assert.ok(!textGrew(52.6, null));
});

test('a large text check compares two screens of the same page', () => {
    const steps = plans.hybrid.filter((step) => step.textLargerThan);
    assert.equal(steps.length, 1);
    for (const step of steps) {
        const before = plans.hybrid.slice(0, plans.hybrid.indexOf(step)).find(({ screen }) => screen === step.textLargerThan);
        assert.equal(before?.visit, step.visit);
        assert.ok(step.screen);
    }
});

test('each Android setting goes back to its old value, once', () => {
    const { adb, calls } = phone([''], {
        'shell settings get system font_scale': '1.15\n',
        'shell settings get secure show_ime_with_hard_keyboard': 'null\n',
        'shell settings get secure accessibility_non_interactive_ui_timeout_ms': '0\n',
        'shell settings get global hide_error_dialogs': '0\n',
        'shell settings get global sysui_demo_allowed': 'null\n',
        'shell cmd uimode night': 'Night mode: auto\n',
        'shell cmd overlay list': `android\n[ ] com.android.internal.display.cutout.emulation.tall\n[x] ${CUTOUT_OVERLAY}\n`,
        'shell cmd locale get-app-locales com.acme.app': 'Locales for com.acme.app for user 0 are [he,en-US]\n',
    });
    const restore = saveAndroidSettings(adb, 'com.acme.app');
    assert.ok(calls.every((line) => /settings get|night$|overlay list|get-app-locales/.test(line)), 'saving changes nothing');
    calls.length = 0;
    restore();
    restore();
    assert.deepEqual(calls, [
        'shell am broadcast -a com.android.systemui.demo -e command exit',
        'shell settings put system font_scale 1.15',
        'shell settings delete secure show_ime_with_hard_keyboard',
        'shell settings put secure accessibility_non_interactive_ui_timeout_ms 0',
        'shell settings put global hide_error_dialogs 0',
        'shell settings delete global sysui_demo_allowed',
        'shell cmd uimode night auto',
        `shell cmd overlay enable ${CUTOUT_OVERLAY}`,
        'shell cmd locale set-app-locales com.acme.app --locales he,en-US',
    ]);
});

test('with nothing set before, the app\'s language is cleared and unknown settings are left alone', () => {
    const { adb, calls } = phone([''], { 'shell cmd locale get-app-locales': 'Locales for com.acme.app for user 0 are []\n' });
    const restore = saveAndroidSettings(adb, 'com.acme.app');
    calls.length = 0;
    restore();
    assert.deepEqual(calls, ['shell am broadcast -a com.android.systemui.demo -e command exit', 'shell cmd locale set-app-locales com.acme.app']);
});

test('the proxy breaks the requests a fault names, and counts them', async (t) => {
    const seen = [];
    const server = http.createServer((request, response) => {
        seen.push(`${request.method} ${request.url}`);
        const json = request.url.startsWith('/json');
        response.writeHead(200, { 'content-type': json ? 'application/json' : 'text/html', 'content-length': json ? 14 : 26 });
        response.end(json ? '{"name":"Ada"}' : '<head></head><p>hello</p> ');
    });
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    const proxy = await startProxy({ port: 0, serverPort: server.address().port });
    t.after(() => {
        proxy.close();
        server.closeAllConnections();
        server.close();
    });
    const get = (path, options) => fetch(`http://127.0.0.1:${proxy.port}${path}`, options);

    assert.equal(await (await get('/login')).text(), '<head><script src="/__lairport/driver.js"></script></head><p>hello</p> ');
    assert.equal(proxy.requestCount('GET', '/login'), 1);

    proxy.fault({ path: '/login', method: 'POST', status: 403, headers: { 'x-csrf-error': 'expired' } });
    assert.equal(proxy.requestCount('GET', '/login'), 0, 'counting starts again');
    const refused = await get('/login?a=1', { method: 'POST', body: 'x' });
    assert.deepEqual([refused.status, refused.headers.get('x-csrf-error')], [403, 'expired']);
    assert.equal((await get('/login')).status, 200, 'another method is untouched');
    assert.deepEqual([proxy.requestCount('POST', '/login'), proxy.requestCount('GET', '/login')], [1, 1]);
    assert.deepEqual(proxy.requestKeys('POST', '/login'), [null], 'a request without a key counts too');
    for (const key of ['a', 'a', 'b']) await get('/login', { method: 'POST', headers: { 'idempotency-key': key } });
    assert.deepEqual(proxy.requestKeys('POST', '/login'), [null, 'a', 'b']);
    assert.deepEqual(proxy.requestKeys('POST', '/register'), []);
    assert.ok(!seen.includes('POST /login?a=1'), 'the server never sees it');

    proxy.fault({ path: '/login', close: true });
    await assert.rejects(get('/login'));
    assert.equal(proxy.requestCount('GET', '/login'), 1);
    assert.equal((await get('/register')).status, 200, 'another path is untouched');

    proxy.fault({ path: '/json', rewrite: (body) => body.replace('"name"', '"full_name"'), headers: { 'x-fault': 'yes' } });
    const changed = await get('/json');
    assert.deepEqual(await changed.json(), { full_name: 'Ada' });
    assert.equal(changed.headers.get('x-fault'), 'yes');

    proxy.fault({ path: '/slow', delay: 300 });
    const started = Date.now();
    assert.equal((await get('/slow')).status, 200);
    assert.ok(Date.now() - started >= 290);

    proxy.clearFaults();
    assert.equal((await get('/login')).status, 200);
    assert.deepEqual(await (await get('/json')).json(), { name: 'Ada' });
});

test('a page says where it is, only when asked to', async (t) => {
    const server = http.createServer((request, response) => response.writeHead(200, { 'content-type': 'text/html' }).end('<head></head>'));
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    const proxy = await startProxy({ port: 0, serverPort: server.address().port, where: true });
    t.after(() => {
        proxy.close();
        server.closeAllConnections();
        server.close();
    });
    assert.match(await (await fetch(`http://127.0.0.1:${proxy.port}/`)).text(), /__lairport\/where/);
    assert.equal(proxy.where(), null);
    await fetch(`http://127.0.0.1:${proxy.port}/__lairport/where`, { method: 'POST', body: JSON.stringify({ at: '/notes?show=open', scroll: 40 }) });
    assert.deepEqual([proxy.where().at, proxy.where().scroll], ['/notes?show=open', 40]);
    t.mock.timers.enable({ apis: ['Date'], now: Date.now() + 6000 });
    assert.equal(proxy.where(), null, 'a page that went quiet is not on screen');
});

test('the proxy takes the whole server away, and its pages can still report', async (t) => {
    const server = http.createServer((request, response) => response.writeHead(200, { 'content-type': 'text/html' }).end('<head></head>'));
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    // A free port for the pages' own calls.
    const free = http.createServer();
    await new Promise((done) => free.listen(0, '127.0.0.1', done));
    const controlPort = free.address().port;
    await new Promise((done) => free.close(done));
    const proxy = await startProxy({ port: 0, serverPort: server.address().port, where: true, controlPort });
    t.after(() => {
        proxy.close();
        server.closeAllConnections();
        server.close();
    });
    const get = (options) => fetch(`http://127.0.0.1:${proxy.port}/notes`, options);
    const say = (text) => fetch(`http://127.0.0.1:${controlPort}/__lairport/where`, { method: 'POST', body: JSON.stringify({ at: '/notes', text }) });

    assert.match(await (await get()).text(), new RegExp(`127.0.0.1:${controlPort}/__lairport/where`));
    const driver = await (await fetch(`http://127.0.0.1:${proxy.port}/__lairport/driver.js`)).text();
    assert.equal(driver.match(new RegExp(`http://127.0.0.1:${controlPort}/__lairport/(next|report)`, 'g'))?.length, 2, 'the driver asks and reports there');

    await proxy.setServer('stopped');
    // The first can still use the connection from before, which has just closed.
    await get().catch(() => {});
    await assert.rejects(get(), (error) => error.cause.code === 'ECONNREFUSED');
    assert.equal((await say('Not sent')).headers.get('access-control-allow-origin'), '*');
    await say('Sent');
    assert.ok(proxy.showed('Not sent'), 'a text that is gone by now');
    proxy.clearTexts();
    assert.ok(!proxy.showed('Not sent'));

    await proxy.setServer('502');
    assert.equal((await get()).status, 502);

    await proxy.setServer('hang');
    await assert.rejects(get({ signal: AbortSignal.timeout(300) }), { name: 'TimeoutError' });
    const waiting = get();
    await new Promise((done) => setTimeout(done, 200));
    await proxy.setServer('up');
    await assert.rejects(waiting, 'the connection ends without an answer');
    assert.equal((await get()).status, 200);
    await assert.rejects(proxy.setServer('down'), /no server mode down/);
});

test('each check on a native screen has a label for the report', () => {
    for (const step of Object.values(plans).flat()) {
        if (step.nativeText || step.nativeBanner || step.nativeGone || step.requests || step.savedPages || step.paints || step.at !== undefined) assert.ok(step.label, JSON.stringify(step));
        // These are read together with `at`, and would otherwise be skipped.
        if (step.scrolled || step.loads !== undefined || step.nativeSelected !== undefined || step.nativeHidden || step.typed || step.pageText || step.drawn || step.sameHistory || step.noFrame || step.wide !== undefined || step.relaunch || step.installOver) assert.ok(step.at !== undefined, JSON.stringify(step));
        assert.ok(!('native' in step), `${step.label} uses \`native\`, which is now \`nativeText\``);
    }
});

test('a step that logs in fills the whole form, since a step taken again finds it empty', () => {
    const logins = plans.native.filter((step) => step.visit === '/login' && step.nativeTap);
    assert.equal(logins.length, 6);
    for (const step of logins) assert.deepEqual(Object.keys(step.nativeFill), ['email', 'password'], step.label);
});

test('the chrome plan taps the header\'s own Back on Android, where nativeBack is the system\'s', () => {
    assert.ok(plans.chrome.some((step) => step.only === 'android' && step.nativeTap === 'Back' && step.at));
});

test('the hybrid plan closes the app right after the login, and installs over it, on both phones', () => {
    const login = plans.hybrid.findIndex((step) => step.relaunch);
    for (const step of plans.hybrid.slice(login, login + 2)) assert.ok(step.phone && !step.only && step.at === '/dashboard', step.label);
    assert.deepEqual(Object.keys(plans.hybrid[login].fill), ['email', 'password']);
    assert.ok(plans.hybrid[login + 1].installOver);
});

test('making the activity again counts only when each new one loads a page', async () => {
    const taken = [];
    const device = { recreate: (on) => taken.push(on) };
    const proxy = (...answers) => ({ reports: [], nextReport: async () => answers.shift() });
    assert.equal(await recreateActivity(device, proxy({ type: 'ready' }, { type: 'ready' })), true);
    assert.equal(await recreateActivity(device, proxy(null, { type: 'ready' })), false);
    assert.equal(await recreateActivity(device, proxy({ type: 'ready' }, null)), false);
    assert.deepEqual(taken, [true, false, true, false, true, false], 'the overlay is always turned off again');
});

test('the native plan breaks the login form in each way and reads its message', () => {
    const messages = plans.native.filter((step) => step.nativeBanner && step.at === '/login');
    const faults = plans.native.filter((step) => step.fault?.path === '/login').map(({ fault }) => fault.status ?? 'closed');
    assert.deepEqual(faults, [500, 429, 'closed', 403]);
    assert.equal(new Set(messages.map((step) => step.nativeBanner)).size, faults.length);
    for (const step of messages) assert.equal(step.nativeText, step.nativeFill.email, 'the typed email stays');
});

test('the native plan makes the activity again and then reads its screen', () => {
    const step = plans.native.find((step) => step.recreate);
    assert.equal(step?.visit, '/dashboard');
    assert.ok(step.nativeText && step.label);
});

test('an app\'s server starts with cargo or npm, through a shell on Windows for npm', () => {
    assert.deepEqual(serverCommand('cargo run', 'linux'), ['cargo', ['run', '-q']]);
    assert.deepEqual(serverCommand('cargo run', 'win32'), ['cargo.exe', ['run', '-q']]);
    assert.deepEqual(serverCommand('node server.mjs', 'darwin'), ['npm', ['run', '-s', 'dev:server']]);
    assert.deepEqual(serverCommand('node server.mjs', 'win32'), ['cmd.exe', ['/d', '/s', '/c', 'npm run -s dev:server']]);
});

test('a step taken again starts from the page that the steps before it opened', () => {
    const android = (step) => Boolean(step.only && step.only !== 'android');
    const before = (kit, test) => stepsBefore(plans[kit], plans[kit].findIndex(test), android);

    const star = before('chrome', (step) => step.nativeTap === 'Star');
    assert.equal(star.findLast((step) => step.visit).visit, '/home');
    assert.equal(star.at(-1).click, 'Header buttons');

    // The server is up for the page, and away again for the link.
    const link = before('chrome', (step) => step.label === "The link's page opens once the server answers");
    assert.deepEqual(link.slice(-3).map(({ server, visit, click }) => ({ server, visit, click })), [
        { server: 'up', visit: undefined, click: undefined },
        { server: undefined, visit: '/notes', click: undefined },
        { server: 'stopped', visit: undefined, click: 'Note 7' },
    ]);
    const offline = before('chrome', (step) => step.server === 'up' && step.at === '/notes');
    assert.deepEqual(offline.map(({ server, restart, nativeTap }) => ({ server, restart, nativeTap })), [
        { server: 'up', restart: undefined, nativeTap: undefined },
        { server: 'stopped', restart: true, nativeTap: undefined },
        { server: undefined, restart: undefined, nativeTap: 'Notes' },
    ]);

    // A visit needs only the history. Another platform's visit is no page this app was on.
    assert.deepEqual(stepsBefore([{ visit: '/a' }, { click: 'B' }, { only: 'ios', visit: '/c' }, { visit: '/d' }], 3, android), [{ visit: '/a' }, { server: 'up' }]);
    // A form saved to the database isn't sent twice.
    assert.deepEqual(stepsBefore([{ visit: '/a' }, { fill: { name: 'Apples' } }, { query: '' }], 2), [{ visit: '/a' }, { server: 'up' }]);
    // Nor in a plan that also says where a step leaves the page.
    assert.deepEqual(stepsBefore([{ visit: '/a' }, { fill: { name: 'Apples' } }, { click: 'B', at: '/b' }, { query: '' }], 2), [{ visit: '/a' }, { server: 'up' }]);
    // The app opens again after its upgrade, and keeps none of the older one's history.
    assert.deepEqual(stepsBefore([{ visit: '/a' }, { installOver: true }, { visit: '/b' }, { visit: '/c' }], 3), [{ visit: '/b' }, { server: 'up' }]);
    // A screenshot taken before stays as it was.
    assert.deepEqual(stepsBefore([{ visit: '/a', screen: 'a' }, { click: 'B' }], 1), [{ server: 'up' }, { visit: '/a' }]);
});

test('a command that no page took does not reach the next page', async (t) => {
    const proxy = await startProxy({ port: 0, serverPort: 1 });
    t.after(() => proxy.close());
    const url = `http://127.0.0.1:${proxy.port}/__lairport`;
    assert.equal(await proxy.command({ type: 'click', text: 'Old' }, 0), null);
    await fetch(`${url}/report`, { method: 'POST', body: JSON.stringify({ type: 'ready', page: 'new' }) });
    const next = fetch(`${url}/next?page=new`).then((response) => response.json());
    const sent = proxy.command({ type: 'click', text: 'New' }, 2);
    assert.equal((await next).text, 'New');
    await sent;
});

// A folder with an app and its server for the real run.mjs, which `start` runs until the test ends.
async function madeApp(t) {
    const dir = mkdtempSync(join(tmpdir(), 'lairport-visual-'));
    const file = (name, text, mode) => {
        writeFileSync(join(dir, name), text, { mode });
        return join(dir, name);
    };
    const pid = (name) => Number(existsSync(join(dir, name)) && readFileSync(join(dir, name), 'utf8'));
    const runs = (id) => {
        try {
            return process.kill(id, 0);
        } catch {
            return false;
        }
    };
    // The check needs two free ports in a row.
    const free = () => new Promise((done) => {
        const first = http.createServer().listen(0, '127.0.0.1', () => {
            const { port } = first.address();
            const second = http.createServer();
            const close = (found) => first.close(() => done(found));
            second.on('error', () => close(null)).listen(port + 1, '127.0.0.1', () => second.close(() => close(port)));
        });
    });
    let port = null;
    while (!port) port = await free();

    file('package.json', JSON.stringify({ scripts: { 'dev:server': 'node server.cjs' } }));
    file('server.cjs', `require('node:fs').writeFileSync('server.pid', String(process.pid));
require('node:http').createServer((request, response) => response.end('ok')).listen(process.env.SERVER_PORT, '127.0.0.1');`);
    file('lairport.toml', '[app]\nid = "com.acme.app"\n');
    // Only comparing images needs these packages, and no check here gets that far.
    const hooks = file('hooks.mjs', `import { registerHooks } from 'node:module';
registerHooks({ resolve: (name, context, next) => ['pixelmatch', 'pngjs', 'sharp'].includes(name)
    ? { url: 'data:text/javascript,export default null; export const PNG = null', shortCircuit: true } : next(name, context) });`);

    let check;
    const start = (platform, kit, bundle, env = {}) => {
        check = spawn(process.execPath, ['--import', hooks, fileURLToPath(new URL('run.mjs', import.meta.url)),
            '--platform', platform, '--kit', kit, '--app', dir, '--bundle', bundle, '--out', join(dir, 'out'), '--port', String(port)],
        { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, ...env } });
        const running = { check, output: '', exited: new Promise((done) => check.on('exit', done)) };
        check.stdout.on('data', (text) => (running.output += text));
        check.stderr.on('data', (text) => (running.output += text));
        return running;
    };
    t.after(() => {
        check?.kill('SIGKILL');
        for (const id of [pid('app.pid'), pid('server.pid')]) if (id && runs(id)) process.kill(id);
        rmSync(dir, { recursive: true, force: true });
    });
    return { dir, port, file, pid, runs, start };
}

test('a server that cannot start ends the check with the reason', { skip: process.platform === 'win32' }, async (t) => {
    const { dir, start } = await madeApp(t);
    const running = start('desktop-linux', 'default', 'acme', { PATH: dir });
    assert.equal(await running.exited, 1, running.output);
    assert.match(running.output, /The app's server didn't start: spawn npm ENOENT\./);
});

test('an app that closes under a click gets the clicks before it again', { skip: process.platform === 'win32' }, async (t) => {
    const { dir, port, file, start } = await madeApp(t);
    // `adb` for a phone whose app is on screen unless the file `left` is there.
    file('adb', `#!${process.execPath}
const fs = require('node:fs');
const line = process.argv.slice(2).join(' ');
if (line.includes('pm path')) console.log('package:app');
if (line.includes('monkey')) { fs.rmSync(${JSON.stringify(join(dir, 'left'))}, { force: true }); fs.appendFileSync(${JSON.stringify(join(dir, 'launches'))}, '.'); }
if (line.includes('dumpsys activity')) console.log('topResumedActivity=' + (fs.existsSync(${JSON.stringify(join(dir, 'left'))}) ? 'com.android.launcher/.Home' : 'com.acme.app/.Main'));
`, 0o755);
    const running = start('android', 'dont-text-them', 'app.apk', { PATH: `${dir}:${process.env.PATH}` });

    // The app's page: it takes each command, and the app closes once, under the second click.
    const url = `http://127.0.0.1:${port}/__lairport`;
    const launches = () => (existsSync(join(dir, 'launches')) ? readFileSync(join(dir, 'launches'), 'utf8').length : 0);
    const got = [];
    let over = false;
    running.exited.then(() => (over = true));
    const app = async () => {
        for (let shown = 0; !over;) {
            if (launches() === shown) {
                await new Promise((done) => setTimeout(done, 50));
                continue;
            }
            shown = launches();
            got.push('launch');
            const ready = () => fetch(`${url}/report`, { method: 'POST', body: JSON.stringify({ type: 'ready', page: String(shown), path: '/', dark: false }) });
            await ready();
            while (!over && !existsSync(join(dir, 'left'))) {
                const response = await fetch(`${url}/next?page=${shown}`);
                if (response.status !== 200) continue;
                const command = await response.json();
                got.push(command.path ?? command.text);
                if (shown === 1 && got.length === 4) file('left', '');
                await ready();
            }
        }
    };
    // The proxy closes the last request when the check ends.
    await Promise.all([running.exited, app().catch(() => {})]);

    const [first, second, third] = plans['dont-text-them'].flatMap((step) => step.click ?? []);
    assert.deepEqual(got, ['launch', '/', first, second, 'launch', '/', first, second, third], running.output);
    const results = JSON.parse(readFileSync(join(dir, 'out/results.json'), 'utf8'));
    assert.equal(results.retries.length, 1);
    assert.deepEqual(results.screens.map(({ name }) => name), ['first-page', 'three-flags']);
});

test('a stopped check closes the desktop app and the server', { skip: process.platform !== 'linux' }, async (t) => {
    const { file, pid, runs, start } = await madeApp(t);
    const bundle = file('acme', '#!/bin/sh\necho $$ > app.pid\nexec sleep 120\n', 0o755);
    const until = async (test) => {
        for (let tries = 0; tries < 300 && !test(); tries++) await new Promise((done) => setTimeout(done, 100));
        return test();
    };
    const running = start('desktop-linux', 'hybrid', bundle);
    assert.ok(await until(() => pid('app.pid') && pid('server.pid')), running.output);
    running.check.kill('SIGINT');
    assert.equal(await running.exited, 130, running.output);
    assert.ok(await until(() => !runs(pid('server.pid'))), 'the server still runs');
    assert.ok(await until(() => !runs(pid('app.pid'))), 'the app still runs');
});
