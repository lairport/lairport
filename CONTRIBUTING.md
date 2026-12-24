# Contributing to Lairport

This page says how the branches work and how a change gets in.

## The two branches

| Branch | Holds | Who writes it |
| --- | --- | --- |
| `main` | Released code only. It always matches the versions on crates.io and npm | The release script, once per release |
| `dev` | The code for the next release, work in progress included | An export script, often. It is force-pushed |

The team works in a private repository, which also holds the paid plugins and Lairport Cloud. A script copies the open-source part here. So nobody merges a pull request with the button on GitHub: a maintainer applies your change to the private repository with you as the author. It then reaches `dev` with the next export, and `main` with the next release.

The checks run on `dev`: Linux, macOS and Windows, an Android emulator and an iOS simulator. A release is the commit that passed there. It gets a `v<version>` tag on `main`, and the crates and npm packages are published from that tag.

## Sending a change

1. For a feature or a change in behaviour, open an issue first, so we can agree on it before you write code.
2. Branch from `main`. Do not base work on `dev`, because it is force-pushed.
3. Make the change, with a test for it.
4. Run the checks below.
5. Open a pull request against `main`. Say what the change does and how you tested it.

A maintainer reviews it and applies it with your name on the commit. The pull request is then closed with a link to that commit on `dev`. If `dev` has already changed the code you touched, we port your change and tell you what differed.

Leave the version numbers and the release sections of `CHANGELOG.md` alone. The release script sets them.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
```

For `@lairport/core`, in `packages/mobile`:

```sh
npm test
npm run types:check
```

After you change help text or a `lairport.toml` key, regenerate `docs/reference/`:

```sh
UPDATE_DOCS=1 cargo test -p lairport
```

## Style

Everything a developer touches should feel like it shipped with Laravel:

- Commands are verbs, and flags are whole words: `--dry-run`, not `-n`.
- Every `lairport.toml` key has a default that is right for most apps.
- Every error says what is wrong, where, and gives a fix to copy.
- Messages are full sentences.

## Security

Do not open a public issue for a security problem. [SECURITY.md](SECURITY.md) says how to report it in private.

## Licences

Each crate and package names its licence in its own manifest. Your contribution is under the licence of the files you change.
