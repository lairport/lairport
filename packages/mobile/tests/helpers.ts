import { vi } from 'vitest';

export const globals = globalThis as Record<string, unknown>;

/** Runs the page inside the native app, recording every native call. */
export function inApp(
    userAgent = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
    reply?: (command: string, args?: Record<string, unknown>) => unknown,
) {
    const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => reply?.(command, args));
    globals.window = { __TAURI_INTERNALS__: { invoke } };
    // Node's own navigator is read-only, so it goes first.
    delete globals.navigator;
    globals.navigator = { userAgent };

    return invoke;
}

/** Answers every call as an app without the plugin does, whichever name the page calls it by. */
export async function notInApp(command: string): Promise<never> {
    throw `plugin ${command.match(/^plugin:([^|]+)/)?.[1]} not found`;
}

/** An element of `fakePage()`, with what the package reads and writes on it. */
interface FakeElement {
    tag: string;
    attributes: Record<string, string>;
    textContent: string;
    children: FakeElement[];
    click(): void;
}

/** Stands in for the page's document and returns the elements the package adds to its body. */
export function fakePage(): FakeElement[] {
    const body: FakeElement[] = [];
    const createElement = (tag: string) => {
        const attributes: Record<string, string> = {};
        const children: FakeElement[] = [];
        const listeners: Record<string, (event: unknown) => void> = {};
        const element = {
            tag,
            attributes,
            children,
            textContent: '',
            style: {},
            setAttribute: (name: string, value: string) => void (attributes[name] = value),
            append: (child: FakeElement) => void children.push(child),
            addEventListener: (event: string, listener: (event: unknown) => void) => void (listeners[event] = listener),
            click: () => listeners.click?.({ target: element }),
            showModal: () => {},
            close: () => listeners.close?.({}),
            remove: () => void body.splice(body.indexOf(element), 1),
        };

        return element;
    };
    globals.HTMLDialogElement = class {};
    globals.requestAnimationFrame = () => 0;
    globals.document = { createElement, querySelector: () => null, body: { append: (element: FakeElement) => void body.push(element) } };

    return body;
}

/** The part of a browser's document that React needs to render a text. */
export function fakeReactRoot() {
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

interface VueNode {
    text: string;
    children: VueNode[];
    parent?: VueNode;
}

/** A renderer for Vue that needs no document, with the element it renders into. */
export function fakeVueRoot(createRenderer: (typeof import('vue'))['createRenderer']) {
    const node = (text = ''): VueNode => ({ text, children: [] });
    const remove = (child: VueNode) => void child.parent?.children.splice(child.parent.children.indexOf(child), 1);
    const { render } = createRenderer<VueNode, VueNode>({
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
    const root = node();
    const text = (from: VueNode): string => from.text + from.children.map(text).join('');

    return { render, root, text: () => text(root) };
}
