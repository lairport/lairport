// `play` passes through src/lib.rs, which checks the address before the native code under
// android/ and ios/ plays it; `pause`, `resume`, `stop`, `seek`, and `state` run there directly.
// register_listener and remove_listener let pages hear what the player does. The plugin is
// phone-only; in a browser and the desktop app, `@lairport/core` plays with an `<audio>` element.
const COMMANDS: &[&str] = &["play", "pause", "resume", "stop", "seek", "state", "register_listener", "remove_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
