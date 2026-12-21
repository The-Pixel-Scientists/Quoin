// SPDX-License-Identifier: AGPL-3.0-or-later
//! The person's workspace presets as TOML files in the app's config folder
//! (issue #42), and importing or exporting one through the system's file
//! dialogs. The page reads and writes the TOML; the shell only keeps the
//! files. File names are the presets' ids, so a rename keeps its file.
//!
//! The page never names a path here: presets live in one folder the shell
//! picks, and import and export go through a dialog the person answers.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;

use crate::document::write_atomic;

/// The largest preset file Quoin reads. Real ones are a few hundred bytes.
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;

/// One preset file: its id (the file name without `.toml`) and its text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresetFile {
    pub id: String,
    pub text: String,
}

/// An id is safe as a file name: ASCII letters, digits and dashes, 1 to 64.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn folder<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|d| d.join("presets"))
        .map_err(|e| e.to_string())
}

/// Reads every `<id>.toml` in `dir`, sorted by id. `None` when the folder
/// does not exist yet, so the page knows nothing has been kept there.
pub fn read_folder(dir: &Path) -> Option<Vec<PresetFile>> {
    let entries = fs::read_dir(dir).ok()?;
    let mut files: Vec<PresetFile> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "toml" {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_owned();
            if !valid_id(&id) || e.metadata().ok()?.len() > MAX_PRESET_BYTES {
                return None;
            }
            Some(PresetFile {
                id,
                text: fs::read_to_string(&path).ok()?,
            })
        })
        .collect();
    files.sort_by(|a, b| a.id.cmp(&b.id));
    Some(files)
}

/// Makes `dir` hold exactly `files`: writes each, and removes any other
/// preset file. Other files in the folder are left alone.
pub fn write_folder(dir: &Path, files: &[PresetFile]) -> Result<(), String> {
    if let Some(bad) = files.iter().find(|f| !valid_id(&f.id)) {
        return Err(format!("“{}” cannot name a preset file", bad.id));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for f in files {
        let path = dir.join(format!("{}.toml", f.id));
        if fs::read_to_string(&path).ok().as_deref() != Some(f.text.as_str()) {
            write_atomic(&path, f.text.as_bytes()).map_err(|e| e.to_string())?;
        }
    }
    for old in read_folder(dir).unwrap_or_default() {
        if !files.iter().any(|f| f.id == old.id) {
            fs::remove_file(dir.join(format!("{}.toml", old.id))).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The person's own presets, or `None` before any have been kept.
#[tauri::command]
pub fn load_presets<R: Runtime>(app: AppHandle<R>) -> Result<Option<Vec<PresetFile>>, String> {
    Ok(read_folder(&folder(&app)?))
}

/// Keeps exactly these presets.
#[tauri::command]
pub fn save_presets<R: Runtime>(app: AppHandle<R>, files: Vec<PresetFile>) -> Result<(), String> {
    write_folder(&folder(&app)?, &files)
}

async fn wait<T: Send + 'static>(
    start: impl FnOnce(std::sync::mpsc::Sender<Option<T>>),
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    start(tx);
    tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .ok()
        .flatten()
}

/// Asks where to save a preset, and saves it there. Returns the path, or
/// nothing if the person cancelled.
#[tauri::command]
pub async fn export_preset<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    text: String,
) -> Result<Option<PathBuf>, String> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Export workspace preset")
        .set_file_name(&name)
        .add_filter("Workspace preset", &["toml"]);
    let Some(path) = wait(|tx| {
        dialog.save_file(move |file| {
            let _ = tx.send(file.and_then(|f| f.into_path().ok()));
        })
    })
    .await
    else {
        return Ok(None);
    };
    let path = crate::files::with_extension(path, Some("toml"));
    write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(path))
}

/// Asks for a preset file and returns its text, or nothing if cancelled.
#[tauri::command]
pub async fn import_preset<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Import workspace preset")
        .add_filter("Workspace preset", &["toml"]);
    let Some(path) = wait(|tx| {
        dialog.pick_file(move |file| {
            let _ = tx.send(file.and_then(|f| f.into_path().ok()));
        })
    })
    .await
    else {
        return Ok(None);
    };
    read_limited(&path).map(Some)
}

/// Reads a picked file, refusing one too big to be a preset.
pub fn read_limited(path: &Path) -> Result<String, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_PRESET_BYTES {
        return Err("That file is too big to be a workspace preset.".into());
    }
    fs::read_to_string(path).map_err(|_| "That file is not text Quoin can read.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let name = format!("quoin-presets-{}-{}", std::process::id(), rand_suffix());
        let dir = std::env::temp_dir().join(name); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    }

    fn file(id: &str, text: &str) -> PresetFile {
        PresetFile {
            id: id.into(),
            text: text.into(),
        }
    }

    #[test]
    fn ids_are_safe_file_names() {
        assert!(valid_id("own-m4k2"));
        assert!(!valid_id(""));
        assert!(!valid_id("../evil"));
        assert!(!valid_id("a/b"));
        assert!(!valid_id("a.b"));
        assert!(!valid_id(&"a".repeat(65)));
    }

    #[test]
    fn a_missing_folder_reads_as_nothing_kept() {
        assert_eq!(read_folder(&temp()), None);
    }

    #[test]
    fn the_folder_holds_exactly_what_was_saved() {
        let dir = temp();
        write_folder(
            &dir,
            &[file("own-a", "name = \"A\""), file("own-b", "name = \"B\"")],
        )
        .unwrap();
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        write_folder(&dir, &[file("own-b", "name = \"Bee\"")]).unwrap();
        assert_eq!(
            read_folder(&dir),
            Some(vec![file("own-b", "name = \"Bee\"")])
        );
        assert!(dir.join("notes.txt").exists(), "other files are left alone");
        write_folder(&dir, &[]).unwrap();
        assert_eq!(read_folder(&dir), Some(vec![]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bad_id_writes_nothing() {
        let dir = temp();
        assert!(write_folder(&dir, &[file("own-a", "x"), file("../x", "y")]).is_err());
        assert_eq!(read_folder(&dir), None);
    }

    #[test]
    fn big_files_are_refused() {
        let dir = temp();
        fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.toml");
        fs::write(&big, vec![b'#'; MAX_PRESET_BYTES as usize + 1]).unwrap();
        assert!(read_limited(&big).is_err());
        assert_eq!(read_folder(&dir), Some(vec![]));
        fs::remove_dir_all(&dir).unwrap();
    }
}
