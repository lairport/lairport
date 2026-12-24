# Shared Rust

## Introduction

The `crates/shared` directory is an ordinary Rust crate in your workspace. Since your server and your app are both written in Rust, anything you place in this crate compiles into both of them, with no glue code.

The starter crate that `init` creates is empty, apart from a comment about how to use it. For example, you might add a username rule that both your server and your app check:

```rust title="crates/shared/src/lib.rs"
/// The longest username both the server and the app accept.
pub const MAX_USERNAME_LENGTH: usize = 32;

/// Whether `name` is a valid username: 3 to 32 letters, digits, `_`, or `-`.
pub fn is_valid_username(name: &str) -> bool {
    (3..=MAX_USERNAME_LENGTH).contains(&name.chars().count())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
```

## Using It From Your Server

The `init` command adds `crates/shared` to your workspace, but nothing depends on it until you need it. If your project already has a crate there, `init` keeps it as it is, with its own name. To use the crate from your server, add it to the `[dependencies]` of your root `Cargo.toml`, under the `name` in its `Cargo.toml` file:

```toml title="Cargo.toml"
[dependencies]
shared = { path = "crates/shared" }
```

Then your server and your app may call the same function, just as they would any other crate:

```rust
if !shared::is_valid_username(&input.username) {
    // ...
}
```

## What to Share

Shared code works best for the rules that your server and your app both apply. For example, you might share:

- Domain types and validation rules, so your app rejects invalid input offline with the rules your server had when that app was built.
- Encryption and signing helpers.
- Local storage and sync logic for offline use.

## Keeping Old Apps Working

Your server and your app compile the same crate, but not on the same day. A deploy changes the server's copy at once. The app's copy changes only when people install a new version from the store, so your server hears from several older copies at the same time.

A few habits keep those copies working together:

- Add new fields as an `Option`. An older app doesn't send them, and Serde then reads `None`.
- Never rename or remove a field that your app sends or saves, or change its type. Add a new field beside it instead.
- Don't send a new enum variant to every app. An older copy can't read a value it doesn't know.
- Put a version number in data that is stored, synced, or encrypted. When its format has to change, the number tells your code how to read it.

For example, version 1.3.0 of this app added a category to its receipts:

```rust title="crates/shared/src/lib.rs"
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Receipt {
    /// The version of this format. Raise it when the meaning of a field changes.
    pub format: u32,
    pub merchant: String,
    pub cents: i64,
    /// Apps older than 1.3.0 don't send it.
    pub category: Option<String>,
}
```

The order matters for a validation rule too. To loosen a rule, such as allowing longer usernames, deploy your server first and release the app after it. Otherwise, the new app accepts what your server still refuses. To tighten a rule, wait until the apps with the old rule are gone, because they would keep accepting what your server now refuses. Setting a [minimum version](/updating-installed-apps/#requiring-a-minimum-version) retires them. Until then, keep reading the formats they send.

### Testing Against Released Apps

A test can tell you when a change would break an app that people already have. For each release that changes the data, save an example of what that version sends, in a file named after the version:

```json title="crates/shared/tests/fixtures/1.2.0.json"
{ "format": 1, "merchant": "Corner Bakery", "cents": 1250 }
```

Then read every file with the crate as it is now:

```rust title="crates/shared/tests/released_apps.rs"
use shared::Receipt;

#[test]
fn it_reads_receipts_from_released_apps() {
    for entry in std::fs::read_dir("tests/fixtures").unwrap() {
        let path = entry.unwrap().path();
        let json = std::fs::read_to_string(&path).unwrap();

        if let Err(error) = serde_json::from_str::<Receipt>(&json) {
            panic!("{}: {error}", path.display());
        }
    }
}
```

The example needs Serde in the crate, and `serde_json` for its tests:

```toml title="crates/shared/Cargo.toml"
[dependencies]
serde = { version = "1", features = ["derive"] }

[dev-dependencies]
serde_json = "1"
```

Run it with the rest of the crate's tests:

```sh
cargo test -p shared
```

Never edit a file you have saved, since the apps that send it won't change either. If you have the [GitHub workflows](/structure/#the-github-workflows) that `init` adds, `lairport.yml` runs these tests on each pull request that touches the crate.

## Keeping It Portable

Since this crate also compiles for phones, you should never add `laravel-rust` or other server-only crates to it. If a piece of code only makes sense on one platform, you may place it behind a `cfg` attribute, or keep it out of the crate entirely.

## Next Steps

To see how the rest of your repository serves both the web and the app, read [Working in One Repository](/one-repository/). [Updating Installed Apps](/updating-installed-apps/) covers the pages and plugins that older apps still use.
