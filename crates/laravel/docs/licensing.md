# Licensing

## Introduction

Lairport is made of several parts under different licenses. The CLI is licensed under the Functional Source License, version 1.1, with an MIT future license (FSL-1.1-MIT). The framework, config crate, JavaScript adapter, skills, and reference docs are MIT licensed. You can read the source of every part on [GitHub](https://github.com/lairport/lairport).

Building and shipping your own apps with Lairport is not a Competing Use, so you may sell those apps under any terms you choose.

## Which License Covers What

- The CLI (`lairport`) and the compatibility crate (`lairport-cli`) are licensed under FSL-1.1-MIT from the next release on. Each release becomes MIT two years after it is published.
- The config crate (`lairport-config`), the framework (`lairport-laravel`), the JavaScript adapter (`@lairport/core`), the agent skills, and the reference docs are MIT licensed from the next release on.
- The starter kits and app templates that the CLI copies into your app are MIT licensed, so the code it gives you is yours to keep and change.
- The free plugins in `plugins/`, which are `browser`, `camera`, `keyboard`, and `share`, are licensed under MIT or Apache-2.0, at your option, like Tauri's own plugins. This applies from 0.1.0-alpha.2, and earlier versions keep the Lairport Source License.
- Releases before the next release keep the Lairport Source License, version 1.0.
- Versions published before this change keep the MIT license they shipped under. That covers `laravel-mobile-cli` and `laravel-mobile-config` 0.1.1, and `@laravel-rust-mobile/core` 0.1.0.
- The premium plugins and Lairport Cloud are proprietary and are not covered by these licenses. They keep their own terms, as described in [Premium Plugins](/native-plugins/#premium-plugins) and on the [Lairport Cloud](/cloud-services/) page.

## Trademarks

MIT grants no trademark rights, so the Lairport name and logo are not licensed.

## Laravel

Lairport is not affiliated with, endorsed by, or sponsored by Laravel. Laravel is a trademark of its owner, and no license here grants any right to use it.

## Next Steps

Each part's license text is in a `LICENSE` file in its own folder. The Lairport Source License is in the `LICENSE` file of each release before the next release, such as `v0.8.1`.
