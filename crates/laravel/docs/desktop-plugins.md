# Desktop Plugins

## Introduction

A desktop app can do things that a phone app can't, such as open when your user logs in, or hear a keyboard shortcut while another app is in front. Your Inertia pages reach these features through nine plugins, which the Tauri team maintains. You turn on eight of them in `lairport.toml`, and every desktop app has the ninth:

| Plugin | What it does | Methods |
| --- | --- | --- |
| [`autostart`](#opening-the-app-at-login) | Opens the app when your user logs in. | `native.autostart` |
| [`cli`](#reading-command-line-options) | Reads the options the app was opened with. | `native.cli` |
| [`global-shortcut`](#hearing-shortcuts-in-other-apps) | Hears a shortcut while another app is in front. | `native.shortcuts` |
| [`positioner`](#moving-the-window) | Moves the window to a corner, an edge, or the center. | `native.window` |
| [`process`](#quitting-and-restarting) | Quits or restarts the app. | `native.process` |
| [`shell`](#running-other-programs) | Runs the programs you name. | `native.shell` |
| [`updater`](#installing-updates) | Installs new versions from your server. | `native.updates` |
| [`persisted-scope`](#keeping-picked-files-open) | Keeps the files your user picked open after a restart. | None |
| [`window-state`](#remembering-the-window) | Opens the window where your user left it. | None |

All nine are Alpha on macOS, Windows, and Linux, so they work, but they may change. To add one, name it in the `install` command, which turns it on in `lairport.toml` and syncs the app:

```sh
lairport install autostart process
```

A build for a phone leaves these plugins out, so you may turn them on in an app that ships on both.

## Checking for a Plugin

On a phone, in a browser, and in an app you released before you added the plugin, these methods throw an `UnsupportedError`. So ask `native.supports` first, with the plugin's key, and show the feature only where it works:

```tsx title="resources/js/components/quit-button.tsx"
import { native } from '@lairport/core';

export default function QuitButton() {
    if (!native.supports('process')) {
        return null;
    }

    return <button onClick={() => native.process.exit()}>Quit</button>;
}
```

A plugin is part of the build, so release a new version of your app after you add one. Every script on your pages may use the plugins you turn on. [Auth and Security](/auth-and-security/) lists what each one gives a script.

## Opening the App at Login

The `autostart` plugin opens your app each time your user logs in to the computer. It is alpha on macOS, Windows, and Linux:

```toml title="lairport.toml"
[plugins]
autostart = true
```

Nothing opens at login until your page calls `enable`, so give your user a setting for it. The `enabled` method resolves the current state, and `disable` turns it off:

```tsx title="resources/js/components/open-at-login.tsx"
import { native } from '@lairport/core';
import { useEffect, useState } from 'react';

export default function OpenAtLogin() {
    const [enabled, setEnabled] = useState(false);

    useEffect(() => {
        if (native.supports('autostart')) {
            native.autostart.enabled().then(setEnabled).catch(console.error);
        }
    }, []);

    if (!native.supports('autostart')) {
        return null;
    }

    const change = async (open: boolean) => {
        await (open ? native.autostart.enable() : native.autostart.disable());
        setEnabled(open);
    };

    return (
        <label>
            <input
                type="checkbox"
                checked={enabled}
                onChange={(event) => change(event.target.checked).catch(console.error)}
            />
            Open at login
        </label>
    );
}
```

The computer remembers where the app was when you called `enable`. Under `lairport dev desktop`, that is your development build, so turn the setting off again after you try it.

## Reading Command Line Options

The `cli` plugin reads the options your app was opened with, such as `receipts --open /receipts/7`. It is alpha on macOS, Windows, and Linux. Describe each option in a `[[cli.args]]` table:

```toml title="lairport.toml"
[plugins]
cli = true

[[cli.args]]
name = "open"
short = "o"
takes_value = true
description = "The page to open."

[[cli.args]]
name = "kiosk"
description = "Hide the menu."
```

Only `name` is required. The `short` key adds a one-letter form, here `-o`. The `takes_value` key defaults to `false`, which makes the option a flag. Every app already has `--help` and `--version`, so you can't use those two names.

The `matches` method resolves the options by name. A flag is `true` or `false`, and an option with a value is left out when it wasn't given. This component opens the page that `--open` names:

```tsx title="resources/js/components/open-from-command-line.tsx"
import { router } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect } from 'react';

export default function OpenFromCommandLine() {
    useEffect(() => {
        if (!native.supports('cli') || sessionStorage.getItem('read-options')) {
            return;
        }

        sessionStorage.setItem('read-options', 'yes');

        native.cli
            .matches()
            .then(({ open }) => {
                // Only a path of this app, never another site.
                if (typeof open === 'string' && /^\/\w/.test(open)) {
                    router.visit(open);
                }
            })
            .catch(console.error);
    }, []);

    return null;
}
```

The options stay the same until the app closes, so the component notes that it has read them. Otherwise it would open the page again each time it mounts.

The `matches` method rejects when the app was opened with an option it doesn't know. While your app is open, opening it a second time only brings its window to the front, and the new options are ignored. To open a page in a running app, use a [deep link](/auth-and-security/#oauth-and-deep-links) instead.

## Hearing Shortcuts in Other Apps

The `global-shortcut` plugin calls your page when your user presses a shortcut, also while another app is in front. It is alpha on macOS, Windows, and Linux:

```toml title="lairport.toml"
[plugins]
global-shortcut = true
```

The `register` method takes the shortcut and a callback, and resolves a function that removes it. `CommandOrControl` is Cmd on a Mac and Ctrl elsewhere:

```tsx title="resources/js/components/search-shortcut.tsx"
import { router } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect } from 'react';

export default function SearchShortcut() {
    useEffect(() => {
        if (!native.supports('global-shortcut')) {
            return;
        }

        const registered = native.shortcuts.register('CommandOrControl+Shift+K', () => router.visit('/search'));
        registered.catch(console.error);

        return () => {
            registered.then((stop) => stop()).catch(() => {});
        };
    }, []);

    return null;
}
```

Put the component in a layout that stays mounted, so the shortcut works on every page. The callback runs in the page, and the app's window stays where it is.

A shortcut needs Ctrl, Alt, Cmd, or Super, unless it is a function key such as `F9` or a media key such as `MediaPlayPause`. Shift alone is not enough. Without this rule, a script could read what your user types in other apps. The app refuses any other shortcut with this message:

```text
A shortcut needs Ctrl, Alt, Cmd, or Super, or a function key.
```

The `register` method also rejects when another app already has the shortcut, so let your user choose a different one.

> **Caution**
>
> The plugin hears shortcuts through X11. In a Wayland session, which many Linux systems use by default, a shortcut doesn't arrive while a Wayland app is in front. Give your Linux users another way to do the same thing.

## Moving the Window

The `positioner` plugin moves your app's window to a place on its screen. It is alpha on macOS, Windows, and Linux:

```toml title="lairport.toml"
[plugins]
positioner = true
```

Give the `moveTo` method one of nine places: `top-left`, `top-center`, `top-right`, `left-center`, `center`, `right-center`, `bottom-left`, `bottom-center`, or `bottom-right`:

```tsx title="resources/js/components/dock-button.tsx"
import { native } from '@lairport/core';

export default function DockButton() {
    if (!native.supports('positioner')) {
        return null;
    }

    return <button onClick={() => native.window.moveTo('top-right')}>Move to the corner</button>;
}
```

In a Wayland session on Linux, only the system places windows, so `moveTo` has no effect there.

## Quitting and Restarting

The `process` plugin closes your app, or closes it and opens it again. It is alpha on macOS, Windows, and Linux:

```toml title="lairport.toml"
[plugins]
process = true
```

The page gets no warning before the app closes, so save your user's work first:

```tsx title="resources/js/components/restart-button.tsx"
import { native } from '@lairport/core';

export default function RestartButton({ save }: { save: () => Promise<void> }) {
    if (!native.supports('process')) {
        return null;
    }

    const restart = async () => {
        await save();
        await native.process.restart();
    };

    return <button onClick={restart}>Restart</button>;
}
```

To quit without opening the app again, call `native.process.exit()`. The most common use of `restart` is to finish [an update](#installing-updates) on macOS and Linux.

## Running Other Programs

The `shell` plugin runs a program that is installed on your user's computer. It is alpha on macOS, Windows, and Linux. Your pages can run only the commands you name in `[shell.commands]`, and with none named, they can run nothing. This command prints a PDF on a label printer with `lp`, which macOS and most Linux systems have:

```toml title="lairport.toml"
[plugins]
shell = true

[shell.commands.print-label]
program = "lp"
args = ["-d", "labels", { pattern = '/.+\.pdf' }]
```

The `program` key is the program's name or its full path. In `args`, text is always sent as you wrote it, and a `pattern` takes that argument from the page. The pattern is a [Rust regular expression](https://docs.rs/regex/#syntax), and the page's whole argument must match it.

The `run` method takes the command's name and a value for each entry of `args`, in order. It resolves the exit `code`, `stdout`, and `stderr` when the program ends:

```tsx title="resources/js/components/print-label.tsx"
import { native } from '@lairport/core';

export default function PrintLabel() {
    if (!native.supports('shell')) {
        return null;
    }

    const print = async () => {
        const path = await native.dialog.pickFile({ filters: [{ name: 'Labels', extensions: ['pdf'] }] });

        if (!path) {
            return;
        }

        const { code, stderr } = await native.shell.run('print-label', ['-d', 'labels', path]);
        native.toast(code === 0 ? 'Sent to the printer.' : stderr);
    };

    return <button onClick={() => print().catch(console.error)}>Print a label</button>;
}
```

A program that fails still resolves, so check that `code` is `0`. The method rejects when the program isn't installed, or when the app refuses the call.

### What the App Refuses

The app refuses these calls from a page:

- A command that isn't in `[shell.commands]`.
- An argument that is missing, or doesn't match its pattern.
- Environment variables, or a folder to run the command in.
- Starting a program without waiting for it, writing to its input, and stopping it.

In `lairport.toml`, a program that runs any code it is given, such as `bash`, `python`, or `node`, can't have a pattern. `lairport config check` reports it, because a page could then run anything. Give such a program fixed `args`.

> **Caution**
>
> Name few programs, and keep each pattern narrow. Start it with fixed text, such as the `/` above, so a page can't send an option that begins with `-`.

A Mac app opened from Finder doesn't get the `PATH` of your user's terminal. So give the full path of a program that isn't part of macOS, such as `/opt/homebrew/bin/ffmpeg`.

## Installing Updates

The `updater` plugin installs new versions of your app from your own server. It is alpha on macOS, Windows, and Linux. Phones update through their stores. Add it with the `install` command, along with `process`:

```sh
lairport install updater process
```

The command makes the key pair that signs your updates, and writes the public half to your `lairport.toml` file:

```toml title="lairport.toml"
[plugins]
process = true
updater = true

[updater]
public_key = "dW50cnVzdGVk..."
```

The private half is in `~/.lairport/updater`, in a file named after your `app.id`, such as `com.acme.receipts.key`. Back up that file and the `.key.pub` file beside it. Installed apps take only updates signed with this key, so if you lose it, they can't update again.

In your page, `check` resolves the new version, or `null` when the app is up to date. Then `install` downloads and installs it:

```ts
const update = native.supports('updater') ? await native.updates.check() : null;

if (update && (await native.dialog.confirm(`Install version ${update.version}?`))) {
    await update.install(({ loaded, total }) => setProgress(total ? loaded / total : null));
    await native.process.restart();
}
```

On Windows, the installer closes your app and opens the new version by itself. On macOS and Linux, the new version runs from the next start, so call `native.process.restart()` after `install`.

### Where Updates Come From

The app asks for `/updates/{{target}}-{{arch}}.json` on your `server.url`, and fills in the system and the kind of processor, such as `windows-x86_64`. To use another address, set `updater.url`, which must use `https`. The address and the public key are part of the build. A page can't change them, so a script can't make the app install something else.

### Publishing the Files

Raise `app.version`, then run `lairport build desktop` with version 2.13 or later of the Tauri CLI. Older versions don't sign the version number, and installed apps then refuse the update.

Each build writes the `.json` file for its own system and processor, so build on each one you ship to. Copy every file that the command lists to `public/updates/`, and deploy your server. On Linux, an app that was installed from the `.deb` updates only from a `.deb`, so publish that file along with the `.AppImage`. Builds on Lairport Cloud make no update files.

If you set `updater.url`, the command prints an address below each file, so upload the file there instead. When the address lacks `{{target}}` or `{{arch}}`, several of your builds share it, but each `.json` file names only one system and processor. Join the `platforms` of all your builds in one file at that address.

[Updating Installed Apps](/desktop-apps/#updating-installed-apps) in the Desktop Apps guide has a complete update button, and explains how to sign in CI.

## Keeping Picked Files Open

Your app may use a file that your user picked until it closes. The `persisted-scope` plugin keeps that file open to your app after a restart, too. It is alpha on macOS, Windows, and Linux, and it needs the `fs` plugin. The example below also keeps the file's path, with `store`:

```toml title="lairport.toml"
[plugins]
fs = true
persisted-scope = true
store = true
```

The plugin has no methods of its own. Keep the path your user picked, and read the file again the next time:

```ts
async function openBudget(): Promise<string | null> {
    const saved = await native.storage.get<string | null>('budget', null);
    const path = saved ?? (await native.dialog.pickFile({ filters: [{ name: 'Spreadsheets', extensions: ['csv'] }] }));

    if (!path) {
        return null;
    }

    await native.storage.put('budget', path);

    return native.files.readText(path);
}
```

> **Caution**
>
> Any script on your pages can read and change every file your user has picked, and with `persisted-scope`, that lasts after a restart. Leave the plugin out if your app doesn't open the same files again.

The [Files](/files/#picking-files-on-the-desktop) guide covers the file pickers and the methods that read and write.

## Remembering the Window

The `window-state` plugin opens the window with the size and position your user left it in, also when it was maximized or in full screen. It is alpha on macOS, Windows, and Linux. Every desktop app has it, so it has no key in `lairport.toml`, and your pages can't call it. In a Wayland session on Linux, the system chooses the position.

You may set the size for the first time the app opens, which defaults to 1200 by 800:

```toml title="lairport.toml"
[desktop]
width = 1000
height = 700
```

If a page should open with the window in a fixed place instead, turn on [`positioner`](#moving-the-window), and call `native.window.moveTo('center')` when the page mounts.

## Next Steps

Read [Desktop Apps](/desktop-apps/) to build, sign, and share your installers. The [JavaScript Adapter](/js-adapter/#desktop-apis) lists every desktop method, and the [configuration](/configuration/#plugins) reference lists every key. For a feature that no plugin here covers, such as a tray icon, write [your own plugin](/custom-plugins/).
