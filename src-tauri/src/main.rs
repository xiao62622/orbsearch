#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

fn main() {
    if let Some(code) = orbsearch_lib::route_helper() {
        std::process::exit(code);
    }
    orbsearch_lib::run();
}
