// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recent documents, documents the system asks Quoin to open (a
//! double-clicked `.typ` file, or a second launch), and the save dialog
//! (issue #14).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;

/// How many recent documents the File menu lists.
pub const RECENT_LIMIT: usize = 10;

/// Emitted to the front window when documents wait in `take_pending_opens`.
pub const PENDING_EVENT: &str = "file://pending";

/// Recent documents, newest first, kept in `recent.json` in the app's
/// config folder. Each is a document folder, or a `.typ` file when the
/// document starts from a file other than `main.typ`.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Recent {
    pub paths: Vec<PathBuf>,
}

impl Recent {
    /// Puts `path` first, without repeats, and keeps the newest
    /// [`RECENT_LIMIT`].
    pub fn add(&mut self, path: PathBuf) {
        self.paths.retain(|p| p != &path);
        self.paths.insert(0, path);
        self.paths.truncate(RECENT_LIMIT);
    }

    pub fn load(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)
    }
}

/// The shell's file state, managed by Tauri.
#[derive(Default)]
pub struct Files {
    recent: Mutex<Recent>,
    /// Paths the system asked us to open before a window could take them.
    pending: Mutex<Vec<PathBuf>>,
}

fn recent_file<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("recent.json"))
}

impl Files {
    pub fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        let recent = recent_file(app)
            .map(|f| Recent::load(&f))
            .unwrap_or_default();
        Self {
            recent: Mutex::new(recent),
            pending: Mutex::default(),
        }
    }

    pub fn recent(&self) -> Vec<PathBuf> {
        self.recent
            .lock()
            .map(|r| r.paths.clone())
            .unwrap_or_default()
    }
}

/// Adds a document to the recent list, saves it and rebuilds the menu.
pub fn add_recent<R: Runtime>(app: &AppHandle<R>, path: PathBuf) {
    let files = app.state::<Files>();
    let mut recent = files.recent.lock().unwrap_or_else(|p| p.into_inner());
    recent.add(path);
    if let Some(file) = recent_file(app)
        && let Err(e) = recent.save(&file)
    {
        eprintln!("quoin: could not save the recent documents list: {e}");
    }
    drop(recent);
    crate::menu::refresh(app);
}

pub fn clear_recent<R: Runtime>(app: &AppHandle<R>) {
    let files = app.state::<Files>();
    let mut recent = files.recent.lock().unwrap_or_else(|p| p.into_inner());
    *recent = Recent::default();
    if let Some(file) = recent_file(app) {
        let _ = recent.save(&file);
    }
    drop(recent);
    crate::menu::refresh(app);
}

/// The documents named on a command line, as the system passes a
/// double-clicked file on Windows and Linux: `.typ` files and folders.
/// Flags and anything else are skipped. Relative paths are taken from
/// `cwd`.
pub fn paths_from_args<I, S>(args: I, cwd: &Path) -> Vec<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    args.into_iter()
        .skip(1)
        .map(|a| PathBuf::from(a.into()))
        .filter(|p| !p.as_os_str().to_string_lossy().starts_with('-'))
        .map(|p| if p.is_absolute() { p } else { cwd.join(p) })
        .filter(|p| p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| e == "typ")))
        .collect()
}

/// Documents the system asked Quoin to open, from the command line at
/// launch, a second launch, or a double-click on macOS. They wait in a
/// queue, and the front window gets a `file://pending` event; the
/// interface collects them with `take_pending_opens` on that event and once
/// when its page starts, so none is lost while the page is still loading.
pub fn open_from_system<R: Runtime>(app: &AppHandle<R>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    app.state::<Files>()
        .pending
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .extend(paths);
    if let Some(window) = crate::menu::front_window(app) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.emit_to(window.label(), PENDING_EVENT, ());
    }
}

/// A file type offered in a save dialog.
#[derive(Clone, Debug, Deserialize)]
pub struct Filter {
    pub name: String,
    pub extensions: Vec<String>,
}

/// Shows the system's save dialog. Returns the path chosen, with the first
/// filter's extension added if the user typed none, or nothing if they
/// cancelled.
#[tauri::command]
pub async fn pick_save_path<R: Runtime>(
    app: AppHandle<R>,
    title: Option<String>,
    name: Option<String>,
    filters: Option<Vec<Filter>>,
) -> Option<PathBuf> {
    let filters = filters.unwrap_or_default();
    let mut dialog = app
        .dialog()
        .file()
        .set_title(title.unwrap_or_else(|| "Save".into()));
    if let Some(name) = &name {
        dialog = dialog.set_file_name(name);
    }
    for f in &filters {
        let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(&f.name, &exts);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.save_file(move |file| {
        let _ = tx.send(file.and_then(|f| f.into_path().ok()));
    });
    let path = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .ok()
        .flatten()?;
    let default_ext = filters.first().and_then(|f| f.extensions.first()).cloned();
    Some(with_extension(path, default_ext.as_deref()))
}

/// Adds `ext` when the path has no extension.
pub fn with_extension(mut path: PathBuf, ext: Option<&str>) -> PathBuf {
    if path.extension().is_none()
        && let Some(ext) = ext
    {
        path.set_extension(ext);
    }
    path
}

/// The recent documents list, newest first.
#[tauri::command]
pub fn recent_files(files: tauri::State<'_, Files>) -> Vec<PathBuf> {
    files.recent()
}

/// Documents the system asked Quoin to open before the interface was
/// listening. Each is returned once.
#[tauri::command]
pub fn take_pending_opens(files: tauri::State<'_, Files>) -> Vec<PathBuf> {
    std::mem::take(&mut *files.pending.lock().unwrap_or_else(|p| p.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_list_moves_repeats_to_the_front_and_stays_short() {
        let mut recent = Recent::default();
        for i in 0..15 {
            recent.add(PathBuf::from(format!("/docs/{i}")));
        }
        assert_eq!(recent.paths.len(), RECENT_LIMIT);
        assert_eq!(recent.paths[0], PathBuf::from("/docs/14"));
        recent.add(PathBuf::from("/docs/10"));
        assert_eq!(recent.paths[0], PathBuf::from("/docs/10"));
        assert_eq!(recent.paths.len(), RECENT_LIMIT);
        assert_eq!(recent.paths.iter().filter(|p| p.ends_with("10")).count(), 1);
    }

    #[test]
    fn recent_list_survives_a_round_trip_and_a_bad_file() {
        let dir = std::env::temp_dir().join(format!("quoin-recent-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let file = dir.join("recent.json");
        let mut recent = Recent::default();
        recent.add(PathBuf::from("/docs/thesis"));
        recent.save(&file).unwrap();
        assert_eq!(Recent::load(&file), recent);

        fs::write(&file, b"not json").unwrap();
        assert_eq!(Recent::load(&file), Recent::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_paths_get_the_filter_extension_only_when_missing() {
        assert_eq!(
            with_extension(PathBuf::from("/out/report"), Some("pdf")),
            PathBuf::from("/out/report.pdf")
        );
        assert_eq!(
            with_extension(PathBuf::from("/out/report.svg"), Some("pdf")),
            PathBuf::from("/out/report.svg")
        );
        assert_eq!(
            with_extension(PathBuf::from("/out/report"), None),
            PathBuf::from("/out/report")
        );
    }

    #[test]
    fn command_line_yields_typst_files_and_folders() {
        let dir = std::env::temp_dir().join(format!("quoin-args-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        fs::create_dir_all(dir.join("thesis")).unwrap();
        fs::write(dir.join("notes.typ"), b"").unwrap();
        fs::write(dir.join("data.csv"), b"").unwrap();
        let found = paths_from_args(
            [
                "quoin",
                "--flag",
                "notes.typ",
                "missing.typ",
                "data.csv",
                "thesis",
            ],
            &dir,
        );
        assert_eq!(found, vec![dir.join("notes.typ"), dir.join("thesis")]);
        let _ = fs::remove_dir_all(dir);
    }
}
