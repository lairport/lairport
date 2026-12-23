// `start`, `pause`, and `resume` run in the native code under android/ and ios/; `stop` and `read`
// pass through src/lib.rs, which hands the page the recording's bytes. register_listener and
// remove_listener let pages hear the level and interruptions. The plugin is phone-only; in a
// browser and the desktop app, `@lairport/core` records with the web's MediaRecorder.
const COMMANDS: &[&str] = &["start", "pause", "resume", "stop", "read", "register_listener", "remove_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
