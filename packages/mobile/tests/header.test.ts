import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { HeaderItem, HeaderItems } from '../src/index';
import { globals, inApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android; header; tabs; actions)';
const drawn = { native: { is_app: true, chrome: { header: true, tabs: true, actions: true } } };
const browser = { native: { is_app: false } };

/** What Inertia's `usePage()` gives, and the router the package connects to. */
let page: { props: Record<string, unknown> };
let router: { visit: ReturnType<typeof vi.fn>; reload: ReturnType<typeof vi.fn>; on(event: string, listener: Listener): void };
let listeners: Record<string, Listener[]>;
let windowListeners: Record<string, Array<(event: object) => void>>;
let invoke: ReturnType<typeof inApp>;

type Listener = (event: { detail: Record<string, unknown> }) => void;
type Sent = Record<'actions' | 'menu', Array<{ id: string; label: string }>> & { url: string };

/** Every `<NativeHeader>` of the page, each with a text as its children. */
interface Rendered {
    text(): string;
    render(...headers: HeaderItems[]): Promise<void>;
}

const sent = () => invoke.mock.calls.filter(([command]) => command === 'plugin:lairport|header_actions').map(([, args]) => args as unknown as Sent);
const last = () => sent().at(-1)!;
const tap = (id: string) => (globals.window as { __lairportHeaderAction(id: string): void }).__lairportHeaderAction(id);

/** Opens a page at `url`, as Inertia does before it says so. */
function navigate(url: string) {
    (globals.window as { location: URL }).location = new URL(url, 'https://acme.com');
    listeners.navigate.forEach((listener) => listener({ detail: { page: { url, props: page.props } } }));
}

/** Shows the page, as WebKit does after a load, or with `persisted` when it takes the page back from its cache. */
function showPage(persisted: boolean) {
    windowListeners.pageshow.forEach((listener) => listener({ persisted }));
}

/** The part of a browser's document that React needs to render a text. */
function fakeRoot() {
    const fakeNode = (nodeType: number, more: object = {}) => ({ nodeType, addEventListener: () => {}, ...more });
    const ownerDocument = fakeNode(9, { createTextNode: (nodeValue: string) => fakeNode(3, { nodeValue }) });
    const children: Array<{ nodeValue?: string }> = [];
    const insert = (child: object, before?: object) => {
        const at = before ? children.indexOf(before) : children.length;
        children.splice(at, 0, child);
    };

    return fakeNode(1, {
        tagName: 'DIV',
        nodeName: 'DIV',
        namespaceURI: 'http://www.w3.org/1999/xhtml',
        ownerDocument,
        children,
        appendChild: insert,
        insertBefore: insert,
        removeChild: (child: object) => children.splice(children.indexOf(child), 1),
        set textContent(_: string) {
            children.length = 0;
        },
    }) as unknown as Element & { children: Array<{ nodeValue: string }> };
}

async function withReact(): Promise<Rendered> {
    vi.doMock('@inertiajs/react', () => ({ router, usePage: () => page }));
    const { NativeHeader } = await import('../src/react');
    const { act, createElement, StrictMode } = await import('react');
    const { createRoot } = await import('react-dom/client');
    globals.IS_REACT_ACT_ENVIRONMENT = true;
    const container = fakeRoot();
    const root = createRoot(container);

    return {
        text: () => Array.from(container.children, ({ nodeValue }) => nodeValue).join(''),
        render: (...headers) =>
            act(async () => root.render(createElement(StrictMode, null, headers.map((items, key) => createElement(NativeHeader, { key, ...items }, 'Fallback'))))),
    };
}

async function withVue(): Promise<Rendered> {
    vi.doMock('@inertiajs/vue3', () => ({ router, usePage: () => page }));
    const { NativeHeader } = await import('../src/vue');
    const { createRenderer, h, nextTick, reactive, shallowRef } = await import('vue');
    page = reactive(page);
    interface Node {
        text: string;
        children: Node[];
        parent?: Node;
    }
    const node = (text = ''): Node => ({ text, children: [] });
    const remove = (child: Node) => void child.parent?.children.splice(child.parent.children.indexOf(child), 1);
    const { render } = createRenderer<Node, Node>({
        createElement: () => node(),
        createText: node,
        createComment: () => node(),
        setText: (target, text) => void (target.text = text),
        setElementText: (target, text) => void (target.text = text),
        patchProp: () => {},
        insert(child, parent, anchor) {
            child.parent = parent;
            parent.children.splice(anchor ? parent.children.indexOf(anchor) : parent.children.length, 0, child);
        },
        remove,
        parentNode: ({ parent }) => parent ?? null,
        nextSibling: (child) => child.parent?.children[child.parent.children.indexOf(child) + 1] ?? null,
    });
    const headers = shallowRef<HeaderItems[]>([]);
    const root = node();
    render(h({ render: () => headers.value.map((items, key) => h(NativeHeader, { key, ...items }, () => 'Fallback')) }), root);
    const text = (from: Node): string => from.text + from.children.map(text).join('');

    return {
        text: () => text(root),
        async render(...items) {
            headers.value = items;
            await nextTick();
        },
    };
}

beforeEach(() => {
    vi.resetModules();
    page = { props: drawn };
    listeners = {};
    windowListeners = {};
    router = {
        visit: vi.fn(),
        reload: vi.fn(),
        on: (event, listener) => void (listeners[event] ??= []).push(listener),
    };
    invoke = inApp(android);
    Object.assign(globals.window as object, {
        location: new URL('https://acme.com/notes/1'),
        addEventListener: (event: string, listener: (event: object) => void) => void (windowListeners[event] ??= []).push(listener),
        // React asks whether the focus is in a frame.
        HTMLIFrameElement: class {},
        __LAIRPORT__: { platform: 'android', debug: true },
    });
});

afterEach(() => {
    vi.doUnmock('@inertiajs/react');
    vi.doUnmock('@inertiajs/vue3');
    vi.restoreAllMocks();
    for (const name of ['window', 'navigator', 'IS_REACT_ACT_ENVIRONMENT']) {
        delete globals[name];
    }
});

describe.each([
    ['React', withReact],
    ['Vue', withVue],
])('<NativeHeader> in %s', (_, open) => {
    it('sends its items to the app, and hides its children', async () => {
        const { render, text } = await open();
        await render({
            actions: [{ label: 'Save', icon: 'check', onClick: () => {}, disabled: true }],
            menu: [{ label: 'Edit', href: '/notes/1/edit' }, { label: 'Delete', destructive: true, onClick: () => {} }],
        });

        expect(sent()[0]).toEqual({
            url: 'https://acme.com/notes/1',
            actions: [{ id: expect.any(String), label: 'Save', icon: 'check', disabled: true, destructive: false }],
            menu: [
                { id: expect.any(String), label: 'Edit', disabled: false, destructive: false },
                { id: expect.any(String), label: 'Delete', disabled: false, destructive: true },
            ],
        });
        expect(new Set([...last().actions, ...last().menu].map(({ id }) => id)).size).toBe(3);
        expect(text()).toBe('');
    });

    it('runs the item that was tapped', async () => {
        const save = vi.fn();
        const archive = vi.fn();
        const { render } = await open();
        await render({ actions: [{ label: 'Save', onClick: save }, { label: 'Archive', onClick: archive, disabled: true }], menu: [{ label: 'Edit', href: '/notes/1/edit' }] });
        const { actions, menu } = last();

        tap(actions[0].id);
        expect(save).toHaveBeenCalledOnce();
        expect(router.visit).not.toHaveBeenCalled();

        tap(menu[0].id);
        expect(router.visit).toHaveBeenCalledExactlyOnceWith('/notes/1/edit');

        tap(actions[1].id);
        tap('gone');
        expect(archive).not.toHaveBeenCalled();
        expect(save).toHaveBeenCalledOnce();
    });

    it('sends again only what changed, and runs the newest onClick', async () => {
        const [first, second] = [vi.fn(), vi.fn()];
        const { render } = await open();
        await render({ actions: [{ label: 'Save', onClick: first }] });
        const { id } = last().actions[0];
        const count = sent().length;

        await render({ actions: [{ label: 'Save', onClick: second }] });
        expect(sent()).toHaveLength(count);
        tap(id);
        expect(first).not.toHaveBeenCalled();
        expect(second).toHaveBeenCalledOnce();

        await render({ actions: [{ label: 'Save', onClick: second, disabled: true }] });
        expect(sent()).toHaveLength(count + 1);
        expect(last().actions).toEqual([{ id, label: 'Save', disabled: true, destructive: false }]);
    });

    it('never gives the ID of one item to another', async () => {
        const remove = vi.fn();
        const { render } = await open();
        await render({ actions: [{ label: 'Save' }] });
        const { id } = last().actions[0];
        await render({ actions: [{ label: 'Delete', onClick: remove }] });

        tap(id);
        expect(remove).not.toHaveBeenCalled();
    });

    it('takes its items out when it unmounts', async () => {
        const save = vi.fn();
        const { render } = await open();
        await render({ actions: [{ label: 'Save', onClick: save }] });
        const { id } = last().actions[0];
        await render();

        expect(last()).toEqual({ url: 'https://acme.com/notes/1', actions: [], menu: [] });
        tap(id);
        expect(save).not.toHaveBeenCalled();

        const count = sent().length;
        navigate('/notes');
        expect(sent()).toHaveLength(count);
    });

    it('sends its items again for the new URL when Inertia navigates', async () => {
        const { render } = await open();
        await render({ actions: [{ label: 'Save' }] });
        const { actions } = last();
        const count = sent().length;
        navigate('/notes/1?tab=history');

        expect(sent()).toHaveLength(count + 1);
        expect(last()).toEqual({ url: 'https://acme.com/notes/1?tab=history', actions, menu: [] });
    });

    it('sends its items again when WebKit takes the page back from its cache', async () => {
        const { render } = await open();
        await render({ actions: [{ label: 'Save' }] });
        const before = last();
        const count = sent().length;

        showPage(false);
        expect(sent()).toHaveLength(count);

        showPage(true);
        expect(sent()).toHaveLength(count + 1);
        expect(last()).toEqual(before);
    });

    it('sends nothing for a page without items that comes back from the cache', async () => {
        await open();
        showPage(true);

        expect(sent()).toEqual([]);
    });

    it('lets the last of two win, and warns once', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        const { render } = await open();
        const [first, second]: HeaderItem[] = [{ label: 'Save' }, { label: 'Print' }];
        await render({ actions: [first] }, { actions: [second] });
        await render({ actions: [{ ...first, disabled: true }] }, { actions: [second] });

        expect(last().actions).toMatchObject([{ label: 'Print' }]);
        expect(warn).toHaveBeenCalledExactlyOnceWith(expect.stringContaining('more than one `<NativeHeader>`'));

        await render({ actions: [first] });
        expect(last().actions).toMatchObject([{ label: 'Save' }]);
    });

    it.each([
        ['a browser', browser],
        ['an app or server that does not say it draws them', { native: { is_app: true, chrome: { header: true, tabs: true } } }],
    ])('shows its children in %s, and sends nothing', async (_where, props) => {
        page.props = props;
        const { render, text } = await open();
        await render({ actions: [{ label: 'Save' }] });
        navigate('/notes/2');

        expect(text()).toBe('Fallback');
        expect(sent()).toEqual([]);
    });

    it('gives its items back to the page where the app stops drawing them', async () => {
        const { render, text } = await open();
        await render({ actions: [{ label: 'Save' }] });
        page.props = browser;
        await render({ actions: [{ label: 'Save' }] });

        expect(text()).toBe('Fallback');
        expect(last()).toMatchObject({ actions: [], menu: [] });
    });
});

describe('<NativeHeader> on the server', () => {
    beforeEach(() => {
        delete globals.window;
        delete globals.navigator;
    });

    const props: HeaderItems = { actions: [{ label: 'Save', onClick: () => {} }] };

    it.each([
        ['shows its children', browser, 'Fallback'],
        ['leaves them out for an app that draws the buttons', drawn, ''],
    ])('%s with React', async (_, shared, html) => {
        page.props = shared;
        vi.doMock('@inertiajs/react', () => ({ router, usePage: () => page }));
        const { NativeHeader } = await import('../src/react');
        const { createElement } = await import('react');
        const { renderToStaticMarkup } = await import('react-dom/server');

        expect(renderToStaticMarkup(createElement(NativeHeader, props, 'Fallback'))).toBe(html);
        expect(invoke).not.toHaveBeenCalled();
    });

    it.each([
        ['shows its slot', browser, 'Fallback'],
        ['leaves it out for an app that draws the buttons', drawn, ''],
    ])('%s with Vue', async (_, shared, html) => {
        page.props = shared;
        vi.doMock('@inertiajs/vue3', () => ({ router, usePage: () => page }));
        const { NativeHeader } = await import('../src/vue');
        const { createSSRApp, h } = await import('vue');
        const { renderToString } = await import('vue/server-renderer');
        const rendered = await renderToString(createSSRApp({ render: () => h(NativeHeader, props, () => 'Fallback') }));

        expect(rendered.replace(/<!--.*?-->/g, '')).toBe(html);
        expect(invoke).not.toHaveBeenCalled();
    });
});

it('follows a change inside the items in Vue', async () => {
    const { render } = await withVue();
    const { nextTick, reactive } = await import('vue');
    const save = reactive<HeaderItem>({ label: 'Save', disabled: true });
    await render({ actions: [save] });
    save.disabled = false;
    await nextTick();

    expect(last().actions).toMatchObject([{ label: 'Save', disabled: false }]);
});
