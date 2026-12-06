// The commands run in the native code; register_listener lets pages hear the keyboard open and close.
const COMMANDS: &[&str] = &["hide", "accessory_bar", "register_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
