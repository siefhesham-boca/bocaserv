// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The app binary also serves as shim, DNS responder and admin helper (see bocaserv_core::multicall).
    if let Some(code) = bocaserv_core::multicall() {
        std::process::exit(code);
    }
    bocaserv_app_lib::run()
}
