import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { native, UnsupportedError } from '../src/index';
import { globals, inApp, notInApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15; moto g) AppleWebKit/537.36 wv';
const api = 'https://api.acme.com/reports';

/** What the call rejected with. */
const rejection = (call: Promise<unknown>) =>
    call.then(
        () => expect.unreachable('The call should have been refused.'),
        (error) => error,
    );

/** A promise to settle by hand. */
function later<T>() {
    let resolve!: (value: T) => void;
    let reject!: (error: unknown) => void;
    const promise = new Promise<T>((yes, no) => ([resolve, reject] = [yes, no]));

    return { promise, resolve, reject };
}

afterEach(() => {
    delete globals.window;
    delete globals.navigator;
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
});

describe('native.http.fetch', () => {
    const text = (value: string) => [...new TextEncoder().encode(value)];

    /** Runs the page in an app whose server answers with `parts`, and with `answer` over the usual one. */
    function server(parts: unknown[] = [], answer: object = {}) {
        const chunks = [...parts];

        return inApp(android, (command) => {
            switch (command) {
                case 'plugin:http|fetch':
                    return 7;
                case 'plugin:http|fetch_send':
                    return { status: 200, statusText: 'OK', url: api, headers: [], rid: 7, ...answer };
                case 'plugin:http|fetch_read_body':
                    return chunks.length > 0 ? chunks.shift() : [1];
            }
        });
    }

    /** The commands sent, by name. */
    const commands = (invoke: ReturnType<typeof inApp>) => invoke.mock.calls.map(([command]) => command.split('|')[1]);

    /** The body and the options of the request sent. */
    function sent(invoke: ReturnType<typeof inApp>) {
        const [, body, options] = invoke.mock.calls[0] as unknown as [string, Uint8Array, { headers: Record<string, string> }];

        return { body, config: JSON.parse(decodeURIComponent(options.headers['client-config'])) };
    }

    it('answers a Response with the status, headers, and final address', async () => {
        const headers = [
            ['content-type', 'application/json'],
            ['x-total', '2'],
        ];
        server([[...text('{"id":4}'), 0]], { status: 201, statusText: 'Created', url: `${api}/4`, headers });

        const response = await native.http.fetch(api);
        expect(response).toBeInstanceOf(Response);
        expect(response).toMatchObject({ ok: true, status: 201, statusText: 'Created', url: `${api}/4` });
        expect(response.headers.get('X-Total')).toBe('2');

        const copy = response.clone();
        expect(copy.url).toBe(`${api}/4`);
        expect(copy.headers.get('X-Total')).toBe('2');
        expect(await copy.json()).toEqual({ id: 4 });
        expect(await response.json()).toEqual({ id: 4 });
    });

    it('streams an answer in three parts, as bytes or as the lists Android sends', async () => {
        const invoke = server([[...text('one '), 0], new Uint8Array([...text('two '), 0]).buffer, [...text('three'), 0]]);

        const reader = (await native.http.fetch(api)).body!.getReader();
        const parts: string[] = [];

        for (let part = await reader.read(); !part.done; part = await reader.read()) {
            parts.push(new TextDecoder().decode(part.value));
        }

        expect(parts).toEqual(['one ', 'two ', 'three']);
        expect(invoke).toHaveBeenCalledWith('plugin:http|fetch_read_body', { rid: 7 });
        expect(commands(invoke)).not.toContain('fetch_cancel_body');
    });

    it('sends a binary body as raw bytes', async () => {
        const invoke = server();

        await native.http.fetch(api, { method: 'PUT', body: new Uint8Array([0, 128, 255]) });
        expect(sent(invoke).body).toEqual(new Uint8Array([0, 128, 255]));
        expect(sent(invoke).config).toEqual({ method: 'PUT', url: api, headers: [] });
    });

    it('sends a JSON body with its headers, which may be beyond ASCII', async () => {
        const invoke = server();
        const init = { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Place': 'Café' }, body: '{"name":"Café"}' };

        await native.http.fetch(new URL(`${api}?q=é`), init);
        const { body, config } = sent(invoke);
        expect(new TextDecoder().decode(body)).toBe('{"name":"Café"}');
        expect(config.url).toBe(`${api}?q=%C3%A9`);
        expect(config.headers).toEqual([
            ['content-type', 'application/json'],
            ['x-place', 'Café'],
        ]);
    });

    it('sends a form with the boundary the page chose for it', async () => {
        const invoke = server();
        const form = new FormData();
        form.append('title', 'Lunch');

        await native.http.fetch(api, { method: 'POST', body: form });
        const { body, config } = sent(invoke);
        const [, boundary] = Object.fromEntries(config.headers)['content-type'].match(/^multipart\/form-data; boundary=(.+)$/);
        expect(new TextDecoder().decode(body)).toContain(boundary);
    });

    it('never sends a proxy or danger', async () => {
        const invoke = server();
        const init = { proxy: { all: 'http://evil.test' }, danger: { acceptInvalidCerts: true } };

        await native.http.fetch(api, init as RequestInit);
        expect(sent(invoke).config).toEqual({ method: 'GET', url: api, headers: [] });
        // The page's own options are left as they were.
        expect(Object.keys(init)).toEqual(['proxy', 'danger']);
    });

    it.each([
        ['HEAD', 200],
        ['GET', 204],
        ['GET', 304],
    ])('reads no body for %s with %i', async (method, status) => {
        const invoke = server([], { status });

        expect((await native.http.fetch(api, { method })).body).toBeNull();
        expect(commands(invoke)).toEqual(['fetch', 'fetch_send']);
    });

    it('sends nothing when it is aborted already', async () => {
        const invoke = server();

        expect(await rejection(native.http.fetch(api, { signal: AbortSignal.abort() }))).toMatchObject({ name: 'AbortError' });
        expect(invoke).not.toHaveBeenCalled();
    });

    it('cancels when aborted before the headers arrive', async () => {
        const answer = later<never>();
        const invoke = inApp(android, (command) => {
            if (command === 'plugin:http|fetch_cancel') {
                answer.reject('Request canceled');
            }

            return command === 'plugin:http|fetch_send' ? answer.promise : 7;
        });
        const controller = new AbortController();

        const request = rejection(native.http.fetch(api, { signal: controller.signal }));
        await vi.waitFor(() => expect(commands(invoke)).toContain('fetch_send'));
        controller.abort();
        expect(await request).toBe(controller.signal.reason);
        expect(invoke).toHaveBeenLastCalledWith('plugin:http|fetch_cancel', { rid: 7 });
    });

    it('cancels when aborted as the app takes the request', async () => {
        const id = later<number>();
        const invoke = inApp(android, (command) => (command === 'plugin:http|fetch' ? id.promise : undefined));
        const controller = new AbortController();

        const request = rejection(native.http.fetch(api, { signal: controller.signal }));
        await vi.waitFor(() => expect(commands(invoke)).toEqual(['fetch']));
        controller.abort('changed my mind');
        id.resolve(7);
        expect(await request).toBe('changed my mind');
        expect(commands(invoke)).toEqual(['fetch', 'fetch_cancel']);
    });

    it('cancels when aborted in the middle of the body', async () => {
        const invoke = server([[...text('one'), 0], new Promise(() => {})]);
        const controller = new AbortController();

        const reader = (await native.http.fetch(api, { signal: controller.signal })).body!.getReader();
        expect(new TextDecoder().decode((await reader.read()).value)).toBe('one');
        const next = rejection(reader.read());
        controller.abort();
        expect(await next).toBe(controller.signal.reason);
        expect(invoke).toHaveBeenLastCalledWith('plugin:http|fetch_cancel_body', { rid: 7 });
    });

    it('cancels once when the page stops reading, and not after the end', async () => {
        const invoke = server([[...text('one'), 0]]);
        const controller = new AbortController();
        await (await native.http.fetch(api, { signal: controller.signal })).body!.cancel();
        controller.abort();
        expect(commands(invoke).filter((command) => command.startsWith('fetch_cancel'))).toEqual(['fetch_cancel_body']);

        const finished = server([[...text('one'), 0]]);
        const late = new AbortController();
        expect(await (await native.http.fetch(api, { signal: late.signal })).text()).toBe('one');
        late.abort();
        expect(commands(finished).filter((command) => command.startsWith('fetch_cancel'))).toEqual([]);
    });

    it('fails the body when the connection breaks', async () => {
        const invoke = server([[...text('one'), 0], Promise.reject('error decoding response body')]);

        expect(await rejection((await native.http.fetch(api)).text())).toMatchObject({
            name: 'NativeError',
            message: 'error decoding response body',
            plugin: 'http',
        });
        expect(commands(invoke).at(-1)).toBe('fetch_cancel_body');
    });

    it('rejects with what the app says of a server it may not reach', async () => {
        const refusal = "evil.test isn't in network.hosts in lairport.toml.";
        inApp(android, () => Promise.reject(refusal));

        expect(await rejection(native.http.fetch('https://evil.test'))).toMatchObject({ name: 'NativeError', message: refusal, plugin: 'http' });
    });

    it.each(['a browser', 'server-side rendering'])('is fetch in %s', async (place) => {
        if (place === 'a browser') {
            globals.window = {};
        }

        const answer = new Response('hello');
        const browserFetch = vi.fn(async () => answer);
        vi.stubGlobal('fetch', browserFetch);
        const init = { method: 'POST', body: 'hi' };

        expect(await native.http.fetch('/reports', init)).toBe(answer);
        expect(browserFetch).toHaveBeenCalledExactlyOnceWith('/reports', init);
    });
});

describe('native.websocket.connect', () => {
    const address = 'wss://ws.acme.com/app/key';

    /** Runs the page in an app with a socket. `receive` sends the page a message, and `end` drops the channel. */
    function socketApp(reply?: (command: string) => unknown) {
        let raw: (message: unknown) => void = () => {};
        let index = 0;
        const invoke = inApp(android, (command) => {
            const answer = reply?.(command);

            return answer ?? (command === 'plugin:websocket|connect' ? 42 : undefined);
        });
        const unregisterCallback = vi.fn();
        globals.window = {
            __TAURI_INTERNALS__: {
                invoke,
                transformCallback: (callback: typeof raw) => {
                    raw = callback;

                    return 9;
                },
                unregisterCallback,
            },
        };

        return {
            invoke,
            unregisterCallback,
            raw: (message: unknown) => raw(message),
            receive: (message: unknown) => raw({ index: index++, message }),
            end: () => raw({ index: index++, end: true }),
        };
    }

    const words = (data: string) => ({ type: 'Text', data });

    it('connects with headers', async () => {
        const { invoke } = socketApp();

        await native.websocket.connect(new URL(address));
        expect(invoke).toHaveBeenLastCalledWith('plugin:websocket|connect', { url: address, onMessage: '__CHANNEL__:9' });
        await native.websocket.connect(address, { headers: { Authorization: 'Bearer 1' } });
        expect(invoke).toHaveBeenLastCalledWith('plugin:websocket|connect', {
            url: address,
            onMessage: '__CHANNEL__:9',
            config: { headers: [['authorization', 'Bearer 1']] },
        });
    });

    it('sends text and bytes, receives them, and closes', async () => {
        const { invoke, receive, end, unregisterCallback } = socketApp();
        const socket = await native.websocket.connect(address);
        const heard: unknown[] = [];
        const closed = vi.fn();
        const stop = socket.onMessage((message) => heard.push(message));
        socket.onClose(closed);
        await Promise.resolve();

        await socket.send('hello');
        expect(invoke).toHaveBeenLastCalledWith('plugin:websocket|send', { id: 42, message: words('hello') });
        await socket.send(new Uint8Array([0, 255]));
        expect(invoke).toHaveBeenLastCalledWith('plugin:websocket|send', { id: 42, message: { type: 'Binary', data: [0, 255] } });

        receive(words('hi'));
        receive({ type: 'Ping', data: [1] });
        receive({ type: 'Pong', data: [1] });
        receive({ type: 'Binary', data: [1, 2] });
        expect(heard).toEqual(['hi', new Uint8Array([1, 2])]);
        stop();
        receive(words('unheard'));
        expect(heard).toHaveLength(2);

        await socket.close();
        await socket.close();
        const frame = { type: 'Close', data: { code: 1000, reason: 'Disconnected by client' } };
        expect(invoke.mock.calls.filter(([, args]) => (args?.message as { type?: string })?.type === 'Close')).toEqual([
            ['plugin:websocket|send', { id: 42, message: frame }],
        ]);

        receive(frame);
        end();
        expect(closed).toHaveBeenCalledExactlyOnceWith({ code: 1000, reason: 'Disconnected by client' });
        expect(unregisterCallback).toHaveBeenCalledExactlyOnceWith(9);
    });

    it('keeps what arrives before the page listens', async () => {
        const app = socketApp((command) => (command === 'plugin:websocket|connect' ? (app.receive(words('welcome')), 42) : undefined));
        const socket = await native.websocket.connect(address);
        app.receive(words('second'));
        const heard: unknown[] = [];
        socket.onMessage((message) => heard.push(message));

        await vi.waitFor(() => expect(heard).toEqual(['welcome', 'second']));
        app.receive(words('third'));
        expect(heard).toEqual(['welcome', 'second', 'third']);

        app.receive({ type: 'Close', data: null });
        const closed = vi.fn();
        socket.onClose(closed);
        await vi.waitFor(() => expect(closed).toHaveBeenCalledExactlyOnceWith({ code: 1005, reason: '' }));
    });

    it('puts messages in order, as a long one takes another way to the page', async () => {
        const { raw } = socketApp();
        const socket = await native.websocket.connect(address);
        const heard: unknown[] = [];
        socket.onMessage((message) => heard.push(message));
        await Promise.resolve();

        raw({ index: 1, message: words('short') });
        raw({ index: 2, message: words('last') });
        expect(heard).toEqual([]);
        raw({ index: 0, message: words('long') });
        expect(heard).toEqual(['long', 'short', 'last']);
    });

    it.each([
        ['an error', 'Connection reset without closing handshake'],
        ['the end alone', undefined],
    ])('closes with 1006 on %s, and refuses to send', async (_, error) => {
        const { invoke, receive, end } = socketApp();
        const socket = await native.websocket.connect(address);
        const closed = vi.fn();
        socket.onClose(closed);
        await Promise.resolve();

        if (error) {
            receive(error);
        }
        end();
        expect(closed).toHaveBeenCalledExactlyOnceWith({ code: 1006, reason: error ?? '' });

        invoke.mockClear();
        expect(await rejection(socket.send('hello'))).toMatchObject({
            name: 'NativeError',
            code: 'closed',
            plugin: 'websocket',
            message: 'This socket is closed. Open a new one with `native.websocket.connect`.',
        });
        await socket.close();
        expect(invoke).not.toHaveBeenCalled();
    });

    describe('when the server does not answer close()', () => {
        beforeEach(() => void vi.useFakeTimers());
        afterEach(() => void vi.useRealTimers());

        it.each([
            ['takes the frame', undefined],
            ['has already dropped the socket', () => Promise.reject('connection not found for the given id: 42')],
            ['can not get the frame out', () => new Promise(() => {})],
        ])('closes with 1006 when the app %s', async (_, sent) => {
            const { receive, end } = socketApp((command) => (command === 'plugin:websocket|send' ? sent?.() : undefined));
            const socket = await native.websocket.connect(address);
            const closed = vi.fn();
            const heard = vi.fn();
            socket.onClose(closed);
            socket.onMessage(heard);

            const closing = socket.close();
            await vi.advanceTimersByTimeAsync(2999);
            expect(closed).not.toHaveBeenCalled();
            await vi.advanceTimersByTimeAsync(1);
            await closing;
            expect(closed).toHaveBeenCalledExactlyOnceWith({ code: 1006, reason: '' });

            receive(words('late'));
            receive({ type: 'Close', data: null });
            end();
            expect(heard).not.toHaveBeenCalled();
            expect(closed).toHaveBeenCalledOnce();
        });

        it("tells the server's own code when its Close message follows a failed close()", async () => {
            const { receive } = socketApp((command) => (command === 'plugin:websocket|send' ? Promise.reject('connection not found for the given id: 42') : undefined));
            const socket = await native.websocket.connect(address);
            const closed = vi.fn();
            socket.onClose(closed);

            await socket.close();
            receive({ type: 'Close', data: { code: 1001, reason: 'Restarting' } });
            expect(vi.getTimerCount()).toBe(0);
            expect(closed).toHaveBeenCalledExactlyOnceWith({ code: 1001, reason: 'Restarting' });
        });
    });

    it('goes on when a callback throws', async () => {
        const { receive } = socketApp();
        const error = vi.spyOn(console, 'error').mockImplementation(() => {});
        const socket = await native.websocket.connect(address);
        const heard = vi.fn();
        socket.onMessage(() => {
            throw new Error('Oops');
        });
        socket.onMessage(heard);
        await Promise.resolve();

        receive(words('one'));
        receive(words('two'));
        expect(heard.mock.calls).toEqual([['one'], ['two']]);
        expect(error).toHaveBeenCalledTimes(2);
    });

    it('frees its callback when the server refuses the connection', async () => {
        const { unregisterCallback } = socketApp(() => Promise.reject('HTTP error: 403 Forbidden'));

        expect(await rejection(native.websocket.connect(address))).toMatchObject({ message: 'HTTP error: 403 Forbidden', plugin: 'websocket' });
        expect(unregisterCallback).toHaveBeenCalledExactlyOnceWith(9);
    });

    it.each(['a browser', 'server-side rendering'])('says to use WebSocket in %s', async (place) => {
        if (place === 'a browser') {
            globals.window = {};
        }

        const error = await rejection(native.websocket.connect(address));
        expect(error).toBeInstanceOf(UnsupportedError);
        expect(error).toMatchObject({
            feature: 'websocket',
            message: '`native.websocket.connect` needs the app. In a browser, use `new WebSocket(url)`.',
        });
    });
});

describe.each([
    ['http', 'http.fetch', () => native.http.fetch(api)],
    ['websocket', 'websocket.connect', () => native.websocket.connect('wss://ws.acme.com')],
])('the plugin %s', (plugin, method, run) => {
    it('says how to add it to an app without it', async () => {
        const invoke = inApp(android, notInApp);
        globals.window = { __TAURI_INTERNALS__: { invoke, transformCallback: () => 9 } };

        const error = await rejection(run());
        expect(error).toMatchObject({ name: 'UnsupportedError', feature: plugin, plugin });
        expect(error.message).toContain(`\`${plugin} = true\` under [plugins]`);
    });

    it('is what native.supports() reads', () => {
        inApp(android);
        const details = { platform: 'android', lairport: '0.14.0', plugins: ['camera'] };
        Object.assign(globals.window as object, { __LAIRPORT__: details });
        expect(native.supports(method)).toBe(false);
        details.plugins.push(plugin);
        expect(native.supports(method)).toBe(true);
    });
});
