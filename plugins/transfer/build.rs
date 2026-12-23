const COMMANDS: &[&str] = &["download", "upload", "cancel"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).build();
}
