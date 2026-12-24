// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files dropped on a window, where the page cannot read them itself
//! (issue #187). WebKitGTK since 2.50.3 keeps what is in a dropped file from
//! the page (CVE-2025-13947, WebKit bug 323277), so on Linux the shell takes
//! the drop, tells the page the names, and hands over a file when asked. It
//! gives out only what a person has just dropped on that window. Windows and
//! macOS never send this event here: there the page has the drop.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{DragDropEvent, Emitter, Runtime, WebviewWindow, Window};

/// Tells a window that files fell on it.
pub const DROPPED_EVENT: &str = "window://dropped";

/// As much as Quoin imports. Nothing dropped is larger.
const MOST_BYTES: u64 = 200 * 1024 * 1024;

/// What was last dropped on each window.
#[derive(Debug, Default)]
pub struct Drops(Mutex<HashMap<String, Vec<PathBuf>>>);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct DroppedItem {
    name: String,
    folder: bool,
}

#[derive(Debug, Clone, Serialize)]
struct DroppedFiles {
    files: Vec<DroppedItem>,
    /// It was a link from a web page. Its address has lost its escapes on
    /// the way here and may lead somewhere else, so it is not passed on.
    link: bool,
    /// Where they fell, in the page's own units.
    x: f64,
    y: f64,
}

impl Drops {
    /// Keeps the files among `paths` for the window, and answers their
    /// names. A link dragged from a browser comes as a path too, but is not
    /// one.
    fn keep(&self, label: &str, paths: &[PathBuf]) -> Vec<DroppedItem> {
        let there: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_absolute() && p.exists())
            .cloned()
            .collect();
        let items = there
            .iter()
            .map(|p| DroppedItem {
                name: p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                folder: p.is_dir(),
            })
            .collect();
        if let Ok(mut all) = self.0.lock() {
            all.insert(label.to_string(), there);
        }
        items
    }

    fn read(&self, label: &str, index: usize) -> Result<Vec<u8>, String> {
        let path = self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .get(label)
            .and_then(|files| files.get(index))
            .cloned()
            .ok_or("That file is not there any more.")?;
        let about = std::fs::metadata(&path).map_err(crate::words::words)?;
        if !about.is_file() {
            return Err("That is not a file.".into());
        }
        if about.len() > MOST_BYTES {
            return Err("That file is over 200 MB, which is more than Quoin can take in.".into());
        }
        std::fs::read(&path).map_err(crate::words::words)
    }

    pub fn forget(&self, label: &str) {
        if let Ok(mut all) = self.0.lock() {
            all.remove(label);
        }
    }
}

/// Whether a dropped "path" is really the address of a web page.
fn is_link(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|p| p.starts_with("https://") || p.starts_with("http://"))
}

/// Passes a drop on to the page.
pub fn on_drag_drop<R: Runtime>(window: &Window<R>, drops: &Drops, event: &DragDropEvent) {
    let DragDropEvent::Drop { paths, position } = event else {
        return;
    };
    let files = drops.keep(window.label(), paths);
    let link = files.is_empty() && paths.iter().any(|p| is_link(p));
    if files.is_empty() && !link {
        return;
    }
    // The program the files came from still has the keyboard, and a drop
    // often asks for some words.
    let _ = window.set_focus();
    // GTK gives the place in the page's units, whatever the type says.
    let _ = window.emit_to(
        window.label(),
        DROPPED_EVENT,
        DroppedFiles {
            files,
            link,
            x: position.x,
            y: position.y,
        },
    );
}

/// What is in one of the files just dropped on this window.
#[tauri::command]
pub async fn dropped_file<R: Runtime>(
    window: WebviewWindow<R>,
    drops: tauri::State<'_, Drops>,
    index: usize,
) -> Result<tauri::ipc::Response, String> {
    drops
        .read(window.label(), index)
        .map(tauri::ipc::Response::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_dropped_on_a_window_can_be_read_there() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.csv");
        std::fs::write(&file, "x").unwrap();
        let drops = Drops::default();
        let items = drops.keep(
            "main",
            &[
                PathBuf::from("https://example.org/a.png"),
                file.clone(),
                dir.path().to_path_buf(),
                dir.path().join("gone.csv"),
            ],
        );
        let names: Vec<_> = items.iter().map(|i| (i.name.as_str(), i.folder)).collect();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0], ("a.csv", false));
        assert!(names[1].1);
        assert_eq!(drops.read("main", 0).unwrap(), b"x");
        assert!(drops.read("main", 1).is_err(), "a folder");
        assert!(drops.read("main", 2).is_err());
        assert!(drops.read("main-2", 0).is_err(), "another window");
        drops.forget("main");
        assert!(drops.read("main", 0).is_err());
    }
}
