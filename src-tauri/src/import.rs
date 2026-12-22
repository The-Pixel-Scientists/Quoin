// SPDX-License-Identifier: AGPL-3.0-or-later
//! Import (issue #26): turns a document written elsewhere into a new Quoin
//! document folder and opens it. The original file is only read.

use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE};
use quoin_import::Imported;
use serde::Serialize;
use tauri::{AppHandle, Runtime, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::document::{self, DocumentInfo, SETTINGS_FILE, write_atomic};
use crate::starters::{STARTER_SETTINGS, ensure_empty};

/// The new document, and what did not come across.
#[derive(Debug, Serialize)]
pub struct ImportedDocument {
    pub document: DocumentInfo,
    /// Sentences for the person, none when everything came.
    pub notes: Vec<String>,
}

/// The settings a new document starts with, offering the styles an import
/// defines.
fn settings(imported: &Imported) -> String {
    let lists: Vec<String> = [
        ("paragraph-styles", &imported.paragraph_styles),
        ("character-styles", &imported.character_styles),
    ]
    .into_iter()
    .filter(|(_, names)| !names.is_empty())
    // Rust writes a list of plain names as TOML does.
    .map(|(key, names)| format!("{key} = {names:?}\n"))
    .collect();
    if lists.is_empty() {
        return STARTER_SETTINGS.into();
    }
    format!("{STARTER_SETTINGS}\n[editor]\n{}", lists.concat())
}

/// Writes an import to `folder`, which may exist only if it is empty. When
/// a file cannot be written, a folder made here is taken away again.
pub fn write(folder: &Path, imported: &Imported) -> Result<Location, String> {
    ensure_empty(folder)?;
    let made = !folder.exists();
    let all = || -> Result<(), String> {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        for (path, bytes) in &imported.files {
            let path = document::inside(folder, path)?;
            write_atomic(&path, bytes).map_err(|e| e.to_string())?;
        }
        write_atomic(&folder.join(SETTINGS_FILE), settings(imported).as_bytes())
            .map_err(|e| e.to_string())?;
        write_atomic(&folder.join(MAIN_FILE), imported.main.as_bytes()).map_err(|e| e.to_string())
    };
    if let Err(e) = all() {
        if made {
            let _ = fs::remove_dir_all(folder);
        }
        return Err(e);
    }
    Location::find(folder).map_err(|e| e.to_string())
}

/// Asks which file to import.
#[tauri::command]
pub async fn pick_import_file<R: Runtime>(app: AppHandle<R>) -> Option<PathBuf> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Import a document")
        .add_filter("Documents Quoin can import", quoin_import::EXTENSIONS)
        .pick_file(move |file| {
            let _ = tx.send(file.and_then(|f| f.into_path().ok()));
        });
    tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .ok()
        .flatten()
}

/// Reads the document at `source` into a new folder at `path` and opens it.
#[tauri::command]
pub async fn import_document<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    path: PathBuf,
    source: PathBuf,
) -> Result<ImportedDocument, String> {
    let (location, notes) = tauri::async_runtime::spawn_blocking(move || {
        let imported = quoin_import::import(&source)?;
        let location = write(&path, &imported)?;
        Ok::<_, String>((location, imported.notes))
    })
    .await
    .map_err(|e| e.to_string())??;
    let document = document::open_in(&app, &window, location).await?;
    Ok(ImportedDocument { document, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_becomes_a_document_folder() {
        let name = format!("quoin-import-shell-{}", std::process::id());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        let imported = Imported {
            main: "= Hello\n".into(),
            files: vec![("assets/a.svg".into(), b"<svg/>".to_vec())],
            paragraph_styles: vec!["key-message".into()],
            ..Default::default()
        };
        let folder = dir.join("report");
        let location = write(&folder, &imported).unwrap();
        assert_eq!(location.main, MAIN_FILE);
        assert!(folder.join("assets/a.svg").is_file());
        let settings = fs::read_to_string(folder.join(SETTINGS_FILE)).unwrap();
        let styles = crate::editor::EditorDoc::open(&imported.main, [settings.as_str()])
            .view(None)
            .styles;
        assert_eq!(styles.paragraph[0].name, "key-message");
        assert!(styles.character.is_empty());
        assert!(write(&folder, &imported).is_err(), "not empty");

        // A path that leaves the folder stops the import and leaves nothing.
        let bad = Imported {
            files: vec![("../b.svg".into(), Vec::new())],
            ..imported
        };
        assert!(write(&dir.join("other"), &bad).is_err());
        assert!(!dir.join("other").exists() && !dir.join("b.svg").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
