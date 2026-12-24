// SPDX-License-Identifier: AGPL-3.0-or-later
//! The licences of Quoin and of everything built into it, for Help >
//! Licences. `scripts/licence_texts.py` gathers them when the installers are
//! built, and they travel beside the app as a plain text file.

use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager, Runtime};

/// Where the installers put the file, within the app's resources.
const FILE: &str = "licences/LICENCES.txt";
/// Quoin's own, for a build from source, which has no such file.
const OWN: &str = include_str!("../../LICENSE");
const NOTICE: &str = include_str!("../../NOTICE");

#[tauri::command]
pub async fn licences<R: Runtime>(app: AppHandle<R>) -> String {
    app.path()
        .resolve(FILE, BaseDirectory::Resource)
        .ok()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .unwrap_or_else(|| format!("{NOTICE}\n\n{OWN}"))
}
