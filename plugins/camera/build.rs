const COMMANDS: &[&str] =
    &["take_photo", "record_video", "pick", "read", "keep", "save", "check_permissions", "request_permissions"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").ios_path("ios").build();
}
