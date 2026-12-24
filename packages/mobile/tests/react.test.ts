import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest';

import type { NativeChrome, NativeProp } from '../src/index';

/** What Inertia's `usePage()` gives. */
const page: { props: { native?: NativeProp; mobile?: NativeProp } } = { props: {} };

beforeEach(() => {
    vi.resetModules();
    vi.doMock('@inertiajs/react', () => ({ router: { visit: vi.fn() }, usePage: () => page }));
});

afterAll(() => {
    vi.doUnmock('@inertiajs/react');
});

/** Renders a layout with both components, and gives its HTML and the chrome the layout read. */
async function render(props: typeof page.props): Promise<{ html: string; chrome: NativeChrome }> {
    page.props = props;
    const { AppOnly, WebOnly, useNativeChrome } = await import('../src/react');
    const { createElement, Fragment } = await import('react');
    const { renderToStaticMarkup } = await import('react-dom/server');
    let chrome!: NativeChrome;

    function Layout() {
        chrome = useNativeChrome();

        return createElement(
            Fragment,
            null,
            createElement(AppOnly, null, createElement('button', null, 'Log out')),
            createElement(WebOnly, null, createElement('aside', null, 'Sidebar')),
        );
    }

    return { html: renderToStaticMarkup(createElement(Layout)), chrome };
}

const inBrowser = '<aside>Sidebar</aside>';
const inTheApp = '<button>Log out</button>';
const none = { header: false, tabs: false, actions: false };

describe('AppOnly, WebOnly and useNativeChrome in React', () => {
    it.each<[string, typeof page.props, string, NativeChrome]>([
        ['a browser', { native: { is_app: false } }, inBrowser, none],
        ['a page without the prop', {}, inBrowser, none],
        [
            'an app that says what it draws',
            { native: { is_app: true, chrome: { header: true, tabs: false, actions: true } } },
            inTheApp,
            { header: true, tabs: false, actions: true },
        ],
        ['an app that does not say what it draws', { native: { is_app: true } }, inTheApp, { ...none, tabs: true }],
        // The 0.4 name, `mobile`, is no longer read.
        ['a page with only the old prop', { mobile: { is_app: true } }, inBrowser, none],
    ])('follow the page prop in %s', async (_, props, html, chrome) => {
        expect(await render(props)).toEqual({ html, chrome });
    });
});
