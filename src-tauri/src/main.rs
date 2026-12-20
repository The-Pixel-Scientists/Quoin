// Quoin: open source writing and page layout.
// SPDX-License-Identifier: AGPL-3.0-or-later

// Release builds on Windows open no console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    quoin_lib::run()
}
