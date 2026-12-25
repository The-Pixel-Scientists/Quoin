// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a connected assistant can ask for: reading the documents open now,
//! seeing their pages, and, when the person has allowed it, small changes.
//!
//! Only the `.typ` files the document lists can be read, so nothing hidden,
//! outside the folder or in a data file is ever sent. Where the folder is
//! on the computer is not told either.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use quoin_compile::{Diagnostic, ExportFormat};
use quoin_source::{BlockKind, BlockKindView, BlockView, Document, EditError, PhraseError};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::document::{Documents, Open, list_files};
use crate::editor::EditorDoc;

/// The most text one answer holds, in characters. The rest is there to ask for.
const MOST_TEXT: usize = 40_000;
/// The most pictures of pages in one answer.
const MOST_PAGES: usize = 4;
/// The largest PDF sent whole.
const MOST_PDF: usize = 10 * 1024 * 1024;

/// The tools that change a document.
const CHANGES: &[&str] = &["replace_text", "insert_block", "delete_block"];

pub fn is_tool(name: &str) -> bool {
    list().iter().any(|t| t["name"] == name)
}

pub fn changes_documents(name: &str) -> bool {
    CHANGES.contains(&name)
}

/// The tools, in a fixed order, as `tools/list` gives them.
pub fn list() -> Vec<Value> {
    let tool = |name: &str, title: &str, about: &str, own: Value, required: &[&str]| {
        let mut properties = json!({
            "document": {"type": "string", "description": "The document's id from list_documents. Can be left out when only one is open."},
        });
        if let (Some(all), Value::Object(own)) = (properties.as_object_mut(), own) {
            all.extend(own);
        }
        if name == "list_documents" {
            properties = json!({});
        }
        let changes = changes_documents(name);
        json!({
            "name": name,
            "title": title,
            "description": about,
            "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
            "annotations": {
                "readOnlyHint": !changes,
                "destructiveHint": changes && name != "insert_block",
                "idempotentHint": !changes,
                "openWorldHint": false,
            },
        })
    };
    let file = json!({"type": "string", "description": "A .typ file of the document, such as chapters/one.typ. Left out, the main file."});
    let revision = json!({"type": "string", "description": "The revision read_text or the last change gave, so a block number is never used on text that has moved."});
    let change = "Only when the person has allowed changes in Quoin's Preferences. The change shows in their window, is not saved until they save, and is one step they can undo.";
    vec![
        tool(
            "list_documents",
            "List the open documents",
            "The documents open in Quoin now, with their Typst files.",
            json!({}),
            &[],
        ),
        tool(
            "read_outline",
            "Read the outline",
            "The headings of every file, with their block numbers, the names cross-references can point at, and how many words there are.",
            json!({}),
            &[],
        ),
        tool(
            "list_slots",
            "List the template's slots",
            "The named places the document's template gives its writing, such as the title and the summary: what each is for, whether it is empty, how its words begin, and the block that marks where it starts. To fill one, add a block after its marker. A slot with no block is not in the file, and the person has to add it. Empty for a document with no template.",
            json!({"file": file}),
            &[],
        ),
        tool(
            "read_text",
            "Read the text",
            "A file's text as a reader sees it, as numbered blocks: headings, paragraphs and list items. Notes, maths and pictures stand in the text, in square brackets or as Typst. A locked block is code Quoin leaves alone; read_source shows it. One with a slot marks where that part of the template starts. A prompt says what to write there and is never printed: replace all of its text.",
            json!({
                "file": file,
                "from": {"type": "integer", "minimum": 0, "description": "The block to start at. A long file is given in parts, each naming the next."},
            }),
            &[],
        ),
        tool(
            "read_source",
            "Read the Typst source",
            "A file's Typst source, line by line.",
            json!({
                "file": file,
                "from_line": {"type": "integer", "minimum": 1, "description": "The line to start at. A long file is given in parts, each naming the next."},
            }),
            &[],
        ),
        tool(
            "check_document",
            "Check the document",
            "Sets the document's pages and gives how many there are, with any errors and warnings.",
            json!({}),
            &[],
        ),
        tool(
            "page_images",
            "See pages",
            "Pictures of up to four pages, as they will print.",
            json!({
                "pages": {"type": "array", "items": {"type": "integer", "minimum": 1}, "minItems": 1, "maxItems": MOST_PAGES, "description": "Page numbers, counted from 1. Left out, the first page."},
                "ppi": {"type": "integer", "minimum": 50, "maximum": 200, "description": "Pixels per inch: 100 unless you ask."},
            }),
            &[],
        ),
        tool(
            "read_pdf",
            "Get the PDF",
            "The whole document as a PDF.",
            json!({}),
            &[],
        ),
        tool(
            "replace_text",
            "Change some words",
            &format!(
                "Changes one phrase to another. Give the phrase as read_text shows it, long enough to be there only once. The new words are plain text: Typst marks in them are shown, not run. {change}"
            ),
            json!({
                "file": file,
                "find": {"type": "string", "description": "The words to change, within one block."},
                "replace": {"type": "string", "description": "What they become. Words the two share are left untouched, with their emphasis and notes."},
                "block": {"type": "integer", "minimum": 0, "description": "Look in this block only."},
                "revision": revision,
            }),
            &["find", "replace"],
        ),
        tool(
            "insert_block",
            "Add a block",
            &format!("Adds a heading, a paragraph or a list item, as plain text. {change}"),
            json!({
                "file": file,
                "after": {"type": "integer", "minimum": 0, "description": "The block it goes after. Left out, the end of the file."},
                "kind": {"type": "string", "enum": ["paragraph", "heading", "bullet", "numbered"]},
                "level": {"type": "integer", "minimum": 1, "maximum": 6, "description": "A heading's level: 1 unless you say."},
                "text": {"type": "string", "description": "Its words, with no line breaks. Add one block for each paragraph."},
                "revision": revision,
            }),
            &["kind", "text", "revision"],
        ),
        tool(
            "delete_block",
            "Take out a block",
            &format!("Takes out a block, with any list items nested under it. {change}"),
            json!({"file": file, "block": {"type": "integer", "minimum": 0}, "revision": revision}),
            &["block", "revision"],
        ),
    ]
}

/// A change an assistant asked for, made when the person's window takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub change: Change,
    /// The text the block numbers belong to.
    pub revision: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Replace {
        block: Option<usize>,
        find: String,
        with: String,
    },
    Insert {
        after: Option<usize>,
        kind: BlockKind,
        text: String,
    },
    Remove {
        block: usize,
    },
}

/// Names a text, so a change can tell whether it is still the one read.
pub fn revision(source: &str) -> String {
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Why a change was refused, in words for the assistant.
pub fn refusal(e: PhraseError) -> String {
    match e {
        PhraseError::NotFound => "No block reads that way. Use read_text and give the words exactly as it shows them, within one block.".into(),
        PhraseError::Several(blocks) => format!(
            "Those words are there {} times, in blocks {}. Give more of the words around them, or the block.",
            blocks.len(),
            blocks.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
        ),
        PhraseError::CrossesMarkup => "The words that change are partly emphasised, or touch maths, a reference or something else that is not plain text. Change the plain words on each side of it one at a time.".into(),
        PhraseError::Same => "It reads that way already, so there was nothing to change.".into(),
        PhraseError::Empties => "Nothing would be left of that block. Use delete_block to take it out.".into(),
        PhraseError::Edit(EditError::Locked | EditError::ChangesLocked) => "That holds Typst that Quoin leaves alone, so only the person can change it.".into(),
        PhraseError::Edit(EditError::LineBreak) => "Text may not hold line breaks. Add one block for each paragraph with insert_block.".into(),
        PhraseError::Edit(EditError::OutOfBounds | EditError::WrongKind) => "There is no text block with that number. Use read_text for the numbers.".into(),
        PhraseError::Edit(EditError::BadLevel) => "Headings go from level 1 to 6.".into(),
        PhraseError::Edit(_) => "That change would break something around it, so it was not made.".into(),
    }
}

/// What a tool answers: its data, and any pictures or files with it.
pub struct Answer {
    data: Value,
    attached: Vec<Value>,
}

impl From<Value> for Answer {
    fn from(data: Value) -> Self {
        Self {
            data,
            attached: Vec::new(),
        }
    }
}

/// The MCP result for an answer or a refusal.
pub fn result(answer: Result<Answer, String>) -> Value {
    match answer {
        Ok(a) => {
            let mut content = vec![json!({"type": "text", "text": a.data.to_string()})];
            content.extend(a.attached);
            json!({"content": content, "structuredContent": a.data, "isError": false})
        }
        Err(why) => json!({"content": [{"type": "text", "text": why}], "isError": true}),
    }
}

/// Hands a change to the window showing a document: its label, the file and
/// the change. Answers once the window has made it, with what it says now.
pub type AskWindow<'a> = &'a dyn Fn(&str, &str, Wanted) -> Result<Value, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhichDocument {
    document: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhichFile {
    document: Option<String>,
    file: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadText {
    document: Option<String>,
    file: Option<String>,
    from: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadSource {
    document: Option<String>,
    file: Option<String>,
    from_line: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageImages {
    document: Option<String>,
    pages: Option<Vec<usize>>,
    ppi: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplaceText {
    document: Option<String>,
    file: Option<String>,
    find: String,
    replace: String,
    block: Option<usize>,
    revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NewKind {
    Paragraph,
    Heading,
    Bullet,
    Numbered,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InsertBlock {
    document: Option<String>,
    file: Option<String>,
    after: Option<usize>,
    kind: NewKind,
    level: Option<u8>,
    text: String,
    revision: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteBlock {
    document: Option<String>,
    file: Option<String>,
    block: usize,
    revision: String,
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("Those arguments do not fit the tool: {e}."))
}

/// Runs one tool over the open documents.
pub fn run(
    documents: &Documents,
    name: &str,
    args: Value,
    ask: AskWindow,
) -> Result<Answer, String> {
    match name {
        "list_documents" => {
            read::<Nothing>(args)?;
            let mut all = Vec::new();
            for (id, open) in documents.all() {
                let open = lock(&open)?;
                all.push(json!({
                    "document": id,
                    "name": open.name(),
                    "main": open.location.main,
                    "files": typst_files(&open),
                }));
            }
            Ok(json!({"documents": all}).into())
        }
        "read_outline" => {
            let (id, open) = find(documents, read::<WhichDocument>(args)?.document)?;
            let open = lock(&open)?;
            let mut files = Vec::new();
            for file in typst_files(&open) {
                let doc = mapped(&open, &text_of(&open, &file)?);
                let headings: Vec<Value> = doc
                    .view()
                    .iter()
                    .filter_map(|b| match b.kind {
                        BlockKindView::Heading { level } => {
                            Some(json!({"block": b.index, "level": level, "text": b.reading()}))
                        }
                        _ => None,
                    })
                    .collect();
                let names: Vec<Value> = doc
                    .targets()
                    .iter()
                    .map(|t| json!({"name": t.name, "text": t.text}))
                    .collect();
                files.push(json!({
                    "file": file,
                    "words": doc.counts().words,
                    "headings": headings,
                    "names": names,
                }));
            }
            Ok(json!({"document": id, "main": open.location.main, "files": files}).into())
        }
        "list_slots" => {
            let a: WhichFile = read(args)?;
            let (id, open) = find(documents, a.document)?;
            let open = lock(&open)?;
            let file = file_of(&open, a.file)?;
            let text = text_of(&open, &file)?;
            let doc = mapped(&open, &text);
            let view = doc.view();
            let slots: Vec<Value> = doc
                .slots()
                .into_iter()
                .map(|s| {
                    let mut out = json!({
                        "slot": s.name,
                        "label": s.label,
                        "holds": s.kind,
                        "main": s.main,
                        "in_template": s.declared,
                        "empty": s.empty,
                        "text": s.text,
                    });
                    if !s.hint.is_empty() {
                        out["hint"] = json!(s.hint);
                    }
                    // Two markers may share a name; the slot is the first.
                    if let Some(at) = s.marker
                        && let Some(b) = view.iter().find(|b| b.range.start == at.start)
                    {
                        out["block"] = json!(b.index);
                    }
                    out
                })
                .collect();
            Ok(
                json!({"document": id, "file": file, "revision": revision(&text), "slots": slots})
                    .into(),
            )
        }
        "read_text" => {
            let a: ReadText = read(args)?;
            let (id, open) = find(documents, a.document)?;
            let open = lock(&open)?;
            let file = file_of(&open, a.file)?;
            let text = text_of(&open, &file)?;
            let mut blocks = Vec::new();
            let mut size = 0;
            let mut next = None;
            for b in mapped(&open, &text).view() {
                if b.index < a.from.unwrap_or(0)
                    || matches!(b.kind, BlockKindView::Break | BlockKindView::Comment)
                {
                    continue;
                }
                let shown = block(&b);
                let length = shown["text"].as_str().map_or(0, |t| t.chars().count());
                if !blocks.is_empty() && size + length > MOST_TEXT {
                    next = Some(b.index);
                    break;
                }
                size += length;
                blocks.push(shown);
            }
            let mut out = json!({"document": id, "file": file, "revision": revision(&text), "blocks": blocks});
            if let Some(next) = next {
                out["next_from"] = json!(next);
            }
            Ok(out.into())
        }
        "read_source" => {
            let a: ReadSource = read(args)?;
            let (id, open) = find(documents, a.document)?;
            let open = lock(&open)?;
            let file = file_of(&open, a.file)?;
            let text = text_of(&open, &file)?;
            let first = a.from_line.unwrap_or(1).max(1);
            let mut part = String::new();
            let mut next = None;
            for (n, line) in text.split_inclusive('\n').enumerate().skip(first - 1) {
                if !part.is_empty() && part.len() + line.len() > MOST_TEXT {
                    next = Some(n + 1);
                    break;
                }
                part.push_str(line);
            }
            let mut out = json!({"document": id, "file": file, "from_line": first, "source": part});
            if let Some(next) = next {
                out["next_from_line"] = json!(next);
            }
            Ok(out.into())
        }
        "check_document" => {
            let (id, open) = find(documents, read::<WhichDocument>(args)?.document)?;
            let mut open = lock(&open)?;
            let (pages, diagnostics) = open.compiler.pages();
            let problems = problems(&open, &diagnostics);
            Ok(match pages {
                Some(p) => json!({"document": id, "pages": p.count(), "problems": problems}),
                None => json!({"document": id, "pages": null, "problems": problems}),
            }
            .into())
        }
        "page_images" => {
            let a: PageImages = read(args)?;
            let wanted = a.pages.unwrap_or_else(|| vec![1]);
            if wanted.is_empty() || wanted.len() > MOST_PAGES {
                return Err(format!("Ask for 1 to {MOST_PAGES} pages at a time."));
            }
            let ppi = a.ppi.unwrap_or(100).clamp(50, 200);
            let (id, open) = find(documents, a.document)?;
            // Drawn after the lock is let go, so typing never waits for it.
            let pages = pages_of(&open)?;
            let mut attached = Vec::new();
            for n in &wanted {
                let png = n
                    .checked_sub(1)
                    .and_then(|i| pages.png(i, ppi))
                    .ok_or_else(|| match pages.count() {
                        1 => "The document has 1 page.".to_string(),
                        count => format!("The document has {count} pages, counted from 1."),
                    })?
                    .map_err(|e| format!("Page {n} could not be drawn: {e}."))?;
                attached.push(
                    json!({"type": "image", "mimeType": "image/png", "data": BASE64.encode(png)}),
                );
            }
            Ok(Answer {
                data: json!({"document": id, "pages": wanted, "of": pages.count()}),
                attached,
            })
        }
        "read_pdf" => {
            let (id, open) = find(documents, read::<WhichDocument>(args)?.document)?;
            let mut open = lock(&open)?;
            let files = open
                .compiler
                .export(&ExportFormat::Pdf { standard: None })
                .map_err(|d| broken(&open, &d))?;
            let pdf = files.first().ok_or("There is no PDF.")?;
            if pdf.len() > MOST_PDF {
                return Err(
                    "The PDF is too big to send. Use page_images, or ask the person to export it."
                        .into(),
                );
            }
            Ok(Answer {
                data: json!({"document": id, "bytes": pdf.len()}),
                attached: vec![json!({"type": "resource", "resource": {
                    "uri": format!("quoin://{id}/document.pdf"),
                    "mimeType": "application/pdf",
                    "blob": BASE64.encode(pdf),
                }})],
            })
        }
        "replace_text" => {
            let a: ReplaceText = read(args)?;
            let change = Change::Replace {
                block: a.block,
                find: a.find,
                with: a.replace,
            };
            changed(documents, a.document, a.file, a.revision, change, ask)
        }
        "insert_block" => {
            let a: InsertBlock = read(args)?;
            let kind = match a.kind {
                NewKind::Paragraph => BlockKind::Paragraph,
                NewKind::Heading => BlockKind::Heading(a.level.unwrap_or(1)),
                NewKind::Bullet => BlockKind::ListItem,
                NewKind::Numbered => BlockKind::EnumItem,
            };
            let change = Change::Insert {
                after: a.after,
                kind,
                text: a.text,
            };
            changed(documents, a.document, a.file, Some(a.revision), change, ask)
        }
        "delete_block" => {
            let a: DeleteBlock = read(args)?;
            let change = Change::Remove { block: a.block };
            changed(documents, a.document, a.file, Some(a.revision), change, ask)
        }
        _ => Err("There is no such tool.".into()),
    }
}

fn changed(
    documents: &Documents,
    document: Option<String>,
    file: Option<String>,
    revision: Option<String>,
    change: Change,
    ask: AskWindow,
) -> Result<Answer, String> {
    let (id, open) = find(documents, document)?;
    // The lock goes before the window is asked: it needs it to answer.
    let file = file_of(&*lock(&open)?, file)?;
    let mut now = ask(&id, &file, Wanted { change, revision })?;
    now["document"] = json!(id);
    now["file"] = json!(file);
    Ok(now.into())
}

fn lock(open: &Arc<Mutex<Open>>) -> Result<MutexGuard<'_, Open>, String> {
    open.lock()
        .map_err(|_| "That document has to be opened again in Quoin.".into())
}

fn find(
    documents: &Documents,
    wanted: Option<String>,
) -> Result<(String, Arc<Mutex<Open>>), String> {
    let mut all = documents.all();
    match wanted {
        Some(id) => all.into_iter().find(|(i, _)| *i == id).ok_or_else(|| {
            "No open document has that id. list_documents gives the ones there are.".into()
        }),
        None if all.len() == 1 => Ok(all.remove(0)),
        None if all.is_empty() => {
            Err("No document is open in Quoin. Ask the person to open one.".into())
        }
        None => {
            Err("Several documents are open. Say which, with an id from list_documents.".into())
        }
    }
}

fn typst_files(open: &Open) -> Vec<String> {
    let mut files = list_files(&open.location.root);
    files.retain(|f| f.ends_with(".typ"));
    files
}

fn file_of(open: &Open, wanted: Option<String>) -> Result<String, String> {
    let file = wanted.unwrap_or_else(|| open.location.main.clone());
    // Only a file the document lists: never a hidden one or one outside.
    if typst_files(open).contains(&file) {
        Ok(file)
    } else {
        Err("The document has no .typ file of that name. list_documents gives its files.".into())
    }
}

/// A file's text as the person has it now, saved or not.
fn text_of(open: &Open, file: &str) -> Result<String, String> {
    match open.compiler.unsaved(file) {
        Some(text) => Ok(text.to_string()),
        None => std::fs::read_to_string(crate::document::inside(&open.location.root, file)?)
            .map_err(|_| format!("{file} could not be read.")),
    }
}

fn mapped(open: &Open, text: &str) -> Document {
    EditorDoc::with(text, open.config()).into_document()
}

/// A block as read_text gives it.
pub fn block(b: &BlockView) -> Value {
    let kind = match b.kind {
        BlockKindView::Paragraph => "paragraph",
        BlockKindView::Heading { .. } => "heading",
        BlockKindView::ListItem => "bullet",
        BlockKindView::TickItem { .. } => "tick",
        BlockKindView::EnumItem => "numbered",
        BlockKindView::TermItem => "term",
        BlockKindView::Locked => "locked",
        BlockKindView::Break | BlockKindView::Comment => "other",
    };
    let mut out = json!({"block": b.index, "kind": kind, "text": b.reading()});
    if let BlockKindView::Heading { level } = b.kind {
        out["level"] = json!(level);
    }
    if let BlockKindView::TickItem { done } = b.kind {
        out["done"] = json!(done);
    }
    if b.depth > 0 {
        out["depth"] = json!(b.depth);
    }
    if b.prompt {
        out["prompt"] = json!(true);
    }
    if let Some(slot) = &b.slot {
        out["slot"] = json!(slot);
    }
    out
}

fn problems(open: &Open, diagnostics: &[Diagnostic]) -> Vec<Value> {
    diagnostics
        .iter()
        .map(|d| {
            let mut out = json!({"severity": d.severity, "message": d.message});
            if !d.hints.is_empty() {
                out["hints"] = json!(d.hints);
            }
            if let Some(file) = &d.file {
                out["file"] = json!(file);
                if let (Some((start, _)), Ok(text)) = (d.range, text_of(open, file))
                    && let Some(before) = text.get(..start)
                {
                    out["line"] = json!(before.matches('\n').count() + 1);
                }
            }
            out
        })
        .collect()
}

fn broken(open: &Open, diagnostics: &[Diagnostic]) -> String {
    let problems = Value::from(problems(open, diagnostics));
    format!("The document has errors, so there are no pages: {problems}")
}

fn pages_of(open: &Arc<Mutex<Open>>) -> Result<quoin_compile::Pages, String> {
    let mut open = lock(open)?;
    let (pages, diagnostics) = open.compiler.pages();
    pages.ok_or_else(|| broken(&open, &diagnostics))
}
