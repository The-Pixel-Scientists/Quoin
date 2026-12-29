// SPDX-License-Identifier: AGPL-3.0-or-later
//! The system's file dialogs. Each belongs to the window that asked for it,
//! so it opens over that window and can't be lost behind it (issue #180),
//! and each starts in a folder the person knows (issue #181): left to
//! itself, Windows starts the first one in Quoin's program folder.

use std::path::{Path, PathBuf};

use tauri::{Manager, Runtime, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::document::Documents;
use crate::files::Files;

/// Where a dialog starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// Beside the last document, for making or opening one.
    BesideLast,
    /// Where the last dialog ended up, for everything else.
    LastUsed,
    /// Where the last file made from this document went, or beside it. A
    /// picture may have been fetched from anywhere since.
    Made,
}

/// What a dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    File,
    /// One or more.
    Files,
    Folder,
    /// A name and a place for something new.
    Save,
}

/// Shows a dialog over `window` and answers the path chosen, or nothing if
/// the person cancelled. `more` adds what only this dialog has, such as
/// its file types.
pub async fn ask<R: Runtime>(
    window: &WebviewWindow<R>,
    pick: Pick,
    start: Start,
    title: &str,
    more: impl FnOnce(FileDialogBuilder<R>) -> FileDialogBuilder<R>,
) -> Option<PathBuf> {
    let all = ask_all(window, pick, start, title, more).await;
    all.into_iter().next()
}

/// The same for every path chosen, which are none if the person cancelled.
pub async fn ask_all<R: Runtime>(
    window: &WebviewWindow<R>,
    pick: Pick,
    start: Start,
    title: &str,
    more: impl FnOnce(FileDialogBuilder<R>) -> FileDialogBuilder<R>,
) -> Vec<PathBuf> {
    // Looking for a folder on a network drive that has gone can take a while.
    let handle = window.clone();
    let (root, folder) = tauri::async_runtime::spawn_blocking(move || {
        let root = (start == Start::Made).then(|| root(&handle)).flatten();
        let folder = folder(&handle, start, root.as_deref());
        (root, folder)
    })
    .await
    .unwrap_or_default();
    let mut dialog = more(window.dialog().file().set_title(title));
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    // The same systems the dialog plugin does this on for its own dialogs.
    #[cfg(any(windows, target_os = "macos"))]
    {
        dialog = dialog.set_parent(window);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let send = move |paths: Vec<FilePath>| {
        let paths = paths.into_iter().filter_map(|p| p.into_path().ok());
        let _ = tx.send(paths.collect());
    };
    match pick {
        Pick::File => dialog.pick_file(move |path| send(path.into_iter().collect())),
        Pick::Files => dialog.pick_files(move |paths| send(paths.unwrap_or_default())),
        Pick::Folder => dialog.pick_folder(move |path| send(path.into_iter().collect())),
        Pick::Save => dialog.save_file(move |path| send(path.into_iter().collect())),
    }
    let paths: Vec<PathBuf> =
        tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or_default())
            .await
            .unwrap_or_default();
    let Some(first) = paths.first() else {
        return paths;
    };
    let used = first.parent().map(Path::to_path_buf);
    let files = window.state::<Files>();
    match (start, root, used) {
        (Start::Made, Some(root), Some(used)) => files.set_made_in(root, used),
        (_, _, used) => files.set_last_used(used),
    }
    paths
}

/// The folder of the document in `window`.
fn root<R: Runtime>(window: &WebviewWindow<R>) -> Option<PathBuf> {
    let open = window.state::<Documents>().get(window.label()).ok()?;
    let open = open.lock().ok()?;
    Some(open.location.root.clone())
}

fn folder<R: Runtime>(
    window: &WebviewWindow<R>,
    start: Start,
    root: Option<&Path>,
) -> Option<PathBuf> {
    let files = window.state::<Files>();
    let paths = window.path();
    // Some Linux desktops name no Documents folder.
    let documents = paths.document_dir().or_else(|_| paths.home_dir()).ok();
    let used = match start {
        Start::BesideLast => None,
        Start::LastUsed => files.last_used(),
        Start::Made => root.and_then(|root| {
            let beside = || beside(&files.recent(), root, documents.as_deref());
            files.made_in(root).filter(|p| p.is_dir()).or_else(beside)
        }),
    };
    used.filter(|p| p.is_dir())
        .or_else(|| beside_last(&files.recent(), documents.as_deref()))
        .or(documents)
        .filter(|p| p.is_dir())
}

/// The folder that holds the document at `root`, which is a folder or one
/// of the `recent` files in it.
fn beside(recent: &[PathBuf], root: &Path, documents: Option<&Path>) -> Option<PathBuf> {
    let this = |p: &&PathBuf| *p == root || p.parent() == Some(root);
    let this = recent.iter().find(this).cloned();
    beside_last(&[this.unwrap_or_else(|| root.to_path_buf())], documents)
}

/// The folder the newest of the `recent` documents that is still there was
/// kept in. The samples are passed over: their folder is Quoin's, not one
/// the person keeps things in.
fn beside_last(recent: &[PathBuf], documents: Option<&Path>) -> Option<PathBuf> {
    let samples = documents.map(|d| d.join(crate::samples::FOLDER));
    recent
        .iter()
        // A document folder, or a .typ file (see `Recent`): both sit in
        // the folder wanted.
        .filter(|p| p.exists())
        .filter_map(|p| p.parent())
        .find(|p| !p.as_os_str().is_empty() && samples.as_deref() != Some(*p))
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_new_document_goes_beside_the_last_one_that_is_still_there() {
        let dir = std::env::temp_dir().join(format!("quoin-beside-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        let sample = dir.join(crate::samples::FOLDER).join("Walking to school");
        let report = dir.join("Work").join("Report");
        for folder in [&sample, &report] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(report.join("notes.typ"), "Notes").unwrap();
        let gone = dir.join("Old").join("Gone");

        // A folder that has gone and a sample are passed over.
        let recent = [gone.clone(), sample.clone(), report.clone()];
        assert_eq!(beside_last(&recent, Some(&dir)), Some(dir.join("Work")));
        assert_eq!(
            beside_last(&[report.join("notes.typ")], Some(&dir)),
            Some(report.clone())
        );
        // What is made from a document goes beside it, whichever is newest.
        let notes = report.join("notes.typ");
        let recent = [sample.clone(), notes.clone()];
        assert_eq!(beside(&recent, &report, Some(&dir)), Some(report.clone()));
        let work = Some(dir.join("Work"));
        assert_eq!(
            beside(std::slice::from_ref(&sample), &report, Some(&dir)),
            work
        );
        assert_eq!(beside(&[], &sample, Some(&dir)), None);
        // With nothing else to go by, the caller falls back to Documents.
        assert_eq!(beside_last(&[gone, sample], Some(&dir)), None);
        assert_eq!(beside_last(&[], Some(&dir)), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
