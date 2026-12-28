// SPDX-License-Identifier: AGPL-3.0-or-later
//! Live data in the shell (#27): the data files in the open document, and
//! drawings of what it takes from them for the visual editor and the Data
//! dialog. The Typst that does the work is `quoin-data.typ`, copied into
//! the document's folder on first use.

use std::path::{Path, PathBuf};

use quoin_compile::data::{self, DATA_FILE, DATA_LIBRARY, DataDrawing, DataFile, with_each};
use quoin_compile::equations::EquationDrawing;
use quoin_source::{DataItem, INDEX_FILE, INDEX_TYPST};
use serde::Deserialize;
use tauri::{Runtime, WebviewWindow};

use crate::document::{Documents, list_files, write_atomic};

/// Something to draw: what the dialog has chosen so far, or a call as the
/// document has it.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Drawable {
    Item(DataItem),
    Source(String),
}

/// The live data functions, put in a document's folder a moment ago.
#[derive(Debug)]
pub struct Brought {
    path: PathBuf,
    /// What the file said before, where there was one.
    was: Option<String>,
}

impl Brought {
    /// Leaves the folder as it was, when the change that needed them failed.
    pub fn take_back(self) {
        let _ = match self.was {
            Some(text) => write_atomic(&self.path, text.as_bytes()),
            None => std::fs::remove_file(&self.path),
        };
    }
}

/// Puts the live data functions in the document's folder, unless it has a
/// file of that name. One that is there is the document's own: a document
/// keeps drawing the way it did when it was written. Only the function for a
/// copy of `each` row, which came later, is put at the end of one without it.
/// Answers what it put there.
pub fn add_library(root: &Path, each: bool) -> Result<Option<Brought>, String> {
    let path = root.join(DATA_FILE);
    let failed = |e| {
        format!(
            "{DATA_FILE} could not be put in the document’s folder: {}",
            crate::words::words(e)
        )
    };
    let was = match quoin_compile::read_text(root, DATA_FILE) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // It is there, and only its own Typst could say more of it.
        Err(_) if !each => return Ok(None),
        Err(e) => return Err(failed(e)),
    };
    let text = match &was {
        None => DATA_LIBRARY.to_string(),
        Some(text) if each => match with_each(text) {
            Some(text) => text,
            None => return Ok(None),
        },
        Some(_) => return Ok(None),
    };
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&path, text.as_bytes()).map_err(failed)?;
    Ok(Some(Brought { path, was }))
}

/// Puts the functions for the index and the glossary (#307) in the
/// document's folder, unless it has a file of that name, which is its own.
pub fn add_index(root: &Path) -> Result<Option<Brought>, String> {
    let path = root.join(INDEX_FILE);
    if path.exists() {
        return Ok(None);
    }
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&path, INDEX_TYPST.as_bytes()).map_err(|e| {
        format!(
            "{INDEX_FILE} could not be put in the document’s folder: {}",
            crate::words::words(e)
        )
    })?;
    Ok(Some(Brought { path, was: None }))
}

/// The data files in the open document and what is in them.
#[tauri::command]
pub async fn data_files<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Vec<DataFile>, String> {
    let root = documents.root(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        list_files(&root)
            .iter()
            .filter(|f| data::is_data(f) && !crate::tally::is_figures(&root, f))
            .map(|f| data::read(&root, f))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Draws each number, table or chart as the page would now, tables and
/// charts `width` points wide.
#[tauri::command]
pub async fn draw_data<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    items: Vec<Drawable>,
    width: f64,
) -> Result<Vec<DataDrawing>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let calls: Vec<String> = items
            .into_iter()
            .map(|d| match d {
                Drawable::Item(item) => item.to_call(),
                Drawable::Source(source) => source,
            })
            .collect();
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(open.compiler.draw_data(&calls, width))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Draws equations of `file` for the writing; nothing for one that will not
/// draw on its own.
#[tauri::command]
pub async fn draw_equations<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    file: String,
    equations: Vec<String>,
) -> Result<Vec<Option<EquationDrawing>>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(open.compiler.draw_equations(&file, &equations))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_are_added_once_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("quoin-data-lib-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(add_library(&dir, false).unwrap().is_some());
        let path = dir.join(DATA_FILE);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DATA_LIBRARY);
        std::fs::write(&path, "// Mine now.").unwrap();
        assert!(add_library(&dir, false).unwrap().is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "// Mine now.");

        // The functions for copies go after what is there, once.
        let brought = add_library(&dir, true).unwrap().unwrap();
        let now = std::fs::read_to_string(&path).unwrap();
        assert!(now.starts_with("// Mine now.\n\n// Copies"), "{now}");
        assert_eq!(now.matches("#let ").count(), 2, "{now}");
        assert!(add_library(&dir, true).unwrap().is_none());
        brought.take_back();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "// Mine now.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_editor_and_the_library_agree() {
        // The mapper and the compiler are separate crates; the names they
        // share must be the ones in the Typst file.
        assert_eq!(quoin_source::DATA_FILE, DATA_FILE);
        let copies = [quoin_source::EACH_FUNCTION, quoin_source::LINES_FUNCTION];
        for name in quoin_source::DATA_FUNCTIONS.iter().chain(&copies) {
            assert!(DATA_LIBRARY.contains(&format!("#let {name}(")), "{name}");
        }
    }

    #[test]
    fn a_drawing_is_asked_for_by_choice_or_by_source() {
        let got: Vec<Drawable> = serde_json::from_str(
            r#"[{"type":"value","file":"a.json","at":["n"],"digits":1},"data-value(\"/a.json\", \"n\")"]"#,
        )
        .unwrap();
        assert!(
            matches!(&got[0], Drawable::Item(i) if i.to_call() == "data-value(\"/a.json\", \"n\", digits: 1)")
        );
        assert!(matches!(&got[1], Drawable::Source(_)));
    }
}
