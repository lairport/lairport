// The desktop app's entry point, for `laravel-mobile dev desktop`. Phones start at `mobile_lib::run`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mobile_lib::run()
}
