// Prevents an additional console window in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rmw_archive_lib::run()
}
