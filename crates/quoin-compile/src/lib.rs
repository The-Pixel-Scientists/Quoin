//! Quoin's compiler: Typst built into the app.
//!
//! A [`Compiler`] holds one open document folder. The interface sends the
//! text it is editing with [`Compiler::set_source`] before it is saved, and
//! [`Compiler::compile`] draws the pages as SVG. Typst remembers what it
//! worked out last time, so a compile after a small edit takes milliseconds.
//! Pages the interface already holds come back as a hash without their SVG,
//! so only changed pages cross to the web view.
//!
//! Nothing here touches the network. Packages are read from the folders
//! where Typst keeps them on this computer; a package that is not there is
//! reported as an error in the document, like any other.

mod across;
mod behind;
pub mod bibliography;
mod booklet;
mod boxes;
mod caret;
pub mod check;
mod colours;
pub mod copies;
pub mod crop;
pub mod data;
mod docx;
mod docx_cites;
mod docx_contents;
mod docx_edges;
mod docx_fonts;
mod docx_language;
mod docx_lists;
mod docx_numbers;
mod docx_sides;
mod docx_sizes;
mod docx_tables;
mod dom;
mod drawn;
mod dress;
mod endings;
mod epub;
mod equation_numbers;
pub mod equations;
mod fewer;
pub mod frames;
mod front;
mod gaps;
mod index;
mod inside_out;
mod labels;
mod laid_out;
mod latex;
mod latex_cites;
mod latex_edges;
mod latex_maths;
mod latex_numbers;
mod latex_scripts;
mod latex_tables;
mod letterhead;
mod lighter;
mod links;
mod look;
mod lost;
mod math_lines;
mod maths;
mod nowhere;
mod numbers;
mod own_styles;
pub mod page_pictures;
mod page_refs;
mod panels;
mod pdf_comments;
pub mod pdf_pages;
mod pdf_update;
mod pptx;
mod print;
mod references;
mod remarks;
pub use endings::ending;
pub use lost::Fix;
pub use references::{Beside, Contents, ContentsLine, Numbered, Printed};
pub use remarks::{Remark, Said};
mod rows;
mod rules;
mod sizes;
mod smaller;
pub mod sources;
mod spaces;
mod stories;
mod table_look;
mod turns;
mod web;
mod web_look;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use typst::diag::{
    FileError, FileResult, PackageError, Severity, SourceDiagnostic, SourceResult, Warned,
};
use typst::foundations::{Bytes, Datetime, Dict, Duration, Value};
use typst::introspection::PagedPosition;
use typst::layout::{Abs, Frame, FrameItem, Point};
pub use typst::syntax::package::PackageSpec;
use typst::syntax::{DiagSpan, FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Feature, Library, LibraryExt, World, WorldExt};
use typst_ide::{IdeWorld, Jump};
use typst_kit::datetime::Time;
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{self, FontPath, FontStore};
use typst_layout::PagedDocument;

/// The file a new document folder starts from, and the one opened when a
/// folder is given without naming a file.
pub const MAIN_FILE: &str = "main.typ";

/// A document that could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Nothing is there.
    Gone(PathBuf),
    /// It is not a folder.
    NotAFolder(PathBuf),
    /// The main file is missing, or lies outside the folder.
    NoMainFile(PathBuf),
    /// A folder with no Typst file in it at all.
    NoTypstFiles(PathBuf),
    /// A folder with several Typst files and no `main.typ` or `quoin.toml`
    /// to say which one the document starts from.
    WhichMain(PathBuf),
    /// `quoin.toml` could not be read: its path and what is wrong.
    Settings(PathBuf, String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone(p) => write!(
                f,
                "{} is not there any more. It may have been moved, renamed or deleted, or be on a drive that is not connected",
                p.display()
            ),
            Self::NotAFolder(p) => write!(f, "{} is not a folder", p.display()),
            Self::NoMainFile(p) => write!(f, "{} is not a Typst file in the folder", p.display()),
            Self::NoTypstFiles(p) => write!(
                f,
                "{} has no Typst files, so there is nothing to open. Choose New Document to start one there",
                p.display()
            ),
            Self::WhichMain(p) => write!(
                f,
                "{} has several Typst files and none is main.typ. Open the one the document starts from",
                p.display()
            ),
            Self::Settings(p, why) => write!(f, "{} could not be read: {why}", p.display()),
        }
    }
}

impl std::error::Error for OpenError {}

/// The settings file at the top of a document folder.
pub const SETTINGS_FILE: &str = "quoin.toml";

/// What `quoin.toml` says about the document. Every key is optional, and
/// tables other tools use (such as `[editor]`) are left to them.
///
/// ```toml
/// main = "thesis.typ"            # the file Typst starts from
/// fonts = ["fonts", "brand/type"] # folders of fonts, inside the document
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Settings {
    pub main: Option<String>,
    pub fonts: Option<Vec<String>>,
}

impl Settings {
    /// Reads the folder's `quoin.toml`; a folder without one has defaults.
    pub fn read(root: &Path) -> Result<Self, OpenError> {
        let path = root.join(SETTINGS_FILE);
        let Ok(text) = read_text(root, SETTINGS_FILE) else {
            return Ok(Self::default());
        };
        let settings: Self = toml::from_str(&text)
            .map_err(|e| OpenError::Settings(path.clone(), e.message().to_string()))?;
        for named in settings.main.iter().chain(settings.fonts.iter().flatten()) {
            if !inside_folder(named) {
                return Err(OpenError::Settings(
                    path,
                    format!("`{named}` must be a path inside the document's folder"),
                ));
            }
        }
        Ok(settings)
    }

    /// The main file, relative to the folder.
    pub fn main_file(&self) -> &str {
        self.main.as_deref().unwrap_or(MAIN_FILE)
    }

    /// Font folders, relative to the folder.
    pub fn font_folders(&self) -> Vec<String> {
        self.fonts.clone().unwrap_or_else(|| vec!["fonts".into()])
    }
}

/// `words` with a capital and a full stop.
fn sentence(words: &str) -> String {
    let mut letters = words.trim().trim_end_matches('.').chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

/// A relative path that stays inside the folder: no root, drive or `..`.
fn inside_folder(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty()
        && p.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

/// What a document is made of, for sending it to somebody (issue #279).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MadeOf {
    /// The files in its folder that it reads, sorted.
    pub files: Vec<String>,
    /// Fonts it prints that are on this computer only.
    pub fonts: Vec<String>,
    /// Packages it uses that are on this computer only.
    pub packages: Vec<String>,
}

/// Where a document lives: its folder, and the file Typst starts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub root: PathBuf,
    /// The main file, relative to `root`, with forward slashes.
    pub main: String,
}

impl Location {
    /// What is wrong with the document's `quoin.toml`, if it was left aside
    /// to open the document.
    pub fn trouble(&self) -> Option<String> {
        match Settings::read(&self.root) {
            Err(OpenError::Settings(_, why)) => Some(format!(
                "{SETTINGS_FILE} in the document’s folder is damaged, so the document opened without its settings. {}",
                sentence(&why)
            )),
            Ok(Settings {
                main: Some(main), ..
            }) if !self.root.join(&main).is_file() => Some(format!(
                "{SETTINGS_FILE} says that the document starts from {main}, which is not there. It opened from {} instead.",
                self.main
            )),
            _ => None,
        }
    }

    /// Works out the folder and main file from what someone opened: a
    /// folder (the main file its `quoin.toml` names, or `main.typ`) or a
    /// `.typ` file (its own folder). A file inside a folder that has
    /// `quoin.toml` further up opens that folder instead, so opening a
    /// chapter opens the whole document.
    pub fn find(opened: &Path) -> Result<Self, OpenError> {
        if opened.is_dir() {
            // A damaged quoin.toml, or one that names a file which has gone,
            // is no reason to keep someone from their writing: `trouble`
            // says what is wrong with it.
            let settings = Settings::read(opened);
            let named = settings.as_ref().ok().and_then(|s| s.main.clone());
            let mut main = named
                .clone()
                .filter(|m| opened.join(m).is_file())
                .unwrap_or_else(|| MAIN_FILE.into());
            if !opened.join(&main).is_file() {
                // No main.typ and no quoin.toml naming one: a folder with a
                // single Typst file starts from that file.
                if let Some(named) = named {
                    return Err(OpenError::NoMainFile(opened.join(named)));
                }
                settings?;
                let typst: Vec<String> = std::fs::read_dir(opened)
                    .map_err(|_| OpenError::NotAFolder(opened.to_path_buf()))?
                    .filter_map(|e| {
                        let path = e.ok()?.path();
                        (path.is_file() && path.extension()? == "typ")
                            .then(|| path.file_name()?.to_str().map(str::to_owned))?
                    })
                    .collect();
                match typst.as_slice() {
                    [] => return Err(OpenError::NoTypstFiles(opened.to_path_buf())),
                    [only] => main = only.clone(),
                    _ => return Err(OpenError::WhichMain(opened.to_path_buf())),
                }
            }
            if !opened.join(&main).is_file() {
                return Err(OpenError::NoMainFile(opened.join(main)));
            }
            return Ok(Self {
                root: opened.to_path_buf(),
                main,
            });
        }
        if !opened.exists() {
            return Err(OpenError::Gone(opened.to_path_buf()));
        }
        if !opened.is_file() || opened.extension().is_none_or(|e| e != "typ") {
            return Err(OpenError::NoMainFile(opened.to_path_buf()));
        }
        let own = opened.parent().unwrap_or(Path::new("."));
        for dir in own.ancestors() {
            if dir.join(SETTINGS_FILE).is_file() {
                let main = Settings::read(dir)
                    .unwrap_or_default()
                    .main_file()
                    .to_string();
                if dir.join(&main).is_file() {
                    return Ok(Self {
                        root: dir.to_path_buf(),
                        main,
                    });
                }
            }
        }
        let name = opened
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| MAIN_FILE.into());
        Ok(Self {
            root: own.to_path_buf(),
            main: name,
        })
    }
}

/// One drawn page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageOut {
    /// Changes whenever anything on the page changes.
    pub hash: String,
    /// Size in points.
    pub width: f64,
    pub height: f64,
    /// Left out when the caller already holds a page with this hash.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
}

/// A problem Typst found.
/// What to export as.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportFormat {
    /// A PDF, tagged for accessibility, perhaps to a standard.
    Pdf {
        #[serde(default)]
        standard: Option<PdfKind>,
    },
    /// A PDF for a print shop, with crop marks.
    Print,
    /// A PDF to print on both sides and fold down the middle.
    Booklet,
    /// A PDF of labels or cards, several on a sheet, that starts at the label
    /// `first` of the first one, counted from 1.
    Labels { first: usize },
    /// One PNG picture per page, at `ppi` pixels per inch.
    Png { ppi: u32 },
    /// One SVG picture per page.
    Svg,
    /// One web page, from Typst's HTML writer. Pictures are written into
    /// the page, so it stands alone.
    Html,
    /// A Word document, written from the same HTML: Word lays out the
    /// text with its own named styles.
    Docx,
    /// LaTeX that any TeX can build: a .zip of `main.tex` and its
    /// pictures, ready for Overleaf.
    Latex,
    /// An EPUB 3 book, for reading apps that lay out the text themselves.
    Epub,
    /// PowerPoint slides, one for each heading of the first two levels.
    Pptx,
}

/// The PDF standards Quoin offers.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum PdfKind {
    /// PDF/A-2b, for keeping.
    #[serde(rename = "a-2b")]
    A2b,
    /// PDF/A-3b, for keeping with files attached.
    #[serde(rename = "a-3b")]
    A3b,
    /// PDF/A-4, the newest archive standard.
    #[serde(rename = "a-4")]
    A4,
    /// PDF/UA-1, for readers who use assistive technology.
    #[serde(rename = "ua-1")]
    Ua1,
}

impl PdfKind {
    fn typst(self) -> typst_pdf::PdfStandard {
        match self {
            Self::A2b => typst_pdf::PdfStandard::A_2b,
            Self::A3b => typst_pdf::PdfStandard::A_3b,
            Self::A4 => typst_pdf::PdfStandard::A_4,
            Self::Ua1 => typst_pdf::PdfStandard::Ua_1,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: Level,
    pub message: String,
    /// The file, relative to the document folder, or a package path such
    /// as `@preview/name:1.0.0/lib.typ`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Byte range in that file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    /// The package of Typst Universe, such as `@preview/cetz:0.4.0`, that
    /// is not on this computer (#190).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// What Quoin can do about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

/// What Typst says when a package is not in its folders, up to the name.
const NO_PACKAGE: &str = "package not found (searched for ";

/// How Typst's warning of a missing font starts.
const NO_FONT: &str = "unknown font family: ";

/// A font's name as people write it: Typst has it in lower case.
fn font_name(lower: &str) -> String {
    let words = lower.split(' ').map(|word| {
        // Such as the UI of Segoe UI and the MT of Gill Sans MT.
        if word.len() <= 2 {
            return word.to_uppercase();
        }
        let mut letters = word.chars();
        letters
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(letters)
            .collect()
    });
    words.collect::<Vec<_>>().join(" ")
}

/// What the fonts of one family start with, such as "aptos" of "aptos display".
fn family(lower: &str) -> &str {
    lower.split(' ').next().unwrap_or(lower)
}

/// Every new Word document asks for Aptos, which Word fetches for itself.
pub const APTOS: &str = "Word keeps its own copy, which other apps cannot see. Microsoft has the same font to download free. Install that, then start Quoin again.";

/// That the fonts `names` are missing.
fn not_here(names: &[String]) -> String {
    let (last, others) = names.split_last().expect("there is one at least");
    if others.is_empty() {
        return format!("The font {last} is not on this computer, so another stands in.");
    }
    format!(
        "The fonts {} and {last} are not on this computer, so another stands in.",
        others.join(", ")
    )
}

/// The package of Typst Universe that `message` says is missing. Packages
/// of any other namespace are only ever on the computer.
fn missing_package(message: &str) -> Option<String> {
    let name = message.strip_prefix(NO_PACKAGE)?.strip_suffix(')')?;
    let spec: PackageSpec = name.parse().ok()?;
    (spec.namespace == UNIVERSE).then(|| spec.to_string())
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
}

/// What one compile produced.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compiled {
    /// Every page in order, or nothing when the document has errors; the
    /// interface then keeps showing the last good pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<Vec<PageOut>>,
    pub diagnostics: Vec<Diagnostic>,
    /// How long the compile and drawing took.
    pub millis: f64,
}

/// Where a click on a page leads (issue #13).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Target {
    /// A byte offset in a file of the document, relative to its folder.
    Source { file: String, offset: usize },
    /// A link to somewhere outside the document.
    Url { url: String },
    /// Another place in the document, such as a cross-reference's target.
    Page { page: usize, x: f64, y: f64 },
    /// One of the template's empty slots, which the preview shows as a box
    /// linking to [`SLOT_LINK`] and its name (issue #31).
    Slot { name: String },
}

/// What the link on an empty slot in the preview starts with.
pub const SLOT_LINK: &str = "quoin:slot/";

/// A point on a page: the page from 0, and points from its top left.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PagePoint {
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

impl From<PagedPosition> for PagePoint {
    fn from(p: PagedPosition) -> Self {
        Self {
            page: p.page.get() - 1,
            x: p.point.x.to_pt(),
            y: p.point.y.to_pt(),
        }
    }
}

/// A font family a document can use.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FontFamily {
    pub name: String,
    pub from: FontHome,
}

/// Where a font comes from, which says who else has it.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FontHome {
    /// Comes with Quoin, so it is on every computer Quoin is on.
    Quoin,
    /// In the document's folder, so it goes wherever the document goes.
    Document,
    /// On this computer only.
    Computer,
}

/// How many compiles what Typst has worked out is kept for without being
/// used. Typst's own `watch` has 10. In a report of 115 pages each one more
/// was 150 MB, and 3 were as quick as 10. With 1, a letter now and then took
/// three times as long.
const KEPT: usize = 3;

/// Whether Typst has something called `name`, such as `quote`.
pub fn is_typsts(name: &str) -> bool {
    Library::default().global.scope().get(name).is_some()
}

/// One open document.
pub struct Compiler {
    world: QuoinWorld,
    /// The last document that compiled, for jumps between page and source.
    last: Option<PagedDocument>,
    /// The row the pages are for, in a document with a copy for each.
    row: usize,
    /// How often something it is made of has changed.
    changes: u64,
    /// The same, when its pages were last set.
    set: Option<u64>,
}

/// A document whose pages are to be set. It has all that Typst reads, as it
/// was.
pub struct Started {
    world: QuoinWorld,
    changes: u64,
    /// Whether these pages have been set before.
    again: bool,
}

/// What came of setting the pages of a [`Started`] document.
pub struct Finished {
    compiled: Compiled,
    document: Option<PagedDocument>,
    nowhere: nowhere::Nowhere,
    changes: u64,
}

impl Started {
    /// Sets the pages and draws them. Those whose hash is in `known` come
    /// without their SVG.
    pub fn finish(mut self, known: &HashSet<String>) -> Finished {
        let started = Instant::now();
        let warned = self.world.typeset(self.again);
        let mut diagnostics = self.world.warnings(&warned.warnings);
        let (pages, document) = match warned.output {
            Ok(document) => {
                diagnostics.splice(0..0, self.world.nowhere.said(&document, &self.world));
                diagnostics.extend(lost::lost(&document, &self.world));
                (Some(draw(&document, known)), Some(document))
            }
            Err(errors) => {
                diagnostics.splice(0..0, errors.iter().map(|d| self.world.diagnostic(d)));
                (None, None)
            }
        };
        Finished {
            compiled: Compiled {
                pages,
                diagnostics,
                millis: started.elapsed().as_secs_f64() * 1000.0,
            },
            document,
            nowhere: self.world.nowhere,
            changes: self.changes,
        }
    }
}

impl Compiler {
    /// Opens a document folder. Scans fonts, so takes a moment; open once
    /// and keep it.
    pub fn open(location: &Location) -> Result<Self, OpenError> {
        if !location.root.is_dir() {
            return Err(OpenError::NotAFolder(location.root.clone()));
        }
        let main_path = location.root.join(&location.main);
        let vpath = VirtualPath::new(&location.main)
            .map_err(|_| OpenError::NoMainFile(main_path.clone()))?;
        if !main_path.is_file() {
            return Err(OpenError::NoMainFile(main_path));
        }
        let settings = Settings::read(&location.root).unwrap_or_default();
        let (fonts, own_fonts) = font_store(&location.root, &settings.font_folders());
        let main = RootedPath::new(VirtualRoot::Project, vpath).intern();
        Ok(Self {
            world: QuoinWorld {
                main,
                libraries: Arc::new(Libraries::new(None)),
                fonts,
                own_fonts,
                files: files_of(&location.root),
                overlay: HashMap::new(),
                kept: HashMap::new(),
                nowhere: nowhere::Nowhere::default(),
                smaller: smaller::Smaller::default(),
                lighter: lighter::Lighter::default(),
                as_named: endings::AsNamed::default(),
                time: Arc::new(Time::system()),
            },
            last: None,
            row: 1,
            changes: 0,
            set: None,
        })
    }

    /// The font families the document can use for text, by name.
    pub fn font_families(&self) -> Vec<FontFamily> {
        let shipped = shipped_families();
        let mut all: Vec<FontFamily> = self
            .world
            .fonts
            .book()
            .families()
            .filter(|(name, _)| !name.starts_with('.') && !name.ends_with(" Math"))
            .map(|(name, mut fonts)| FontFamily {
                name: name.to_string(),
                from: if shipped.contains(name) {
                    FontHome::Quoin
                } else if fonts.any(|i| i < self.world.own_fonts) {
                    FontHome::Document
                } else {
                    FontHome::Computer
                },
            })
            .collect();
        all.sort_by_key(|f| f.name.to_lowercase());
        all
    }

    /// Uses `text` for the file at `path` (relative to the folder) in place
    /// of what is on disk, until [`Compiler::forget_source`] or
    /// [`Compiler::refresh`].
    pub fn set_source(&mut self, path: &str, text: &str) -> Result<(), FileError> {
        let id = project_file(path)?;
        match self.world.overlay.get_mut(&id) {
            Some(source) if source.text() == text => return Ok(()),
            Some(source) => {
                source.replace(text);
            }
            None => {
                // The pages set from the text before are most of the next.
                let source = match self.world.written(id) {
                    Ok(mut source) => {
                        source.replace(text);
                        source
                    }
                    Err(_) => Source::new(id, text.to_owned()),
                };
                self.world.kept.remove(&id);
                self.world.overlay.insert(id, source);
            }
        }
        self.changes += 1;
        Ok(())
    }

    /// The files whose text is not what is on disk, with that text.
    pub fn all_unsaved(&self) -> Vec<(String, String)> {
        self.world
            .overlay
            .iter()
            .map(|(id, source)| (file_name(*id), source.text().to_string()))
            .collect()
    }

    /// Notes that `text` is now on disk as `path`, and goes back to the disk
    /// copy. Text newer than what was saved, typed meanwhile, is kept.
    pub fn saved_source(&mut self, path: &str, text: &str) {
        let newer = project_file(path)
            .ok()
            .and_then(|id| self.world.overlay.get(&id))
            .is_some_and(|source| source.text() != text);
        if newer {
            self.world.reread();
            return;
        }
        if let Ok(id) = project_file(path)
            && let Some(source) = self.world.overlay.remove(&id)
        {
            self.world.kept.insert(id, source);
        }
        self.refresh();
    }

    /// Goes back to the disk copy of one file.
    pub fn forget_source(&mut self, path: &str) {
        self.changes += 1;
        if let Ok(id) = project_file(path) {
            self.world.overlay.remove(&id);
        }
        self.world.reread();
    }

    /// Reads every file from disk again, after something outside Quoin
    /// changed them. Text set with [`Compiler::set_source`] is kept.
    pub fn refresh(&mut self) {
        self.changes += 1;
        self.world.reread();
    }

    /// The same, for `files` that changed. Fonts are looked for again when
    /// one of them may be a font, or says where the fonts are.
    pub fn refresh_after(&mut self, files: &[String]) {
        self.refresh();
        let root = &self.world.files.loader().root;
        let Ok(settings) = Settings::read(root.path()) else {
            return;
        };
        let folders = settings.font_folders();
        let font = |file: &String| {
            file == SETTINGS_FILE
                || folders
                    .iter()
                    .any(|f| Path::new(file).starts_with(f.trim_start_matches("./")))
        };
        if files.iter().any(font) {
            let (fonts, own_fonts) = font_store(root.path(), &folders);
            self.world.fonts = fonts;
            self.world.own_fonts = own_fonts;
        }
    }

    /// Compiles the document and draws its pages. Pages whose hash is in
    /// `known` come back without their SVG.
    pub fn compile(&mut self, known: &HashSet<String>) -> Compiled {
        let done = self.start().finish(known);
        self.keep(done).0
    }

    /// The document as it is now, for its pages to be set while it is
    /// written in further. [`Compiler::keep`] takes what comes of it.
    pub fn start(&self) -> Started {
        Started {
            world: self.world.clone(),
            changes: self.changes,
            again: self.set == Some(self.changes),
        }
    }

    /// Takes in the pages that [`Compiler::start`] began. Answers whether
    /// they are of the document as it still is. Pages that took so long that
    /// newer ones came first are not kept.
    pub fn keep(&mut self, done: Finished) -> (Compiled, bool) {
        if self.set.is_some_and(|set| set > done.changes) {
            return (done.compiled, false);
        }
        if done.document.is_some() {
            self.last = done.document;
        }
        self.world.nowhere = done.nowhere;
        self.set = Some(done.changes);
        (done.compiled, done.changes == self.changes)
    }

    /// Compiles the document without drawing it, and hands over its pages,
    /// or nothing when it has errors. The pages stand alone, so they can be
    /// drawn while the document is edited further.
    pub fn pages(&mut self) -> (Option<Pages>, Vec<Diagnostic>) {
        let warned = self.world.typeset(self.set == Some(self.changes));
        self.set = Some(self.changes);
        let mut diagnostics = self.world.warnings(&warned.warnings);
        match warned.output {
            Ok(document) => {
                diagnostics.splice(0..0, self.world.nowhere.said(&document, &self.world));
                diagnostics.extend(lost::lost(&document, &self.world));
                (Some(Pages(document)), diagnostics)
            }
            Err(errors) => {
                diagnostics.splice(0..0, errors.iter().map(|d| self.world.diagnostic(d)));
                (None, diagnostics)
            }
        }
    }

    /// The text set for the file at `path` and not yet saved, if any.
    pub fn unsaved(&self, path: &str) -> Option<&str> {
        let id = project_file(path).ok()?;
        self.world.overlay.get(&id).map(Source::text)
    }

    /// Compiles without drawing, to see where things land. Answers whether
    /// the document compiled.
    pub fn lay_out(&mut self) -> bool {
        match self.world.settled().output {
            Ok(document) => {
                self.last = Some(document);
                true
            }
            Err(_) => false,
        }
    }

    /// What the document is made of. Nothing when it has errors, since a
    /// file named after one is never read.
    pub fn made_of(&self) -> Option<MadeOf> {
        let world = ExportWorld {
            document: &self.world,
            library: &self.world.libraries.pages,
            marked: None,
            styles: None,
            read: Some(Mutex::default()),
        };
        let document = typst::compile::<PagedDocument>(&world).output.ok()?;
        let read = world.read?.into_inner().unwrap_or_else(|p| p.into_inner());
        let mut files = BTreeSet::new();
        let mut packages = BTreeSet::new();
        for id in read {
            match id.root() {
                VirtualRoot::Project => {
                    files.insert(file_name(id));
                }
                // Those of Typst Universe can be fetched anywhere.
                VirtualRoot::Package(spec) if spec.namespace != "preview" => {
                    packages.insert(spec.to_string());
                }
                VirtualRoot::Package(_) => {}
            }
        }

        fn walk<'a>(frame: &'a Frame, out: &mut BTreeSet<&'a str>) {
            for (_, item) in frame.items() {
                match item {
                    FrameItem::Group(group) => walk(&group.frame, out),
                    FrameItem::Text(text) => {
                        out.insert(&text.font.info().family);
                    }
                    _ => {}
                }
            }
        }
        let mut used = BTreeSet::new();
        for page in document.pages() {
            walk(&page.frame, &mut used);
        }
        let shipped = shipped_families();
        let book = self.world.fonts.book();
        let own = |family: &str| {
            let mut fonts = book.select_family(&family.to_lowercase());
            fonts.any(|i| i < self.world.own_fonts)
        };
        let fonts = (used.into_iter())
            .filter(|f| !shipped.contains(*f) && !own(f))
            .map(str::to_owned)
            .collect();
        Some(MadeOf {
            files: files.into_iter().collect(),
            fonts,
            packages: packages.into_iter().collect(),
        })
    }

    /// The text of the file at `path` as it is compiled: what is being
    /// edited, or what is on disk.
    pub fn source(&self, path: &str) -> Option<String> {
        let id = project_file(path).ok()?;
        Some(self.world.written(id).ok()?.text().to_owned())
    }

    /// The file that `from` means by `path`: from the document's folder when
    /// it starts with a slash, or from beside `from`, as Typst reads it.
    /// Never one outside the folder.
    pub fn file_beside(&self, from: &str, path: &str) -> Option<Vec<u8>> {
        let id = beside(project_file(from).ok()?, path)?;
        Some(self.world.files.file(id).ok()?.to_vec())
    }

    /// The same to show on screen: a large photo has fewer dots.
    pub fn picture_beside(&self, from: &str, path: &str) -> Option<Bytes> {
        let id = beside(project_file(from).ok()?, path)?;
        self.world.file(id).ok()
    }

    /// Where that file is, from the document's folder.
    pub fn path_beside(&self, from: &str, path: &str) -> Option<String> {
        Some(file_name(beside(project_file(from).ok()?, path)?))
    }

    /// Compiles the document to a tagged PDF.
    pub fn pdf(&mut self) -> Result<Vec<u8>, Vec<Diagnostic>> {
        self.export(&ExportFormat::Pdf { standard: None })
            .map(|mut files| files.remove(0))
    }

    /// The words on page `page` (from 0) of the last good compile, in the
    /// order they were laid out, one space between runs.
    pub fn page_text(&self, page: usize) -> Option<String> {
        fn walk(frame: &Frame, out: &mut String) {
            for (_, item) in frame.items() {
                match item {
                    FrameItem::Group(group) => walk(&group.frame, out),
                    FrameItem::Text(text) => {
                        if !out.is_empty() {
                            out.push(' ');
                        }
                        out.push_str(&text.text);
                    }
                    _ => {}
                }
            }
        }
        let document = self.last.as_ref()?;
        let page = document.pages().get(page)?;
        let mut out = String::new();
        walk(&page.frame, &mut out);
        Some(out)
    }

    /// The formats that take the text and not the pages, each written from
    /// Typst's HTML document. `None` for one drawn page by page. `drawn` is
    /// the pages to go by, or those last shown.
    fn export_text(
        &self,
        format: &ExportFormat,
        remarks: &[Remark],
        drawn: Option<&PagedDocument>,
    ) -> Option<Result<Vec<u8>, Vec<Diagnostic>>> {
        let drawn = drawn.or(self.last.as_ref());
        type Writer<'a> =
            &'a dyn Fn(&typst_html::HtmlDocument, &dyn World) -> Result<Vec<u8>, String>;
        let looks = drawn.filter(|_| matches!(format, ExportFormat::Docx | ExportFormat::Html));
        let looks = looks.map(|drawn| {
            let look = look::Look::of(&self.world, Some(drawn));
            front::Looks::of(&self.world, drawn, &look)
        });
        let looks = looks.unwrap_or_default();
        let word = |document: &typst_html::HtmlDocument, world: &dyn World| {
            let running = docx_edges::running(world, drawn);
            let pages = docx_contents::pages(drawn);
            let mut look = look::Look::of(world, drawn);
            look.own = self.own_styles();
            rows::settle_headings(document, &mut look);
            let used = |s: &&quoin_source::OwnStyle| own_styles::uses(document.root(), s);
            look.own.extend(looks.styles.iter().filter(used).cloned());
            let mut document = document.clone();
            remarks::mark(&mut document, world, remarks)?;
            let paper = turns::Paper::of(world, document.root(), drawn, &look);
            let indexes = index::lines(drawn);
            let marked = (pages, indexes);
            let template = look.is_dressed();
            let letterhead = letterhead::of(&self.on_paper(), drawn, &running, template);
            // A template's letterhead has the picture in it.
            let behind = letterhead.is_none().then(|| behind::of(drawn, &running));
            let running = (&running, letterhead.as_ref(), behind.flatten());
            docx::docx(&document, world, running, marked, &look, paper, remarks)
        };
        let (what, write): (&str, Writer) = match format {
            ExportFormat::Html => ("web page", &|document, world| {
                let look = look::Look::of(world, drawn);
                web::web_page(document, &look, world)
            }),
            ExportFormat::Docx => ("Word document", &word),
            ExportFormat::Pptx => ("slides", &|document, world| {
                let look = look::Look::of(world, drawn);
                pptx::pptx(document, &look, world)
            }),
            ExportFormat::Epub => ("EPUB", &|document, world| {
                let look = look::Look::of(world, drawn);
                epub::epub(document, &look, now_utc())
            }),
            ExportFormat::Latex => ("LaTeX", &|document, world| {
                let look = look::Look::of(world, drawn);
                let running = docx_edges::running(world, drawn);
                let paper = turns::Paper::of(world, document.root(), drawn, &look);
                let template = look.is_dressed();
                let letterhead = letterhead::of(&self.on_paper(), drawn, &running, template);
                let text = (paper.sides(), look.points(), paper.top());
                let mut edges = latex_edges::edges(&running, letterhead.as_ref(), text);
                edges.preamble.insert_str(0, &paper.in_latex());
                let behind = letterhead.is_none().then(|| behind::of(drawn, &running));
                if let Some(behind) = behind.flatten() {
                    let file = format!("behind.{}", behind.picture.ext);
                    let size = paper.points(paper.side);
                    edges.preamble.push_str(&behind.in_latex(&file, size));
                    edges.pictures.push((file, behind.picture.bytes));
                }
                edges.preamble.push_str(&latex_edges::frame(&running));
                latex::latex(document, (&look, &running.mark, edges), world)
            }),
            ExportFormat::Pdf { .. }
            | ExportFormat::Print
            | ExportFormat::Booklet
            | ExportFormat::Labels { .. }
            | ExportFormat::Png { .. }
            | ExportFormat::Svg => return None,
        };
        let world = ExportWorld {
            document: &self.world,
            library: match format {
                ExportFormat::Docx => &self.world.libraries.word,
                ExportFormat::Latex => &self.world.libraries.latex,
                _ => &self.world.libraries.html,
            },
            marked: matches!(format, ExportFormat::Docx | ExportFormat::Latex)
                .then(turns::Marked::default),
            styles: Some(own_styles::StandIn::new(match format {
                ExportFormat::Docx => own_styles::As::Name,
                _ => {
                    let look = look::Look::of(&self.world, drawn);
                    own_styles::As::Look(look.points())
                }
            })),
            read: Some(Mutex::default()),
        };
        // The rule may be in a chapter.
        let light = || {
            let rule = quoin_source::LIGHT_WORDS.trim_end();
            let read = world.read.as_ref().map(|r| r.lock());
            let read = read.map(|r| r.unwrap_or_else(|p| p.into_inner()));
            let has = |id: &FileId| {
                let source = self.world.written(*id);
                source.is_ok_and(|s| s.text().contains(rule))
            };
            read.is_some_and(|read| read.iter().any(has))
        };
        let written = typst::compile::<typst_html::HtmlDocument>(&world)
            .output
            .map_err(|e| e.iter().map(|d| self.world.diagnostic(d)).collect())
            .and_then(|mut document| {
                links::sound(&mut document);
                // Word reads a style by its name.
                if !matches!(format, ExportFormat::Docx) {
                    inside_out::settle(&mut document);
                }
                table_look::settle(&mut document, light());
                turns::settle(&mut document);
                numbers::settle(&mut document, || match drawn {
                    Some(drawn) => references::read(drawn, &self.world).references,
                    None => BTreeMap::new(),
                });
                if let Some(drawn) = drawn.filter(|_| page_refs::any(document.root())) {
                    let said = references::read(drawn, &self.world).references;
                    page_refs::settle(document.root_mut(), &said);
                }
                rules::settle(&mut document);
                let measure = ExportWorld {
                    library: &self.world.libraries.spaces,
                    ..self.on_paper()
                };
                spaces::settle(&mut document, &measure);
                let written = !matches!(format, ExportFormat::Html | ExportFormat::Epub);
                equation_numbers::settle(&mut document, written);
                let boxes = match format {
                    ExportFormat::Html | ExportFormat::Epub => boxes::As::Hanging,
                    ExportFormat::Pptx => boxes::As::Words,
                    _ => boxes::As::Own,
                };
                boxes::settle(&mut document, boxes);
                let front = match format {
                    ExportFormat::Docx => Some(front::As::Boxes),
                    ExportFormat::Latex => Some(front::As::Marks),
                    ExportFormat::Html => Some(front::As::Panels),
                    _ => None,
                };
                if let Some(how) = front {
                    front::settle(&mut document, &world, &looks, how);
                }
                if world.marked.is_some() {
                    let look = look::Look::of(&self.world, None);
                    // In a single column there is nothing to go across.
                    if look.columns > 1 {
                        across::settle(&mut document);
                    }
                    if let (Some(sheet), Some(drawn)) = (look.sheet(), drawn) {
                        sizes::as_drawn(&mut document, drawn, sheet.by);
                    }
                }
                laid_out::settle(&mut document);
                if !written {
                    table_look::as_css(document.root_mut());
                    rules::as_css(document.root_mut());
                    spaces::as_css(document.root_mut());
                }
                sizes::settle(&mut document);
                gaps::settle(&mut document, &world);
                colours::settle(&mut document, &world);
                write(&document, &world).map_err(|message| {
                    vec![Diagnostic {
                        severity: Level::Error,
                        message: format!("The {what} could not be written: {message}"),
                        file: None,
                        range: None,
                        hints: Vec::new(),
                        package: None,
                        fix: None,
                    }]
                })
            });
        Some(written)
    }

    /// The styles the document made for itself, as they are now.
    fn own_styles(&self) -> Vec<quoin_source::OwnStyle> {
        let source = self.source(quoin_source::STYLES_FILE);
        source.map_or(Vec::new(), |s| quoin_source::own_styles(&s))
    }

    /// The document as it is printed.
    fn on_paper(&self) -> ExportWorld<'_> {
        ExportWorld {
            document: &self.world,
            library: &self.world.libraries.pages,
            marked: None,
            styles: None,
            read: None,
        }
    }

    /// The pages, where `format` takes something from how they look: drawn
    /// if they never were, and in a document made with a template as they
    /// are printed. Its preview also says what goes in each empty slot.
    fn draw_for(&mut self, format: &ExportFormat) -> Option<PagedDocument> {
        let takes = matches!(
            format,
            ExportFormat::Docx
                | ExportFormat::Latex
                | ExportFormat::Html
                | ExportFormat::Epub
                | ExportFormat::Pptx
        );
        if takes && self.last.is_none() {
            self.compile(&HashSet::new());
        }
        if !takes || dress::file(&self.world, "lib.typ").is_none() {
            return None;
        }
        typst::compile(&self.on_paper()).output.ok()
    }

    /// Writes the document as a Word file with `remarks` as its comments.
    pub fn export_with_remarks(&mut self, remarks: &[Remark]) -> Result<Vec<u8>, Vec<Diagnostic>> {
        let drawn = self.draw_for(&ExportFormat::Docx);
        self.export_text(&ExportFormat::Docx, remarks, drawn.as_ref())
            .unwrap_or_else(|| Ok(Vec::new()))
    }

    /// Compiles the document and writes it as `format`: one file for a
    /// PDF, one per page for pictures. A PDF standard Typst cannot meet
    /// comes back as diagnostics that say why.
    pub fn export(&mut self, format: &ExportFormat) -> Result<Vec<Vec<u8>>, Vec<Diagnostic>> {
        self.export_remarked(format, &[])
    }

    /// Like [`Compiler::export`], with `remarks` as the comments of a Word
    /// file or an ordinary PDF. Other formats have none.
    pub fn export_remarked(
        &mut self,
        format: &ExportFormat,
        remarks: &[Remark],
    ) -> Result<Vec<Vec<u8>>, Vec<Diagnostic>> {
        let made = self.written_as(format, remarks);
        // Before its pages were ever set, it is not known what points nowhere.
        if made.is_err() && self.set != Some(self.changes) {
            self.pages();
            if !self.world.nowhere.is_empty() {
                return self.written_as(format, remarks);
            }
        }
        made
    }

    /// How much the pictures weigh, in bytes, that [`Compiler::export_smaller`]
    /// would make smaller.
    pub fn heavy_pictures(&self) -> usize {
        let weight = |last| smaller::weight(last, &self.world.lighter);
        self.last.as_ref().map_or(0, weight)
    }

    /// Like [`Compiler::export_remarked`], with no more dots in a picture
    /// than it needs at the size it is drawn, for a file small enough to
    /// send (issue #411).
    pub fn export_smaller(
        &mut self,
        format: &ExportFormat,
        remarks: &[Remark],
    ) -> Result<Vec<Vec<u8>>, Vec<Diagnostic>> {
        // The pages on screen are not to be set with these.
        if self.last.is_none() || self.set != Some(self.changes) {
            self.compile(&HashSet::new());
        }
        if let Some(drawn) = &self.last {
            self.world.smaller = smaller::Smaller::new(drawn, &self.world.lighter);
        }
        let made = self.export_remarked(format, remarks);
        self.world.smaller = smaller::Smaller::default();
        made
    }

    fn written_as(
        &mut self,
        format: &ExportFormat,
        remarks: &[Remark],
    ) -> Result<Vec<Vec<u8>>, Vec<Diagnostic>> {
        let drawn = self.draw_for(format);
        if let Some(written) = self.export_text(format, remarks, drawn.as_ref()) {
            return written.map(|file| vec![file]);
        }
        let world = self.on_paper();
        let warned = typst::compile::<PagedDocument>(&world);
        let document = warned.output.map_err(|e| {
            e.iter()
                .map(|d| self.world.diagnostic(d))
                .collect::<Vec<_>>()
        })?;
        match format {
            ExportFormat::Pdf { standard } => {
                let list: Vec<typst_pdf::PdfStandard> =
                    standard.iter().map(|s| s.typst()).collect();
                let standards = typst_pdf::PdfStandards::new(&list).map_err(|e| {
                    vec![Diagnostic {
                        severity: Level::Error,
                        message: e.message().to_string(),
                        file: None,
                        range: None,
                        hints: e.hints().iter().map(|h| h.to_string()).collect(),
                        package: None,
                        fix: None,
                    }]
                })?;
                let options = typst_pdf::PdfOptions {
                    standards,
                    ..pdf_options()
                };
                let document = match standard {
                    Some(_) => pdf_pages::drawn(document),
                    None => document,
                };
                let file = typst_pdf::pdf(&document, &options).map_err(|e| {
                    e.iter()
                        .map(|d| self.world.diagnostic(d))
                        .collect::<Vec<_>>()
                })?;
                if standard.is_some() || remarks.is_empty() {
                    return Ok(vec![file]);
                }
                let aside = |r: &Remark| stories::cursor(&document, &self.world, &r.file, r.at?.0);
                pdf_comments::add(file, &document, &world, remarks, &aside)
                    .map(|bytes| vec![bytes])
                    .map_err(|e| {
                        vec![Diagnostic {
                            severity: Level::Error,
                            message: format!("The PDF was made, but {e}"),
                            file: None,
                            range: None,
                            hints: Vec::new(),
                            package: None,
                            fix: None,
                        }]
                    })
            }
            ExportFormat::Print => {
                let options = typst_pdf::PdfOptions {
                    tagged: false,
                    ..pdf_options()
                };
                let file = typst_pdf::pdf(&document, &options).map_err(|e| {
                    e.iter()
                        .map(|d| self.world.diagnostic(d))
                        .collect::<Vec<_>>()
                })?;
                let marked = print::marked(file, &document).ok_or_else(|| {
                    vec![Diagnostic {
                        severity: Level::Error,
                        message: "The crop marks could not be added to the PDF".into(),
                        file: None,
                        range: None,
                        hints: Vec::new(),
                        package: None,
                        fix: None,
                    }]
                })?;
                Ok(vec![marked])
            }
            ExportFormat::Booklet => {
                // Its pages are out of order, so tags would mislead.
                let options = typst_pdf::PdfOptions {
                    tagged: false,
                    ..pdf_options()
                };
                let file = typst_pdf::pdf(&booklet::folded(&document), &options);
                let file = file.map_err(|e| {
                    e.iter()
                        .map(|d| self.world.diagnostic(d))
                        .collect::<Vec<_>>()
                })?;
                Ok(vec![booklet::both_sides(file)])
            }
            ExportFormat::Labels { first } => {
                let info = typst::model::Document::info(&document).clone();
                let file = self.labels(document.pages(), info, *first, true)?;
                Ok(vec![file])
            }
            ExportFormat::Png { ppi } => document
                .pages()
                .iter()
                .map(|page| {
                    png(page, *ppi).map_err(|e| {
                        vec![Diagnostic {
                            severity: Level::Error,
                            message: format!("The picture could not be written: {e}"),
                            file: None,
                            range: None,
                            hints: vec![],
                            package: None,
                            fix: None,
                        }]
                    })
                })
                .collect(),
            ExportFormat::Svg => {
                // The same writer and options as the preview, so a page
                // exported is the page shown.
                let options = typst_svg::SvgOptions::default();
                Ok(document
                    .pages()
                    .iter()
                    .map(|page| typst_svg::svg(page, &options).into_bytes())
                    .collect())
            }
            // Not drawn as pages, so written above.
            _ => Ok(Vec::new()),
        }
    }

    /// Where a click at (`x`, `y`) points on page `page` (from 0) of the
    /// last good compile leads: usually the source text that drew it.
    pub fn jump_from_click(&self, page: usize, x: f64, y: f64) -> Option<Target> {
        let document = self.last.as_ref()?;
        let position = PagedPosition {
            page: NonZeroUsize::new(page + 1)?,
            point: Point::new(Abs::pt(x), Abs::pt(y)),
        };
        match typst_ide::jump_from_click(&self.world, document, &position)? {
            Jump::File(id, offset) => match id.root() {
                // Words Quoin's frames cut in two are written in its file.
                VirtualRoot::Project if file_name(id).ends_with(frames::HELPER) => {
                    stories::click(document, &self.world, page, position.point)
                }
                VirtualRoot::Project => Some(Target::Source {
                    file: file_name(id),
                    offset,
                }),
                // Text drawn by a package's own code: nothing of the
                // person's to show.
                VirtualRoot::Package(_) => None,
            },
            Jump::Url(url) => Some(match url.as_str().strip_prefix(SLOT_LINK) {
                Some(name) => Target::Slot { name: name.into() },
                None => Target::Url {
                    url: url.as_str().to_string(),
                },
            }),
            Jump::Position(p) => {
                let p = PagePoint::from(p);
                Some(Target::Page {
                    page: p.page,
                    x: p.x,
                    y: p.y,
                })
            }
        }
    }

    /// Where the text at byte `offset` of `file` appears on the pages of
    /// the last good compile. Empty when it draws nothing, as in code. Where
    /// it is drawn more than once, as a heading is in a list of contents, the
    /// place among the writing that follows it comes first.
    pub fn jump_from_cursor(&self, file: &str, offset: usize) -> Vec<PagePoint> {
        let (Some(document), Ok(id)) = (self.last.as_ref(), project_file(file)) else {
            return vec![];
        };
        let Ok(source) = self.world.source(id) else {
            return vec![];
        };
        let mut points = caret::on_pages(document, &source, offset);
        if points.len() > 1 {
            caret::writing_first(document, &source, offset, &mut points);
        }
        if points.is_empty() {
            let near = typst_ide::jump_from_cursor(document, &source, offset);
            points.extend(near.into_iter().map(PagePoint::from));
        }
        if points.is_empty() {
            points.extend(stories::cursor(document, &self.world, file, offset));
        }
        points
    }

    /// The file and the place in it where the writing on page `page` (from 0)
    /// of the last good compile starts, or on the first page after it that
    /// has any. Lists of contents, headers and what a template writes are not.
    pub fn page_start(&self, page: usize) -> Option<(String, usize)> {
        let document = self.last.as_ref()?;
        let on = |page: usize| {
            let written = caret::written_on(document, page);
            written.into_iter().find_map(|(span, at)| {
                let id = span.id().filter(|id| *id.root() == VirtualRoot::Project)?;
                let source = self.world.source(id).ok()?;
                let node = source.find(span).filter(caret::is_writing)?;
                let (file, offset) = (file_name(id), node.offset() + at);
                let there = self.jump_from_cursor(&file, offset);
                (there.first()?.page == page).then_some((file, offset))
            })
        };
        (page..document.pages().len()).find_map(on)
    }

    /// Like [`Compiler::jump_from_cursor`], and where that is nothing, as in
    /// a reference or a setting, the end of the words before it.
    pub fn jump_near_cursor(&self, file: &str, offset: usize) -> Vec<PagePoint> {
        let points = self.jump_from_cursor(file, offset);
        let source = project_file(file).and_then(|id| self.world.source(id));
        match (self.last.as_ref(), source) {
            (Some(document), Ok(source)) if points.is_empty() => {
                caret::before(document, &source, offset)
                    .into_iter()
                    .collect()
            }
            _ => points,
        }
    }
}

/// The pages of one good compile.
pub struct Pages(PagedDocument);

impl Pages {
    pub fn count(&self) -> usize {
        self.0.pages().len()
    }

    /// Page `page` (from 0) as a PNG picture at `ppi` pixels per inch, or
    /// nothing when there is no such page.
    pub fn png(&self, page: usize, ppi: u32) -> Option<Result<Vec<u8>, String>> {
        let page = self.0.pages().get(page)?;
        Some(png(page, ppi))
    }
}

fn png(page: &typst_layout::Page, ppi: u32) -> Result<Vec<u8>, String> {
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(f64::from(ppi) / 72.0),
        render_bleed: false,
    };
    typst_render::render(page, &options)
        .encode_png()
        .map_err(|e| e.to_string())
}

/// How every PDF is written.
fn pdf_options() -> typst_pdf::PdfOptions {
    typst_pdf::PdfOptions {
        // The archive standards need a date; this is used only when the
        // document does not set its own.
        timestamp: now_utc().map(typst_pdf::Timestamp::new_utc),
        ..Default::default()
    }
}

/// The time now, in UTC.
fn now_utc() -> Option<Datetime> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    utc_from_secs(secs)
}

/// The UTC date and time `secs` seconds after 1970.
fn utc_from_secs(secs: i64) -> Option<Datetime> {
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    Datetime::from_ymd_hms(
        year,
        month,
        day,
        (rest / 3600) as u8,
        (rest % 3600 / 60) as u8,
        (rest % 60) as u8,
    )
}

fn draw(document: &PagedDocument, known: &HashSet<String>) -> Vec<PageOut> {
    let options = typst_svg::SvgOptions::default();
    let mut out: Vec<PageOut> = (document.pages().iter())
        .map(|page| {
            let size = page.frame.size();
            PageOut {
                hash: format!("{:032x}", typst::utils::hash128(page)),
                width: size.x.to_pt(),
                height: size.y.to_pt(),
                svg: None,
            }
        })
        .collect();
    let new = |n: &usize| !known.contains(&out[*n].hash);
    let new: Vec<usize> = (0..out.len()).filter(new).collect();
    let drawn = fewer::at_once(&new, |n| {
        let page = pdf_pages::for_screen(&document.pages()[*n]);
        (*n, typst_svg::svg(&page, &options))
    });
    for (n, svg) in drawn {
        out[n].svg = Some(svg);
    }
    out
}

fn project_file(path: &str) -> Result<FileId, FileError> {
    let vpath = VirtualPath::new(path).map_err(|_| FileError::AccessDenied)?;
    Ok(RootedPath::new(VirtualRoot::Project, vpath).intern())
}

/// The file of the document that the one at `from` means by `path`.
fn beside(from: FileId, path: &str) -> Option<FileId> {
    if !matches!(from.root(), VirtualRoot::Project) || path.starts_with('@') {
        return None;
    }
    let place = match path.strip_prefix('/') {
        Some(path) => VirtualPath::new(path),
        None => from.vpath().parent()?.join(path),
    };
    Some(RootedPath::new(VirtualRoot::Project, place.ok()?).intern())
}

fn file_name(id: FileId) -> String {
    let path = id.vpath().get_without_slash().to_string();
    match id.root() {
        VirtualRoot::Project => path,
        VirtualRoot::Package(spec) => format!("{spec}/{path}"),
    }
}

#[derive(Clone)]
struct QuoinWorld {
    main: FileId,
    libraries: Arc<Libraries>,
    fonts: Arc<FontStore>,
    /// How many of them, from the first, are in the document's folder.
    own_fonts: usize,
    files: Arc<FileStore<FolderLoader>>,
    /// Text being edited and not yet saved, parsed in place so Typst can
    /// reuse what it knew about the old text.
    overlay: HashMap<FileId, Source>,
    /// Those since saved, while the disk says the same. What was last set
    /// knows its places in them, and not in the same text parsed anew.
    kept: HashMap<FileId, Source>,
    /// What is pointed at and is not there.
    nowhere: nowhere::Nowhere,
    /// Pictures with fewer dots, while a file for an email is made.
    smaller: smaller::Smaller,
    /// Pictures with fewer dots, for the pages on screen.
    lighter: lighter::Lighter,
    /// Pictures of another kind than their names say.
    as_named: endings::AsNamed,
    time: Arc<Time>,
}

/// Typst's library as each kind of drawing or export needs it.
struct Libraries {
    /// For the page preview.
    preview: LazyHash<Library>,
    /// For pages that are exported.
    pages: LazyHash<Library>,
    /// Those pages again, where each space says how high it is.
    spaces: LazyHash<Library>,
    /// With Typst's HTML features, for web pages.
    html: LazyHash<Library>,
    /// That one for Word documents, which keep page breaks.
    word: LazyHash<Library>,
    /// That one for LaTeX, which has citations of its own.
    latex: LazyHash<Library>,
}

impl Libraries {
    /// Those for the copy that is for row `row` of a data file, or for a
    /// document of which there is one.
    fn new(row: Option<usize>) -> Self {
        let pages = |way: Option<&str>| {
            let library = Library::builder().with_inputs(inputs(way, row));
            LazyHash::new(library.build())
        };
        let mut spaces = Library::builder().with_inputs(inputs(None, row)).build();
        spaces::measure(&mut spaces);
        Self {
            preview: pages(Some("preview")),
            pages: pages(None),
            spaces: LazyHash::new(spaces),
            html: LazyHash::new(html_library(None, row)),
            word: LazyHash::new(docx::library(row)),
            latex: LazyHash::new(latex::library(row)),
        }
    }
}

fn html_library(way: Option<&str>, row: Option<usize>) -> Library {
    let mut library = Library::builder()
        .with_inputs(inputs(way, row))
        .with_features([Feature::Html].into_iter().collect())
        .build();
    laid_out::keep_words(&mut library);
    numbers::keep_patterns(&mut library);
    equation_numbers::keep(&mut library);
    math_lines::keep(&mut library);
    rules::keep(&mut library);
    spaces::keep(&mut library);
    page_refs::keep(&mut library);
    laid_out::keep_breaks(&mut library);
    library
}

/// What `sys.inputs` holds. `quoin: "preview"` is for the page preview, where a
/// template shows its empty slots (issue #30), and `quoin: "word"` for a Word
/// document, where it says how its parts lie on the pages (issue #556). The
/// other exports have neither. In one copy of many, `row` is the row of the
/// data file it is for.
fn inputs(way: Option<&str>, row: Option<usize>) -> Dict {
    let way = way.map(|way| ("quoin".into(), Value::Str(way.into())));
    let row = row.map(|row| ("row".into(), Value::Str(row.to_string().into())));
    way.into_iter().chain(row).collect()
}

impl QuoinWorld {
    /// Has every file read from disk again.
    fn reread(&mut self) {
        self.lighter.reread();
        self.as_named.reread();
        match Arc::get_mut(&mut self.files) {
            Some(files) => files.reset(),
            // The pages are being set from those it has.
            None => self.files = files_of(self.files.loader().root.path()),
        }
        let files = &self.files;
        self.kept.retain(|id, source| {
            let on_disk = files.source(*id);
            on_disk.is_ok_and(|on_disk| on_disk.text() == source.text())
        });
    }

    /// The pages by Typst. It keeps what it works out, to do the next one
    /// sooner, and never lets go of it by itself: in a short report that was
    /// most of a megabyte for each letter typed. What the last few did not
    /// use goes. Pages set `again` with nothing changed use only the whole of
    /// it, not the parts, so they do not count: the next letter needs those.
    fn typeset(&mut self, again: bool) -> Warned<SourceResult<PagedDocument>> {
        if self.lighter.is_new() {
            self.ready_pictures();
        }
        let mut made = self.settled();
        let widest = made.output.as_ref().map_or(0.0, |document| {
            let pages = document.pages().iter();
            pages.map(|p| p.frame.width().to_pt()).fold(0.0, f64::max)
        });
        if self.lighter.for_page(widest) {
            made = self.settled();
        }
        if !again {
            typst::comemo::evict(KEPT);
        }
        made
    }

    /// The pages, with what points at nothing left out of them. Typst says
    /// all of those there are at once, but one may bring others with it.
    fn settled(&mut self) -> Warned<SourceResult<PagedDocument>> {
        for _ in 0..6 {
            let made = typst::compile(&*self);
            let now = match &made.output {
                Ok(document) => {
                    let main = self.written(self.main).ok();
                    let main = main.as_ref().map_or("", Source::text);
                    self.nowhere.without(document, main)
                }
                Err(errors) => self.nowhere.with(errors, self),
            };
            match now {
                Some(now) => self.nowhere = now,
                None => return made,
            }
        }
        typst::compile(&*self)
    }

    /// The text of a file as the person has it.
    fn written(&self, id: FileId) -> FileResult<Source> {
        match self.overlay.get(&id).or_else(|| self.kept.get(&id)) {
            Some(source) => Ok(source.clone()),
            None => self.files.source(id),
        }
    }

    /// A file as an export has it.
    fn whole(&self, id: FileId) -> FileResult<Bytes> {
        match self.overlay.get(&id) {
            Some(_) => self.file(id),
            None => self.on_disk(id).map(|file| self.smaller.of(file)),
        }
    }

    /// The file in the folder, of the kind that its name says.
    fn on_disk(&self, id: FileId) -> FileResult<Bytes> {
        let file = self.files.file(id)?;
        Ok(self.as_named.of(id.vpath().extension(), file))
    }

    /// Makes the pictures ready that the document has when it is opened, all
    /// at once. One that comes later is made when Typst asks for it.
    fn ready_pictures(&self) {
        let mut seen = HashSet::from([self.main]);
        let mut texts = vec![self.main];
        let mut pictures = Vec::new();
        while let Some(id) = texts.pop() {
            let Ok(text) = self.written(id) else {
                continue;
            };
            let named = quoin_source::strings_in(text.text());
            for id in named.iter().filter_map(|name| beside(id, name)) {
                let kind = id.vpath().extension().map(str::to_lowercase);
                match kind.as_deref() {
                    Some("typ") if seen.insert(id) => texts.push(id),
                    Some("jpg" | "jpeg" | "png") if seen.insert(id) => {
                        pictures.push(id);
                    }
                    _ => {}
                }
            }
        }
        fewer::at_once(&pictures, |id| self.file(*id));
    }

    /// Typst's warnings, with the fonts that are missing said once for each
    /// family (#558). Typst says so again at every place that asks for one.
    fn warnings(&self, all: &[SourceDiagnostic]) -> Vec<Diagnostic> {
        let missing: Vec<&str> = all
            .iter()
            .filter_map(|d| d.message.strip_prefix(NO_FONT))
            .collect();
        let mut said = HashSet::new();
        all.iter()
            .filter_map(|d| {
                let Some(font) = d.message.strip_prefix(NO_FONT) else {
                    return Some(self.diagnostic(d));
                };
                let family = family(font);
                if !said.insert(family) {
                    return None;
                }
                let its: BTreeSet<_> = missing
                    .iter()
                    .filter(|f| self::family(f) == family)
                    .map(|f| font_name(f))
                    .collect();
                let mut told = Diagnostic {
                    message: not_here(&its.into_iter().collect::<Vec<_>>()),
                    ..self.diagnostic(d)
                };
                if family == "aptos" {
                    told.hints = vec![APTOS.into()];
                    told.fix = Some(Fix::Aptos);
                }
                Some(told)
            })
            .collect()
    }

    fn diagnostic(&self, d: &SourceDiagnostic) -> Diagnostic {
        // A problem found inside the live data functions is with the call
        // that used them: show the person that, not the function's code.
        let in_data = |span: DiagSpan| span.id().is_some_and(|id| file_name(id) == data::DATA_FILE);
        let from_data = in_data(d.span);
        let span = if from_data {
            d.trace
                .iter()
                .map(|t| t.span.into())
                .find(|s| !in_data(*s))
                .unwrap_or(d.span)
        } else {
            d.span
        };
        let file = span.id().map(file_name);
        let range = self.range(span).map(|r| (r.start, r.end));
        Diagnostic {
            severity: match d.severity {
                Severity::Error => Level::Error,
                Severity::Warning => Level::Warning,
            },
            message: if from_data {
                data::plain_message(&d.message)
            } else {
                d.message.to_string()
            },
            file,
            range,
            hints: d.hints.iter().map(|h| h.v.to_string()).collect(),
            package: missing_package(&d.message),
            fix: None,
        }
    }
}

/// The page preview's world.
impl World for QuoinWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.libraries.preview
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        Ok(self.nowhere.read(self.written(id)?))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        match self.overlay.get(&id) {
            Some(source) => Ok(Bytes::from_string(source.text().to_owned())),
            None => Ok(self.lighter.of(self.on_disk(id)?)),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}

/// The document's world as an export sees it: everything the same as the
/// preview but the library, which is plain for pages and has Typst's HTML
/// features for a web page.
struct ExportWorld<'a> {
    document: &'a QuoinWorld,
    library: &'a LazyHash<Library>,
    /// For a Word file, the sources with marks where the pages turn.
    marked: Option<turns::Marked>,
    /// The document's own styles, as they are said in Typst's HTML.
    styles: Option<own_styles::StandIn>,
    /// The files read, where they are to be known.
    read: Option<Mutex<HashSet<FileId>>>,
}

impl ExportWorld<'_> {
    fn note(&self, id: FileId) {
        if let Some(read) = &self.read {
            read.lock().unwrap_or_else(|p| p.into_inner()).insert(id);
        }
    }
}

impl World for ExportWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.document.book()
    }

    fn main(&self) -> FileId {
        self.document.main()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        let source = self.document.source(id)?;
        self.note(id);
        let source = match &self.styles {
            Some(styles) => numbers::in_html(styles.read(id, source)),
            None => source,
        };
        Ok(match &self.marked {
            Some(marked) if *id.root() == VirtualRoot::Project => {
                marked.read(source, self.document.main())
            }
            _ => source,
        })
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let file = self.document.whole(id)?;
        self.note(id);
        Ok(file)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.document.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.document.today(offset)
    }
}

impl IdeWorld for QuoinWorld {
    fn upcast(&self) -> &dyn World {
        self
    }
}

/// Reads project files from the document folder and packages from the
/// folders Typst keeps them in.
fn files_of(root: &Path) -> Arc<FileStore<FolderLoader>> {
    Arc::new(FileStore::new(FolderLoader {
        root: FsRoot::new(root.to_path_buf()),
        packages: package_folders(),
    }))
}

/// Whether `path`, in the document's folder `root`, is a link that a document
/// from somebody else could use to have this person's secrets on its pages,
/// and with them in what is exported and sent back: one to a hidden file, or
/// one in a hidden folder, elsewhere on the computer. Keys and passwords are
/// kept in such places, and a bibliography or a picture that somebody shares
/// between documents is not. A device is no file at all, and may never end.
pub fn leads_away(root: &Path, path: &Path) -> bool {
    let (Ok(root), Ok(to)) = (std::fs::canonicalize(root), std::fs::canonicalize(path)) else {
        return false;
    };
    // Linux shows the secrets of running programs as plain files in /proc.
    let device = std::fs::metadata(&to).is_ok_and(|m| !m.is_file() && !m.is_dir());
    if device || to.starts_with("/proc") {
        return true;
    }
    if to.starts_with(&root) {
        return false;
    }
    // The document may be in a hidden folder itself.
    let shared = to.iter().zip(root.iter()).take_while(|(a, b)| a == b);
    to.iter()
        .skip(shared.count())
        .any(|part| part.to_string_lossy().starts_with('.'))
}

/// The bytes of `file`, from the document's own folder. The document may be
/// somebody else's, so a link that [`leads_away`] is not followed: every read
/// of a file the folder may bring goes through here.
pub fn read_bytes(root: &Path, file: &str) -> std::io::Result<Vec<u8>> {
    let path = root.join(file);
    if leads_away(root, &path) {
        return Err(std::io::Error::other(PRIVATE));
    }
    std::fs::read(path)
}

/// [`read_bytes`] of a file of text.
pub fn read_text(root: &Path, file: &str) -> std::io::Result<String> {
    String::from_utf8(read_bytes(root, file)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.utf8_error()))
}

/// Why a link that [`leads_away`] is not read.
pub const PRIVATE: &str = "it is a link to something private outside the document's folder";

struct FolderLoader {
    root: FsRoot,
    packages: Vec<PathBuf>,
}

impl FileLoader for FolderLoader {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        match id.root() {
            VirtualRoot::Project => {
                let path = self.root.resolve(id.vpath())?;
                match leads_away(self.root.path(), &path) {
                    true => Err(FileError::Other(Some(PRIVATE.into()))),
                    false => self.root.load(id.vpath()),
                }
            }
            VirtualRoot::Package(spec) => {
                let relative = Path::new(spec.namespace.as_str())
                    .join(spec.name.as_str())
                    .join(spec.version.to_string());
                let found = self
                    .packages
                    .iter()
                    .map(|dir| dir.join(&relative))
                    .find(|dir| dir.is_dir())
                    .ok_or_else(|| FileError::Package(PackageError::NotFound(spec.clone())))?;
                FsRoot::new(found).load(id.vpath())
            }
        }
    }
}

/// Typst's own package folders on this computer, local packages first:
/// `<data>/typst/packages` then `<cache>/typst/packages`.
pub fn package_folders() -> Vec<PathBuf> {
    let own = dirs::data_dir().map(|d| d.join("typst").join("packages"));
    own.into_iter().chain(fetched_packages()).collect()
}

/// The folder where Typst keeps the packages it fetched.
pub fn fetched_packages() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("typst").join("packages"))
}

/// The namespace of the packages on Typst Universe.
pub const UNIVERSE: &str = "preview";

/// Fonts found on this computer, scanned once per run.
static SYSTEM_FONTS: LazyLock<Vec<(PathBuf, u32, FontInfo)>> = LazyLock::new(|| {
    fonts::system()
        .map(|(p, info)| (p.path, p.index, info))
        .collect()
});

/// The fonts Quoin's templates are set in, so a template looks the same on
/// every computer: Source Serif 4 and Source Sans 3, both under the SIL Open
/// Font License (see `fonts/`).
const TEMPLATE_FONTS: [&[u8]; 8] = [
    include_bytes!("../fonts/SourceSerif4-Regular.ttf"),
    include_bytes!("../fonts/SourceSerif4-Italic.ttf"),
    include_bytes!("../fonts/SourceSerif4-Bold.ttf"),
    include_bytes!("../fonts/SourceSerif4-BoldItalic.ttf"),
    include_bytes!("../fonts/SourceSans3-Regular.ttf"),
    include_bytes!("../fonts/SourceSans3-Italic.ttf"),
    include_bytes!("../fonts/SourceSans3-Bold.ttf"),
    include_bytes!("../fonts/SourceSans3-BoldItalic.ttf"),
];

/// The document's own font folders first (`fonts/` unless `quoin.toml`
/// names others), then the computer's fonts, then the templates' fonts and
/// the fonts built into Typst, so a document always has a text, maths and
/// code face. Answers how many are the document's own, too.
fn font_store(root: &Path, folders: &[String]) -> (Arc<FontStore>, usize) {
    let mut store = FontStore::new();
    let mut own_fonts = 0;
    for folder in folders {
        let own = root.join(folder);
        if own.is_dir() {
            store.extend(fonts::scan(&own).inspect(|_| own_fonts += 1));
        }
    }
    store.extend(
        SYSTEM_FONTS
            .iter()
            .map(|(path, index, info)| {
                (
                    FontPath {
                        path: path.clone(),
                        index: *index,
                    },
                    info.clone(),
                )
            })
            .collect::<Vec<_>>(),
    );
    store.extend(template_fonts());
    store.extend(fonts::embedded());
    (Arc::new(store), own_fonts)
}

fn template_fonts() -> impl Iterator<Item = (Font, FontInfo)> {
    TEMPLATE_FONTS
        .iter()
        .flat_map(|data| Font::iter(Bytes::new(*data)))
        .map(|font| {
            let info = font.info().clone();
            (font, info)
        })
}

/// The families that come with Quoin.
fn shipped_families() -> HashSet<String> {
    template_fonts()
        .chain(fonts::embedded())
        .map(|(_, info)| info.family.as_str().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_since_1970_become_a_utc_date() {
        let at = |s| utc_from_secs(s).unwrap();
        assert_eq!(at(0), Datetime::from_ymd_hms(1970, 1, 1, 0, 0, 0).unwrap());
        // 29 February 2028, 13:14:15.
        assert_eq!(
            at(1_835_442_855),
            Datetime::from_ymd_hms(2028, 2, 29, 13, 14, 15).unwrap()
        );
    }
}
