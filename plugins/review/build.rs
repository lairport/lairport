// The command runs in the native code under android/ and ios/. The plugin is phone-only; in a
// browser and the desktop app, `@lairport/core` resolves on its own.
const COMMANDS: &[&str] = &["request"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
