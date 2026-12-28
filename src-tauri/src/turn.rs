// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turns a picture of the document by a quarter (issue #496). As with a crop,
//! what it makes goes in a new file beside the picture. Each is made from the
//! picture as it was, so that turning it often loses nothing, and turning it
//! all the way round leads back to the first file.

use std::path::Path;

use quoin_compile::MAIN_FILE;
use quoin_compile::crop::{self, width};
use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

use crate::crop::{beside, folder_for, parts, without};
use crate::document::Open;
use crate::files::{bring, keep_in};

/// What the name of a picture ends in after each quarter to the right.
const TURNED: [&str; 3] = ["-turned-right", "-upside-down", "-turned-left"];

/// A picture that has been turned.
#[derive(Debug, PartialEq, Serialize)]
pub struct Turned {
    /// Where it is, from the document's folder.
    path: String,
    /// How many times as wide it is, in dots.
    wider: f64,
}

/// The picture that the one at `path` was turned from, if it is still beside
/// it, and by how many quarters.
fn before(root: &Path, path: &str) -> Option<(String, usize)> {
    let (folder, stem, _) = parts(path);
    let (n, first) = TURNED
        .iter()
        .enumerate()
        .find_map(|(n, ending)| Some((n, without(stem, ending)?)))?;
    Some((beside(root, folder, first)?, n + 1))
}

fn turn_in(open: &mut Open, file: &str, path: &str, quarters: usize) -> Result<Turned, String> {
    let missing = || format!("There is no picture at {path}.");
    let from = open.compiler.path_beside(file, path).ok_or_else(missing)?;
    let bytes = open.compiler.file_beside(file, path).ok_or_else(missing)?;
    let wide = width(&bytes).map(f64::from);
    let (first, whole, turned) = before(&open.location.root, &from)
        .and_then(|(first, turned)| {
            let whole = open.compiler.file_beside(MAIN_FILE, &format!("/{first}"))?;
            Some((first, whole, turned))
        })
        .unwrap_or((from, bytes, 0));
    let quarters = (turned + quarters) % 4;
    let share = |now: f64| wide.map_or(1.0, |was| now / was);
    let across = f64::from(width(&whole).unwrap_or(1));
    let Some(ending) = quarters.checked_sub(1).map(|n| TURNED[n]) else {
        return Ok(Turned {
            path: first,
            wider: share(across),
        });
    };
    let (made, kind, wider) = crop::turn(&whole, quarters as u8)?;
    let path = bring(open, |root| {
        let (_, stem, _) = parts(&first);
        let name = format!("{stem}{ending}.{kind}");
        keep_in(root, folder_for(root, &first), Path::new(&name), &made)
    })?;
    Ok(Turned {
        path,
        wider: share(across * wider),
    })
}

/// Turns the picture that `file` places from `path` to the right by
/// `quarters` of a full turn, and answers where the turned one is.
#[tauri::command]
pub async fn turn_picture<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
    quarters: usize,
) -> Result<Turned, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        turn_in(&mut open, &file, &path, quarters % 4)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_quarters_lead_back_to_the_first_file() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::write(root.join("main.typ"), "Words.\n").unwrap();
        std::fs::create_dir(root.join("assets")).unwrap();
        let bytes = include_bytes!("../../crates/quoin-import/tests/latex/figures/quay.png");
        std::fs::write(root.join("assets/quay.png"), bytes).unwrap();
        let mut open = Open::for_test(root);
        let mut to = |path: &str, quarters| turn_in(&mut open, "main.typ", path, quarters);
        let mut at = "assets/quay.png".to_string();
        let mut wide = 1.0;
        for ending in ["-turned-right", "-upside-down", "-turned-left", ""] {
            let turned = to(&format!("/{at}"), 1).unwrap();
            wide *= turned.wider;
            at = turned.path;
            assert_eq!(at, format!("assets/quay{ending}.png"));
        }
        assert!((wide - 1.0).abs() < 1e-9, "{wide}");
        // The other way, which is the third of those again.
        assert_eq!(to(&at, 3).unwrap().path, "assets/quay-turned-left.png");
        // Without the first one, it is the picture there is that turns.
        std::fs::remove_file(root.join("assets/quay.png")).unwrap();
        let on = to("assets/quay-turned-left.png", 1).unwrap().path;
        assert_eq!(on, "assets/quay-turned-left-turned-right.png");
        assert!(to("gone.png", 1).is_err());
    }
}
