// SPDX-License-Identifier: AGPL-3.0-or-later
//! Live data in the shell (#27): the data files in the open document, and
//! drawings of what it takes from them for the visual editor and the Data
//! dialog. The Typst that does the work is `quoin-data.typ`, copied into
//! the document's folder on first use.

use std::path::Path;

use quoin_compile::data::{self, DATA_FILE, DATA_LIBRARY, DataDrawing, DataFile};
use quoin_compile::equations::EquationDrawing;
use quoin_source::DataItem;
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

/// Puts the live data functions in the document's folder, unless it has a
/// file of that name. One that is there is the document's own: a document
/// keeps drawing the way it did when it was written. Answers whether it put
/// one there.
pub fn add_library(root: &Path) -> Result<bool, String> {
    let path = root.join(DATA_FILE);
    if path.exists() {
        return Ok(false);
    }
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&path, DATA_LIBRARY.as_bytes())
        .map(|()| true)
        .map_err(|e| {
            format!(
                "{DATA_FILE} could not be put in the document’s folder: {}",
                crate::words::words(e)
            )
        })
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
        assert!(add_library(&dir).unwrap());
        let path = dir.join(DATA_FILE);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DATA_LIBRARY);
        std::fs::write(&path, "// Mine now.").unwrap();
        assert!(!add_library(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "// Mine now.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_editor_and_the_library_agree() {
        // The mapper and the compiler are separate crates; the names they
        // share must be the ones in the Typst file.
        assert_eq!(quoin_source::DATA_FILE, DATA_FILE);
        for name in quoin_source::DATA_FUNCTIONS {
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
