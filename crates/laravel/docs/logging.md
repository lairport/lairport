# Logging

## Introduction

Your Laravel app logs what happens on the server. What happens on the device, such as a sync that stopped halfway, is harder to see once the app is in someone's hands. `native.log` writes lines from your Inertia pages to a log on the device, next to what the app itself reports.

> **Caution**
>
> The `log` plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Enabling the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file, or run `lairport install log`, which adds the line and syncs the app for you:

```toml title="lairport.toml"
[plugins]
log = true
```

The plugin is `tauri-plugin-log`, maintained by the Tauri team, and it works on iOS, Android, macOS, Windows, and Linux. It needs no `[permissions]` entry. It lets your pages add lines to the log, but not read them.

## Writing to the Log

There is a method for each level, from an error to the finest detail:

```js
import { native } from '@lairport/core';

native.log.error('The upload failed.');
native.log.warn('The server took 9 seconds.');
native.log.info('Synced 12 receipts.');
native.log.debug('Sync started.');
native.log.trace('Sent receipt 4 of 12.');
```

These methods never reject, so you don't have to wait for them. In a browser, and in an app without the plugin, the same lines go to the console.

Every line from your pages is kept, whatever its level. From the app's own Rust code, and the crates it uses, the log keeps `info`, `warn`, and `error`. Your own Tauri commands can write to it with Rust's `log` crate. The log leaves out SQL statements, because they may hold private data.

An error that nobody catches in your page doesn't reach the log by itself. Write it down where you handle it:

```js
try {
    saveDraft();
} catch (error) {
    native.log.error(`The draft wasn't saved: ${error instanceof Error ? error.message : error}`);
}
```

## Finding the Log

The log is a file named after your app, such as `Acme.log`, in a folder named after your `app.id`:

| Platform | File |
| --- | --- |
| Android | `/data/data/com.acme.app/logs/Acme.log` |
| iOS | `Library/Application Support/com.acme.app/logs/Acme.log`, in the app's container |
| macOS | `~/Library/Logs/com.acme.app/Acme.log` |
| Windows | `%LOCALAPPDATA%\com.acme.app\logs\Acme.log` |
| Linux | `~/.local/share/com.acme.app/logs/Acme.log` |

The file holds about 40 KB. When it is full, the app deletes it and starts a new one, so it shows recent events and not a history.

On the desktop, each line has its time, in UTC, and its level. On phones, a line has neither, so put what you need in the message.

### Reading It on Android

With the phone connected over USB, `adb` shows the lines as they come, with their time and level. The lines of your pages have `[webview]` in front:

```sh
adb logcat | grep webview
```

In a debug build, you may also read the file itself:

```sh
adb shell run-as com.acme.app cat logs/Acme.log
```

### Reading It on iOS

A debug build also writes to the system's log, which the Console app on your Mac shows for a connected iPhone. A release build writes only to the file.

For the file on the simulator, ask for the app's container, then open the path from the table inside it:

```sh
xcrun simctl get_app_container booted com.acme.app data
```

For an app that you installed on an iPhone from your Mac, open **Window > Devices and Simulators** in Xcode, choose the app, and download its container.

### Logs From Your Users

The log stays on the device. Nothing sends it to you, and you can't read it on a phone that installed your app from a store. When you need to hear about a problem, have your page post it to a route of your Laravel app, and log it there.

## What Not to Log

The file isn't encrypted. On a phone it may go along in backups, and on a computer any program that your user runs can read it. On Android, the same lines also go to the system's log, which anyone with a cable and `adb` can see.

So leave these out:

- Passwords, tokens, cookies, and one-time codes.
- Names, email addresses, locations, and anything else about a person.
- Whole requests, responses, and form values, because they may hold any of these.
- Full URLs with a query string, such as a password reset link.

Log what happened and an ID you can look up, such as `Receipt 42 failed with status 422.`, and keep the rest on your server.

## Next Steps

Read [Troubleshooting](/troubleshooting/) for problems while you build and run your app, and [Security](/auth-and-security/) for what else stays on a device. The [configuration](/configuration/#plugins) reference lists every plugin key.
