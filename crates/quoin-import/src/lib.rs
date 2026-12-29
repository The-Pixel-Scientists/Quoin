// SPDX-License-Identifier: AGPL-3.0-or-later
//! Import (issue #26): reads a document written elsewhere and writes it as
//! a Quoin document folder.
//!
//! Each format has a reader that produces the same [`model::Doc`], and one
//! writer turns that into Typst in the house subset, so the visual editor
//! can edit all of it whatever it came from. Nothing is written to disk
//! here: the caller gets the files and decides where they go.

mod boxes;
mod docx;
mod edges;
mod equation;
mod headings;
mod html;
mod latex;
mod letters;
mod markdown;
pub mod model;
mod notes;
mod numbers;
mod odt;
mod omml;
mod pictures;
mod rtf;
pub mod tex_math;
mod typst;
mod web;
mod works;
mod xml;

pub use docx::{Remark, Returned, Said, Template, lift_alignment, returned};
pub use equation::equation;
pub use markdown::pasted as pasted_markdown;

use std::io::Read;
use std::path::Path;

use quoin_compile::data::DATA_LIBRARY;
use quoin_source::{DATA_FILE, INDEX_FILE, INDEX_TYPST, STYLES_FILE, with_next, with_style};

/// Blocks as Typst, without a document's settings, for putting into one.
pub fn markup(blocks: &[model::Block]) -> String {
    typst::blocks(blocks)
}

/// The words of a paragraph as Typst.
pub fn words(runs: &[model::Inline]) -> String {
    typst::content(runs)
}

use notes::Notes;
use pictures::Pictures;

/// The extensions [`import`] reads.
pub const EXTENSIONS: &[&str] = &[
    "docx", "docm", "dotx", "doc", "odt", "ott", "rtf", "md", "markdown", "qmd", "rmd", "tex",
    "html", "htm", "xhtml",
];

const OLD_WORD: &str = "That file is from Word 2003 or older (.doc). Open it in Word or LibreOffice, save it as a Word document (.docx), and import that.";

/// A source file larger than this is refused rather than read into memory.
const MAX_SOURCE_BYTES: u64 = 200 * 1024 * 1024;

/// A document ready to be written to a folder.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Imported {
    /// The text of `main.typ`.
    pub main: String,
    /// Other files, by path relative to the folder: its pictures, and the
    /// styles it made for itself.
    pub files: Vec<(String, Vec<u8>)>,
    /// The comments in it, each on its words in `main`.
    pub comments: Vec<Remark>,
    /// What did not come across, in sentences for the person.
    pub notes: Vec<String>,
}

fn ending(path: &Path) -> String {
    let ending = path.extension().and_then(|e| e.to_str());
    ending.unwrap_or_default().to_ascii_lowercase()
}

/// What a `.doc` really is. Many programs call something else that, for Word
/// to open.
fn kind_of_doc(bytes: &[u8]) -> Result<&'static str, &'static str> {
    match bytes.trim_ascii_start() {
        b if b.starts_with(b"{\\rtf") => Ok("rtf"),
        b if b.starts_with(b"PK") => Ok("docx"),
        b if b.starts_with(b"<") => Ok("html"),
        _ => Err(OLD_WORD),
    }
}

/// Whether the document at `path` can be seen at once to be one that Quoin
/// does not read, from how it starts. The error is a sentence for the person,
/// who is not asked where to keep it first (issue #584).
pub fn check(path: &Path) -> Result<(), String> {
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(1024).read_to_end(&mut start));
    read.map_err(|e| e.to_string())?;
    match ending(path).as_str() {
        "doc" => kind_of_doc(&start).map(|_| ())?,
        "docx" | "docm" | "dotx" => docx::is_open(&start)?,
        _ => {}
    }
    Ok(())
}

/// Reads the document at `path`, by its extension. Pictures it names are
/// looked for from the folder it is in. The error is a sentence for the
/// person.
pub fn import(path: &Path) -> Result<Imported, String> {
    let mut ext = ending(path);
    if !EXTENSIONS.contains(&ext.as_str()) {
        return Err(
            "Choose a Word document (.docx), a LibreOffice document (.odt), a rich text file (.rtf), a Markdown file (.md), a LaTeX file (.tex) or a web page (.html).".into(),
        );
    }
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_SOURCE_BYTES {
        return Err("That file is over 200 MB, which is more than Quoin can import.".into());
    }
    let mut bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if ext == "doc" {
        ext = kind_of_doc(&bytes)?.into();
    }
    match ext.as_str() {
        "odt" | "ott" => bytes = odt::as_word(bytes)?,
        "rtf" => bytes = rtf::as_word(&bytes)?,
        _ => {}
    }
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut notes = Notes::default();
    let mut pictures = Pictures::default();
    let file_name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    let mut comments = Vec::new();
    let mut doc = match ext.as_str() {
        "md" | "markdown" => {
            markdown::read(&text(bytes)?, folder, false, &mut pictures, &mut notes)
        }
        // Quarto and R Markdown, which run through Pandoc.
        "qmd" | "rmd" => markdown::read(&text(bytes)?, folder, true, &mut pictures, &mut notes),
        "html" | "htm" | "xhtml" => {
            web::read(&web::letters(bytes), folder, &mut pictures, &mut notes)
        }
        "tex" => latex::read(bytes, folder, &mut pictures, &mut notes)?,
        _ => {
            let write = |mut doc: model::Doc| {
                doc.name = doc.name.or_else(|| file_name.clone());
                doc.join_boxes();
                doc.join_kept();
                doc.settle_boxes();
                numbers::settle(&mut doc);
                doc.settle_spaces();
                doc.settle_chapters();
                doc.settle_dark_cells();
                typst::write(&doc)
            };
            let doc;
            (doc, comments) = docx::read(bytes, &mut pictures, &mut notes, write)?;
            doc
        }
    };
    doc.name = doc.name.or(file_name);
    if matches!(
        ext.as_str(),
        "docx" | "docm" | "dotx" | "odt" | "ott" | "rtf"
    ) {
        doc.join_boxes();
        doc.join_kept();
    }
    doc.settle_boxes();
    let mixed = numbers::settle(&mut doc);
    if mixed.levels {
        notes.add(notes::Kind::ListNumbers, "");
    }
    if mixed.clauses {
        notes.add(notes::Kind::ClauseNumbers, "");
    }
    doc.settle_spaces();
    doc.settle_chapters();
    doc.settle_dark_cells();
    doc.settle_notes();
    if doc.index {
        pictures.files.push((INDEX_FILE.into(), INDEX_TYPST.into()));
    }
    if doc.charts {
        pictures.files.push((DATA_FILE.into(), DATA_LIBRARY.into()));
    }
    let mut styles = String::new();
    for s in &doc.styles {
        styles = with_style(&styles, &s.name, !s.character, &s.look);
        styles = with_next(&styles, &s.name, s.next.as_deref());
    }
    if !styles.is_empty() {
        pictures
            .files
            .push((STYLES_FILE.into(), styles.into_bytes()));
    }
    Ok(Imported {
        main: typst::write(&doc),
        files: pictures.files,
        comments,
        notes: notes.sentences(),
    })
}

/// The extensions [`template`] reads. What a file has of macros is left.
pub const TEMPLATE_EXTENSIONS: &[&str] = &["dotx", "docx", "dotm", "docm"];

/// Makes a template called `title` from the Word file at `path`. The error
/// is a sentence for the person.
pub fn template(path: &Path, title: &str) -> Result<Template, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_SOURCE_BYTES {
        return Err("That file is over 200 MB, which is more than Quoin can read.".into());
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    docx::template(bytes, name.as_deref().unwrap_or("a Word file"), title)
}

/// A text file's text, without the mark some Windows programs start it
/// with. UTF-16 is read too, since Notepad offers it.
fn text(bytes: Vec<u8>) -> Result<String, String> {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| read([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] => return Ok(utf16(rest, u16::from_le_bytes)),
        [0xfe, 0xff, rest @ ..] => return Ok(utf16(rest, u16::from_be_bytes)),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()),
        _ => String::from_utf8(bytes),
    }
    .map_err(|_| {
        "That file is not plain text in UTF-8. Save it as UTF-8 and import it again.".into()
    })
}
