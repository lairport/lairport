// The proxy between a made app and its Laravel server. It adds driver.js to every page, hands
// that script its commands, and keeps what the pages report. It can also break the server on
// purpose: answer with an error, close the connection, wait, or change a reply. Or it can take the
// whole server away.
import { readFileSync } from 'node:fs';
import http from 'node:http';
import https from 'node:https';

const pageProps = (html) => {
    const json = /<script[^>]*data-page[^>]*>([\s\S]*?)<\/script>/.exec(html)?.[1]
        ?? /data-page="([^"]*)"/.exec(html)?.[1]?.replace(/&quot;/g, '"').replace(/&#039;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');
    try {
        return JSON.parse(json ?? 'null')?.props ?? null;
    } catch {
        return null;
    }
};

// A page that shows the safe areas and has a field at the bottom of the screen, for the keyboard.
const insetsPage = `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"><title>Insets</title>
<style>body { margin: 0; min-height: 100vh; font: 16px system-ui, sans-serif; background: #fff; color: #18181b; }
main { padding: max(16px, env(safe-area-inset-top)) max(16px, env(safe-area-inset-right)) 0 max(16px, env(safe-area-inset-left)); }
textarea { position: fixed; left: 0; right: 0; bottom: 0; height: 22vh; box-sizing: border-box; width: 100%; border: 0; border-top: 2px solid #18181b;
  padding: 12px 16px env(safe-area-inset-bottom); font: inherit; background: #f4f4f5; }</style>
<script src="/__lairport/driver.js"></script></head>
<body><main><h1>Safe areas</h1><p>The page starts below the status bar, and the field stays above the keyboard.</p></main>
<textarea aria-label="Note" placeholder="Type a note"></textarea></body></html>`;

// Says where the page is twice a second, since an Inertia visit or Back that a tap on a native
// control starts isn't reported by driver.js. It adds what the page shows and what its fields hold,
// how long its history is, whether a native screen draws it, whether it is wider than tall, whether
// it has a frame, which is where Inertia shows an answer that is no page of the app, and how wide the
// first word of its first paragraph is. A width tells the text's size: unlike a height, it isn't rounded.
const whereScript = (origin, nonce) => `<script${nonce}>setInterval(() => fetch('${origin}/__lairport/where', { method: 'POST',
  body: JSON.stringify({ at: location.pathname + location.search, scroll: Math.round(scrollY), history: history.length,
    wide: innerWidth > innerHeight, frame: document.querySelector('iframe') !== null,
    drawn: document.documentElement.dataset.lairportScreen === undefined ? 'web' : 'native', text: document.body.innerText,
    typed: Object.fromEntries([...document.querySelectorAll('input[name]')].map((field) => [field.name, field.value])),
    word: (() => {
      const text = document.createTreeWalker(document.querySelector('p') ?? document.createElement('p'), NodeFilter.SHOW_TEXT).nextNode();
      const word = /\\S+/.exec(text?.data);
      if (!text || !word) return null;
      const range = document.createRange();
      range.setStart(text, word.index);
      range.setEnd(text, word.index + word[0].length);
      return range.getBoundingClientRect().width;
    })() }) }).catch(() => {}), 500)</script>`;

// Reports each promise that a page leaves rejected, which a user never sees and a test easily misses.
const rejectionScript = (origin, nonce) => `<script${nonce}>addEventListener('unhandledrejection', ({ reason }) => fetch('${origin}/__lairport/rejection', { method: 'POST', keepalive: true,
  body: JSON.stringify({ at: location.pathname, message: String(reason?.message ?? reason) }) }).catch(() => {}))</script>`;

// A page that calls the app's native side through the @lairport/core that the app's own pages use.
// tests/starter-kits/upgrade-app adds the command `upgrade_check`, which an app from before it lacks.
const nativePage = (scripts) => `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Native calls</title>
<script src="/__lairport/driver.js"></script>${scripts}</head><body><main></main><script type="module">
import { native } from '/__lairport/core.js';
const say = (text) => document.querySelector('main').append(Object.assign(document.createElement('p'), { textContent: text }));
say('upgrade_check: ' + (native.supports('upgrade_check') ? 'in this app.' : 'not in this app.'));
// Neither call may fail. The second asks the plugin itself, since an app without haptics does nothing.
await native.haptics.impact();
await window.__TAURI_INTERNALS__.invoke('plugin:haptics|impact_feedback', { style: 'medium' });
say('Haptics: played by the app.');
await native.toast('Saved.');
say('Toast: ' + (document.querySelector('[data-lairport-toast]') ? 'drawn in the page.' : 'shown by the app.'));
</script></body></html>`;

// Starts the proxy on `port`, in front of the Laravel server on `serverPort` or the deployed one at
// `upstreamUrl`. `publicUrl` is the address the app loads when it isn't the proxy's own. With
// `tls`, `{ port, cert, key }`, it also answers HTTPS there. With `where`, each page keeps saying
// where it is. With `watchRejections`, each says which promises it left rejected. `core` is the file of
// @lairport/core for the page of native calls. With `controlPort`, the pages take their commands
// and report there, so they can still do both while the server is away.
export async function startProxy({ port, serverPort, publicUrl = null, upstreamUrl = null, tls = null, where = false, watchRejections = false, core = null, controlPort = null, log = () => {} }) {
    // A release build loads no plain http.
    const control = controlPort ? `${tls ? `https://${publicUrl.hostname}` : 'http://127.0.0.1'}:${controlPort}` : '';
    const driver = readFileSync(new URL('../../crates/cli/verify/driver.js', import.meta.url), 'utf8')
        .replace(/(fetch\(['`])(\/__lairport\/)/g, (_, call, path) => `${call}${control}${path}`)
        // `lairport verify` calls no command with arguments, and turning the app on its side does.
        .replace('ipc.invoke(command.command)', 'ipc.invoke(command.command, command.args)');
    const reports = [];
    const rejections = [];
    const commands = [];
    let waiting = [];
    let currentPage = null;
    let reportArrived = () => {};
    let commandId = 0;
    // The session and CSRF cookies the server hands out, which must never show up in a log.
    const secrets = new Set();
    // Full page loads by address, so a deep link can be shown to open its page exactly once.
    const pageLoads = new Map();
    let faults = [];
    let requests = new Map();
    let keys = new Map();
    let lastWhere = null;
    let texts = [];
    let mode = 'up';
    // The requests that `hang` leaves without an answer.
    const held = new Set();

    const check = {
        reports,
        // The promises that pages left rejected, but for those while a fault was set, which can be its own.
        rejections,
        secrets,
        pageLoads,
        // Right to left: each page gets dir="rtl", as an app in Arabic or Hebrew would set it.
        rtl: false,
        // With a deployed server, the props of the last full page it sent, such as auth.user.
        lastProps: null,

        // The path and query of the page on screen, and how far it is scrolled, or null when none has
        // said so for 5 seconds.
        where() {
            return lastWhere && Date.now() - lastWhere.time < 5000 ? lastWhere : null;
        },

        // Whether the page showed this text since clearTexts(), also for a moment, as a message does.
        showed(text) {
            return texts.some((shown) => shown.includes(text));
        },
        clearTexts() {
            texts = [];
        },

        // Takes the whole server away, or brings it back: `stopped` refuses each connection, `hang`
        // takes requests and never answers, `502` answers as a proxy without its server does, and
        // `up` is the server itself.
        get mode() {
            return mode;
        },
        async setServer(next) {
            if (!['up', 'stopped', 'hang', '502'].includes(next)) throw new Error(`There is no server mode ${next}.`);
            if (next === mode) return;
            const before = mode;
            mode = next;
            log(`The server is now ${next}.`);
            if (next === 'stopped') await Promise.all(listeners.map(stop));
            else if (before === 'stopped') await Promise.all(listeners.map(listen));
            for (const socket of held) socket.destroy();
            held.clear();
        },

        // Waits for driver.js to report after the given count of reports.
        async nextReport(after, seconds) {
            const deadline = Date.now() + seconds * 1000;
            while (reports.length <= after && Date.now() < deadline) {
                await new Promise((done) => {
                    reportArrived = done;
                    setTimeout(done, 1000);
                });
            }
            return reports.length > after ? reports[reports.length - 1] : null;
        },

        async command(body, seconds = 60) {
            const after = reports.length;
            const command = { id: ++commandId, ...body };
            commands.push(command);
            deliver();
            const report = await check.nextReport(after, seconds);
            // One that no page took, as when the app closed, must not reach the next page.
            if (commands.includes(command)) commands.splice(commands.indexOf(command), 1);
            return report;
        },

        // Breaks each request to `path`, a path or a pattern for one, or only those with `method`,
        // until clearFaults(). `status` answers in the server's place, `close` drops the connection,
        // `delay` waits that many milliseconds first, and `rewrite` changes the reply's text with a
        // function, and its status when the fault has one. `headers` join the answer's own. The last fault that matches wins. Counting
        // starts again.
        fault(rule) {
            faults.push(rule);
            requests = new Map();
            keys = new Map();
        },
        clearFaults() {
            faults = [];
        },

        // How many requests the app made since the last fault was set, or since the start.
        requestCount(method, path) {
            return requests.get(`${method} ${path}`) ?? 0;
        },

        // The different idempotency keys of those requests, with null for one that had none.
        requestKeys(method, path) {
            return [...(keys.get(`${method} ${path}`) ?? [])];
        },

        close() {
            for (const { server } of [...listeners, ...controls]) {
                server.close();
                server.closeAllConnections();
            }
        },
    };

    // Sends the next command to the page that reported last, which is the one on screen.
    function deliver() {
        const index = waiting.findIndex((poll) => poll.page === currentPage);
        if (commands.length && index >= 0) {
            const [{ response }] = waiting.splice(index, 1);
            const next = commands.shift();
            log(`Sending ${next.type} ${next.path ?? next.text ?? Object.keys(next.fields ?? {}).join(', ')}.`);
            response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(next));
        }
    }

    // The inline scripts that every page gets.
    const pageScripts = (nonce) => `${watchRejections ? rejectionScript(control, nonce) : ''}${where ? whereScript(control, nonce) : ''}`;

    const handle = (request, response) => {
        // With a port of its own for these, the page calls them from another origin.
        if (control && request.url.startsWith('/__lairport/')) response.setHeader('access-control-allow-origin', '*');
        if (request.url === '/__lairport/insets') {
            return response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(insetsPage);
        }
        if (request.url === '/__lairport/native') {
            return response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(nativePage(pageScripts('')));
        }
        if (core && request.url === '/__lairport/core.js') {
            return response.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(readFileSync(core));
        }
        if (request.url === '/__lairport/rejection') {
            let body = '';
            request.on('data', (chunk) => (body += chunk));
            request.on('end', () => {
                const { at, message } = JSON.parse(body);
                log(`Unhandled rejection on ${at}: ${message}`);
                if (!faults.length) rejections.push(`${at}: ${message}`);
                response.writeHead(204).end();
            });
            return;
        }
        if (request.url === '/__lairport/driver.js') {
            return response.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' }).end(driver);
        }
        if (request.url.startsWith('/__lairport/next')) {
            const poll = { page: new URL(request.url, 'http://check').searchParams.get('page'), response };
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
        if (request.url === '/__lairport/where') {
            let body = '';
            request.on('data', (chunk) => (body += chunk));
            request.on('end', () => {
                lastWhere = { ...JSON.parse(body), time: Date.now() };
                texts.push(lastWhere.text ?? '');
                response.writeHead(204).end();
            });
            return;
        }
        if (request.url === '/__lairport/report') {
            let body = '';
            request.on('data', (chunk) => (body += chunk));
            request.on('end', () => {
                const report = JSON.parse(body);
                reports.push(report);
                if (report.type === 'ready') currentPage = report.page;
                log(`Page reports ${report.type}: ${report.path ?? ''} ${report.message ?? ''}`.trim());
                reportArrived();
                response.writeHead(204).end();
                deliver();
            });
            return;
        }
        if (mode === 'hang') return void held.add(request.socket);
        if (mode === '502') {
            request.resume();
            return response.writeHead(502, { 'content-type': 'text/html; charset=utf-8' }).end('<h1>502 Bad Gateway</h1>');
        }
        const path = request.url.split('?')[0];
        const counted = `${request.method} ${path}`;
        requests.set(counted, (requests.get(counted) ?? 0) + 1);
        keys.set(counted, (keys.get(counted) ?? new Set()).add(request.headers['idempotency-key'] ?? null));
        const fault = faults.findLast((rule) => (rule.path instanceof RegExp ? rule.path.test(path) : rule.path === path) && (!rule.method || rule.method === request.method));
        if (fault?.delay) return setTimeout(() => answer(request, response, fault), fault.delay);
        answer(request, response, fault);
    };

    function answer(request, response, fault) {
        if (fault?.close) return request.socket.destroy();
        if (fault?.status && !fault.rewrite) {
            request.resume();
            // As Laravel's own error pages say. A WebView may otherwise keep the answer.
            return response.writeHead(fault.status, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-cache, private', ...fault.headers }).end(`<h1>${fault.status}</h1>`);
        }
        const headers = { ...request.headers };
        delete headers['accept-encoding'];
        // A deployed server sees its own address, as if the app had loaded it directly.
        if (upstreamUrl) {
            headers.host = upstreamUrl.host;
            for (const name of ['origin', 'referer']) {
                if (headers[name]) headers[name] = headers[name].replace(/^https?:\/\/[^/]+/, upstreamUrl.origin);
            }
        }
        const target = upstreamUrl
            ? { protocol: 'https:', host: upstreamUrl.hostname, port: upstreamUrl.port || 443, servername: upstreamUrl.hostname }
            : { host: '127.0.0.1', port: serverPort };
        const upstream = (upstreamUrl ? https : http).request({ ...target, method: request.method, path: request.url, headers }, (reply) => {
            if (upstreamUrl) {
                // The app talks plain http to the proxy: keep its redirects here, and its cookies too,
                // which a Secure flag would keep off http.
                if (reply.headers.location?.startsWith(upstreamUrl.origin)) {
                    reply.headers.location = reply.headers.location.slice(upstreamUrl.origin.length) || '/';
                }
                reply.headers['set-cookie'] &&= [reply.headers['set-cookie']].flat()
                    .map((cookie) => cookie.replace(/;\s*secure/gi, '').replace(/;\s*(domain=[^;]*|partitioned)/gi, '').replace(/samesite=none/gi, 'SameSite=Lax'));
                delete reply.headers['strict-transport-security'];
            }
            // Behind a tunnel the server sees plain http and doesn't trust its X-Forwarded-Proto (Laravel
            // Cloud is trusted on its own), so it redirects to http://<public host>. A release build
            // won't load that; put back the https the app came in on.
            if (publicUrl && reply.headers.location?.startsWith(`http://${publicUrl.host}`)) {
                reply.headers.location = `https://${reply.headers.location.slice('http://'.length)}`;
            }
            for (const cookie of [reply.headers['set-cookie'] ?? []].flat()) {
                const [, name, value] = /^([^=]+)=([^;]*)/.exec(cookie) ?? [];
                if (value && /session|xsrf/i.test(name)) {
                    secrets.add(value);
                    secrets.add(decodeURIComponent(value));
                }
            }
            const html = (reply.headers['content-type'] ?? '').includes('text/html');
            if (html && request.method === 'GET') pageLoads.set(request.url, (pageLoads.get(request.url) ?? 0) + 1);
            const status = fault?.status ?? reply.statusCode;
            const replyHeaders = { ...reply.headers, ...fault?.headers };
            if (!html && !fault?.rewrite) {
                response.writeHead(status, replyHeaders);
                return reply.pipe(response);
            }
            const chunks = [];
            reply.on('data', (chunk) => chunks.push(chunk));
            reply.on('end', () => {
                let page = Buffer.concat(chunks).toString('utf8');
                if (fault?.rewrite) page = fault.rewrite(page);
                if (html) {
                    // A built kit's policy blocks an inline script without the nonce of that page.
                    const [, value] = /'nonce-([^']+)'/.exec(replyHeaders['content-security-policy']) ?? [];
                    const nonce = value ? ` nonce="${value}"` : '';
                    const tag = `${check.rtl ? `<script${nonce}>document.documentElement.dir = "rtl";</script>` : ''}<script src="/__lairport/driver.js"></script>${pageScripts(nonce)}`;
                    if (upstreamUrl) {
                        page = page.replaceAll(upstreamUrl.origin, '');
                        if (request.method === 'GET') check.lastProps = pageProps(page);
                    }
                    page = page.includes('</head>') ? page.replace('</head>', `${tag}</head>`) : tag + page;
                }
                delete replyHeaders['content-length'];
                response.writeHead(status, replyHeaders);
                response.end(page);
            });
        });
        upstream.on('error', (error) => response.writeHead(502).end(String(error)));
        request.pipe(upstream);
    }

    const listen = (listener) =>
        new Promise((done, failed) => {
            const { server, port, host, optional } = listener;
            server.once('error', optional ? done : failed);
            server.listen(port, host, () => {
                // The same port again after `stopped`, also when the system picked it.
                listener.port = server.address().port;
                done();
            });
        });
    const stop = ({ server }) =>
        new Promise((done) => {
            server.close(done);
            server.closeAllConnections();
        });
    const listeners = [
        { server: http.createServer(handle), port, host: '127.0.0.1' },
        // Also on IPv6's loopback, where `localhost` can point, for the check that another origin can't
        // call native code.
        { server: http.createServer(handle), port, host: '::1', optional: true },
    ];
    if (tls) listeners.push({ server: https.createServer({ cert: tls.cert, key: tls.key }, handle), port: tls.port, host: '127.0.0.1' });
    const controls = controlPort ? [{ server: tls ? https.createServer({ cert: tls.cert, key: tls.key }, handle) : http.createServer(handle), port: controlPort, host: '127.0.0.1' }] : [];
    await Promise.all([...listeners, ...controls].map(listen));
    check.port = listeners[0].port;
    return check;
}
