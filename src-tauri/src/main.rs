// Stops Windows opening a console behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cleancut_lib::run();
}
