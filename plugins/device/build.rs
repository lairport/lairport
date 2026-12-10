// The commands run in the native code under android/ and ios/. The plugin is phone-only; in a
// browser and the desktop app, `@lairport/core` answers on its own.
const COMMANDS: &[&str] = &["install_id", "model", "battery", "flashlight", "open_settings"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
