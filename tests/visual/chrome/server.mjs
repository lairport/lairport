// The chrome app's server: Inertia's protocol by hand, with a page for each case of the plan in
// tests/visual/plans.mjs. It keeps who is logged in and the saved note in memory.
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import http from 'node:http';

const VERSION = '1';
const USERS = { ada: { id: 1, name: 'Ada' }, grace: { id: 2, name: 'Grace' } };
const sessions = new Map();
let saved = 'A new note';

// What `Native::from(request)` shares in a Laravel app.
function native(request, path) {
    const [, version, marker] = /Lairport\/(\S+) \(([^)]*)\)/.exec(request.headers['user-agent'] ?? '') ?? [];
    if (!marker) return { is_app: false };
    const parts = marker.split(';').map((part) => part.trim());
    const underTab = /^\/(home|notes|account)(\/|$)/.test(path);
    return {
        is_app: true,
        platform: parts[0],
        version,
        chrome: { header: parts.includes('header'), tabs: parts.includes('tabs') && underTab, actions: parts.includes('actions') },
    };
}

// The page for a path, as its component and props, or the path to go to instead.
function pageFor(path, query, user) {
    if (path === '/') return '/home';
    if (path === '/home') return ['Home'];
    if (path === '/home/broken') return ['Broken'];
    if (path === '/home/buttons') return ['Buttons'];
    if (path === '/home/choices') return ['Choices'];
    if (path === '/home/draft') return ['Draft'];
    if (path === '/home/unsaved') return ['Unsaved'];
    if (path === '/notes') return ['Notes', { count: 40 }];
    if (path === '/notes/create') return ['CreateNote'];
    if (path === '/notes/create/tags') return ['CreateTags'];
    if (path === '/about') return ['About'];
    if (path === '/login') return ['Login'];
    if (path === '/account') return user ? ['Account'] : '/login';
    if (path === '/account/details') return user ? ['AccountDetails'] : '/login';
    const id = Number(/^\/notes\/(\d+)$/.exec(path)?.[1]);
    if (id) return ['Note', { id, title: id === 41 ? saved : `Note ${id}`, show: query.get('show') ?? 'none' }];
    return null;
}

async function json(request) {
    let body = '';
    for await (const chunk of request) body += chunk;
    return JSON.parse(body || '{}');
}

const server = http.createServer(async (request, response) => {
    const { pathname: path, searchParams: query } = new URL(request.url, 'http://chrome');
    const redirect = (to, headers = {}) => response.writeHead(303, { location: to, ...headers }).end();
    if (path === '/up') return response.end('ok');
    // As lairport-laravel serves it. The offline page returns as soon as it can read this.
    if (path === '/.well-known/lairport/path-configuration.json') {
        response.writeHead(200, { 'content-type': 'application/json', 'access-control-allow-origin': '*', 'cache-control': 'private, no-cache' });
        return response.end(readFileSync(new URL('apps/native/path-configuration.json', import.meta.url)));
    }
    if (path === '/app.js') {
        response.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' });
        return response.end(readFileSync(new URL('public/app.js', import.meta.url)));
    }

    const session = /(?:^|; )chrome_session=([^;]+)/.exec(request.headers.cookie ?? '')?.[1];
    if (request.method === 'POST') {
        const form = await json(request);
        if (path === '/login' && USERS[form.name]) {
            const id = randomUUID();
            sessions.set(id, USERS[form.name]);
            return redirect('/home', { 'set-cookie': `chrome_session=${id}; Path=/; HttpOnly; SameSite=Lax` });
        }
        if (path === '/logout') {
            sessions.delete(session);
            return redirect('/login');
        }
        if (path === '/notes' || path === '/home/draft') {
            saved = form.title || 'A new note';
            return redirect('/notes/41');
        }
        return response.writeHead(422).end();
    }

    const user = sessions.get(session) ?? null;
    const found = pageFor(path, query, user);
    if (!found) return response.writeHead(404).end();
    if (typeof found === 'string') return redirect(found);
    const [component, props = {}] = found;
    const page = { component, props: { errors: {}, auth: { user }, native: native(request, path), ...props }, url: request.url, version: VERSION };
    const headers = { vary: 'X-Inertia', 'cache-control': 'no-store' };
    if (request.headers['x-inertia']) {
        if (request.headers['x-inertia-version'] !== VERSION) {
            return response.writeHead(409, { 'x-inertia-location': request.url }).end();
        }
        return response.writeHead(200, { ...headers, 'content-type': 'application/json', 'x-inertia': 'true' }).end(JSON.stringify(page));
    }
    response.writeHead(200, { ...headers, 'content-type': 'text/html; charset=utf-8' });
    response.end(`<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<style>body { margin: 0; font: 17px system-ui, sans-serif; background: #fff; color: #18181b; } main { padding: 16px; }
a, button { display: block; margin: 0 0 12px; padding: 12px; font: inherit; color: #1d4ed8; background: #f4f4f5; border: 0; text-align: start; }</style></head>
<body><script data-page="app" type="application/json">${JSON.stringify(page).replaceAll('<', '\\u003c')}</script><div id="app"></div>
<script src="/app.js" defer></script></body></html>`);
});

const port = Number(process.env.SERVER_PORT ?? 8000);
server.listen(port, process.env.SERVER_HOST ?? '127.0.0.1', () => console.log(`The chrome app's server answers on ${port}.`));
