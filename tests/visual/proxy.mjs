// The proxy between a made app and its Laravel server. It adds driver.js to every page, hands
// that script its commands, and keeps what the pages report. It can also break the server on
// purpose: answer with an error, close the connection, wait, or change a reply.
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
// control starts isn't reported by driver.js.
const whereScript = `<script>setInterval(() => fetch('/__lairport/where', { method: 'POST',
  body: JSON.stringify({ at: location.pathname + location.search, scroll: Math.round(scrollY) }) }).catch(() => {}), 500)</script>`;

// Starts the proxy on `port`, in front of the Laravel server on `serverPort` or the deployed one at
// `upstreamUrl`. `publicUrl` is the address the app loads when it isn't the proxy's own. With
// `tls`, `{ port, cert, key }`, it also answers HTTPS there. With `where`, each page keeps saying
// where it is.
export async function startProxy({ port, serverPort, publicUrl = null, upstreamUrl = null, tls = null, where = false, log = () => {} }) {
    const driver = readFileSync(new URL('../../crates/cli/verify/driver.js', import.meta.url), 'utf8');
    const reports = [];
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
    let lastWhere = null;

    const check = {
        reports,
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
            commands.push({ id: ++commandId, ...body });
            deliver();
            return check.nextReport(after, seconds);
        },

        // Breaks each request to `path`, or only those with `method`, until clearFaults(). `status`
        // answers in the server's place, `close` drops the connection, `delay` waits that many
        // milliseconds first, and `rewrite` changes the reply's text with a function. `headers`
        // join the answer's own. The last fault that matches wins. Counting starts again.
        fault(rule) {
            faults.push(rule);
            requests = new Map();
        },
        clearFaults() {
            faults = [];
        },

        // How many requests the app made since the last fault was set, or since the start.
        requestCount(method, path) {
            return requests.get(`${method} ${path}`) ?? 0;
        },

        close() {
            proxy.close();
            proxy.closeAllConnections?.();
            proxy6.close();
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

    const proxy = http.createServer((request, response) => {
        if (request.url === '/__lairport/insets') {
            return response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' }).end(insetsPage);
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
        const path = request.url.split('?')[0];
        const counted = `${request.method} ${path}`;
        requests.set(counted, (requests.get(counted) ?? 0) + 1);
        const fault = faults.findLast((rule) => rule.path === path && (!rule.method || rule.method === request.method));
        if (fault?.delay) return setTimeout(() => answer(request, response, fault), fault.delay);
        answer(request, response, fault);
    });

    function answer(request, response, fault) {
        if (fault?.close) return request.socket.destroy();
        if (fault?.status) {
            request.resume();
            return response.writeHead(fault.status, { 'content-type': 'text/html; charset=utf-8', ...fault.headers }).end(`<h1>${fault.status}</h1>`);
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
            const replyHeaders = { ...reply.headers, ...fault?.headers };
            if (!html && !fault?.rewrite) {
                response.writeHead(reply.statusCode, replyHeaders);
                return reply.pipe(response);
            }
            const chunks = [];
            reply.on('data', (chunk) => chunks.push(chunk));
            reply.on('end', () => {
                let page = Buffer.concat(chunks).toString('utf8');
                if (fault?.rewrite) page = fault.rewrite(page);
                if (html) {
                    const tag = `${check.rtl ? '<script>document.documentElement.dir = "rtl";</script>' : ''}<script src="/__lairport/driver.js"></script>${where ? whereScript : ''}`;
                    if (upstreamUrl) {
                        page = page.replaceAll(upstreamUrl.origin, '');
                        if (request.method === 'GET') check.lastProps = pageProps(page);
                    }
                    page = page.includes('</head>') ? page.replace('</head>', `${tag}</head>`) : tag + page;
                }
                delete replyHeaders['content-length'];
                response.writeHead(reply.statusCode, replyHeaders);
                response.end(page);
            });
        });
        upstream.on('error', (error) => response.writeHead(502).end(String(error)));
        request.pipe(upstream);
    }

    await new Promise((done) => proxy.listen(port, '127.0.0.1', done));
    // Also on IPv6's loopback, where `localhost` can point, for the check that another origin can't
    // call native code.
    const proxy6 = http.createServer((request, response) => proxy.emit('request', request, response));
    proxy6.on('error', () => {});
    proxy6.listen(port, '::1');
    if (tls) {
        const secure = https.createServer({ cert: tls.cert, key: tls.key }, (request, response) => proxy.emit('request', request, response));
        await new Promise((done) => secure.listen(tls.port, '127.0.0.1', done));
    }
    check.port = proxy.address().port;
    return check;
}
