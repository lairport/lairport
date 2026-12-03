// The native app. It opens one WebView on your Laravel Rust server; `src/plugins.rs` is generated
// from mobile.toml. Add your own Tauri commands and plugins here.
mod plugins;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    plugins::register(tauri::Builder::default())
        .run(tauri::generate_context!())
        .expect("error while running the mobile app");
}
