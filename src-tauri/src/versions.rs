// SPDX-License-Identifier: AGPL-3.0-or-later
//! Versions of the open document (issue #29): the commands behind the
//! Versions panel. The work is done by `quoin-versions`; this module finds
//! the open folder, keeps two windows from saving versions at once, and
//! refuses to keep versions of a folder that is plainly not a document.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use quoin_versions::{
    Change, FolderSize, PAGE, Restored, Version, VersionList, Versions, folder_size,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::document::{Documents, list_files};

/// One version command at a time, whichever window asks.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(crate) fn one_at_a_time() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner())
}

/// What the Versions panel shows above the list.
#[derive(Debug, Serialize)]
#[serde(
    tag = "kept",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    /// No versions yet.
    No {
        /// What keeping them would take in.
        folder: FolderSize,
        /// Why this folder cannot have versions, if it cannot.
        refusal: Option<String>,
        /// The name git is set up to use, if it is.
        git_author: Option<String>,
    },
    Yes {
        /// Changed since the last version, as saved on disk.
        changes: Vec<Change>,
        on_save: bool,
        git_author: Option<String>,
        /// The larger git repository's folder, when the document is part of one.
        larger_folder: Option<PathBuf>,
    },
}

/// Folders that hold everything rather than one document. Opening a loose
/// `.typ` file opens the folder it is in, so versions could otherwise take
/// in the whole of Downloads.
pub(crate) fn holds_everything(root: &Path, shared: &[PathBuf]) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let root = full(root);
    root.parent().is_none() || shared.iter().any(|s| full(s) == root)
}

fn refusal(root: &Path, shared: &[PathBuf]) -> Option<String> {
    holds_everything(root, shared).then(|| {
        "This document sits loose among your other files, and versions cover a whole folder. Choose Save As to give it a folder of its own first.".into()
    })
}

pub(crate) fn shared_folders<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    let path = app.path();
    [
        path.home_dir(),
        path.desktop_dir(),
        path.document_dir(),
        path.download_dir(),
        path.picture_dir(),
        path.public_dir(),
    ]
    .into_iter()
    .flatten()
    .chain([std::env::temp_dir()]) // nosemgrep: rust.lang.security.temp-dir.temp-dir (compared with, never written to)
    .collect()
}

pub fn status(root: &Path, shared: &[PathBuf]) -> Result<Status, String> {
    // Asked first: a folder of everything may already be a repository, as
    // when someone keeps their settings in git.
    if let Some(why) = refusal(root, shared) {
        return Ok(Status::No {
            folder: FolderSize::default(),
            refusal: Some(why),
            git_author: quoin_versions::default_author(),
        });
    }
    match Versions::open(root).map_err(|e| e.to_string())? {
        None => Ok(Status::No {
            folder: folder_size(root),
            refusal: None,
            git_author: quoin_versions::default_author(),
        }),
        Some(v) => Ok(Status::Yes {
            changes: v.changes().map_err(|e| e.to_string())?,
            on_save: v.on_save(),
            git_author: v.git_author(),
            larger_folder: v.larger_folder(),
        }),
    }
}

pub(crate) fn kept(root: &Path) -> Result<Versions, String> {
    Versions::open(root)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No versions of this document are kept yet.".into())
}

/// The same, to change them, which a folder of everything never allows.
pub(crate) fn kept_to_change(root: &Path, shared: &[PathBuf]) -> Result<Versions, String> {
    match refusal(root, shared) {
        Some(why) => Err(why),
        None => kept(root),
    }
}

/// Has the window read files again after `work` changed them on disk. When
/// it failed, which files it had reached is not known, so that is all of them.
pub(crate) fn read_changed<R: Runtime, T, E: From<String>>(
    window: &WebviewWindow<R>,
    work: Result<T, E>,
    files: impl FnOnce(&T) -> &[String],
) -> Result<T, E> {
    let documents = window.state::<Documents>();
    match &work {
        Ok(done) => documents.read_again(window.label(), files(done))?,
        Err(_) => {
            let root = documents.root(window.label())?;
            documents.read_again(window.label(), &list_files(&root))?;
        }
    }
    work
}

/// Runs `work` on the open document's folder, away from the window's thread.
pub(crate) async fn on_folder<R: Runtime, T: Send + 'static, E: From<String> + Send + 'static>(
    window: &WebviewWindow<R>,
    work: impl FnOnce(&Path) -> Result<T, E> + Send + 'static,
) -> Result<T, E> {
    let root = window.state::<Documents>().root(window.label())?;
    tauri::async_runtime::spawn_blocking(move || work(&root))
        .await
        .map_err(|e| E::from(e.to_string()))?
}

/// The same, one at a time.
async fn on_document<R: Runtime, T: Send + 'static>(
    window: &WebviewWindow<R>,
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    on_folder(window, move |root| {
        let _turn = one_at_a_time();
        work(root)
    })
    .await
}

/// Whether versions are kept, and what has changed since the last one.
#[tauri::command]
pub async fn versions_status<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
) -> Result<Status, String> {
    let shared = shared_folders(&app);
    on_document(&window, move |root| status(root, &shared)).await
}

/// Starts keeping versions and saves the first one.
#[tauri::command]
pub async fn versions_start<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    note: String,
    author: String,
) -> Result<Option<Version>, String> {
    let shared = shared_folders(&app);
    on_document(&window, move |root| {
        if let Some(why) = refusal(root, &shared) {
            return Err(why);
        }
        Versions::start(root)
            .and_then(|v| v.save(&note, &author))
            .map_err(|e| e.to_string())
    })
    .await
}

/// Saves a version, or answers nothing when nothing has changed.
#[tauri::command]
pub async fn versions_save<R: Runtime>(
    window: WebviewWindow<R>,
    note: String,
    author: String,
) -> Result<Option<Version>, String> {
    let shared = shared_folders(window.app_handle());
    on_document(&window, move |root| {
        kept_to_change(root, &shared)?
            .save(&note, &author)
            .map_err(|e| e.to_string())
    })
    .await
}

/// Versions, newest first, after the one with id `after` if given.
#[tauri::command]
pub async fn versions_list<R: Runtime>(
    window: WebviewWindow<R>,
    after: Option<String>,
) -> Result<VersionList, String> {
    on_document(&window, move |root| {
        kept(root)?
            .list(after.as_deref(), PAGE)
            .map_err(|e| e.to_string())
    })
    .await
}

/// Puts the document back to version `id`, saving a version of how things
/// are first. The interface has saved its text before it asks.
#[tauri::command]
pub async fn versions_restore<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    author: String,
) -> Result<Restored, String> {
    let shared = shared_folders(window.app_handle());
    let done = on_document(&window, move |root| {
        kept_to_change(root, &shared)?
            .restore(&id, &author)
            .map_err(|e| e.to_string())
    })
    .await;
    read_changed(&window, done, |d| &d.files)
}

/// Turns saving a version with every save on or off, for this document.
#[tauri::command]
pub async fn versions_on_save<R: Runtime>(
    window: WebviewWindow<R>,
    on: bool,
) -> Result<(), String> {
    on_document(&window, move |root| {
        kept(root)?.set_on_save(on).map_err(|e| e.to_string())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quoin-ver-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_folder_of_everything_is_refused() {
        let downloads = temp("downloads");
        let document = downloads.join("Report");
        fs::create_dir_all(&document).unwrap();
        let shared = [downloads.clone()];
        assert!(refusal(&downloads, &shared).is_some());
        assert!(refusal(&document, &shared).is_none());
        assert!(refusal(Path::new("/"), &[]).is_some());
        let _ = fs::remove_dir_all(downloads);
    }

    #[test]
    fn a_folder_of_everything_is_refused_even_when_git_has_it() {
        let home = temp("dotfiles");
        fs::write(home.join("letter.typ"), "Dear all").unwrap();
        fs::write(home.join("passwords.txt"), "secret").unwrap();
        Versions::start(&home).unwrap();
        let shared = [home.clone()];
        let json = serde_json::to_value(status(&home, &shared).unwrap()).unwrap();
        assert_eq!(json["kept"], "no");
        assert!(json["refusal"].as_str().unwrap().contains("Save As"));
        assert!(kept_to_change(&home, &shared).is_err());
        assert!(kept_to_change(&home, &[]).is_ok());
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn the_status_says_what_the_panel_needs() {
        let dir = temp("status");
        fs::write(dir.join("main.typ"), "Hello").unwrap();
        let json = serde_json::to_value(status(&dir, &[]).unwrap()).unwrap();
        assert_eq!(json["kept"], "no");
        assert_eq!(json["folder"]["files"], 1);
        assert_eq!(json["refusal"], serde_json::Value::Null);
        assert!(kept(&dir).is_err());

        Versions::start(&dir).unwrap();
        let json = serde_json::to_value(status(&dir, &[]).unwrap()).unwrap();
        assert_eq!(json["kept"], "yes");
        assert_eq!(json["changes"][0]["path"], "main.typ");
        assert_eq!(json["changes"][0]["kind"], "added");
        assert_eq!(json["onSave"], false);
        assert_eq!(json["largerFolder"], serde_json::Value::Null);
        let _ = fs::remove_dir_all(dir);
    }
}
