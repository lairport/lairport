// The desktop app's entry point, for `lairport dev desktop`. Phones start at `native_lib::run`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    native_lib::run()
}
