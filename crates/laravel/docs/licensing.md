# Licensing

## Introduction

Lairport is made of several parts under different licenses. The CLI is licensed under the Functional Source License, version 1.1, with an MIT future license (FSL-1.1-MIT). The framework, config crate, JavaScript adapter, skills, and reference docs are MIT licensed. You can read the source of all of these on [GitHub](https://github.com/lairport/lairport).

Building and shipping your own apps with Lairport is not a Competing Use, so you may sell those apps under any terms you choose.

## Which License Covers What

- The CLI (`lairport`) and the compatibility crate (`lairport-cli`) are licensed under FSL-1.1-MIT from 0.9.0 on. Each release becomes MIT two years after it is published.
- The config crate (`lairport-config`), the framework (`lairport-laravel`), the JavaScript adapter (`@lairport/core`), the agent skills, and the reference docs are MIT licensed from 0.9.0 on.
- Everything the CLI copies into your app, such as the starter kits, the native screens in them, and the agent skills, is MIT licensed, so the code it gives you is yours to keep and change.
- The free plugins in `plugins/`, which are `browser`, `camera`, `device`, `keyboard`, `media`, `microphone`, `review`, `share`, and `transfer`, are licensed under MIT or Apache-2.0, at your option, like Tauri's own plugins. Only version 0.1.0-alpha.1 of `browser`, `camera`, `keyboard`, and `share` keeps the Lairport Source License.
- Releases before 0.9.0 keep the Lairport Source License, version 1.0.
- Versions published before this change keep the MIT license they shipped under. That covers `laravel-mobile-cli` and `laravel-mobile-config` 0.1.1, and `@laravel-rust-mobile/core` 0.1.0.
- The premium plugins and Lairport Cloud are proprietary and are not covered by these licenses. They keep their own terms, as described in [Premium Plugins](/native-plugins/#premium-plugins) and on the [Lairport Cloud](/cloud-services/) page.

## Plugins From Other Authors

Some plugins are not ours. Their authors license them to you, so check the license of the version you add:

- Most of the built-in plugins, such as `haptics` and `biometric`, are Tauri's own, under MIT or Apache-2.0.
- [Push notifications](/push-notifications/) use `tauri-plugin-notifications`, by Choochmeque, under MIT.
- The recipe for [purchases](/purchases/) uses `tauri-plugin-iap`, by Choochmeque, under MIT.
- The recipes for [social sign-in](/social-sign-in/) use `tauri-plugin-siwa`, by GavynStanley, and `tauri-plugin-google-auth`, by Choochmeque, both under MIT.
- The example in [Writing Your Own Plugins](/custom-plugins/#using-a-community-plugin) uses `tauri-plugin-tts`, by brenogonzaga, under MIT.

## If Your Plan Ends

The [premium plugins](/native-plugins/#premium-plugins) come with a paid Lairport Cloud plan. When your plan ends, what you already built keeps working:

- Apps in the stores, and on people's phones, work as before.
- If you had a plan for 12 months in a row, you keep each version of the plugins that was published before your plan ended, with no end date. Cargo can still download it. You may go on using it, and release new builds of your app with it.
- If your plan ends sooner, you may build with the plugins for 30 more days. After that, a new build of your app needs a plan, or an app without the premium plugins.
- A version published after your plan ended needs a plan, and so does a cloud build of an app with any premium plugin. Build the app on your own machine instead.

The [Lairport Premium Plugin License](https://lairport.app/premium-license/) has the exact terms.

An account that never had a plan can't download the premium plugins. The registry answers Cargo with a 403 error that says which plans include them.

## Trademarks

MIT grants no trademark rights, so the Lairport name and logo are not licensed.

## Laravel

Lairport is not affiliated with, endorsed by, or sponsored by Laravel. Laravel is a trademark of its owner, and no license here grants any right to use it.

## Next Steps

Each part's license text is in its own folder, in a `LICENSE` file, or in `LICENSE-MIT` and `LICENSE-APACHE` for a free plugin. The Lairport Source License is in the `LICENSE` file of each release before 0.9.0, such as `v0.8.1`.
