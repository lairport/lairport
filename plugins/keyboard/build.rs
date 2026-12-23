// SPDX-License-Identifier: MIT OR Apache-2.0

// The commands run in the native code; register_listener and remove_listener let pages hear the
// keyboard open and close, and stop.
const COMMANDS: &[&str] = &["hide", "accessory_bar", "register_listener", "remove_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
