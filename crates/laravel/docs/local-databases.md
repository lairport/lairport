# Local Databases

## Introduction

Your Laravel app's own database is the home of your data, and most pages never need another one. Sometimes, though, a page should remember something on the device itself: the last tab, a half-written note, or a price list to search without a connection. Lairport gives your Inertia pages three free ways to keep it, and a paid one with migrations.

## Choosing a Plugin

Pick the simplest one that holds your data:

| Plugin | Methods | Choose it for | Encrypted |
| --- | --- | --- | --- |
| `store` | `native.storage` | Settings, drafts, and other small values. | No |
| `sql` | `native.sql` | Many rows that a page searches or sorts. | No |
| `stronghold` | `native.vault` | A few values behind a password that your user types. | Yes, with that password |
| `sqlite` | `native.db` | A phone database whose tables change over time, with migrations and transactions. A [paid plugin](/native-plugins/#sqlite). | No |

None of the four is a place for a token your app needs without asking, such as an API key. Keep those on your server, or, when the phone must have one, in the paid [`secure-storage`](/native-plugins/#secure-storage) plugin, which uses the iOS Keychain and the Android Keystore.

The three free plugins are maintained by the Tauri team, and work on iOS, Android, macOS, Windows, and Linux. None of them needs a `[permissions]` entry, because each keeps to your app's own folder:

| Plugin | Crate | Stage | What your pages may do |
| --- | --- | --- | --- |
| `store` | `tauri-plugin-store` | Stable | Open a store by one plain name that ends in `.json`. |
| `sql` | `tauri-plugin-sql` | Alpha | Open a SQLite database by its name, and run queries in it. |
| `stronghold` | `tauri-plugin-stronghold` | Alpha | Open a vault by its name, and read, write, and save its values. |

Every script on your pages may do the same, including one from another company that you load.

## Storing Small Values

To get started, enable the `store` plugin in your `lairport.toml` file, or run `lairport install store`, which adds the line and syncs the app for you:

```toml title="lairport.toml"
[plugins]
store = true
```

The `put` method stores any JSON value under a key, and `get` reads it back, or gives your fallback when there is none:

```js
import { native } from '@lairport/core';

await native.storage.put('sort', { by: 'date', newestFirst: true });

const sort = await native.storage.get('sort', { by: 'name', newestFirst: false });
```

The `has` method says whether a key holds a value, and `forget` removes it:

```js
if (await native.storage.has('draft')) {
    await native.storage.forget('draft');
}
```

In a browser, the same methods use `localStorage`, so your pages need no other code there.

The values live in one file, `lairport.json`, as plain JSON. Don't put passwords or tokens in it. If you call Tauri's store plugin yourself, the app opens a store by one plain name that ends in `.json`, such as `drafts.json`. It refuses any path with a folder in it:

```text
The store can only open a .json file in the app's own data folder.
```

## Querying a Database

For more than a handful of values, enable the `sql` plugin, or run `lairport install sql`:

```toml title="lairport.toml"
[plugins]
sql = true
```

The `open` method opens a database, and creates it the first time. Then `execute` runs a statement, and `select` resolves the rows of a query as objects:

```ts
const notes = await native.sql.open('notes');

await notes.execute('CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL)');

const { lastInsertId } = await notes.execute('INSERT INTO notes (title) VALUES (?)', ['Lunch']);
const rows = await notes.select<{ id: number; title: string }>('SELECT * FROM notes ORDER BY id DESC');
```

Always pass values as bindings, the array after the query, and never build a query from what your user typed. `execute` also resolves `rowsAffected`, the number of rows that a statement changed.

The `close` method closes the database for the whole page. You rarely need it, since a page may keep a database open.

### What the Plugin Refuses

SQLite is the only driver. The plugin can't reach MySQL or Postgres, because your page would then hold the password of your server's database. Ask your Laravel app for that data instead.

A name may have letters, digits, `-`, and `_`, and `notes` is kept in `notes.db`. The app also refuses the words `ATTACH` and `VACUUM` in a query, because both can open or write a file elsewhere on the device:

```text
ATTACH and VACUUM are not allowed from a page.
```

If a column has one of these names, put it in double quotes.

### Knowing the Limits

Each query runs by itself, and two of them may use different connections. So `BEGIN` and `COMMIT` don't make a transaction here. There are no migrations either: `CREATE TABLE IF NOT EXISTS` makes a table once, and doesn't change it later. When you need either one on a phone, use the paid [`sqlite`](/native-plugins/#sqlite) plugin.

The database file isn't encrypted, and any script on your pages can read all of its rows. When people share a device, open a database for each of them, such as `` native.sql.open(`notes-${user.id}`) ``.

## Keeping Encrypted Values

The `stronghold` plugin keeps small values in a vault, an encrypted file that only opens with its password. Enable it, or run `lairport install stronghold`:

```toml title="lairport.toml"
[plugins]
stronghold = true
```

Ask your user for the password, then open the vault with it. The first `open` starts an empty vault with that password:

```ts
async function saveCodes(password: string, codes: string[]) {
    const vault = await native.vault.open('secrets', password);

    await vault.put('recovery_codes', codes);
    await vault.save();
}
```

Only `save` writes to the disk. Until you call it, what you `put` or `forget` is gone when the page reloads or the app closes. If you open the vault again on the same page, you get the same vault, with the values you haven't saved yet. Another password is refused there, even before the first `save`.

To read a value, open the vault again. When the password is wrong, `open` rejects with a `NativeError` whose `code` is `wrongPassword`. `get` resolves `undefined` when there is no value:

```ts
import { native, NativeError } from '@lairport/core';

async function readCodes(password: string) {
    try {
        const vault = await native.vault.open('secrets', password);

        return await vault.get<string[]>('recovery_codes');
    } catch (error) {
        if (!(error instanceof NativeError) || error.code !== 'wrongPassword') {
            throw error;
        }

        await native.toast('Wrong password. Try again.');
    }
}
```

Making a key from the password takes a moment on purpose, so show your user that the vault is opening.

In a debug build, such as the one `lairport dev` runs, opening or saving a vault can take minutes, because Rust doesn't optimize the crate that encrypts it. Optimize that crate in `apps/native/Cargo.toml`, or in the `Cargo.toml` at the root of your app when `apps/native` has no `[workspace]` of its own:

```toml title="apps/native/Cargo.toml"
[profile.dev.package.scrypt]
opt-level = 3
```

### What a Vault Protects

A vault protects a lost or copied disk: without the password, the file tells nobody anything. It doesn't protect against a bad script on your pages. Such a script can read the password as your user types it, and every value while the vault is open. Never write the password in your page's code, because then everyone has it.

Nobody can reset a forgotten password, and that includes you. Keep only values in a vault that your user can get again.

### Keeping the Salt

The app makes the key from the password and a random salt, which it writes to `salt.txt` beside the vaults the first time. All vaults of the app share it. Without that file, no vault opens again. Even the right password then gives `wrongPassword`. So if your own Rust code moves or cleans up the app's local data folder, treat `salt.txt` and the `.hold` files as one.

## Checking for a Plugin

`native.sql` and `native.vault` throw an `UnsupportedError` in a browser, and in an app you released before you added the plugin. Check first, and let the page work without them:

```ts
if (native.supports('sql')) {
    const notes = await native.sql.open('notes');
}
```

A plugin is part of the build, so release a new version of your app after you add one. [Updating Installed Apps](/updating-installed-apps/) explains the order.

## Clearing Data at Logout

What your pages store stays on the device when your user logs out, and may go along in the phone's backups. Remove what belongs to one user in your logout code, as [Shared and Lost Phones](/auth-and-security/#shared-and-lost-phones) explains, and keep a copy on your server of anything that must not be lost.

## Next Steps

Read the [Files](/files/) guide to keep whole files on the device, and [SQLite](/native-plugins/#sqlite) and [Offline Requests](/native-plugins/#offline-requests) for the paid plugins that make a page work without a connection. The [configuration](/configuration/#plugins) reference lists every plugin key.
