// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recent documents, documents the system asks Quoin to open (a
//! double-clicked `.typ` file, or a second launch), and the save dialog
//! (issue #14).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use quoin_compile::pdf_pages;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::dialogs::{self, Pick, Start};
use crate::document::Open;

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
    /// The folder last chosen in a file dialog, since Quoin started.
    last_used: Mutex<Option<PathBuf>>,
    /// The folder last chosen for a file made from each document.
    made_in: Mutex<HashMap<PathBuf, PathBuf>>,
    /// The files made since Quoin started, which it may be asked to open.
    made: Mutex<HashSet<PathBuf>>,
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
            last_used: Mutex::default(),
            made_in: Mutex::default(),
            made: Mutex::default(),
        }
    }

    pub fn last_used(&self) -> Option<PathBuf> {
        self.last_used.lock().ok().and_then(|p| p.clone())
    }

    pub fn set_last_used(&self, folder: Option<PathBuf>) {
        if let Ok(mut last) = self.last_used.lock() {
            *last = folder;
        }
    }

    /// The folder the last file made from the document at `root` went to.
    pub fn made_in(&self, root: &Path) -> Option<PathBuf> {
        self.made_in.lock().ok()?.get(root).cloned()
    }

    pub fn set_made_in(&self, root: PathBuf, folder: PathBuf) {
        if let Ok(mut made_in) = self.made_in.lock() {
            made_in.insert(root, folder);
        }
    }

    /// Remembers what was made, so that it can be opened.
    pub fn note_made(&self, paths: &[PathBuf]) {
        if let Ok(mut made) = self.made.lock() {
            made.extend(paths.iter().cloned());
        }
    }

    /// Whether `path` was made since Quoin started, or is the folder of
    /// something that was.
    pub fn is_made(&self, path: &Path) -> bool {
        self.made
            .lock()
            .is_ok_and(|made| made.iter().any(|m| m == path || m.parent() == Some(path)))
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

/// Takes one off the list, which is not there under that name any more.
pub fn forget_recent<R: Runtime>(app: &AppHandle<R>, path: &Path) {
    keep_recent(app, |p| p != path);
}

pub fn clear_recent<R: Runtime>(app: &AppHandle<R>) {
    keep_recent(app, |_| false);
}

fn keep_recent<R: Runtime>(app: &AppHandle<R>, keeps: impl Fn(&Path) -> bool) {
    let files = app.state::<Files>();
    let mut recent = files.recent.lock().unwrap_or_else(|p| p.into_inner());
    recent.paths.retain(|p| keeps(p));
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
        .filter(|p| {
            p.is_dir()
                || p.is_file()
                    && (p.extension().is_some_and(|e| e == "typ") || crate::parcel::is_parcel(p))
        })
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
    window: WebviewWindow<R>,
    title: Option<String>,
    name: Option<String>,
    filters: Option<Vec<Filter>>,
) -> Option<PathBuf> {
    let filters = filters.unwrap_or_default();
    let title = title.unwrap_or_else(|| "Save".into());
    let path = dialogs::ask(&window, Pick::Save, Start::Made, &title, |mut dialog| {
        if let Some(name) = &name {
            dialog = dialog.set_file_name(name);
        }
        for f in &filters {
            let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter(&f.name, &exts);
        }
        dialog
    })
    .await?;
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

/// The kinds of file a document takes in, each into its own folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    /// Tables and values for live data (#27).
    Data,
    /// Pictures Typst can place (#121).
    Picture,
    /// A PDF whose pages go in (#531).
    Papers,
    /// References to cite from (#187).
    Bibliography,
}

impl FileKind {
    fn folder(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Picture | Self::Papers => "assets",
            // Beside the text, where a reference manager would put it.
            Self::Bibliography => "",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Data => "Add a data file",
            Self::Picture => "Add a picture",
            Self::Papers => "Add the pages of a PDF",
            Self::Bibliography => "Add a bibliography",
        }
    }

    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Data => ("CSV and JSON", &["csv", "tsv", "json"]),
            Self::Picture => (
                "Pictures",
                &["png", "jpg", "jpeg", "gif", "svg", "webp", "pdf"],
            ),
            Self::Papers => ("PDF", &["pdf"]),
            Self::Bibliography => ("Bibliographies", &["bib", "yml", "yaml"]),
        }
    }
}

/// A file brought into a document's folder.
#[derive(Debug)]
pub struct Kept {
    /// Its path there, with forward slashes.
    pub path: String,
    /// Whether it was written now, and not there already.
    pub new: bool,
}

/// Brings `source` into the document folder `root`, in `folder`, and
/// answers its path there with forward slashes. A file already in the
/// folder stays where it is, and nothing is ever written over: a second
/// `a.csv` with other contents becomes `a-2.csv`.
pub fn copy_in(root: &Path, source: &Path, folder: &str) -> Result<Kept, String> {
    let full = |p: &Path| fs::canonicalize(p).map_err(crate::words::words);
    let (root, source) = (full(root)?, full(source)?);
    let bytes = fs::read(&source).map_err(crate::words::words)?;
    let name = Path::new(source.file_name().unwrap_or_default());
    is_picture(name, &bytes)?;
    let relative = |p: &Path| {
        p.strip_prefix(&root).ok().map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
    };
    if let Some(inside) = relative(&source) {
        return Ok(Kept {
            path: inside,
            new: false,
        });
    }
    keep_in(&root, folder, name, &bytes)
}

/// The endings of the pictures that are made of dots.
const DOTS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// Stops a file that is called a picture and is not one that Typst reads, such
/// as a photo from a phone that somebody has only named `.jpg`. With one in it
/// the document has no pages at all.
fn is_picture(name: &Path, bytes: &[u8]) -> Result<(), String> {
    let ending = name.extension().unwrap_or_default().to_string_lossy();
    if DOTS.contains(&ending.to_lowercase().as_str()) && quoin_compile::ending(bytes).is_none() {
        let name = name.display();
        return Err(format!("{name} is not a picture Quoin can place."));
    }
    Ok(())
}

/// The ending that a file called `ending` is to have. A picture gets that of
/// what is in it: Typst goes by the name, and many a JPEG is called `.png`
/// (issue #580).
fn true_ending(ending: String, bytes: &[u8]) -> String {
    let named = match ending.to_lowercase().as_str() {
        "jpeg" => "jpg",
        "svg" => "svg",
        dots if DOTS.contains(&dots) => dots,
        _ => return ending,
    }
    .to_string();
    match quoin_compile::ending(bytes) {
        Some(is) if is != named => is.to_string(),
        _ => ending,
    }
}

/// Writes `bytes` in `folder` of the document folder `root` as `name`, or
/// the next free name like it, and answers the path there. An empty
/// `folder` is the document folder itself.
pub(crate) fn keep_in(
    root: &Path,
    folder: &str,
    name: &Path,
    bytes: &[u8],
) -> Result<Kept, String> {
    let text = |part: Option<&std::ffi::OsStr>| {
        part.map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let stem = text(name.file_stem());
    // Hidden files are left out of a document's file list.
    let stem = match stem.trim_start_matches('.') {
        "" if folder.is_empty() => "file".to_string(),
        "" => folder.to_string(),
        stem => stem.to_string(),
    };
    let extension = match true_ending(text(name.extension()), bytes) {
        e if e.is_empty() => e,
        e => format!(".{e}"),
    };
    let dir = root.join(folder);
    crate::words::there(root).map_err(crate::words::words)?;
    fs::create_dir_all(&dir).map_err(crate::words::words)?;
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{stem}{extension}")
        } else {
            format!("{stem}-{n}{extension}")
        };
        let target = dir.join(&file);
        let answer = if folder.is_empty() {
            file
        } else {
            format!("{folder}/{file}")
        };
        if target.exists() {
            // The same file brought in twice is one file.
            if fs::read(&target).is_ok_and(|b| b == bytes) {
                return Ok(Kept {
                    path: answer,
                    new: false,
                });
            }
            continue;
        }
        crate::document::write_atomic(&target, bytes).map_err(crate::words::words)?;
        return Ok(Kept {
            path: answer,
            new: true,
        });
    }
    Err(format!("There are too many files called {stem} already."))
}

/// Asks for a file of `kind` and brings it into the open document. Answers
/// its path in the folder, or nothing if cancelled. The page never names
/// the file: only the dialog does.
#[tauri::command]
pub async fn add_file<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    kind: FileKind,
) -> Result<Option<String>, String> {
    let open = documents.get(window.label())?;
    let (name, extensions) = kind.filter();
    let Some(source) = dialogs::ask(
        &window,
        Pick::File,
        Start::LastUsed,
        kind.title(),
        |dialog| dialog.add_filter(name, extensions),
    )
    .await
    else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        bring(&mut open, |root| copy_in(root, &source, kind.folder())).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Asks for one or more pictures and brings them into the open document (issue
/// #514). Answers their paths in the folder, which are none if cancelled.
#[tauri::command]
pub async fn add_pictures<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
) -> Result<Vec<String>, String> {
    let open = documents.get(window.label())?;
    let kind = FileKind::Picture;
    let (name, extensions) = kind.filter();
    let chosen = dialogs::ask_all(
        &window,
        Pick::Files,
        Start::LastUsed,
        "Add pictures",
        |dialog| dialog.add_filter(name, extensions),
    )
    .await;
    let most = quoin_source::MOST_PICTURES;
    if chosen.len() > most {
        return Err(format!("Quoin adds up to {most} at a time."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        bring_all(&mut open, &chosen, kind.folder())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Brings all of `sources` into `folder`, or none of them.
fn bring_all(open: &mut Open, sources: &[PathBuf], folder: &str) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    for source in sources {
        match bring(open, |root| copy_in(root, source, folder)) {
            Ok(path) => paths.push(path),
            Err(why) => {
                for path in &paths {
                    take_back(open, path)?;
                }
                return Err(why);
            }
        }
    }
    Ok(paths)
}

/// `name` as a file name. A name is all it may be: anything that leads to
/// another folder is refused.
pub(crate) fn plain_name(name: &str) -> Result<&Path, String> {
    let path = Path::new(name);
    let plain = path.file_name().is_some_and(|f| f == path.as_os_str())
        && !name.contains(['/', '\\', ':', '\0']);
    if plain {
        Ok(path)
    } else {
        Err("That file has a name Quoin cannot use.".into())
    }
}

/// The file name in `name`, when a file of `kind` may be called that.
fn dropped_name(kind: FileKind, name: &str) -> Result<&Path, String> {
    let path = plain_name(name)?;
    let (_, extensions) = kind.filter();
    let known = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e.to_ascii_lowercase().as_str()));
    if !known {
        return Err(match kind {
            FileKind::Data => format!("{name} is not a CSV or JSON file."),
            FileKind::Picture => format!("{name} is not a picture Quoin can place."),
            FileKind::Papers => format!("{name} is not a PDF."),
            FileKind::Bibliography => format!("{name} is not a .bib or .yml bibliography."),
        });
    }
    Ok(path)
}

/// A percent-encoded header of a request that has a file as its body.
pub(crate) fn header(request: &tauri::ipc::Request<'_>, name: &str) -> Result<String, String> {
    let value = request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("The {name} header is missing."))?;
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .map(std::borrow::Cow::into_owned)
        .map_err(|e| e.to_string())
}

/// The file in the body of a request.
pub(crate) fn contents(request: &tauri::ipc::Request<'_>) -> Result<Vec<u8>, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        tauri::ipc::InvokeBody::Json(_) => Err("The file’s contents are missing.".into()),
    }
}

/// Brings a file dropped on the window into the open document. The page has
/// what is in the file but not where it came from, so the bytes come as the
/// body, with the kind and the name (percent-encoded) in the headers.
#[tauri::command]
pub async fn add_dropped_file<R: Runtime>(
    window: tauri::WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let kind: FileKind = serde_json::from_value(header(&request, "x-quoin-kind")?.into())
        .map_err(|e| e.to_string())?;
    let name = header(&request, "x-quoin-name")?;
    let bytes = contents(&request)?;
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let name = dropped_name(kind, &name)?;
        is_picture(name, &bytes)?;
        let mut open = open.lock().map_err(|e| e.to_string())?;
        bring(&mut open, |root| keep_in(root, kind.folder(), name, &bytes))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Copies a file into the open document with `copy`, and remembers whether
/// it is one that was not there before.
pub(crate) fn bring(
    open: &mut Open,
    copy: impl FnOnce(&Path) -> Result<Kept, String>,
) -> Result<String, String> {
    let Kept { path, new } = copy(&open.location.root)?;
    if new {
        open.fresh.insert(path.clone());
    } else {
        open.fresh.remove(&path);
    }
    open.compiler.refresh();
    Ok(path)
}

/// Takes `path` out of the folder again, when Quoin has just copied it there
/// and nothing in the document names it (#219). Any other file stays.
fn take_back(open: &mut Open, path: &str) -> Result<bool, String> {
    if !open.fresh.remove(path) {
        return Ok(false);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    // In a Typst string, a quotation mark in the name is written otherwise.
    let names = |source: &str| {
        source.contains(name)
            || quoin_source::strings_in(source)
                .iter()
                .any(|s| s.contains(name))
    };
    let used = open.editors.values().any(|e| names(e.source()))
        || crate::document::list_files(&open.location.root)
            .iter()
            .filter(|f| f.ends_with(".typ"))
            .any(|f| open.compiler.source(f).is_none_or(|s| names(&s)));
    if used {
        return Ok(false);
    }
    let gone = open.location.root.join(path);
    fs::remove_file(&gone).map_err(crate::words::words)?;
    // Its folder was made for it, if it holds nothing else (#274).
    if let Some(folder) = gone.parent().filter(|f| *f != open.location.root) {
        let _ = fs::remove_dir(folder);
    }
    open.compiler.refresh();
    Ok(true)
}

/// Takes a file that was just added out of the folder, for someone who then
/// chose Cancel. Answers whether it went.
#[tauri::command]
pub async fn take_back_file<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    path: String,
) -> Result<bool, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut open = open.lock().map_err(|e| e.to_string())?;
        take_back(&mut open, &path)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The most a picture may weigh to be shown in the writing. The pages show
/// it whatever its size.
const MOST_SHOWN: usize = 50 * 1024 * 1024;

/// The picture that `file` places from `path`, for the writing view (#169).
#[tauri::command]
pub async fn picture<R: Runtime>(
    window: tauri::WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
) -> Result<tauri::ipc::Response, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let open = open.lock().map_err(|e| e.to_string())?;
        let bytes = open
            .compiler
            .picture_beside(&file, &path)
            .ok_or_else(|| format!("There is no picture at {path}."))?;
        if bytes.len() > MOST_SHOWN {
            return Err(format!(
                "{path} is too large to show here. The pages show it."
            ));
        }
        Ok(tauri::ipc::Response::new(bytes.to_vec()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// How wide and high each page of the PDF is that `file` names as `path`, in
/// points (#531).
#[tauri::command]
pub async fn pdf_pages<R: Runtime>(
    window: tauri::WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
) -> Result<Vec<(f32, f32)>, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || pdf_pages::pages_of(pdf(&open, &file, &path)?))
        .await
        .map_err(|e| e.to_string())?
}

/// How many dots the longer side of a page has in the writing, where it is
/// drawn small, and where it is as wide as the words.
const SMALL: u32 = 440;
const LARGE: u32 = 1600;

/// A picture of page `page` of that PDF, counted from 1.
#[tauri::command]
pub async fn pdf_page<R: Runtime>(
    window: tauri::WebviewWindow<R>,
    documents: tauri::State<'_, crate::document::Documents>,
    file: String,
    path: String,
    page: usize,
    small: bool,
) -> Result<tauri::ipc::Response, String> {
    let open = documents.get(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let dots = if small { SMALL } else { LARGE };
        pdf_pages::picture_of_page(pdf(&open, &file, &path)?, page, dots)
            .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What is in the PDF that `file` names as `path`. The document is free again
/// while its pages are drawn.
fn pdf(open: &Mutex<Open>, file: &str, path: &str) -> Result<Vec<u8>, String> {
    let open = open.lock().map_err(|e| e.to_string())?;
    let bytes = open.compiler.picture_beside(file, path);
    let bytes = bytes.ok_or_else(|| format!("There is no PDF at {path}."))?;
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_decided_against_leaves_the_folder_and_no_other_does() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::write(root.join("main.typ"), "Words.\n").unwrap();
        fs::create_dir(root.join("assets")).unwrap();
        fs::write(root.join("assets/mine.png"), "mine").unwrap();
        let mut open = Open::for_test(root);
        let add = |open: &mut Open, name: &str, bytes: &str| {
            bring(open, |root| {
                keep_in(root, "assets", Path::new(name), bytes.as_bytes())
            })
            .unwrap()
        };
        let there = |path: &str| root.join(path).exists();

        let new = add(&mut open, "new.png", "new");
        assert!(there(&new));
        assert_eq!(take_back(&mut open, &new), Ok(true));
        assert!(!there(&new) && there("assets/mine.png"));
        // A folder made for it goes with it (#274).
        let lone = bring(&mut open, |root| {
            keep_in(root, "data", Path::new("a.csv"), b"a,b")
        });
        assert_eq!(take_back(&mut open, &lone.unwrap()), Ok(true));
        assert!(!there("data") && there("main.typ"));

        // One that was there, brought in again or only named, stays.
        assert_eq!(add(&mut open, "mine.png", "mine"), "assets/mine.png");
        fs::create_dir(root.join("pictures")).unwrap();
        let elsewhere = root.join("pictures/quay.png");
        fs::write(&elsewhere, include_bytes!("../icons/32x32.png")).unwrap();
        let chosen = bring(&mut open, |root| copy_in(root, &elsewhere, "assets"));
        assert_eq!(chosen.as_deref(), Ok("pictures/quay.png"));
        for path in [
            "assets/mine.png",
            "pictures/quay.png",
            "main.typ",
            "../main.typ",
        ] {
            assert_eq!(take_back(&mut open, path), Ok(false), "{path}");
        }
        assert!(elsewhere.exists() && there("assets/mine.png") && there("main.typ"));

        // So does one the writing uses, saved or not.
        let used = add(&mut open, "used.png", "used");
        open.compiler
            .set_source("main.typ", "#image(\"/assets/used.png\")\n")
            .unwrap();
        assert_eq!(take_back(&mut open, &used), Ok(false));
        assert!(there(&used));
        #[cfg(unix)]
        {
            let used = add(&mut open, "the \"big\" crane.png", "used");
            open.compiler
                .set_source(
                    "main.typ",
                    "#image(\"/assets/the \\\"big\\\" crane.png\")\n",
                )
                .unwrap();
            assert_eq!(take_back(&mut open, &used), Ok(false));
            assert!(there(&used));
        }
    }

    /// Issue #580: Word's pictures, and many from the web, are not what
    /// their names say, and Typst goes by the name.
    #[test]
    fn a_picture_is_named_for_what_is_in_it() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("doc");
        fs::create_dir(&root).unwrap();
        let png = include_bytes!("../icons/32x32.png");
        let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0";
        let keep = |name: &str, bytes: &[u8]| {
            let kept = keep_in(&root, "assets", Path::new(name), bytes);
            kept.unwrap().path
        };
        assert_eq!(keep("picture.png", jpeg), "assets/picture.jpg");
        assert_eq!(keep("picture.png", png), "assets/picture.png");
        assert_eq!(keep("the quay 2.1.jpg", png), "assets/the quay 2.1.png");
        assert_eq!(keep("Photo.JPG", jpeg), "assets/Photo.JPG");
        assert_eq!(keep("photo.jpeg", jpeg), "assets/photo.jpeg");
        assert_eq!(keep("drawing.png", b"<svg/>"), "assets/drawing.svg");
        assert_eq!(keep("figures.csv", png), "assets/figures.csv");

        let chosen = |name: &str, bytes: &[u8]| {
            let from = base.path().join(name);
            fs::write(&from, bytes).unwrap();
            copy_in(&root, &from, "assets").map(|kept| kept.path)
        };
        assert_eq!(chosen("a.gif", png), Ok("assets/a.png".into()));
        // Nothing that Typst cannot read comes in under a picture's name.
        assert_eq!(
            chosen("phone.jpg", b"\0\0\0\x18ftypheic"),
            Err("phone.jpg is not a picture Quoin can place.".into())
        );
        assert!(chosen("figures.csv", b"a,b").is_ok());
    }

    #[test]
    fn a_dropped_file_has_a_plain_name_of_its_kind() {
        let ok = |k, n| dropped_name(k, n).is_ok();
        assert!(ok(FileKind::Picture, "Cat photo.JPG"));
        assert!(ok(FileKind::Data, "a.csv"));
        assert!(ok(FileKind::Bibliography, "My refs.BIB"));
        assert!(!ok(FileKind::Bibliography, "refs.csv"));
        for name in [
            "a.csv", "a", ".png", "", "..", "../a.png", "b/a.png", "b\\a.png", "C:a.png", "/a.png",
        ] {
            assert!(!ok(FileKind::Picture, name), "{name}");
        }
    }

    #[test]
    fn a_file_brought_in_never_replaces_another() {
        let base = std::env::temp_dir().join(format!("quoin-copy-in-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&base);
        let root = base.join("doc");
        fs::create_dir_all(root.join("chapters")).unwrap();
        let from = |name: &str, text: &str| {
            let p = base.join(name);
            fs::write(&p, text).unwrap();
            p
        };
        let a = from("a.csv", "one");
        assert_eq!(copy_in(&root, &a, "data").unwrap().path, "data/a.csv");
        assert_eq!(copy_in(&root, &a, "data").unwrap().path, "data/a.csv");
        let a = from("a.csv", "two");
        assert_eq!(copy_in(&root, &a, "data").unwrap().path, "data/a-2.csv");
        assert_eq!(fs::read_to_string(root.join("data/a.csv")).unwrap(), "one");
        let hidden = from(".secret.csv", "x");
        assert_eq!(
            copy_in(&root, &hidden, "data").unwrap().path,
            "data/secret.csv"
        );
        // One already in the folder is used where it is.
        fs::write(root.join("chapters/b.csv"), "b").unwrap();
        let b = root.join("chapters/../chapters/b.csv");
        assert_eq!(copy_in(&root, &b, "data").unwrap().path, "chapters/b.csv");
        assert!(copy_in(&root, &base.join("gone.csv"), "data").is_err());
        // A bibliography goes beside the text.
        let refs = |text: &[u8]| {
            keep_in(&root, "", Path::new("refs.bib"), text)
                .unwrap()
                .path
        };
        assert_eq!(refs(b"one"), "refs.bib");
        assert_eq!(refs(b"two"), "refs-2.bib");
        assert_eq!(refs(b"one"), "refs.bib");
        let _ = fs::remove_dir_all(&base);
    }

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
