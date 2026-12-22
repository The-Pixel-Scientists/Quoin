// Quoin: open source writing and page layout.
// SPDX-License-Identifier: AGPL-3.0-or-later

// Release builds on Windows open no console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // An assistant's app starts Quoin this way to talk to the one that is
    // open. It opens no window.
    let mut args = std::env::args_os().skip(1); // nosemgrep: rust.lang.security.args-os.args-os (a fixed flag; the program path is not read)
    if args.next().is_some_and(|a| a == quoin_lib::assistant::FLAG) {
        return quoin_lib::assistant::serve_app();
    }
    quoin_lib::run()
}
