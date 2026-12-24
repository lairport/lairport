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

The browser opens `http` and `https` pages only. Pages in your own Laravel Rust app belong in the app itself, so link to them with Inertia's `<Link>` instead.

Use the in-app browser to read, not to sign in: it can't hand a session back to your app. To sign your users in with a provider, read [Choosing How People Sign In](/auth-and-security/#choosing-how-people-sign-in).

## Running in a Browser and on the Desktop

Your pages keep working outside the phone. In a browser, `native.browser.open` opens the page in a new tab, and in the desktop app it opens it in your user's default browser. In both, it resolves straight away.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide for the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
