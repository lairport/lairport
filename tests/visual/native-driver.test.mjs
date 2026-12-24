import assert from 'node:assert/strict';
import http from 'node:http';
import { test } from 'node:test';
import { androidDriver, CUTOUT_OVERLAY, findNode, inputTexts, iosDriver, parseDump, saveAndroidSettings } from './native-driver.mjs';
import { plans } from './plans.mjs';
import { startProxy } from './proxy.mjs';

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

test('iOS taps by ID, then by label, and types over the old text', async () => {
    const calls = [];
    const axe = (...list) => {
        calls.push(list.join(' '));
        if (list[0] === 'describe-ui') return { status: 0, stdout: JSON.stringify([{ AXLabel: 'Acme', frame: { width: 400, height: 800 }, children: [{ AXUniqueId: 'submit', AXLabel: 'Log in', AXValue: null }] }]) };
        return { status: list.includes('--id') && list.includes('Log in') ? 1 : 0 };
    };
    const ios = iosDriver({ axe, sleep, log() {} });
    await ios.tap('Log in');
    await ios.fill('email', 'a b');
    await ios.scrollTo('submit');
    await ios.scrollTo('Log in');
    assert.equal(await ios.text(), 'Acme | Log in');
    assert.deepEqual(calls, [
        'tap --id Log in', 'tap --label Log in',
        'tap --id email', 'key-combo --modifiers 227 --key 4', 'key 42', 'type a b',
        'describe-ui', 'swipe --start-x 200 --start-y 560 --end-x 200 --end-y 280 --until-id submit',
        'describe-ui', 'swipe --start-x 200 --start-y 560 --end-x 200 --end-y 280 --until-label Log in',
        'describe-ui',
    ]);
    assert.equal(await iosDriver({ axe: () => ({ status: 0, stdout: '[]' }), sleep, log() {} }).text(), null);
});

test('each Android setting goes back to its old value, once', () => {
    const { adb, calls } = phone([''], {
        'shell settings get system font_scale': '1.15\n',
        'shell settings get secure show_ime_with_hard_keyboard': 'null\n',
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

test('each check on a native screen has a label for the report', () => {
    for (const step of Object.values(plans).flat()) {
        if (step.nativeText || step.nativeGone || step.requests) assert.ok(step.label, JSON.stringify(step));
        assert.ok(!('native' in step), `${step.label} uses \`native\`, which is now \`nativeText\``);
    }
});
