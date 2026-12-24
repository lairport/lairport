# In-App Browser

## Introduction

Some pages don't belong in your app but shouldn't send your users away from it either: your terms of service, a help article, a partner's site. `native.browser.open` shows them over your app in the phone's own browser, a Custom Tab on Android and a Safari view on iOS. Your user reads the page, taps Done or Back, and is right where they left off.

Because it is the phone's browser, the page has the browser's cookies, saved passwords, and reader mode, and your app never sees what your user types there.

> **Caution**
>
> The in-app browser plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Opening a Page

First, enable the plugin in the `plugins` section of your `lairport.toml` file. It needs no permission:

```toml title="lairport.toml"
[plugins]
browser = true
```

Then call `native.browser.open` with the page's address. It resolves once your user closes the page, so you may pick up where they left off:

```tsx title="resources/js/pages/Auth/Register.tsx"
import { native } from '@lairport/core';

export default function Register() {
    return (
        <p>
            By signing up you agree to our{' '}
            <button type="button" onClick={() => native.browser.open('https://acme.com/terms')}>
                terms of service
            </button>
            .
        </p>
    );
}
```

The browser opens `http` and `https` pages only. A relative address, such as `/terms`, opens on your own server. Your user isn't signed in there, because the phone's browser doesn't have your app's session. So use it for public pages, and link to the other pages of your app with Inertia's `<Link>`.

Use the in-app browser to read, not to sign in: it can't hand a session back to your app. To sign your users in with a provider, read [Choosing How People Sign In](/auth-and-security/#choosing-how-people-sign-in).

### Matching Your App's Colors

To make the browser look like part of your app, pass a `toolbarColor` as a hex color, and a `colorScheme` of `light`, `dark`, or `system`:

```js
await native.browser.open('https://acme.com/terms', { toolbarColor: '#0f172a', colorScheme: 'dark' });
```

By default, the toolbar has the phone's own color. With `system`, the browser follows the phone's appearance, even if your app shows a different one. The phone's browser has the last word on both options, so your page shouldn't depend on them. A value it can't read, such as `toolbarColor: 'navy'`, throws a `BrowserError` with the code `notAllowed`.

## Closing the Page

Your user closes the page with Done or Back. On iOS, you may also close it for them with `native.browser.close`, such as when your server tells your page that a payment went through:

```js
const closed = await native.browser.close();
```

It resolves `true` when it closed the page, and the promise of `open` then resolves too. It resolves `false` when no page is open.

On Android, only your user can close the page, so `close` always resolves `false` there. Tell them on the web page itself that they may close it.

An app built before Lairport 0.14 ignores the color options, and `close` resolves `false` there.

## Handling Errors

When the page can't open, `native.browser.open` throws a `BrowserError`. Its `code` says why:

| Code | Meaning |
| --- | --- |
| `busy` | A page, or another plugin's screen, is already open, such as after a double tap. |
| `closed` | Your app's screen closed while the page was open. |
| `notAllowed` | The address isn't an `http` or `https` page, or an option has a value the browser can't use. |
| `unavailable` | The phone can't open the in-app browser. |

If the page is one your user must read, you may open it in their own browser instead, outside your app:

```js
import { BrowserError, native } from '@lairport/core';

try {
    await native.browser.open('https://acme.com/terms');
} catch (error) {
    if (!(error instanceof BrowserError) || error.code !== 'unavailable') {
        throw error;
    }

    await native.opener.open('https://acme.com/terms');
}
```

In an app built before Lairport 0.14, the plugin's own refusals are a `NativeError` without these codes.

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser, `native.browser.open` opens the page in a new tab, and in the desktop app it opens it in your user's default browser. In both, it resolves straight away and ignores the color options, and `close` resolves `false`.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
