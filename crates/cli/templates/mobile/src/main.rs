// Desktop entry point, for `cargo tauri dev` on your computer. Phones start at `mobile_lib::run`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mobile_lib::run()
}
