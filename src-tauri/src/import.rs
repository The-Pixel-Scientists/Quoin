// SPDX-License-Identifier: AGPL-3.0-or-later
//! Import (issue #26): turns a document written elsewhere into a new Quoin
//! document folder and opens it. The original file is only read.

use std::fs;
use std::path::{Path, PathBuf};

use quoin_compile::{Location, MAIN_FILE};
use quoin_import::Imported;
use serde::Serialize;
use tauri::{AppHandle, Runtime, WebviewWindow};

use crate::dialogs::{self, Pick, Start};
use crate::document::{self, DocumentInfo, SETTINGS_FILE, write_atomic};
use crate::files;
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
        fs::create_dir_all(folder).map_err(crate::words::words)?;
        for (path, bytes) in &imported.files {
            let path = document::inside(folder, path)?;
            write_atomic(&path, bytes).map_err(crate::words::words)?;
        }
        write_atomic(&folder.join(SETTINGS_FILE), settings(imported).as_bytes())
            .map_err(crate::words::words)?;
        write_atomic(&folder.join(MAIN_FILE), imported.main.as_bytes()).map_err(crate::words::words)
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
pub async fn pick_import_file<R: Runtime>(window: WebviewWindow<R>) -> Option<PathBuf> {
    dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        "Import a document",
        |dialog| dialog.add_filter("Documents Quoin can import", quoin_import::EXTENSIONS),
    )
    .await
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

/// Reads a document dropped on the window into a new folder and opens it.
/// The page has the file but not where it is, so the bytes come as the body
/// and stay in a folder of their own only while they are read. Anything the
/// document names beside it is not there, and the notes say so.
#[tauri::command]
pub async fn import_dropped<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    request: tauri::ipc::Request<'_>,
) -> Result<ImportedDocument, String> {
    let path = PathBuf::from(files::header(&request, "x-quoin-path")?);
    let name = files::header(&request, "x-quoin-name")?;
    let bytes = files::contents(&request)?;
    let (location, notes) = tauri::async_runtime::spawn_blocking(move || {
        let imported = read_dropped(&name, &bytes)?;
        let location = write(&path, &imported)?;
        Ok::<_, String>((location, imported.notes))
    })
    .await
    .map_err(|e| e.to_string())??;
    let document = document::open_in(&app, &window, location).await?;
    Ok(ImportedDocument { document, notes })
}

fn read_dropped(name: &str, bytes: &[u8]) -> Result<Imported, String> {
    let name = files::plain_name(name)?;
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = folder.path().join(name);
    fs::write(&file, bytes).map_err(crate::words::words)?;
    quoin_import::import(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_document_is_read_from_its_bytes() {
        let read = read_dropped("My notes.md", b"# Hello\n\n![A cat](cat.png)\n").unwrap();
        assert!(read.main.contains("Hello"), "{}", read.main);
        assert!(
            read.notes.iter().any(|n| n.contains("cat.png")),
            "{:?}",
            read.notes
        );
        assert!(read_dropped("../notes.md", b"x").is_err());
        assert!(read_dropped("notes.pages", b"x").is_err());
    }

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
