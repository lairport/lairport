import assert from 'node:assert/strict';
import http from 'node:http';
import { test } from 'node:test';
import { startProxy } from './proxy.mjs';

// The page that the proxy sends for an app's page with these headers, and the reply's own headers.
const proxied = async (t, headers) => {
    const server = http.createServer((request, response) =>
        response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', ...headers }).end('<html><head></head><body></body></html>'));
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    t.after(() => server.close());
    const proxy = await startProxy({ port: 0, serverPort: server.address().port, where: true });
    t.after(() => proxy.close());
    proxy.rtl = true;
    const reply = await fetch(`http://127.0.0.1:${proxy.port}/`);
    return { html: await reply.text(), headers: reply.headers };
};
const inlineScripts = (html) => html.match(/<script(?![^>]*src=)[^>]*>/g);

test('a page with a Content Security Policy gets its nonce on both inline scripts', async (t) => {
    const policy = "script-src 'self' 'nonce-r4nd0m+/='; object-src 'none'; base-uri 'self'";
    const { html, headers } = await proxied(t, { 'content-security-policy': policy });
    assert.deepEqual(inlineScripts(html), Array(2).fill('<script nonce="r4nd0m+/=">'));
    assert.equal(headers.get('content-security-policy'), policy);
});

test('a page without a policy gets both scripts without a nonce', async (t) => {
    const { html, headers } = await proxied(t, {});
    assert.deepEqual(inlineScripts(html), Array(2).fill('<script>'));
    assert.equal(headers.get('content-security-policy'), null);
});

test('a fault with a pattern breaks only the paths that match it', async (t) => {
    const server = http.createServer((request, response) => response.end('built'));
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    t.after(() => server.close());
    const proxy = await startProxy({ port: 0, serverPort: server.address().port });
    t.after(() => proxy.close());
    const status = async (path) => (await fetch(`http://127.0.0.1:${proxy.port}${path}`)).status;
    proxy.fault({ path: /^\/build\/assets\/Profile-.*\.js$/, status: 404 });
    assert.equal(await status('/build/assets/Profile-BAF7N2Tj.js?v=1'), 404);
    assert.equal(await status('/build/assets/Password-BAF7N2Tj.js'), 200);
    proxy.clearFaults();
    assert.equal(await status('/build/assets/Profile-BAF7N2Tj.js'), 200);
});

test('a fault with a status and a rewrite sends the changed page with that status', async (t) => {
    const server = http.createServer((request, response) => response.writeHead(200, { 'content-type': 'application/json', 'x-inertia': 'true' }).end('{"component":"settings/Profile"}'));
    await new Promise((done) => server.listen(0, '127.0.0.1', done));
    t.after(() => server.close());
    const proxy = await startProxy({ port: 0, serverPort: server.address().port });
    t.after(() => proxy.close());
    proxy.fault({ path: '/settings/profile', status: 500, rewrite: (body) => body.replace('settings/Profile', 'Error') });
    const reply = await fetch(`http://127.0.0.1:${proxy.port}/settings/profile`);
    assert.equal(reply.status, 500);
    assert.equal(reply.headers.get('x-inertia'), 'true');
    assert.deepEqual(await reply.json(), { component: 'Error' });
});

test('a rejection on a page is kept, but for one while a fault is set', async (t) => {
    const proxy = await startProxy({ port: 0, serverPort: 1, watchRejections: true });
    t.after(() => proxy.close());
    const reject = (message) =>
        fetch(`http://127.0.0.1:${proxy.port}/__lairport/rejection`, { method: 'POST', body: JSON.stringify({ at: '/dashboard', message }) });
    await reject('plugin:lairport|new not allowed. Command not found');
    proxy.fault({ path: '/login', status: 500 });
    await reject('Failed to fetch');
    assert.deepEqual(proxy.rejections, ['/dashboard: plugin:lairport|new not allowed. Command not found']);
});

test('the page of native calls watches for rejections and says where it is', async (t) => {
    const proxy = await startProxy({ port: 0, serverPort: 1, where: true, watchRejections: true, core: import.meta.filename });
    t.after(() => proxy.close());
    const get = async (path) => (await fetch(`http://127.0.0.1:${proxy.port}/__lairport/${path}`)).text();
    const page = await get('native');
    assert.match(page, /unhandledrejection/);
    assert.match(page, /__lairport\/where/);
    assert.match(await get('core.js'), /the page of native calls/);
});

test('the driver passes the arguments of a command on to the app', async (t) => {
    const proxy = await startProxy({ port: 0, serverPort: 1 });
    t.after(() => proxy.close());
    const driver = await (await fetch(`http://127.0.0.1:${proxy.port}/__lairport/driver.js`)).text();
    assert.match(driver, /ipc\.invoke\(command\.command, command\.args\)/);
});
