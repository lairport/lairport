# Release Notes

## [v0.2.0-alpha.1](https://crates.io/crates/lairport-keyboard/0.2.0-alpha.1)

### Added

- `--keyboard-inset` works on Android in any Tauri app: it's how much of the page the keyboard covers, and `0px` where the app resizes the page, as a Lairport app does.
- On the desktop, `hide()` and `accessoryBar()` reject with "The keyboard plugin runs on iOS and Android only."

### Changed

- Tauri knows the plugin as `lairport-keyboard`, so it can't clash with another keyboard plugin. In a Tauri app, grant `lairport-keyboard:default` instead of `keyboard:default`, and update `lairport-keyboard` and `@lairport/plugin-keyboard` together.
- The crate needs Tauri 2.13 or later, and Rust 1.92.
- `onChange` calls back only when the keyboard opens, closes, or changes height, not when only the inset changes.

### Fixed

- On iOS, `--keyboard-inset` follows the page when it changes size while the keyboard is open, such as when a native tab bar goes away. Before, it left a gap or covered content.
- A page loaded in place of another has `--keyboard-inset` from the start.
- On Android, `--keyboard-inset`, `onChange`, and `hide()` keep working after Android makes the app's activity again while the app runs, such as after a change of theme colors.
