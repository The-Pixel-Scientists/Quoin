// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copies of writing that is not saved yet, so that a crash or a power cut
//! does not take it (#165).
//!
//! Quoin saves a document only when asked to, so these never go near the
//! document's folder. Each window keeps one file in Quoin's own folder on
//! this computer, and it goes when the writing is saved or the person lets it
//! go. One that is still there when its document is next opened was left by a
//! window that never closed properly, and the page offers it back.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::document::{Documents, inside, write_atomic};

/// One window's unsaved writing, as it is on disk.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    root: PathBuf,
    /// When it was written, in seconds.
    at: u64,
    files: BTreeMap<String, KeptFile>,
}

#[derive(Debug, Serialize, Deserialize)]
struct KeptFile {
    text: String,
    /// What the saved file held then, if there was one.
    saved: Option<String>,
}

/// Writing left by a window that never closed properly.
#[derive(Debug, Serialize, PartialEq)]
pub struct Left {
    /// Names it to [`unsaved_done`].
    id: String,
    at: u64,
    files: Vec<LeftFile>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct LeftFile {
    file: String,
    text: String,
    /// The saved file is not the one that was being written over.
    changed: bool,
}

/// Where the copies are, and which belong to windows that are open now.
pub struct Unsaved {
    folder: Option<PathBuf>,
    windows: Mutex<Windows>,
}

#[derive(Default)]
struct Windows {
    /// Each window's own copy, by label.
    own: HashMap<String, String>,
    /// Windows on their way out, which must not leave a copy behind.
    closing: BTreeSet<String>,
}

impl Unsaved {
    pub fn load<R: Runtime>(app: &AppHandle<R>) -> Self {
        let folder = app.path().app_local_data_dir().ok();
        Self::at(folder.map(|f| f.join("unsaved")))
    }

    fn at(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            windows: Mutex::default(),
        }
    }

    fn windows(&self) -> std::sync::MutexGuard<'_, Windows> {
        self.windows.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn folder(&self) -> Result<&Path, String> {
        self.folder
            .as_deref()
            .ok_or_else(|| "This computer has no folder for Quoin's own files.".into())
    }

    /// Makes `label`'s copy hold `files`, or none when there are none.
    /// `disk` is the text some of them had when they were last read.
    fn keep(
        &self,
        label: &str,
        root: &Path,
        files: BTreeMap<String, String>,
        mut disk: BTreeMap<String, String>,
    ) -> Result<(), String> {
        let mut windows = self.windows();
        if files.is_empty() || windows.closing.contains(label) {
            return self.drop_own(&mut windows, label);
        }
        let folder = self.folder()?;
        make_private(folder).map_err(|e| e.to_string())?;
        let id = match windows.own.get(label) {
            Some(id) => id.clone(),
            None => new_id()?,
        };
        // What was there when the writing began to differ, not what someone
        // else may have put there since.
        let last = fs::read(path_of(folder, &id))
            .ok()
            .and_then(|b| serde_json::from_slice::<Kept>(&b).ok());
        // A folder that has been moved away can no longer be looked up, so
        // it goes by the name it had.
        let folder_itself = match &last {
            Some(k) if !root.exists() && k.root.file_name() == root.file_name() => k.root.clone(),
            _ => resolved(root),
        };
        let mut before = last
            .filter(|k| k.root == folder_itself)
            .map(|k| k.files)
            .unwrap_or_default();
        let mut kept = BTreeMap::new();
        for (file, text) in files {
            let saved = match before.remove(&file) {
                Some(was) => was.saved,
                None => match disk.remove(&file) {
                    Some(read) => Some(read),
                    None => fs::read_to_string(inside(root, &file)?).ok(),
                },
            };
            kept.insert(file, KeptFile { text, saved });
        }
        let kept = Kept {
            root: folder_itself,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            files: kept,
        };
        let json = serde_json::to_vec(&kept).map_err(|e| e.to_string())?;
        write_atomic(&path_of(folder, &id), &json).map_err(crate::words::words)?;
        windows.own.insert(label.to_owned(), id);
        Ok(())
    }

    fn drop_own(&self, windows: &mut Windows, label: &str) -> Result<(), String> {
        if let Some(id) = windows.own.get(label) {
            remove(self.folder()?, id)?;
            windows.own.remove(label);
        }
        Ok(())
    }

    /// The newest writing left for the document at `root` that is not in its
    /// files already. A copy with nothing new in it is cleared away.
    fn left(&self, root: &Path) -> Option<Left> {
        let folder = self.folder.as_deref()?;
        let resolved = resolved(root);
        let windows = self.windows();
        let mut newest: Option<Left> = None;
        for entry in fs::read_dir(folder).ok()?.flatten() {
            let path = entry.path();
            let Some(id) = path
                .file_name()
                .and_then(|n| n.to_str()?.strip_suffix(".json"))
                .filter(|id| valid(id) && !windows.own.values().any(|own| own == id))
            else {
                continue;
            };
            // One that cannot be read is left alone, and stands in no one's way.
            let Some(kept) = fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Kept>(&b).ok())
                .filter(|k| k.root == resolved || k.moved_to(root))
            else {
                continue;
            };
            let files: Vec<LeftFile> = kept
                .files
                .into_iter()
                .filter_map(|(file, was)| {
                    let now = fs::read_to_string(inside(root, &file).ok()?).ok();
                    (now.as_ref() != Some(&was.text)).then(|| LeftFile {
                        changed: now != was.saved,
                        text: was.text,
                        file,
                    })
                })
                .collect();
            if files.is_empty() {
                let _ = remove(folder, id);
            } else if newest.as_ref().is_none_or(|n| n.at < kept.at) {
                newest = Some(Left {
                    id: id.to_owned(),
                    at: kept.at,
                    files,
                });
            }
        }
        newest
    }

    /// The person has let `label` close, with its writing saved or not.
    pub fn closing(&self, label: &str) {
        let mut windows = self.windows();
        windows.closing.insert(label.to_owned());
        if let Err(e) = self.drop_own(&mut windows, label) {
            eprintln!("quoin: a copy of unsaved writing could not be removed: {e}");
        }
    }

    /// Forgets a window that has gone, or whose page starts again without the
    /// writing it had. A copy it still has stays on disk: the person never
    /// answered for it.
    pub fn forget(&self, label: &str) {
        let mut windows = self.windows();
        windows.closing.remove(label);
        windows.own.remove(label);
    }
}

impl Kept {
    /// Whether this is of a document that is at `root` now: its folder has
    /// gone from where it was, and a file here is just as it was there.
    fn moved_to(&self, root: &Path) -> bool {
        !self.root.exists()
            && self.files.iter().any(|(file, was)| {
                was.saved.as_ref().is_some_and(|s| !s.trim().is_empty())
                    && inside(root, file).is_ok_and(|p| fs::read_to_string(p).ok() == was.saved)
            })
    }
}

fn path_of(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.json"))
}

/// The folder itself, whichever way the person got to it: by a link, or from
/// where a terminal happened to be.
fn resolved(root: &Path) -> PathBuf {
    fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn remove(folder: &Path, id: &str) -> Result<(), String> {
    match fs::remove_file(path_of(folder, id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(crate::words::words(e)),
        _ => Ok(()),
    }
}

/// Only the person whose writing it is may look in the folder.
fn make_private(folder: &Path) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Keeps a copy of the window's unsaved files, or clears it when there are
/// none. `root` is the document the page has: while another is being opened
/// the two can differ, and then nothing is kept under the wrong name.
#[tauri::command(async)]
pub fn unsaved_keep<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    unsaved: tauri::State<'_, Unsaved>,
    root: PathBuf,
    files: BTreeMap<String, String>,
    disk: BTreeMap<String, String>,
) -> Result<(), String> {
    if files.is_empty() || documents.place(window.label())? == root {
        unsaved.keep(window.label(), &root, files, disk)?;
    }
    Ok(())
}

/// Writing left behind for the open document, if there is any.
#[tauri::command(async)]
pub fn unsaved_left<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    unsaved: tauri::State<'_, Unsaved>,
) -> Result<Option<Left>, String> {
    Ok(unsaved.left(&documents.root(window.label())?))
}

/// Clears writing that was left behind, once the person has answered.
#[tauri::command(async)]
pub fn unsaved_done(unsaved: tauri::State<'_, Unsaved>, id: String) -> Result<(), String> {
    if !valid(&id) {
        return Err("That is not one of Quoin's copies.".into());
    }
    remove(unsaved.folder()?, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(text: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("main.typ".to_owned(), text.to_owned())])
    }

    struct Place {
        _dir: tempfile::TempDir,
        root: PathBuf,
        folder: PathBuf,
    }

    fn place() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("doc");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("main.typ"), "saved").unwrap();
        Place {
            root,
            folder: dir.path().join("unsaved"),
            _dir: dir,
        }
    }

    /// Quoin as it is when it starts, knowing nothing of the last time.
    fn started(p: &Place) -> Unsaved {
        Unsaved::at(Some(p.folder.clone()))
    }

    #[test]
    fn writing_comes_back_after_a_crash_and_only_then() {
        let p = place();
        let first = started(&p);
        assert_eq!(first.left(&p.root), None);
        first
            .keep("main", &p.root, files("one"), BTreeMap::new())
            .unwrap();
        first
            .keep("main", &p.root, files("two"), BTreeMap::new())
            .unwrap();
        assert_eq!(
            first.left(&p.root),
            None,
            "a window that is open is still being written in"
        );
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 1);

        let next = started(&p);
        let left = next.left(&p.root).unwrap();
        assert_eq!(left.files.len(), 1);
        assert_eq!(left.files[0].file, "main.typ");
        assert_eq!(left.files[0].text, "two");
        assert!(!left.files[0].changed);
        assert_eq!(next.left(&p.root.join("other")), None);
        remove(&p.folder, &left.id).unwrap();
        assert_eq!(next.left(&p.root), None);
    }

    #[test]
    fn a_page_that_starts_again_is_offered_what_it_lost() {
        let p = place();
        let now = started(&p);
        now.keep("main", &p.root, files("lost"), BTreeMap::new())
            .unwrap();
        now.forget("main");
        assert_eq!(now.left(&p.root).unwrap().files[0].text, "lost");
        // What is written next goes beside it, not over it.
        now.keep("main", &p.root, files("next"), BTreeMap::new())
            .unwrap();
        assert_eq!(now.left(&p.root).unwrap().files[0].text, "lost");
    }

    #[test]
    fn it_is_found_by_any_path_to_the_same_folder() {
        let p = place();
        let round = p.root.join("..").join("doc");
        started(&p)
            .keep("main", &round, files("mine"), BTreeMap::new())
            .unwrap();
        assert!(started(&p).left(&p.root).is_some());
        assert!(started(&p).left(&round).is_some());
        #[cfg(unix)]
        {
            let link = p.folder.with_file_name("link");
            std::os::unix::fs::symlink(&p.root, &link).unwrap();
            assert!(started(&p).left(&link).is_some());
        }
    }

    #[test]
    fn it_says_when_the_saved_file_has_moved_on() {
        let p = place();
        started(&p)
            .keep("main", &p.root, files("mine"), BTreeMap::new())
            .unwrap();
        fs::write(p.root.join("main.typ"), "someone else's").unwrap();
        assert!(started(&p).left(&p.root).unwrap().files[0].changed);
        // Saved after all, just before the lights went out.
        fs::write(p.root.join("main.typ"), "mine").unwrap();
        assert_eq!(started(&p).left(&p.root), None);
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 0);
    }

    #[test]
    fn it_says_so_when_the_writer_typed_on_after_that() {
        let p = place();
        let now = started(&p);
        // One in a folder, with nobody else's change, is not pointed out.
        fs::create_dir(p.root.join("parts")).unwrap();
        fs::write(p.root.join("parts/one.typ"), "saved").unwrap();
        let part = BTreeMap::from([("parts/one.typ".to_owned(), "mine".to_owned())]);
        now.keep("main", &p.root, part, BTreeMap::new()).unwrap();
        let left = started(&p).left(&p.root).unwrap();
        assert!(!left.files[0].changed);

        now.keep("main", &p.root, files("mine"), BTreeMap::new())
            .unwrap();
        fs::write(p.root.join("main.typ"), "someone else's").unwrap();
        now.keep("main", &p.root, files("mine, longer"), BTreeMap::new())
            .unwrap();
        let left = started(&p).left(&p.root).unwrap();
        assert_eq!(left.files[0].text, "mine, longer");
        assert!(left.files[0].changed);
    }

    #[test]
    fn it_is_kept_and_found_when_the_folder_moves() {
        let p = place();
        let now = started(&p);
        now.keep("main", &p.root, files("one"), BTreeMap::new())
            .unwrap();
        let moved = p.root.with_file_name("moved");
        fs::rename(&p.root, &moved).unwrap();
        now.keep("main", &p.root, files("two"), BTreeMap::new())
            .unwrap();
        // Another document is not taken for it.
        let other = p.root.with_file_name("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("main.typ"), "something else").unwrap();
        assert_eq!(started(&p).left(&other), None);
        let left = started(&p).left(&moved).unwrap();
        assert_eq!(left.files[0].text, "two");
        assert!(!left.files[0].changed);
        // Nor is it lost when the first of it was written after the move.
        let late = started(&p);
        late.keep("main", &p.root, BTreeMap::new(), BTreeMap::new())
            .unwrap();
        fs::remove_dir_all(&p.folder).unwrap();
        late.keep("main", &p.root, files("late"), files("saved"))
            .unwrap();
        assert_eq!(started(&p).left(&moved).unwrap().files[0].text, "late");
        // A copy of a document that is still where it was has nothing to do with it.
        fs::rename(&moved, &p.root).unwrap();
        fs::write(other.join("main.typ"), "saved").unwrap();
        assert_eq!(started(&p).left(&other), None);
    }

    #[test]
    fn saving_or_closing_leaves_nothing_behind() {
        let p = place();
        let now = started(&p);
        now.keep("main", &p.root, files("text"), BTreeMap::new())
            .unwrap();
        now.keep("main", &p.root, BTreeMap::new(), BTreeMap::new())
            .unwrap();
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 0);
        now.keep("main", &p.root, files("text"), BTreeMap::new())
            .unwrap();
        now.closing("main");
        // One last copy that was already on its way.
        now.keep("main", &p.root, files("text"), BTreeMap::new())
            .unwrap();
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 0);
        // A new window of the same name starts afresh.
        now.forget("main");
        now.keep("main", &p.root, files("text"), BTreeMap::new())
            .unwrap();
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 1);
    }

    #[test]
    fn two_windows_each_keep_their_own_and_the_newest_is_offered_first() {
        let p = place();
        let now = started(&p);
        now.keep("main", &p.root, files("older"), BTreeMap::new())
            .unwrap();
        now.keep("main-2", &p.root, files("newer"), BTreeMap::new())
            .unwrap();
        let older = path_of(&p.folder, &now.windows().own["main"].clone());
        let mut kept: Kept = serde_json::from_slice(&fs::read(&older).unwrap()).unwrap();
        kept.at -= 60;
        fs::write(&older, serde_json::to_vec(&kept).unwrap()).unwrap();
        let next = started(&p);
        let left = next.left(&p.root).unwrap();
        assert_eq!(left.files[0].text, "newer");
        remove(&p.folder, &left.id).unwrap();
        assert_eq!(next.left(&p.root).unwrap().files[0].text, "older");
    }

    #[test]
    fn a_copy_never_leads_outside_the_document_or_the_folder() {
        let p = place();
        let now = started(&p);
        let outside = BTreeMap::from([("../x.typ".to_owned(), "text".to_owned())]);
        assert!(now.keep("main", &p.root, outside, BTreeMap::new()).is_err());
        assert!(!valid("../../doc/main"));
        fs::create_dir_all(&p.folder).unwrap();
        fs::write(p.folder.join("notes.json"), "not one of ours").unwrap();
        fs::write(path_of(&p.folder, &new_id().unwrap()), "broken").unwrap();
        assert_eq!(now.left(&p.root), None);
        assert_eq!(fs::read_dir(&p.folder).unwrap().count(), 2);
    }
}
