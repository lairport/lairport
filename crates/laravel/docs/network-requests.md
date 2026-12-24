# Network Requests

## Introduction

Your pages already talk to your Laravel app through Inertia and `fetch`, and most apps need nothing more. Now and then a page must reach another server that a browser won't let it use: one that sends no CORS headers, or a WebSocket that wants an `Authorization` header. For those, `native.http` and `native.websocket` let the app make the connection instead of the page.

> **Caution**
>
> The `http` and `websocket` plugins are in alpha. Their options may change before they are stable, so try them in a test app first.

## When Plain Fetch Is Enough

Use Inertia or `fetch`, with no plugin at all, in these cases:

- **Your own routes.** The page's requests carry your user's session. Those of `native.http` don't.
- **Another server that sends CORS headers for your site.** Many public APIs do.
- **An API with a secret key.** Call it from a Laravel handler, and let your page ask that handler. A key in a page is a key everyone can read.

For a WebSocket, the browser's own `new WebSocket(url)` needs no CORS headers. Reach for `native.websocket` only when the server needs headers that a browser can't send.

## Enabling the Plugins

Enable the plugin you need in your `lairport.toml` file, and name the servers it may reach under `[network]`:

```toml title="lairport.toml"
[plugins]
http = true
websocket = true

[network]
hosts = ["api.acme.com", "ws.acme.com"]
```

You may also run `lairport install http` or `lairport install websocket`, which adds the plugin's line and syncs the app for you. Then add the hosts yourself.

Both plugins, `tauri-plugin-http` and `tauri-plugin-websocket`, are maintained by the Tauri team and work on iOS, Android, macOS, Windows, and Linux. Neither needs a `[permissions]` entry. Each lets your pages connect to the servers described in the next section, and to no others.

The plugins and the list of hosts are part of the build. After you change either one, release a new version of your app.

## Choosing the Hosts

A page always reaches its own host, on any port. Every other server must be in `hosts`, and the app connects to it over `https` or `wss` only:

| Entry | Reaches |
| --- | --- |
| `"api.acme.com"` | That host, on port 443 only. |
| `"api.acme.com:8443"` | That host, on port 8443 only. |
| `"*.acme.dev"` | Every subdomain of `acme.dev`, but not `acme.dev` itself. List both if you need both. |

The list is empty by default. An entry of `"*"` alone is refused, and `lairport config check` tells you so:

```text
`*` in `network.hosts` lets pages reach every server
```

A request to a server that isn't listed rejects, and names the server:

```text
example.com isn't in network.hosts in lairport.toml.
```

A request that is redirected to such a server rejects too.

During [`lairport dev`](/running/), your page comes from your own machine, so it may reach any port there, over plain `http` and `ws` too.

### Keeping the List Short

The browser's cross-origin rules protect your user, and these plugins skip them. The app also sits inside your user's own network, so it can reach servers there that the internet can't, such as a router or a printer. That is why it asks you to name each host.

Every script on your pages can reach the hosts you list, including a script from another company. List only the servers you need, name them in full, and avoid a wildcard for a domain where others can create subdomains.

Pages can't set a proxy or turn off the check of a server's certificate. For a server with a certificate of its own, write a [Rust command](/custom-plugins/#writing-a-rust-command).

## Sending Requests

The `native.http.fetch` method takes what `window.fetch` takes, and resolves a `Response`:

```ts
const response = await native.http.fetch('https://api.acme.com/reports', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ month: '2026-12' }),
});

if (response.ok) {
    const reports = await response.json();
}
```

As with `fetch`, a status such as 404 or 500 doesn't reject. A server that can't be reached does.

To give up on a slow server, pass a `signal`. The app then ends the request, and `fetch` rejects with an `AbortError`:

```ts
const controller = new AbortController();
const timer = setTimeout(() => controller.abort(), 10_000);

try {
    const response = await native.http.fetch('https://api.acme.com/reports', { signal: controller.signal });
    const reports = await response.json();
} finally {
    clearTimeout(timer);
}
```

The app follows redirects to the hosts you allow, whatever `redirect` you pass. The `credentials` option does nothing either.

In a browser, `native.http.fetch` is `window.fetch`, so the server's CORS headers matter again there.

### Cookies

The app keeps its own cookies for these requests, apart from the page's. So a request to your own server isn't signed in as your user, and a cookie that a server sets here never reaches the page. The app keeps the ones with an expiry date after a restart too, and logging out of your app doesn't delete them. If the other server has sessions, end them there at logout.

## Opening a WebSocket

The `native.websocket.connect` method opens a connection, with any `headers` the server needs. This component shows the latest message, and closes the connection when your user leaves the page:

```tsx title="resources/js/components/latest-price.tsx"
import { native, type NativeWebSocket } from '@lairport/core';
import { useEffect, useState } from 'react';

export function LatestPrice({ token }: { token: string }) {
    const [price, setPrice] = useState('Connecting...');

    useEffect(() => {
        let left = false;
        let socket: NativeWebSocket | undefined;

        async function connect() {
            const opened = await native.websocket.connect('wss://ws.acme.com/prices', {
                headers: { Authorization: `Bearer ${token}` },
            });

            // Your user may have left before the server answered.
            if (left) {
                return opened.close();
            }

            socket = opened;
            socket.onMessage((message) => setPrice(String(message)));
            socket.onClose(() => setPrice('Disconnected.'));
        }

        connect().catch(() => setPrice("The prices can't be reached."));

        return () => {
            left = true;
            void socket?.close();
        };
    }, [token]);

    return <p>{price}</p>;
}
```

Messages are text or a `Uint8Array`, and `send` takes either one:

```ts
const socket = await native.websocket.connect('wss://ws.acme.com/prices');

await socket.send('subscribe:EUR');
```

Always close a socket you no longer need. The app holds the connection, so even a full page load doesn't close it.

Give your page a token that expires soon, made by your server for this connection, since every script on the page can read it.

### Connecting Again

Phones change networks, and connections break. The `onClose` callback receives a `code` and a `reason`: `1006` means that the connection broke. If your page didn't close the socket itself, connect again there, after a short wait.

In a browser, `connect` throws an `UnsupportedError`, so use `new WebSocket(url)` on the web. To tell the two apart, and to skip an app you released before you added the plugin, check `native.supports('websocket')`.

## Next Steps

Read the [Files](/files/) guide to download and upload large files with progress, and [Allowed Hosts](/auth-and-security/#allowed-hosts) for the hosts whose pages may open inside your app, which is a separate list. If your app goes to the App Store, see what these plugins mean for [Apple's export question](/app-store-readiness/#export-compliance).
