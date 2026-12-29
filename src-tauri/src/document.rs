// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open documents, one per window (issues #10 and #14).
//!
//! A document is a folder of Typst source. The shell reads and writes its
//! files and keeps a compiler for it; the interface sends the text it is
//! editing and asks for pages. Every path the interface names is relative
//! to the document folder and may not leave it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use quoin_compile::{
    Compiler, Diagnostic, ExportFormat, FontFamily, Location, MAIN_FILE, PRIVATE, PagePoint,
    Remark, Target, leads_away,
};
use quoin_source::{Config, Document, STYLES_FILE};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::editor::{Edit, EditorDoc, Needs, View};
use crate::frames::{self, Drawn};
use crate::setter::Setters;
use crate::steady::held;
use crate::watch::{self, OwnWrites, Watch};

/// The settings file every new document gets.
pub use quoin_compile::SETTINGS_FILE;

/// Folders never listed or copied: version control, build output and
/// package managers' folders.
pub const SKIPPED_FOLDERS: &[&str] = &[".git", "target", "node_modules", "dist", "build"];

/// How many files a document's file list shows at most.
const FILE_LIMIT: usize = 2000;

/// What the interface needs to show a document.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInfo {
    pub root: PathBuf,
    pub main: String,
    /// The folder's name, for the window title.
    pub name: String,
    /// Files in the folder, relative, with forward slashes, sorted.
    pub files: Vec<String>,
    /// Something the person should be told about the document as it opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub(crate) struct Open {
    pub(crate) location: Location,
    pub(crate) compiler: Compiler,
    /// Files this window has just written, so the watcher skips them.
    pub(crate) own: OwnWrites,
    /// Watches the folder for changes made outside Quoin while open.
    pub(crate) watch: Option<Watch>,
    /// Files open in the visual editor, by path.
    pub(crate) editors: HashMap<String, EditorDoc>,
    /// Files Quoin has just copied into the folder, which go again if the
    /// person decides against them (#219).
    pub(crate) fresh: HashSet<String>,
    /// Where its pages are set.
    setters: Setters,
}

impl Open {
    /// The folder's name, as the window title shows it.
    pub(crate) fn name(&self) -> String {
        folder_name(&self.location)
    }

    /// What the visual editor may own in it, and its styles.
    pub(crate) fn config(&self) -> Config {
        editor_config(&self.location.root)
    }

    /// The same for the file at `path`. A chapter has the columns of the
    /// main file.
    fn config_of(&self, path: &str) -> Config {
        let mut config = self.config();
        let main = &self.location.main;
        if path != main
            && let Some(text) = self.compiler.source(main)
        {
            let main = quoin_source::Document::open(text, config.clone());
            config.columns = main.in_columns(&main.doc_settings());
        }
        config
    }

    /// The document in `root`, with no window.
    #[cfg(test)]
    pub(crate) fn for_test(root: &Path) -> Self {
        Self::at_for_test(Location::find(root).unwrap())
    }

    #[cfg(test)]
    pub(crate) fn at_for_test(location: Location) -> Self {
        Self {
            compiler: Compiler::open(&location).unwrap(),
            location,
            own: OwnWrites::default(),
            watch: None,
            editors: HashMap::new(),
            fresh: HashSet::new(),
            setters: Setters::new().unwrap(),
        }
    }

    pub(crate) fn note_own_write(&self, path: &Path, bytes: &[u8]) {
        if let Ok(mut own) = self.own.lock() {
            own.retain(|_, w| w.at.elapsed() < std::time::Duration::from_secs(10));
            own.insert(path.to_path_buf(), watch::OwnWrite::now(bytes));
        }
    }
}

/// The open documents, by window label.
#[derive(Default)]
pub struct Documents {
    open: Mutex<HashMap<String, Arc<Mutex<Open>>>>,
}

impl Documents {
    pub(crate) fn get(&self, label: &str) -> Result<Arc<Mutex<Open>>, String> {
        self.open
            .lock()
            .map_err(|e| e.to_string())?
            .get(label)
            .cloned()
            .ok_or_else(|| "No document is open in this window.".into())
    }

    /// Opens a document without a window or a watch on its folder.
    #[cfg(test)]
    pub(crate) fn put_for_test(&self, label: &str, root: &Path) {
        let location = Location::find(root).unwrap();
        let compiler = Compiler::open(&location).unwrap();
        self.put(
            label,
            Open {
                location,
                compiler,
                own: OwnWrites::default(),
                watch: None,
                editors: HashMap::new(),
                fresh: HashSet::new(),
                setters: Setters::new().unwrap(),
            },
        );
    }

    fn put(&self, label: &str, open: Open) {
        self.open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(label.to_string(), Arc::new(Mutex::new(open)));
    }

    /// Has the document of the window `label` go on with what `before` had of
    /// it: what the visual editor can undo, and the files that can still go.
    pub(crate) fn carry_on(&self, label: &str, before: &Mutex<Open>) -> Result<(), String> {
        let (editors, fresh) = {
            let mut before = before.lock().map_err(|e| e.to_string())?;
            (
                std::mem::take(&mut before.editors),
                std::mem::take(&mut before.fresh),
            )
        };
        let open = self.get(label)?;
        let mut open = open.lock().map_err(|e| e.to_string())?;
        (open.editors, open.fresh) = (editors, fresh);
        Ok(())
    }

    /// Every open document with its window's label, in the labels' order.
    pub(crate) fn all(&self) -> Vec<(String, Arc<Mutex<Open>>)> {
        let open = self.open.lock().unwrap_or_else(|p| p.into_inner());
        let mut all: Vec<_> = open.iter().map(|(l, o)| (l.clone(), o.clone())).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    /// Where the open document's folder is, or was when it was opened.
    pub fn place(&self, label: &str) -> Result<PathBuf, String> {
        let open = self.get(label)?;
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(open.location.root.clone())
    }

    /// The open document's folder, or an error when it has gone from its place.
    pub fn root(&self, label: &str) -> Result<PathBuf, String> {
        let root = self.place(label)?;
        crate::words::there(&root).map_err(crate::words::words)?;
        Ok(root)
    }

    /// Where the open document is, and its text that is not saved yet.
    pub(crate) fn as_written(
        &self,
        label: &str,
    ) -> Result<(Location, Vec<(String, String)>), String> {
        let open = self.get(label)?;
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok((open.location.clone(), open.compiler.all_unsaved()))
    }

    /// Drops what is held of `files`, which have new text on disk, so the
    /// next compile and the visual editor read them again.
    pub fn read_again(&self, label: &str, files: &[String]) -> Result<(), String> {
        let open = self.get(label)?;
        let mut open = open.lock().map_err(|e| e.to_string())?;
        for file in files {
            open.editors.remove(file);
            open.compiler.forget_source(file);
        }
        open.compiler.refresh_after(files);
        Ok(())
    }

    /// Forgets a closed window's document.
    pub fn close(&self, label: &str) {
        self.open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(label);
    }
}

/// The path to show and reopen a document by: its folder, or its main file
/// when that is not `main.typ`.
pub fn recent_path(location: &Location) -> PathBuf {
    if location.main == MAIN_FILE {
        location.root.clone()
    } else {
        location.root.join(&location.main)
    }
}

/// Joins a relative path the interface sent to the document folder,
/// refusing absolute paths, any `..`, and a link that leads to something
/// private elsewhere.
pub fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    let plain = !relative.is_empty()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !plain {
        return Err(format!("{relative} is not a path inside the document."));
    }
    let path = root.join(path);
    if leads_away(root, &path) {
        return Err(format!("{relative} is not read: {PRIVATE}."));
    }
    Ok(path)
}

/// What a list of files is sorted by, as a file manager does: chapter 10
/// after chapter 2, and capitals beside small letters.
fn in_order(path: &str) -> (String, String) {
    let mut key = String::with_capacity(path.len() + 4);
    let mut rest = path;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            let number = rest[..rest.len() - after.len()].trim_start_matches('0');
            // A longer number is a larger one.
            key.push('0');
            key.extend(char::from_u32(number.len() as u32));
            key.push_str(number);
            rest = after;
        } else {
            key.extend(c.to_lowercase());
            rest = &rest[c.len_utf8()..];
        }
    }
    (key, path.to_string())
}

/// Lists the files in a document folder, skipping hidden files and the
/// folders in [`SKIPPED_FOLDERS`].
pub fn list_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= FILE_LIMIT {
                return;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < 8 && !SKIPPED_FOLDERS.contains(&name.as_str()) {
                    walk(root, &path, depth + 1, out);
                }
            } else if kind.is_file()
                && let Ok(rel) = path.strip_prefix(root)
            {
                let parts: Vec<_> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect();
                out.push(parts.join("/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out.sort_by_cached_key(|path| in_order(path));
    out
}

/// Writes a file whole or not at all: to a temporary file beside it, then
/// renamed over it. The bytes are on the disk before the rename, so a power
/// cut leaves the old file or the new one, never an empty one.
///
/// A link is replaced and never followed. Quoin writes files of its own into
/// a document that came from someone else, and a link in it could lead to
/// any file on this computer. [`save_text`] is for the person's own files.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".quoin-tmp");
    let tmp = PathBuf::from(tmp);
    // One left by a crash, or a link put there to be written through.
    let _ = fs::remove_file(&tmp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let written = (|| {
        file.write_all(bytes)?;
        // Who may read the file stays as it was, where the disk has a say in
        // that: some shared folders do not.
        #[cfg(unix)]
        if let Ok(old) = fs::symlink_metadata(path)
            && old.is_file()
        {
            let _ = file.set_permissions(old.permissions());
        }
        flushed(file.sync_all())?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// What came of flushing a file to its disk. Some shared folders cannot be
/// asked to, and that is no reason not to save.
fn flushed(answer: std::io::Result<()>) -> std::io::Result<()> {
    use std::io::ErrorKind::{InvalidInput, Unsupported};
    /// "Inappropriate ioctl for device", which macOS answers with.
    const NOT_FOR_THIS: i32 = 25;
    match answer {
        Err(e)
            if matches!(e.kind(), Unsupported | InvalidInput)
                || (cfg!(unix) && e.raw_os_error() == Some(NOT_FOR_THIS)) =>
        {
            Ok(())
        }
        answer => answer,
    }
}

/// Saves a file the person is writing, at `path` in the document at `root`.
/// A link to a file kept elsewhere, such as one bibliography for several
/// documents, stays a link: the file it leads to is the one written. Files
/// in `.quoin` are Quoin's own.
fn save_text(root: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    let linked = path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    if linked
        && !path.starts_with(root.join(".quoin"))
        && let Ok(real) = fs::canonicalize(path)
    {
        return write_atomic(&real, text.as_bytes());
    }
    write_atomic(path, text.as_bytes())
}

/// Makes a document folder of the files the page still holds.
fn put_back(held: &BTreeMap<String, String>, to: &Path) -> Result<(), String> {
    is_free(to)?;
    let made = !to.exists();
    let all = || -> Result<(), String> {
        for (file, text) in held {
            write_atomic(&inside(to, file)?, text.as_bytes()).map_err(crate::words::words)?;
        }
        Ok(())
    };
    let answer = all();
    if answer.is_err() && made {
        // Left half made, it would be refused the next time for not being empty.
        let _ = fs::remove_dir_all(to);
    }
    answer
}

/// Refuses a folder with anything in it.
fn is_free(to: &Path) -> Result<(), String> {
    if to.exists()
        && fs::read_dir(to)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!("{} already exists and is not empty.", to.display()));
    }
    Ok(())
}

/// Copies a document folder for Save As. The target may exist only if it
/// is empty, and may not lie inside the source.
pub fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let from_full = fs::canonicalize(from).map_err(crate::words::words)?;
    if let Some(parent) = to.parent()
        && let Ok(parent) = fs::canonicalize(parent)
        && parent.starts_with(&from_full)
    {
        return Err("A document cannot be saved inside its own folder.".into());
    }
    is_free(to)?;
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                // Build output is left behind; git history goes with the copy.
                if !SKIPPED_FOLDERS.contains(&name.to_string_lossy().as_ref()) || name == ".git" {
                    copy(&entry.path(), &to.join(&name))?;
                }
            } else if kind.is_file() {
                fs::copy(entry.path(), to.join(&name))?;
            }
        }
        Ok(())
    }
    copy(from, to).map_err(crate::words::words)
}

fn folder_name(location: &Location) -> String {
    location
        .root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| location.main.clone())
}

fn info(location: &Location) -> DocumentInfo {
    DocumentInfo {
        root: location.root.clone(),
        main: location.main.clone(),
        name: folder_name(location),
        files: list_files(&location.root),
        note: location.trouble(),
    }
}

/// Watches the folder of the document in the window `label`, and tells the
/// window what changed.
pub(crate) fn watching<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    root: &Path,
    own: &OwnWrites,
) -> Option<Watch> {
    let label = label.to_string();
    let handle = app.clone();
    watch::start(root.to_path_buf(), own.clone(), move |changed| {
        // Read the files again before the interface asks for pages.
        if let Ok(open) = handle.state::<Documents>().get(&label)
            && let Ok(mut open) = open.lock()
        {
            open.compiler.refresh_after(&changed.files);
        }
        let _ = handle.emit_to(label.as_str(), watch::CHANGED_EVENT, changed);
    })
    .map_err(|e| eprintln!("quoin: changes outside Quoin will not show until reopened: {e}"))
    .ok()
}

/// Opens `location` in `window`: starts its compiler, titles the window and
/// records it as recent.
pub(crate) async fn open_in<R: Runtime>(
    app: &AppHandle<R>,
    window: &WebviewWindow<R>,
    location: Location,
) -> Result<DocumentInfo, String> {
    // Read first: a window that left its document for one that cannot be
    // read would have nothing true to show.
    let main = quoin_compile::read_bytes(&location.root, &location.main).map_err(|e| {
        format!(
            "{} cannot be read: {}",
            location.main,
            crate::words::words(e)
        )
    })?;
    if std::str::from_utf8(&main).is_err() {
        return Err(format!(
            "{} is not saved as UTF-8 text, which Typst needs. Save it as UTF-8 in the program it came from, then open it again.",
            location.main
        ));
    }
    let for_compiler = location.clone();
    let compiler = tauri::async_runtime::spawn_blocking(move || Compiler::open(&for_compiler))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let setters = Setters::new().map_err(crate::words::words)?;
    let info = info(&location);
    let _ = window.set_title(&format!("{} - Fairfold Quoin", info.name));
    crate::files::add_recent(app, recent_path(&location));
    let own = OwnWrites::default();
    let watch = watching(app, window.label(), &location.root, &own);
    app.state::<Documents>().put(
        window.label(),
        Open {
            location,
            compiler,
            own,
            watch,
            editors: HashMap::new(),
            fresh: HashSet::new(),
            setters,
        },
    );
    Ok(info)
}

/// Opens a document folder, or the document a `.typ` file belongs to.
#[tauri::command]
pub async fn open_document<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    path: PathBuf,
) -> Result<DocumentInfo, String> {
    let location = Location::find(&path).map_err(|e| e.to_string())?;
    open_in(&app, &window, location).await
}

/// Opens the document that has been moved to `path`. `seen` is the text its
/// files had when the page last read them, which tells it from another
/// document with a `main.typ` of its own.
#[tauri::command]
pub async fn find_again<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: PathBuf,
    seen: BTreeMap<String, String>,
) -> Result<DocumentInfo, String> {
    let open = documents.get(window.label())?;
    let main = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .main
        .clone();
    // It starts from the file it started from, which its folder alone may not tell.
    let location = Location {
        root: path.clone(),
        main,
    };
    if !is_same(&location.root, &seen) {
        return Err(format!(
            "the document in {} is not the one in this window. Choose the folder it was moved to, or save it in a new place",
            path.display()
        ));
    }
    open_in(&app, &window, location).await
}

/// Whether the folder at `root` has every file in `seen`, and one of them
/// just as it was.
fn is_same(root: &Path, seen: &BTreeMap<String, String>) -> bool {
    let now = |file: &str| inside(root, file).ok().and_then(|p| fs::read(p).ok());
    seen.keys().all(|file| now(file).is_some())
        && seen
            .iter()
            .any(|(file, text)| now(file).is_some_and(|n| n == text.as_bytes()))
}

/// Makes a new document folder at `path` from a starter (issue #42) and
/// opens it. Without one it starts from the plain starter.
#[tauri::command]
pub async fn new_document<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    path: PathBuf,
    starter: Option<String>,
) -> Result<DocumentInfo, String> {
    let location = crate::starters::create_for(&app, &path, starter.as_deref())?;
    open_in(&app, &window, location).await
}

/// Copies the open document to a new folder and opens the copy. The
/// interface then writes its unsaved text into the copy, so the original
/// keeps what was last saved. When the document's folder has gone, the copy
/// is made from `held`, the files the interface has the text of.
#[tauri::command]
pub async fn save_document_as<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: PathBuf,
    held: BTreeMap<String, String>,
) -> Result<DocumentInfo, String> {
    let open = documents.get(window.label())?;
    let from = open.lock().map_err(|e| e.to_string())?.location.clone();
    if from.root.is_dir() {
        copy_folder(&from.root, &path)?;
    } else {
        put_back(&held, &path)?;
    }
    let location = Location {
        root: path,
        main: from.main,
    };
    open_in(&app, &window, location).await
}

/// The files in the open document.
#[tauri::command]
pub fn document_files<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Vec<String>, String> {
    let open = documents.get(window.label())?;
    let root = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .root
        .clone();
    Ok(list_files(&root))
}

/// What "Keep both" puts in the name of the other version of a file.
const OTHER_VERSION: &str = " (other version";

/// Deletes the other version of a file that "Keep both" left beside it
/// (#266), when the person says so. No other file goes this way.
#[tauri::command]
pub fn remove_kept<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    file: String,
) -> Result<Vec<String>, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    take_kept_away(&mut open, &file)?;
    Ok(list_files(&open.location.root))
}

fn take_kept_away(open: &mut Open, file: &str) -> Result<(), String> {
    if file == open.location.main || !file.contains(OTHER_VERSION) {
        return Err(format!("{file} is not another version of a file."));
    }
    fs::remove_file(inside(&open.location.root, file)?).map_err(crate::words::words)?;
    open.editors.remove(file);
    open.compiler.forget_source(file);
    Ok(())
}

/// The largest bibliography file Quoin reads for the citation picker.
const MAX_BIBLIOGRAPHY_BYTES: u64 = 16 * 1024 * 1024;

/// What the citation picker lists (#21).
#[derive(Debug, Serialize)]
pub struct Bibliography {
    pub entries: Vec<quoin_compile::bibliography::BibEntry>,
    pub styles: Vec<quoin_compile::bibliography::CitationStyle>,
    /// Files that could not be read, and why.
    pub problems: Vec<String>,
    /// The file of sources written in Quoin, which it can change (#280).
    pub own: Option<String>,
}

/// Reads every `.bib`, `.yml` and `.yaml` file in `root`. A file that is
/// not a bibliography (a YAML file for something else) is a problem only
/// when it is `.bib`, so data files do not nag.
pub fn read_bibliography(root: &Path) -> Bibliography {
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    for file in list_files(root)
        .into_iter()
        .filter(|f| quoin_compile::bibliography::is_bibliography(f))
    {
        let path = root.join(&file);
        if fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BIBLIOGRAPHY_BYTES {
            problems.push(format!("{file} is too big to list."));
            continue;
        }
        let Ok(text) = quoin_compile::read_text(root, &file) else {
            continue;
        };
        match quoin_compile::bibliography::read_entries(&file, &text) {
            Ok(found) => entries.extend(found),
            Err(e) if file.to_ascii_lowercase().ends_with(".bib") => problems.push(e),
            Err(_) => {}
        }
    }
    Bibliography {
        entries,
        styles: quoin_compile::bibliography::citation_styles(),
        problems,
        own: crate::sources::own_file(root)
            .ok()
            .filter(|f| root.join(f).is_file()),
    }
}

/// The open document's bibliography entries and Typst's citation styles.
#[tauri::command]
pub fn bibliography<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Bibliography, String> {
    let open = documents.get(window.label())?;
    let root = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .root
        .clone();
    Ok(read_bibliography(&root))
}

/// What a citation of an entry that is in each of `files` needs besides
/// itself (#187).
#[tauri::command]
pub fn citation_needs<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    writing: String,
    files: Vec<String>,
) -> Result<crate::zotero::Needs, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    let main = open.location.main.clone();
    Ok(crate::zotero::needs(&main, &writing, &files, |f| {
        open.compiler.source(f)
    }))
}

/// The font families the open document can use, for the template editor (#32).
#[tauri::command]
pub fn font_families<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Vec<FontFamily>, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    Ok(open.compiler.font_families())
}

/// Where a document keeps the workspace presets it suggests (#42).
pub const DOCUMENT_PRESETS: &str = ".quoin/presets";

/// The workspace presets the open document carries in `.quoin/presets/`,
/// for the interface to suggest. A document with none answers an empty list.
#[tauri::command]
pub fn document_presets<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<Vec<crate::presets::PresetFile>, String> {
    let open = documents.get(window.label())?;
    let root = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .root
        .clone();
    Ok(crate::presets::read_folder(&root.join(DOCUMENT_PRESETS)).unwrap_or_default())
}

/// Reads one text file of the open document.
#[tauri::command]
pub fn read_file<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
) -> Result<String, String> {
    let open = documents.get(window.label())?;
    let root = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .root
        .clone();
    fs::read_to_string(inside(&root, &path)?).map_err(crate::words::words)
}

/// Reads one text file of the open document, or answers nothing when there
/// is no such file, so that a file which cannot be read is never taken for
/// a missing one and written over.
#[tauri::command]
pub fn read_file_if_there<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
) -> Result<Option<String>, String> {
    read_if_there(&documents.root(window.label())?, &path)
}

fn read_if_there(root: &Path, path: &str) -> Result<Option<String>, String> {
    match fs::read_to_string(inside(root, path)?) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(crate::words::words(e)),
    }
}

/// Why a file was not saved, for the page to put to the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trouble {
    /// The file is not the one that was read: someone else has changed it.
    Changed,
    /// The document's folder is not where it was.
    Gone,
    /// The disk would not take it.
    Disk,
    Other,
}

#[derive(Clone, Debug, Serialize)]
pub struct NotSaved {
    pub trouble: Trouble,
    pub message: String,
}

impl NotSaved {
    fn new(trouble: Trouble, message: impl Into<String>) -> Self {
        Self {
            trouble,
            message: message.into(),
        }
    }
}

impl From<String> for NotSaved {
    fn from(message: String) -> Self {
        Self::new(Trouble::Other, message)
    }
}

/// Saves `text` at `path` in the document at `root`, unless its folder has
/// gone or the file there is not `seen`, the text it had when it was last
/// read. A file that is not there at all is written again.
///
/// On Windows a sync client or a virus checker may have the file open for a
/// moment, so it is tried again, and looked at again each time: what they
/// were doing may have been to change it.
fn save_over(root: &Path, path: &Path, text: &str, seen: Option<&str>) -> Result<(), NotSaved> {
    for wait in [50, 100, 200, 400] {
        match save_once(root, path, text, seen) {
            Err((_, true)) => std::thread::sleep(std::time::Duration::from_millis(wait)),
            Err((why, false)) => return Err(why),
            Ok(()) => return Ok(()),
        }
    }
    save_once(root, path, text, seen).map_err(|(why, _)| why)
}

/// The same, once. An error comes with whether it may be gone in a moment.
fn save_once(
    root: &Path,
    path: &Path,
    text: &str,
    seen: Option<&str>,
) -> Result<(), (NotSaved, bool)> {
    let refused = |e: std::io::Error| {
        // Access denied, a sharing violation or a lock violation.
        let busy = cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33));
        (NotSaved::new(Trouble::Disk, crate::words::words(e)), busy)
    };
    crate::words::there(root)
        .map_err(|e| (NotSaved::new(Trouble::Gone, crate::words::words(e)), false))?;
    if let Some(seen) = seen {
        match fs::read(path) {
            Ok(now) if now != seen.as_bytes() && now != text.as_bytes() => {
                let why = "it has been changed by another program since Quoin read it";
                return Err((NotSaved::new(Trouble::Changed, why), false));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // What cannot be read cannot be known to be safe to replace.
            Err(e) => return Err(refused(e)),
        }
    }
    save_text(root, path, text).map_err(refused)
}

/// Saves one text file of the open document, then compiles from disk.
/// `seen` is the text the file had when the page last read or saved it.
#[tauri::command]
pub fn write_file<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
    text: String,
    seen: Option<String>,
) -> Result<(), NotSaved> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    let target = inside(&open.location.root, &path)?;
    open.note_own_write(&target, text.as_bytes());
    save_over(&open.location.root, &target, &text, seen.as_deref())?;
    open.compiler.saved_source(&path, &text);
    Ok(())
}

/// Text being edited and not yet saved, for the next compile.
#[tauri::command]
pub fn set_source<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
    text: String,
) -> Result<(), String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    inside(&open.location.root, &path)?;
    // Typed in the Typst view: the visual editor reopens from this text.
    if open.editors.get(&path).is_some_and(|e| e.source() != text) {
        open.editors.remove(&path);
    }
    open.compiler
        .set_source(&path, &text)
        .map_err(|e| e.to_string())
}

/// Reads every file from disk again, after changes made outside Quoin.
#[tauri::command]
pub fn refresh_document<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<(), String> {
    let open = documents.get(window.label())?;
    open.lock().map_err(|e| e.to_string())?.compiler.refresh();
    Ok(())
}

/// Compiles the open document, and says where its frames are. Pages whose hash
/// is in `known` come back without their SVG, and pictures named there not at
/// all.
#[tauri::command]
pub async fn compile<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    known: Vec<String>,
) -> Result<Drawn, String> {
    let open = documents.get(window.label())?;
    let setter = open.lock().map_err(|e| e.to_string())?.setters.next()?;
    let work = move || {
        let known: HashSet<String> = known.into_iter().collect();
        // The document can be written in while Typst works.
        let started = open.lock().map_err(|e| e.to_string())?.compiler.start();
        let done = started.finish(&known);
        let mut open = open.lock().map_err(|e| e.to_string())?;
        // Held here too, or nobody could write in the document afterwards.
        held(|| frames::draw(&mut open, done, &known)).ok_or("The pages could not be drawn.".into())
    };
    setter.run(work).await?
}

/// Where a click on a page leads: usually the source text that drew it
/// (issue #13). `page` counts from 0; `x` and `y` are points from the
/// page's top left.
#[tauri::command]
pub fn jump_from_click<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    page: usize,
    x: f64,
    y: f64,
) -> Result<Option<Target>, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    Ok(open.compiler.jump_from_click(page, x, y))
}

/// Where the text at byte `offset` of `path` appears on the pages, or the
/// words before it.
#[tauri::command]
pub fn jump_from_cursor<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
    offset: usize,
) -> Result<Vec<PagePoint>, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    inside(&open.location.root, &path)?;
    Ok(open.compiler.jump_near_cursor(&path, offset))
}

/// A place in one of the files.
#[derive(Debug, Serialize)]
pub struct Spot {
    file: String,
    offset: usize,
}

/// Where the writing on `page` (from 0) starts, or on the first after it
/// that has any (issue #386).
#[tauri::command]
pub fn page_start<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    page: usize,
) -> Result<Option<Spot>, String> {
    let open = documents.get(window.label())?;
    let open = open.lock().map_err(|e| e.to_string())?;
    let start = open.compiler.page_start(page);
    Ok(start.map(|(file, offset)| Spot { file, offset }))
}

/// Why an export could not be written.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportError {
    pub message: String,
    pub diagnostics: Vec<Diagnostic>,
}

/// Where each page of an export goes: `path` itself for one file, or
/// `name-1.png`, `name-2.png` and so on beside it for pictures of several
/// pages.
pub fn page_paths(path: &Path, count: usize) -> Vec<PathBuf> {
    if count <= 1 {
        return vec![path.to_path_buf()];
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..=count)
        .map(|n| path.with_file_name(format!("{stem}-{n}{ext}")))
        .collect()
}

/// How much the pictures weigh that could go in an export with fewer dots,
/// in bytes (#411).
#[tauri::command]
pub async fn heavy_pictures<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
) -> Result<usize, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        Ok(open.compiler.heavy_pictures())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes the open document to `path`, a path the person chose, as
/// `format`. Answers the files written: one for a PDF, one per page for
/// pictures. A Word file and a PDF take `remarks` as their comments (#278, #287).
/// With `smaller`, the pictures have only the dots they need (#411).
#[tauri::command]
pub async fn export_document<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    made: tauri::State<'_, crate::files::Files>,
    path: PathBuf,
    format: ExportFormat,
    remarks: Option<Vec<Remark>>,
    smaller: Option<bool>,
) -> Result<Vec<PathBuf>, ExportError> {
    let failed = |message: String| ExportError {
        message,
        diagnostics: vec![],
    };
    let open = documents.get(window.label()).map_err(failed)?;
    tauri::async_runtime::spawn_blocking(move || {
        let files = {
            let mut open = open.lock().map_err(|e| failed(e.to_string()))?;
            let remarks = remarks.as_deref().unwrap_or_default();
            let made = held(|| match smaller {
                Some(true) => open.compiler.export_smaller(&format, remarks),
                _ => open.compiler.export_remarked(&format, remarks),
            });
            let made = made.ok_or_else(|| {
                failed("The file could not be made, because of a fault in Quoin. Your document is as it was.".into())
            })?;
            made.map_err(|diagnostics| ExportError {
                message: match format {
                    ExportFormat::Pdf { standard: Some(_) } => {
                        "The document does not meet that standard yet, so nothing was written."
                    }
                    _ => "The document has errors, so nothing was written.",
                }
                .into(),
                diagnostics,
            })?
        };
        let paths = page_paths(&path, files.len());
        for (p, bytes) in paths.iter().zip(&files) {
            write_atomic(p, bytes).map_err(|e| failed(crate::words::words(e)))?;
        }
        Ok(paths)
    })
    .await
    .map_err(|e| failed(e.to_string()))?
    .inspect(|paths| made.note_made(paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changed_by_someone_else_is_not_saved_over() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let main = root.join("main.typ");
        fs::write(&main, "One").unwrap();
        let save = |text: &str, seen: Option<&str>| {
            save_over(root, &main, text, seen).map_err(|e| e.trouble)
        };
        save("Two", Some("One")).unwrap();
        fs::write(&main, "Theirs").unwrap();
        assert_eq!(save("Three", Some("Two")), Err(Trouble::Changed));
        assert_eq!(fs::read_to_string(&main).unwrap(), "Theirs");
        // Both came to the same words, and a file nobody has is no clash.
        save("Theirs", Some("Two")).unwrap();
        fs::remove_file(&main).unwrap();
        save("Three", Some("Theirs")).unwrap();
        save("Four", None).unwrap();
        assert_eq!(fs::read_to_string(&main).unwrap(), "Four");
        // One that cannot be read is not taken for one that is not there.
        fs::remove_file(&main).unwrap();
        fs::create_dir(&main).unwrap();
        assert_eq!(save("Five", Some("Four")), Err(Trouble::Disk));
    }

    #[test]
    fn a_folder_that_has_gone_is_not_made_again() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("thesis");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("main.typ"), "One").unwrap();
        fs::rename(&root, tmp.path().join("moved")).unwrap();
        let why = save_over(&root, &root.join("main.typ"), "Two", Some("One")).unwrap_err();
        assert_eq!(why.trouble, Trouble::Gone);
        assert!(!root.exists());

        let seen = |text: &str| BTreeMap::from([("main.typ".to_string(), text.to_string())]);
        let moved = tmp.path().join("moved");
        assert!(is_same(&moved, &seen("One")));
        assert!(!is_same(&moved, &seen("Another document")));
        assert!(!is_same(&root, &seen("One")));

        // What the page holds can go somewhere new.
        let held = BTreeMap::from([
            ("main.typ".to_string(), "Two".to_string()),
            ("chapters/one.typ".to_string(), "Words".to_string()),
        ]);
        let new = tmp.path().join("new");
        put_back(&held, &new).unwrap();
        assert_eq!(list_files(&new), ["chapters/one.typ", "main.typ"]);
        assert!(put_back(&held, &tmp.path().join("moved")).is_err());
        let out = BTreeMap::from([("../out.typ".to_string(), String::new())]);
        assert!(put_back(&out, &tmp.path().join("other")).is_err());
        assert!(!tmp.path().join("other").exists());
    }

    #[test]
    fn a_file_can_refer_to_labels_in_the_others_and_to_the_works_listed() {
        let dir = tempfile::tempdir().unwrap();
        let put = |file: &str, text: &str| fs::write(dir.path().join(file), text).unwrap();
        put("main.typ", "= One <one>\n\n#include \"two.typ\"\n");
        put("two.typ", "= Two <two>\n");
        put("other.typ", "= Three <three>\n");
        put(
            "refs.bib",
            "@book{smith, title={A}, author={B Smith}, year={2020}}\n",
        );
        let known = || known_names(&Open::for_test(dir.path()), "two.typ");
        assert_eq!(known(), HashSet::from(["one".into(), "two".into()]));
        put(
            "main.typ",
            "#include \"two.typ\"\n\n#bibliography(\"refs.bib\")\n",
        );
        assert_eq!(known(), HashSet::from(["two".into(), "smith".into()]));
    }

    #[test]
    fn files_are_listed_with_their_numbers_in_order() {
        let mut files = [
            "main.typ",
            "chapters/c10.typ",
            "chapters/c2.typ",
            "Appendix.typ",
            "chapters/c02b.typ",
            "chapters/c1.typ",
            "about.typ",
        ];
        files.sort_by_cached_key(|f| in_order(f));
        assert_eq!(
            files,
            [
                "about.typ",
                "Appendix.typ",
                "chapters/c1.typ",
                "chapters/c2.typ",
                "chapters/c02b.typ",
                "chapters/c10.typ",
                "main.typ",
            ]
        );
    }

    #[test]
    fn only_the_other_version_of_a_file_can_be_removed() {
        // Issue #266.
        let dir = tempfile::tempdir().unwrap();
        for name in ["main.typ", "main (other version 2).typ", "two.typ"] {
            fs::write(dir.path().join(name), "One").unwrap();
        }
        let mut open = Open::for_test(dir.path());
        for name in ["main.typ", "two.typ", "../a (other version).typ"] {
            assert!(take_kept_away(&mut open, name).is_err(), "{name}");
        }
        take_kept_away(&mut open, "main (other version 2).typ").unwrap();
        assert_eq!(list_files(dir.path()), ["main.typ", "two.typ"]);
    }

    #[test]
    fn a_missing_file_is_not_mistaken_for_one_that_cannot_be_read() {
        let dir = temp("if-there");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_if_there(&dir, ".quoin/comments.json"), Ok(None));
        fs::write(dir.join("a.json"), "{}").unwrap();
        assert_eq!(read_if_there(&dir, "a.json"), Ok(Some("{}".into())));
        fs::write(dir.join("a.json"), b"caf\xe9").unwrap();
        assert!(read_if_there(&dir, "a.json").is_err());
        assert!(read_if_there(&dir, "../a.json").is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fault_in_an_edit_leaves_the_document_as_it_was() {
        let dir = temp("fault");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.typ"), "One.\n").unwrap();
        let documents = Documents::default();
        documents.put_for_test("main", &dir);
        let open = documents.get("main").unwrap();
        let mut open = open.lock().unwrap();
        let doc = EditorDoc::open("One.\n", std::iter::empty());
        open.editors.insert("main.typ".into(), doc);
        let typed = |at: usize| Edit::InsertText {
            at,
            text: "x".into(),
        };
        let go = |open: &mut Open, at| {
            or_as_it_was(open, "main.typ", |open| {
                make_edit(open, "main.typ", &[], |doc| doc.edit(&typed(at)))
            })
        };
        go(&mut open, 3).unwrap();
        // One that stopped before it changed anything can still be undone.
        let why = or_as_it_was(&mut open, "main.typ", |_| panic!("as a test"));
        assert!(why.unwrap_err().contains("a fault in Quoin"));
        assert_eq!(open.editors["main.typ"].source(), "Onex.\n");
        // One that stopped half way is put back to what the pages have.
        let half = |open: &mut Open| {
            make_edit(open, "main.typ", &[], |doc| {
                doc.edit(&typed(0)).unwrap();
                panic!("as a test")
            })
        };
        assert!(or_as_it_was(&mut open, "main.typ", half).is_err());
        assert_eq!(open.editors["main.typ"].source(), "Onex.\n");
        assert_eq!(go(&mut open, 4).unwrap().source, "Onexx.\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn data_that_cannot_be_added_changes_nothing() {
        let dir = temp("no-library");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.typ"), "Words here.\n").unwrap();
        fs::write(dir.join("a.csv"), "place,n\nWales,2\n").unwrap();
        let documents = Documents::default();
        documents.put_for_test("main", &dir);
        let open = documents.get("main").unwrap();
        let mut open = open.lock().unwrap();
        let text = "Words here.\n";
        let doc = EditorDoc::open(text, std::iter::empty());
        open.editors.insert("main.typ".into(), doc);
        let edit: Edit = serde_json::from_value(serde_json::json!({
            "op": "insertData", "at": 6,
            "item": { "type": "cell", "file": "a.csv", "column": "n", "row": "Wales" },
        }))
        .unwrap();
        let library = dir.join(quoin_source::DATA_FILE);

        // The file cannot be written.
        let mut blocked = library.clone().into_os_string();
        blocked.push(".quoin-tmp");
        fs::create_dir_all(PathBuf::from(&blocked).join("x")).unwrap();
        assert!(make_edit(&mut open, "main.typ", &[Needs::Data], |d| d.edit(&edit)).is_err());
        assert_eq!(open.editors["main.typ"].source(), text);
        fs::remove_dir_all(&blocked).unwrap();

        // The edit is refused.
        let refused = make_edit(&mut open, "main.typ", &[Needs::Data], |_| Err("No.".into()));
        assert!(refused.is_err() && !library.exists());

        let view = make_edit(&mut open, "main.typ", &[Needs::Data], |d| d.edit(&edit)).unwrap();
        assert!(library.is_file() && view.source.contains("#data-value(\"/a.csv\""));
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_a_link_and_who_may_read_the_file() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = temp("save-link");
        fs::create_dir_all(&dir).unwrap();
        let shared = dir.join("shared.bib");
        fs::write(&shared, "old").unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o640)).unwrap();
        fs::create_dir(dir.join("doc")).unwrap();
        let link = dir.join("doc/refs.bib");
        symlink(&shared, &link).unwrap();
        save_text(&dir.join("doc"), &link, "new").unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(&shared).unwrap(), "new");
        let mode = fs::metadata(&shared).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        // A save that fails leaves nothing behind.
        assert!(write_atomic(&dir.join("doc"), b"x").is_err());
        assert!(!dir.join("doc.quoin-tmp").exists());

        // Quoin's own files never go through a link that came with the
        // document, wherever it is put.
        let own = dir.join("doc/.quoin/words.txt");
        fs::create_dir(own.parent().unwrap()).unwrap();
        for at in [own.clone(), dir.join("doc/.quoin/words.txt.quoin-tmp")] {
            symlink(&shared, &at).unwrap();
            save_text(&dir.join("doc"), &own, "words").unwrap();
            write_atomic(&own, b"words").unwrap();
            assert!(own.symlink_metadata().unwrap().is_file());
            assert_eq!(fs::read_to_string(&shared).unwrap(), "new");
            fs::remove_file(&own).unwrap();
        }
        assert!(!dir.join("doc.quoin-tmp").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_flush_can_still_be_saved_to() {
        use std::io::{Error, ErrorKind};
        assert!(flushed(Ok(())).is_ok());
        assert!(flushed(Err(ErrorKind::Unsupported.into())).is_ok());
        assert!(flushed(Err(ErrorKind::StorageFull.into())).is_err());
        assert!(flushed(Err(Error::other("lost"))).is_err());
        #[cfg(unix)]
        for (code, fine) in [(22, true), (25, true), (5, false), (28, false)] {
            assert_eq!(flushed(Err(Error::from_raw_os_error(code))).is_ok(), fine);
        }
    }

    #[test]
    fn the_citation_picker_reads_every_bibliography_in_the_folder() {
        let dir = temp("bib");
        fs::create_dir_all(dir.join("refs")).unwrap();
        fs::write(dir.join("main.typ"), "Hi").unwrap();
        fs::write(
            dir.join("refs/zotero.bib"),
            "@book{knuth, author = {Knuth, Donald}, title = {TAOCP}, year = {1968}}",
        )
        .unwrap();
        fs::write(dir.join("broken.bib"), "@book{oops, title = {open").unwrap();
        fs::write(dir.join("data.yml"), "- just: a list").unwrap();
        let bib = read_bibliography(&dir);
        assert_eq!(bib.entries.len(), 1);
        assert_eq!(bib.entries[0].key, "knuth");
        assert_eq!(bib.entries[0].file, "refs/zotero.bib");
        assert_eq!(bib.problems.len(), 1, "{:?}", bib.problems);
        assert!(bib.problems[0].starts_with("broken.bib"));
        assert!(bib.styles.iter().any(|s| s.name == "apa"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pictures_of_several_pages_are_numbered_beside_the_chosen_name() {
        let chosen = Path::new("out").join("Notes.png");
        assert_eq!(page_paths(&chosen, 1), std::slice::from_ref(&chosen));
        assert_eq!(
            page_paths(&chosen, 3),
            ["Notes-1.png", "Notes-2.png", "Notes-3.png"].map(|n| Path::new("out").join(n))
        );
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quoin-doc-{name}-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn paths_must_stay_inside_the_document() {
        let root = Path::new("/docs/thesis");
        assert_eq!(
            inside(root, "chapters/one.typ").unwrap(),
            root.join("chapters/one.typ")
        );
        for bad in ["../escape.typ", "chapters/../../x", "/etc/passwd", ""] {
            assert!(inside(root, bad).is_err(), "{bad} was allowed");
        }
    }

    fn create(dir: &Path) -> Result<Location, String> {
        crate::starters::create(
            dir,
            crate::starters::DEFAULT_STARTER,
            &dir.join("no-templates"),
        )
    }

    #[test]
    fn a_new_document_compiles_and_refuses_a_full_folder() {
        let dir = temp("new");
        let location = create(&dir).unwrap();
        assert_eq!(list_files(&dir), vec!["main.typ", "quoin.toml"]);
        let mut compiler = Compiler::open(&location).unwrap();
        let compiled = compiler.compile(&HashSet::new());
        assert!(
            compiled.diagnostics.is_empty(),
            "{:?}",
            compiled.diagnostics
        );
        assert!(create(&dir).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn chapters_and_templates_know_that_they_have_columns() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| {
            let at = dir.path().join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        };
        let has = |file: &str, text: &str| {
            let config = Open::for_test(dir.path()).config_of(file);
            EditorDoc::with(text, config).view(None).columns
        };
        let main = "#include \"one.typ\"\n";
        write("main.typ", main);
        write("one.typ", "Words.\n");
        assert!(!has("main.typ", main) && !has("one.typ", "Words.\n"));
        // The main file says.
        let two = format!("#set page(columns: 2)\n\n{main}");
        write("main.typ", &two);
        assert!(has("main.typ", &two) && has("one.typ", "Words.\n"));
        // The template says, and the main file may say otherwise.
        write("main.typ", main);
        write(TEMPLATE_LOOK, "[page]\ncolumns = 2\n");
        assert!(has("main.typ", main) && has("one.typ", "Words.\n"));
        let one = format!("#set page(columns: 1)\n\n{main}");
        write("main.typ", &one);
        assert!(!has("main.typ", &one) && !has("one.typ", "Words.\n"));
    }

    #[test]
    fn save_as_copies_the_folder_but_not_into_itself() {
        let dir = temp("copy");
        create(&dir).unwrap();
        fs::create_dir_all(dir.join("chapters")).unwrap();
        fs::write(dir.join("chapters/one.typ"), "One").unwrap();
        fs::create_dir_all(dir.join("target")).unwrap();
        fs::write(dir.join("target/junk"), "x").unwrap();

        let copy = temp("copy-to");
        copy_folder(&dir, &copy).unwrap();
        assert_eq!(
            list_files(&copy),
            vec!["chapters/one.typ", "main.typ", "quoin.toml"]
        );
        assert!(
            copy_folder(&dir, &copy).is_err(),
            "copied over a full folder"
        );
        assert!(copy_folder(&dir, &dir.join("inner")).is_err());
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(copy);
    }

    #[test]
    fn recent_entries_are_folders_unless_the_main_file_differs() {
        let folder = Location {
            root: "/docs/thesis".into(),
            main: "main.typ".into(),
        };
        assert_eq!(recent_path(&folder), PathBuf::from("/docs/thesis"));
        let file = Location {
            root: "/docs".into(),
            main: "notes.typ".into(),
        };
        assert_eq!(recent_path(&file), PathBuf::from("/docs/notes.typ"));
    }
}

/// The template's manifest, relative to the document: a Typst package's
/// `typst.toml` whose `[tool.quoin]` names the template's slots and styles.
pub const TEMPLATE_MANIFEST: &str = "template/typst.toml";

/// The template's colours, type, margins and columns, beside it.
const TEMPLATE_LOOK: &str = "template/look.toml";

/// Whether the template's look has the pages in columns.
fn in_columns(look: &str) -> bool {
    let look: Option<toml::Table> = toml::from_str(look).ok();
    let columns = look.and_then(|l| l.get("page")?.get("columns")?.as_integer());
    columns.is_some_and(|n| n > 1)
}

/// What the visual editor may own, as the document's settings and then its
/// template's manifest say, with the styles the document made for itself.
pub(crate) fn editor_config(root: &Path) -> Config {
    let mut config = Config::default();
    let read = |file: &str| quoin_compile::read_text(root, file).ok();
    for toml in [SETTINGS_FILE, TEMPLATE_MANIFEST]
        .into_iter()
        .filter_map(read)
    {
        // A settings file the mapper cannot read leaves the defaults; the
        // compiler reports what is wrong with it.
        let _ = config.add_declarations(&toml);
    }
    if let Some(styles) = read(STYLES_FILE) {
        config.add_own_styles(&styles);
    }
    config.columns = read(TEMPLATE_LOOK).is_some_and(|look| in_columns(&look));
    config
}

/// The visual editor's view of `path`, opened from `text`, the file's text
/// as the interface holds it (issue #12).
#[tauri::command]
pub fn editor_view<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    path: String,
    text: String,
) -> Result<View, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    inside(&open.location.root, &path)?;
    let config = open.config_of(&path);
    let counting = crate::chapters::counting(&open, &path);
    let doc = open
        .editors
        .entry(path)
        .and_modify(|e| {
            if e.source() != text {
                *e = EditorDoc::with(&text, config.clone());
            } else {
                e.follow_styles(&config);
            }
        })
        .or_insert_with(|| EditorDoc::with(&text, config.clone()));
    doc.starts_counting(counting);
    Ok(doc.view(None))
}

/// Makes one edit in the visual editor and hands the new text to Typst.
#[tauri::command]
pub fn editor_edit<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    assistant: tauri::State<'_, crate::assistant::Assistant>,
    path: String,
    edit: Edit,
) -> Result<View, String> {
    let open = documents.get(window.label())?;
    let mut open = open.lock().map_err(|e| e.to_string())?;
    or_as_it_was(&mut open, &path, |open| {
        make_asked(open, &assistant, window.label(), &path, edit)
    })
}

/// What `make` does to the editor's copy of `path`. Where a fault stops it, the
/// copy is as Typst has the text, which hears of every edit once it is made.
fn or_as_it_was(
    open: &mut Open,
    path: &str,
    make: impl FnOnce(&mut Open) -> Result<View, String>,
) -> Result<View, String> {
    if let Some(made) = held(|| make(open)) {
        return made;
    }
    let before = open.compiler.source(path);
    if let (Some(text), Some(doc)) = (before, open.editors.get_mut(path))
        && doc.source() != text
    {
        doc.start_over(&text);
    }
    Err("That could not be done, because of a fault in Quoin. Your document is as it was.".into())
}

fn make_asked(
    open: &mut Open,
    assistant: &crate::assistant::Assistant,
    window: &str,
    path: &str,
    mut edit: Edit,
) -> Result<View, String> {
    if edit.uses_frames() {
        crate::frames::bring(open)?;
    }
    if let Some(doc) = open.editors.get_mut(path) {
        let file = |picture: &str| open.compiler.file_beside(path, picture);
        doc.measures_for(&edit, &|p| quoin_compile::crop::shape(&file(p)?));
    }
    if let Some(blocks) = edit.pasted_references() {
        let known = known_names(open, path);
        crate::clip::settle(blocks, &|name| known.contains(name));
    }
    if let Some(held) = edit.held_mut() {
        held.known = known_names(open, path);
        held.go_to(path, &crate::chapters::texts(open));
    }
    if let Edit::AddChapter {
        at,
        chapter,
        new,
        appendix,
    } = &edit
    {
        return crate::chapters::add(open, path, *at, chapter, *new, *appendix);
    }
    if matches!(edit, Edit::SetCounting { .. } | Edit::SetClauses { .. }) {
        let counting = crate::chapters::counting(open, path);
        if let Some(doc) = open.editors.get_mut(path) {
            doc.starts_counting(counting);
        }
    }
    let needs = edit.needs();
    make_edit(open, path, &needs, |doc| match edit {
        Edit::Assistant { id } => assistant.make(id, window, path, doc),
        edit => doc.edit(&edit),
    })
}

/// What the file at `path` can refer to: the labels in the document's files,
/// and the entries of its bibliography where it has one.
fn known_names(open: &Open, path: &str) -> HashSet<String> {
    let text = |file: &str| open.compiler.source(file);
    let mut parts = crate::zotero::made_of(&open.location.main, &text);
    if !parts.iter().any(|(f, _)| f == path) {
        parts = crate::zotero::made_of(path, &text);
    }
    let mut known: HashSet<String> = HashSet::new();
    for (_, source) in &parts {
        known.extend(Document::open(source.as_str(), Config::default()).labels());
    }
    if parts
        .iter()
        .any(|(_, s)| quoin_source::reads(s).bibliography)
    {
        let entries = read_bibliography(&open.location.root).entries;
        known.extend(entries.into_iter().map(|e| e.key));
    }
    known
}

/// Has `make` change the editor's copy of `path`, and hands the new text to
/// Typst. Whatever can fail comes before the change: the window hears of a
/// failure as nothing having happened, so nothing may have.
pub(crate) fn make_edit(
    open: &mut Open,
    path: &str,
    needs: &[Needs],
    make: impl FnOnce(&mut EditorDoc) -> Result<View, String>,
) -> Result<View, String> {
    let doc = open
        .editors
        .get_mut(path)
        .ok_or("The visual editor is not open on that file.")?;
    let root = &open.location.root;
    let mut brought: Vec<crate::data::Brought> = Vec::new();
    for need in needs {
        let made = match need {
            Needs::Index(_) => crate::data::add_index(root),
            need => crate::data::add_library(root, *need == Needs::Each),
        };
        match made {
            Ok(file) => brought.extend(file),
            Err(why) => {
                brought.into_iter().for_each(|b| b.take_back());
                return Err(why);
            }
        }
    }
    let view = match make(doc) {
        Ok(view) => view,
        Err(why) => {
            brought.into_iter().for_each(|b| b.take_back());
            return Err(why);
        }
    };
    if !needs.is_empty() {
        open.compiler.refresh();
    }
    open.compiler
        .set_source(path, &view.source)
        .map_err(|e| e.to_string())?;
    Ok(view)
}
