// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pasting what was copied from a web page, an email or a word processor
//! (issue #206). The page reads the clipboard into these few kinds of block;
//! here they are written as Typst by the same code that writes an import,
//! and the source mapper puts that where the cursor is.

use std::collections::HashSet;

use quoin_import::model::{
    Align, Block, Captioned, Cell, Cited, Form, Inline, Mark, Picture, Table, Width,
};
use quoin_import::{lift_alignment, markup, words};
use quoin_source::{Document, EditError, Entry, Language, Patch};
use serde::Deserialize;

use crate::editor::SideName;

/// The most pieces of text and blocks taken with their formatting. A larger
/// paste, such as a whole spreadsheet, is pasted as plain words.
const MOST: usize = 5_000;

/// The most letters in what is taken for a title.
const LONGEST_TITLE: usize = 150;

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Rich {
    Paragraph {
        runs: Vec<Run>,
    },
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    List {
        /// The first number, or nothing for bullets.
        start: Option<u64>,
        items: Vec<Vec<Rich>>,
    },
    Quote {
        blocks: Vec<Rich>,
    },
    /// Paragraphs in the middle or on the right.
    Aligned {
        side: SideName,
        blocks: Vec<Rich>,
    },
    Code {
        text: String,
    },
    Table {
        /// How many of the first rows are headings.
        header: usize,
        rows: Vec<Vec<RichCell>>,
        #[serde(default)]
        caption: Vec<Run>,
    },
    /// A picture whose file is in the document's folder already (#555).
    Picture {
        path: String,
        #[serde(default)]
        alt: String,
        /// In centimetres.
        width: Option<f64>,
        side: Option<SideName>,
        #[serde(default)]
        caption: Vec<Run>,
    },
    /// The table of contents, or the list of the pictures or tables.
    Contents {
        of: ContentsOf,
        title: Option<String>,
    },
    Rule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentsOf {
    Headings,
    Pictures,
    Tables,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RichCell {
    blocks: Vec<Rich>,
    columns: usize,
    rows: usize,
    #[serde(default)]
    side: Option<SideName>,
}

/// A citation that reads otherwise than its style has it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CiteForm {
    /// The year alone, after a sentence that names the authors.
    Year,
    /// The authors as part of the sentence.
    Prose,
    /// The page that what a cross-reference points at is on (#533).
    Page,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Run {
    Text {
        text: String,
        #[serde(default)]
        marks: Vec<RichMark>,
        /// A web or mail address.
        link: Option<String>,
        /// The colour the words were given in Quoin, as `#rrggbb`.
        colour: Option<String>,
        /// The size they were given there, in hundredths of that around them.
        size: Option<u16>,
        /// The code of the language they were said to be in there (#497).
        language: Option<String>,
    },
    /// A mark for the index or the glossary, copied within Quoin (#307).
    Entry {
        entry: Entry,
    },
    /// A reference or citation, copied within Quoin.
    Reference {
        reference: String,
        /// The page or other words after a citation.
        words: Option<String>,
        /// How a citation reads, when not as its style has it.
        #[serde(default)]
        form: Option<CiteForm>,
        /// How it read where it was copied.
        #[serde(default)]
        shown: String,
    },
    /// An equation as Typst writes it, dollars included.
    Math {
        math: String,
    },
    /// One from a web page or from Word, as it is written there (#568).
    Equation {
        equation: Elsewhere,
        /// On a line of its own.
        #[serde(default)]
        block: bool,
        #[serde(default)]
        shown: String,
    },
    Footnote {
        footnote: String,
    },
    Break {
        #[allow(dead_code)]
        r#break: bool,
    },
}

/// An equation as another program has it.
#[derive(Debug, Clone, Deserialize)]
pub struct Elsewhere {
    tex: Option<String>,
    /// Its MathML, or what Word has for that.
    xml: Option<String>,
}

/// In the order they go round words, outermost first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RichMark {
    Strong,
    Emph,
    Underline,
    Strike,
    Highlight,
    Super,
    Sub,
    Code,
}

/// Patch to paste `blocks` at `at`, with where the cursor goes; `text` is
/// the same as plain words, for where the formatting cannot go.
pub fn paste(
    doc: &Document,
    at: usize,
    blocks: &[Rich],
    text: &str,
) -> Result<(Patch, Option<usize>), EditError> {
    let cells = cells_of(blocks, text);
    if !cells.is_empty() && doc.in_table(at) {
        let (patch, caret) = doc.fill_cells(at, &cells)?;
        return Ok((patch, Some(caret)));
    }
    match formatted(doc, at, blocks, text) {
        Some((patch, caret)) => Ok((patch, Some(caret))),
        None => Ok((doc.paste_text(at, text)?, None)),
    }
}

/// Turns the references in `blocks` to what this document does not have,
/// which would stop its pages, into the words they showed.
pub fn settle(blocks: &mut [Rich], known: &impl Fn(&str) -> bool) {
    let runs = |runs: &mut Vec<Run>| {
        for run in runs {
            if let Run::Reference {
                reference, shown, ..
            } = run
                && !known(reference)
            {
                let text = match shown.is_empty() {
                    true => format!("@{reference}"),
                    false => std::mem::take(shown),
                };
                *run = Run::Text {
                    text,
                    marks: Vec::new(),
                    link: None,
                    colour: None,
                    size: None,
                    language: None,
                };
            }
        }
    };
    for block in blocks {
        match block {
            Rich::Paragraph { runs: r } | Rich::Heading { runs: r, .. } => runs(r),
            Rich::List { items, .. } => items.iter_mut().for_each(|i| settle(i, known)),
            Rich::Quote { blocks } | Rich::Aligned { blocks, .. } => settle(blocks, known),
            Rich::Table { rows, caption, .. } => {
                let cells = rows.iter_mut().flatten();
                cells.for_each(|c| settle(&mut c.blocks, known));
                runs(caption);
            }
            Rich::Picture { caption, .. } => runs(caption),
            Rich::Code { .. } | Rich::Contents { .. } | Rich::Rule => {}
        }
    }
}

/// Whether there is a reference in `blocks`.
pub fn refers(blocks: &[Rich]) -> bool {
    any(blocks, &|r| matches!(r, Run::Reference { .. }))
}

/// Whether there is a mark for the index or the glossary in `blocks`.
pub fn marks(blocks: &[Rich]) -> bool {
    any(blocks, &|r| matches!(r, Run::Entry { .. }))
}

fn any(blocks: &[Rich], is: &dyn Fn(&Run) -> bool) -> bool {
    let runs = |runs: &[Run]| runs.iter().any(is);
    blocks.iter().any(|b| match b {
        Rich::Paragraph { runs: r } | Rich::Heading { runs: r, .. } => runs(r),
        Rich::List { items, .. } => items.iter().any(|i| any(i, is)),
        Rich::Quote { blocks } | Rich::Aligned { blocks, .. } => any(blocks, is),
        Rich::Table { rows, caption, .. } => {
            runs(caption) || rows.iter().flatten().any(|c| any(&c.blocks, is))
        }
        Rich::Picture { caption, .. } => runs(caption),
        Rich::Code { .. } | Rich::Contents { .. } | Rich::Rule => false,
    })
}

/// The words of a heading or item copied on its own, or of a paragraph: a
/// program hands over the whole of its element for one word of it.
fn alone(rich: &[Rich]) -> Option<&[Run]> {
    match rich {
        [Rich::Paragraph { runs } | Rich::Heading { runs, .. }] => Some(runs),
        [Rich::Aligned { blocks, .. }] => alone(blocks),
        [Rich::List { items, .. }] => match items.as_slice() {
            [item] => match item.as_slice() {
                [Rich::Paragraph { runs }] => Some(runs),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

fn formatted(doc: &Document, at: usize, rich: &[Rich], text: &str) -> Option<(Patch, usize)> {
    if size(rich) > MOST {
        return None;
    }
    if let Some(runs) = alone(rich)
        && (matches!(rich, [Rich::Paragraph { .. }]) || doc.among_words(at))
    {
        return doc.paste_words(at, &spaced(&inlines(runs), text)).ok();
    }
    // One table of contents is enough for a document.
    let source = doc.source();
    let listed = source
        .match_indices("#outline(")
        .any(|(i, _)| !source[i..].starts_with("#outline(target"));
    let again = |b: &Rich| {
        matches!(
            b,
            Rich::Contents {
                of: ContentsOf::Headings,
                ..
            }
        )
    };
    let kept: Vec<Rich> = rich
        .iter()
        .filter(|b| !listed || !again(b))
        .cloned()
        .collect();
    // A whole document starts with its title, which goes in the empty one.
    if doc.in_empty_title(at)
        && let [Rich::Paragraph { runs }, rest @ ..] = &kept[..]
        && !rest.is_empty()
        && !runs.iter().any(|r| matches!(r, Run::Break { .. }))
    {
        let title = words(&inlines(runs));
        if title.chars().count() <= LONGEST_TITLE {
            let all = format!("#title[{title}]\n\n{}", markup(&written(rest)));
            if let Ok(made) = doc.paste_written(at, &all) {
                return Some(made);
            }
        }
    }
    put(doc, at, &written(&kept))
}

/// The markup of `runs`, with the space at either end of what was copied,
/// which is part of it.
fn spaced(runs: &[Inline], text: &str) -> String {
    let space = |is: bool| if is { " " } else { "" };
    let (before, after) = (space(text.starts_with(' ')), space(text.ends_with(' ')));
    format!("{before}{}{after}", words(runs))
}

/// `blocks` at `at`, as they are to be written.
fn put(doc: &Document, at: usize, blocks: &[Block]) -> Option<(Patch, usize)> {
    if blocks.is_empty() {
        return None;
    }
    if let [Block::List { items, .. }] = blocks
        && let Some(items) = flat(items)
        && let Ok(made) = doc.paste_items(at, &items)
    {
        return Some(made);
    }
    doc.paste_written(at, &markup(blocks)).ok()
}

/// Patch to paste what plain text said in Markdown (issue #529), as
/// [`paste`] does.
pub fn paste_blocks(
    doc: &Document,
    at: usize,
    blocks: &[Block],
    text: &str,
) -> Result<(Patch, Option<usize>), EditError> {
    if let [Block::Table(table)] = blocks
        && doc.in_table(at)
    {
        let rows = table.header.iter().chain(&table.rows).enumerate();
        let cells: Vec<_> = rows
            .flat_map(|(row, cells)| {
                let one = move |(column, c): (usize, &Cell)| (row, column, body_of(&c.blocks));
                cells.iter().enumerate().map(one)
            })
            .collect();
        let (patch, caret) = doc.fill_cells(at, &cells)?;
        return Ok((patch, Some(caret)));
    }
    let made = match blocks {
        [Block::Paragraph(runs)] => doc.paste_words(at, &spaced(runs, text)).ok(),
        _ => put(doc, at, blocks),
    };
    match made {
        Some((patch, caret)) => Ok((patch, Some(caret))),
        None => paste(doc, at, &[], text),
    }
}

/// What a cell with `blocks` in it has between its brackets.
fn body_of(blocks: &[Block]) -> String {
    match blocks {
        [Block::Paragraph(runs)] => words(runs),
        _ => markup(blocks).trim().to_string(),
    }
}

/// The most cells that go into those of a table in the document.
const MOST_CELLS: usize = 20_000;

/// The row, the column and the markup of each cell in what was copied, when
/// that is one table, or plain words with tabs between them, which is how a
/// spreadsheet has its cells without their look.
fn cells_of(rich: &[Rich], text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    match rich {
        [Rich::Table { rows, .. }] => {
            let mut taken = HashSet::new();
            for (row, cells) in rows.iter().enumerate() {
                let mut column = 0;
                for c in cells {
                    while taken.contains(&(row, column)) {
                        column += 1;
                    }
                    out.push((row, column, body_of(&written(&c.blocks))));
                    let (wide, deep) = (c.columns.clamp(1, 100), c.rows.clamp(1, 1000));
                    let places = (row..row + deep)
                        .flat_map(|r| (column..column + wide).map(move |c| (r, c)));
                    taken.extend(places);
                    if out.len() > MOST_CELLS || taken.len() > MOST_CELLS {
                        return Vec::new();
                    }
                }
            }
        }
        [] if text.contains('\t') => {
            for (row, line) in text.trim_end_matches(['\r', '\n']).lines().enumerate() {
                for (column, cell) in line.split('\t').enumerate() {
                    let body = words(&[Inline::Text(cell.trim().to_string())]);
                    out.push((row, column, body));
                }
                if out.len() > MOST_CELLS {
                    return Vec::new();
                }
            }
        }
        _ => {}
    }
    out
}

/// The items of a list with no list or anything else inside them.
fn flat(items: &[Vec<Block>]) -> Option<Vec<String>> {
    let words_of = |item: &Vec<Block>| match item.as_slice() {
        [Block::Paragraph(runs)] => Some(words(runs)),
        _ => None,
    };
    items.iter().map(words_of).collect()
}

fn size(blocks: &[Rich]) -> usize {
    let one = |b: &Rich| match b {
        Rich::Paragraph { runs } | Rich::Heading { runs, .. } => runs.len(),
        Rich::List { items, .. } => items.iter().map(|i| size(i)).sum(),
        Rich::Quote { blocks } | Rich::Aligned { blocks, .. } => size(blocks),
        Rich::Table { rows, .. } => rows.iter().flatten().map(|c| 1 + size(&c.blocks)).sum(),
        Rich::Code { .. } | Rich::Picture { .. } | Rich::Contents { .. } | Rich::Rule => 0,
    };
    blocks.iter().map(|b| 1 + one(b)).sum()
}

fn written(blocks: &[Rich]) -> Vec<Block> {
    let one = |b: &Rich| match b {
        Rich::Paragraph { runs } => Block::Paragraph(inlines(runs)),
        Rich::Heading { level, runs } => Block::Heading {
            level: (*level).clamp(1, 6),
            body: inlines(runs),
            label: None,
            unnumbered: false,
        },
        Rich::List { start, items } => Block::List {
            start: *start,
            form: Form::default(),
            loose: false,
            items: items.iter().map(|i| written(i)).collect(),
        },
        Rich::Quote { blocks } => Block::Quote(written(blocks)),
        Rich::Aligned { side, blocks } => Block::Aligned(align(*side), written(blocks)),
        Rich::Code { text } => Block::Code {
            language: None,
            text: text.clone(),
        },
        Rich::Table {
            header,
            rows,
            caption,
        } => {
            let row = |(at, cells): (usize, &Vec<RichCell>)| -> Vec<Cell> {
                let cell = |c: &RichCell| {
                    let mut blocks = written(&c.blocks);
                    if at < *header {
                        blocks.iter_mut().for_each(less_bold);
                    }
                    Cell {
                        columns: c.columns.clamp(1, 100),
                        rows: c.rows.clamp(1, 1000),
                        align: c.side.map_or(Align::Auto, align),
                        ..Cell::new(blocks)
                    }
                };
                cells.iter().map(cell).collect()
            };
            let mut rows: Vec<_> = rows.iter().enumerate().map(row).collect();
            let below = rows.split_off((*header).min(rows.len()));
            let mut table = Table {
                header: rows,
                rows: below,
                ..Table::default()
            };
            let wide = |row: &Vec<Cell>| row.iter().map(|c| c.columns).sum::<usize>();
            let columns = table.header.iter().chain(&table.rows).map(wide).max();
            lift_alignment(&mut table, columns.unwrap_or(0));
            with_caption(Block::Table(table), caption)
        }
        Rich::Picture {
            path,
            alt,
            width,
            side,
            caption,
        } => {
            // Each picture's own size, unless it fills the page.
            let width = width.filter(|w| (0.2..=60.0).contains(w)).map(|w| match w {
                w if w > 15.5 => Width::Percent(100.0),
                w => Width::Cm((w * 10.0).round() / 10.0),
            });
            let picture = Picture {
                path: path.clone(),
                alt: alt.clone(),
                width,
                side: side
                    .filter(|_| caption.is_empty())
                    .map_or(Align::Auto, align),
                chart: None,
            };
            with_caption(Block::Picture(picture), caption)
        }
        Rich::Contents { of, title } => {
            let title = title.clone();
            match of {
                ContentsOf::Headings => Block::Outline { depth: None, title },
                ContentsOf::Pictures => Block::Captions {
                    of: Captioned::Pictures,
                    title,
                },
                ContentsOf::Tables => Block::Captions {
                    of: Captioned::Tables,
                    title,
                },
            }
        }
        Rich::Rule => Block::Rule,
    };
    blocks.iter().map(one).collect()
}

fn align(side: SideName) -> Align {
    match side {
        SideName::Left => Align::Left,
        SideName::Center => Align::Centre,
        SideName::Right => Align::Right,
    }
}

/// Takes the bold off the words of a heading cell, which have it as they are.
fn less_bold(block: &mut Block) {
    let Block::Paragraph(runs) = block else {
        return;
    };
    let mut kept = Vec::with_capacity(runs.len());
    for run in runs.drain(..) {
        match run {
            Inline::Marked(Mark::Strong, inner) => kept.extend(inner),
            other => kept.push(other),
        }
    }
    *runs = kept;
}

fn with_caption(content: Block, caption: &[Run]) -> Block {
    if caption.is_empty() {
        return content;
    }
    Block::Figure {
        content: Box::new(content),
        caption: Some(inlines(caption)),
        label: None,
        kind: None,
        across: false,
    }
}

/// Whether this can be written as a label. The clipboard is anybody's, so
/// nothing else in it reaches Typst as anything but words.
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
}

fn inlines(runs: &[Run]) -> Vec<Inline> {
    let one = |r: &Run| match r {
        Run::Break { .. } => Inline::LineBreak,
        Run::Entry { entry } => entry
            .to_call()
            .map_or(Inline::Text(String::new()), Inline::Call),
        Run::Reference { reference, .. } if !is_name(reference) => {
            Inline::Text(format!("@{reference}"))
        }
        Run::Reference {
            reference,
            words,
            form,
            ..
        } if words.is_some() || matches!(form, Some(CiteForm::Year | CiteForm::Prose)) => {
            Inline::Cite {
                key: reference.clone(),
                how: match form {
                    Some(CiteForm::Year) => Cited::Year,
                    Some(CiteForm::Prose) => Cited::Prose,
                    Some(CiteForm::Page) | None => Cited::Plain,
                },
                detail: words.iter().cloned().map(Inline::Text).collect(),
            }
        }
        Run::Reference {
            reference, form, ..
        } => {
            use quoin_import::model::Reference;
            let says = match form {
                Some(CiteForm::Page) => Reference::Page,
                _ => Reference::Full,
            };
            Inline::Reference(reference.clone(), says)
        }
        Run::Math { math } if !quoin_source::is_plain_equation(math) => Inline::Text(math.clone()),
        Run::Math { math } => {
            let body = &math[1..math.len() - 1];
            match body.starts_with(char::is_whitespace) && body.ends_with(char::is_whitespace) {
                true => Inline::DisplayMath(body.to_string()),
                false => Inline::Math(body.to_string()),
            }
        }
        Run::Equation {
            equation,
            block,
            shown,
        } => {
            let made = quoin_import::equation(equation.tex.as_deref(), equation.xml.as_deref());
            match made.filter(|m| quoin_source::is_plain_equation(&format!("${m}$"))) {
                Some(made) if *block => Inline::DisplayMath(format!(" {made} ")),
                Some(made) => Inline::Math(made),
                None => Inline::Text(shown.clone()),
            }
        }
        Run::Footnote { footnote } => Inline::Footnote {
            name: String::new(),
            body: vec![Block::Paragraph(vec![Inline::Text(footnote.clone())])],
        },
        Run::Text {
            text,
            marks,
            link,
            colour,
            size,
            language,
        } => {
            let mut marks = marks.clone();
            marks.sort();
            let mut out = match marks.contains(&RichMark::Code) {
                true => Inline::Code(text.clone()),
                false => Inline::Text(text.clone()),
            };
            for mark in marks.iter().rev() {
                let mark = match mark {
                    RichMark::Strong => Mark::Strong,
                    RichMark::Emph => Mark::Emphasis,
                    RichMark::Underline => Mark::Underline,
                    RichMark::Strike => Mark::Strike,
                    RichMark::Highlight => Mark::Highlight,
                    RichMark::Super => Mark::Superscript,
                    RichMark::Sub => Mark::Subscript,
                    RichMark::Code => continue,
                };
                out = Inline::Marked(mark, vec![out]);
            }
            if let Some(colour) = colour.as_deref().and_then(rgb) {
                out = Inline::Marked(Mark::Colour(colour), vec![out]);
            }
            if let Some(size) = size.filter(|s| (10..=2000).contains(s)) {
                out = Inline::Marked(Mark::Size(size), vec![out]);
            }
            if let Some(language) = language.as_deref().and_then(Language::new) {
                out = Inline::Marked(Mark::Language(language), vec![out]);
            }
            match link {
                Some(url) if url.starts_with("http") || url.starts_with("mailto:") => {
                    Inline::Link {
                        url: url.clone(),
                        body: vec![out],
                    }
                }
                _ => out,
            }
        }
    };
    // A link's words may be cut into runs by the marks on them.
    let mut out: Vec<Inline> = Vec::new();
    for next in runs.iter().map(one) {
        match (out.last_mut(), next) {
            (Some(Inline::Link { url: a, body }), Inline::Link { url: b, body: more })
                if *a == b =>
            {
                body.extend(more);
            }
            (_, next) => out.push(next),
        }
    }
    out
}

/// `#rrggbb` as three numbers.
fn rgb(colour: &str) -> Option<[u8; 3]> {
    let digits = colour.strip_prefix('#')?;
    let n = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    (digits.len() == 6).then_some([r, g, b])
}

/// The copied picture, as a PNG; empty when there is none. WebKitGTK tells
/// the page nothing of a picture on the clipboard, so on Linux the page asks
/// here. Elsewhere a paste brings the picture with it.
#[tauri::command]
pub async fn pasted_picture<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
) -> Result<tauri::ipc::Response, String> {
    #[cfg(target_os = "linux")]
    let png = {
        let (send, mut answer) = tauri::async_runtime::channel(1);
        window
            .run_on_main_thread(move || {
                gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).request_image(
                    move |_, picture| {
                        let png = picture.and_then(|p| p.save_to_bufferv("png", &[]).ok());
                        let _ = send.try_send(png.unwrap_or_default());
                    },
                );
            })
            .map_err(|e| e.to_string())?;
        answer.recv().await.unwrap_or_default()
    };
    #[cfg(not(target_os = "linux"))]
    let png = {
        let _ = window;
        Vec::new()
    };
    Ok(tauri::ipc::Response::new(png))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quoin_source::Config;

    /// Pastes `blocks`, as the page sends them, at the `|` in `src`.
    fn pasted(src: &str, blocks: serde_json::Value, text: &str) -> String {
        let blocks: Vec<Rich> = serde_json::from_value(blocks).unwrap();
        let at = src.find('|').unwrap();
        let mut doc = Document::open(src.replace('|', ""), Config::default());
        let (patch, _) = paste(&doc, at, &blocks, text).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.error_count(), 0);
        doc.source().to_string()
    }

    #[test]
    fn paragraphs_in_the_middle_stay_there() {
        let line = |text: &str| serde_json::json!({"type": "paragraph", "runs": [{"text": text}]});
        let one =
            serde_json::json!([{"type": "aligned", "side": "center", "blocks": [line("Two")]}]);
        assert_eq!(
            pasted("One.\n\n|\n", one.clone(), "Two"),
            "One.\n\n#align(center)[Two]\n"
        );
        // Among other words it is only words.
        assert_eq!(pasted("One |more.\n", one, "Two "), "One Two more.\n");
        let both = serde_json::json!([
            {"type": "aligned", "side": "right", "blocks": [line("Two"), line("Three")]}, line("Four"),
        ]);
        let text = pasted("One.\n\n|\n", both, "Two\n\nThree\n\nFour");
        assert!(text.starts_with("One.\n\n#align(right)["), "{text}");
        assert!(text.ends_with("]\n\nFour\n"), "{text}");
    }

    #[test]
    fn a_paste_from_word_has_its_pictures_captions_and_contents() {
        let words = |text: &str| serde_json::json!([{"text": text}]);
        let cell = |text: &str, side: Option<&str>| serde_json::json!({"columns": 1, "rows": 1, "side": side, "blocks": [{"type": "paragraph", "runs": [{"text": text, "marks": ["strong"]}]}]});
        let copied = serde_json::json!([
            {"type": "contents", "of": "headings", "title": "Contents"},
            {"type": "picture", "path": "assets/picture.png", "alt": "A \"quay\"", "width": 7.01, "caption": words("The quay")},
            {"type": "picture", "path": "assets/b.png", "width": 30, "side": "right"},
            {"type": "table", "header": 1, "caption": words("Heights"), "rows": [
                [cell("Port", None), cell("Metres", None)],
                [cell("Hull", None), cell("7", Some("right"))],
                [cell("Whitby", None), cell("5", Some("right"))],
            ]},
        ]);
        let made = pasted("One.\n\n|\n", copied.clone(), "x");
        let expected = "One.\n\n#outline(title: [Contents])\n\n#figure(\n  image(\"assets/picture.png\", alt: \"A \\\"quay\\\"\", width: 7cm),\n  caption: [The quay],\n)\n\n#align(right, image(\"assets/b.png\", width: 100%))\n\n#figure(\n  table(\n    columns: 2,\n    align: (auto, right),\n    table.header[Port][Metres],\n    [*Hull*], [*7*],\n    [*Whitby*], [*5*],\n  ),\n  caption: [Heights],\n)\n";
        assert_eq!(made, expected);
        // In a new document its first line is the title, and the rest goes under that.
        let mut all = copied.as_array().unwrap().clone();
        all.insert(
            0,
            serde_json::json!({"type": "paragraph", "runs": words("Tides")}),
        );
        let new = pasted("#title[|]\n", serde_json::json!(all), "x");
        assert_eq!(
            new,
            format!("#title[Tides]\n\n{}", &expected["One.\n\n".len()..])
        );
        let under = pasted("#title[|]\n", copied.clone(), "x");
        assert!(under.starts_with("#title[]\n\n#outline("), "{under}");
        // A document that has its contents keeps the one.
        let again = pasted("#outline()\n\n|\n", copied, "x");
        assert_eq!(again.matches("#outline(").count(), 1, "{again}");
    }

    #[test]
    fn copied_cells_go_into_the_cells_of_a_table() {
        let cell = |text: &str, columns: usize| serde_json::json!({"columns": columns, "rows": 1, "blocks": [{"type": "paragraph", "runs": [{"text": text, "marks": ["strong"]}]}]});
        let copied = serde_json::json!([{"type": "table", "header": 0, "rows": [
            [cell("a", 1), cell("b*", 1)],
            [cell("c", 2)],
        ]}]);
        let table = "#table(\n  columns: 2,\n  align: (left, right),\n  table.header[Name][Age],\n  [Ann], [32|],\n  table.footer[All][1],\n)\n";
        // The table grows by a column and a row, above the footer.
        assert_eq!(
            pasted(table, copied.clone(), "a\tb*\nc"),
            "#table(\n  columns: 3,\n  align: (left, right, right),\n  table.header[Name][Age][],\n  [Ann], [*a*], [#strong[b\\*]],\n  [], [*c*], [],\n  table.footer[All][1][],\n)\n"
        );
        // Plain words with tabs, from the heading down.
        assert_eq!(
            pasted(
                &table.replace('|', "").replace("Name", "N|ame"),
                serde_json::json!([]),
                "x\ty\r\n1\t#2\r\n"
            ),
            "#table(\n  columns: 2,\n  align: (left, right),\n  table.header[x][y],\n  [1], [\\#2],\n  table.footer[All][1],\n)\n"
        );
        // Outside a table they are a table of their own, and words.
        let new = pasted("One.\n\n|\n", copied, "a\tb*\nc");
        assert!(new.contains("#table("), "{new}");
        assert!(!pasted("One | two.\n", serde_json::json!([]), "x\ty").contains("table"));
    }

    #[test]
    fn cells_do_not_take_the_place_of_a_layout() {
        let layout = "#grid(columns: 2, [Some |words], [Others])\n";
        let out = pasted(layout, serde_json::json!([]), "x\ty");
        assert!(out.contains("words]") && out.contains("[Others]"), "{out}");
    }

    #[test]
    fn cells_do_not_go_over_merged_ones_or_past_a_footer() {
        let table = "#table(\n  columns: 2,\n  table.cell(colspan: 2)[Both],\n  [a], table.cell(fill: red)[b],\n  table.footer[All][1],\n)\n";
        let at = |word: &str| table.find(word).unwrap() + 1;
        let doc = Document::open(table, Config::default());
        let fill = |word: &str, text: &str| paste(&doc, at(word), &[], text);
        assert_eq!(fill("Both", "x\ty").unwrap_err(), EditError::Merged);
        assert_eq!(
            fill("All", "x\ty\nz\tw").unwrap_err(),
            EditError::PastFooter
        );
        // A cell keeps its colour, and the cursor goes after the last words.
        let (patch, caret) = fill("[a]", "x\tyes").unwrap();
        let mut doc = Document::open(table, Config::default());
        doc.apply(&patch).unwrap();
        let mut now = doc.source().to_string();
        now.insert(caret.unwrap(), '|');
        assert!(
            now.contains("  [x], table.cell(fill: red)[yes|],\n"),
            "{now}"
        );
    }

    /// What is copied in Quoin from the first `<<` to `>>` in `src`, with
    /// `known` in the document it is pasted in.
    fn held(src: &str, known: &[&str]) -> Result<String, EditError> {
        let from = src.find("<<").unwrap();
        let to = src.find(">>").unwrap() - 2;
        let doc = Document::open(src.replace("<<", "").replace(">>", ""), Config::default());
        doc.held(
            from..to,
            &known.iter().map(|k| k.to_string()).collect(),
            &HashSet::new(),
        )
    }

    #[test]
    fn a_copy_in_quoin_keeps_pictures_names_and_other_typst() {
        let figure = "#figure(image(\"a.png\", alt: \"A\"), caption: [Cap]) <fig:a>";
        let all = format!(
            "One *two <<three* x.\n\n{figure}\n\n#let y = 3\n\n#lorem(5)\n\nSee @fig:a _more>> words_.\n"
        );
        assert_eq!(
            held(&all, &[]).unwrap(),
            format!("*three* x.\n\n{figure}\n\n\n\n#lorem(5)\n\nSee @fig:a _more_")
        );
        // The name stays with the one that has it.
        let again = held(&all, &["fig:a"]).unwrap();
        assert!(again.contains("caption: [Cap])\n"), "{again}");
        // A heading and an item stay what they are, taken from their start.
        assert_eq!(
            held("= <<Head\n\n- a\n- b>> c\n", &[]).unwrap(),
            "= Head\n\n- a\n- b"
        );
        assert_eq!(
            held("= He<<ad\n\n- a\n- b>> c\n", &[]).unwrap(),
            "ad\n\n- a\n- b"
        );
        // So does a title, and a paragraph set in the middle.
        let title = "#title[<<A *b*]\n\n#align(center)[Mid>>]\n";
        assert_eq!(
            held(title, &[]).unwrap(),
            "#title[A *b*]\n\n#align(center)[Mid]"
        );
        assert!(held("#title[A <<b]\n\n#lorem(5)>>\n", &[]).is_err());
        // Part of a caption, or a name that is nowhere, is not whole.
        assert!(
            held(
                "#figure(image(\"a.png\"), caption: [C<<ap])\n\nMore>>.\n",
                &[]
            )
            .is_err()
        );
        // A line break before a name still ends a line, and not its cell.
        let broken = "<<#table(\n  [A \\ <a>], [B \\\\ <b>],\n)>>\n";
        assert_eq!(
            held(broken, &["a", "b"]).unwrap(),
            "#table(\n  [A \\ ], [B \\\\],\n)"
        );
        assert!(held("<<See @gone.>>\n", &[]).is_err());
        assert!(held("<<See @gone.>>\n", &["gone"]).is_ok());
    }

    #[test]
    fn all_of_a_document_goes_back_after_a_cut() {
        let start = "#set page(paper: \"a4\")\n\n";
        let words = "#title[Tides]\n\n#set page(flipped: true)\n\n#outline()\n\n= One\n\nWords.\n\n#set page(flipped: false)\n\nLast.\n";
        let src = format!("{start}{words}");
        let mut doc = Document::open(src.as_str(), Config::default());
        let (from, to) = (src.find("Tides").unwrap(), src.rfind('\n').unwrap());
        doc.apply(&doc.delete_range(from..to).unwrap()).unwrap();
        assert_eq!(doc.source(), format!("{start}#title[]\n"));
        let held = (start.len()..src.len(), from - start.len()..to - start.len());
        let at = doc.source().find(']').unwrap();
        let (patch, _) = doc
            .paste_held(at, &src[held.0], held.1, &HashSet::new(), &HashSet::new())
            .unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), src);
        // From the middle of a title it is not whole.
        let whole = |from| doc.can_paste_held(&src, from..to, &HashSet::new(), &HashSet::new());
        assert!(whole(from) && !whole(from + 2));
        // Plain words of many lines do not all go in the title.
        let text = "One\n\nTwo\n\nThree";
        assert_eq!(
            pasted("#title[A |b]\n\nC.\n", serde_json::json!([]), text),
            "#title[A Oneb]\n\nTwo\n\nThree\n\nC.\n"
        );
        assert_eq!(
            pasted("#title[|]\n", serde_json::json!([]), text),
            "#title[One]\n\nTwo\n\nThree\n"
        );
        assert_eq!(
            pasted("#title[|]\n", serde_json::json!([]), "- a\n- b"),
            "#title[]\n\n- a\n- b\n"
        );
    }

    #[test]
    fn a_pasted_picture_has_the_cursor_under_it_and_a_deleted_one_leaves_no_gap() {
        let figure = "#figure(image(\"a.png\"), caption: [Cap]) <fig:a>";
        let paste = |src: &str, at: usize| {
            let mut doc = Document::open(src, Config::default());
            let made = doc.paste_held(
                at,
                figure,
                0..figure.len(),
                &HashSet::new(),
                &HashSet::new(),
            );
            let (patch, caret) = made.unwrap();
            doc.apply(&patch).unwrap();
            let mut now = doc.source().to_string();
            now.insert(caret, '|');
            now
        };
        assert_eq!(
            paste("One.\n\nTwo.\n", 4),
            format!("One.\n\n{figure}\n\n|Two.\n")
        );
        assert_eq!(paste("One.\n", 4), format!("One.\n\n{figure}\n\n|\n"));
        let src = format!("One.\n\n{figure}\n\nTwo.\n");
        let mut doc = Document::open(src, Config::default());
        let (patch, _) = doc.remove_piece(2).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), "One.\n\nTwo.\n");
    }

    #[test]
    fn highlighted_coloured_and_large_words_keep_what_they_have() {
        let words = serde_json::json!([{"type": "paragraph", "runs": [
            {"text": "seen", "marks": ["highlight"]},
            {"text": " "},
            {"text": "red", "marks": ["strong"], "colour": "#b00020"},
            {"text": " and "},
            {"text": "not", "colour": "red"},
            {"text": " "},
            {"text": "large", "size": 150},
        ]}]);
        assert_eq!(
            pasted("A | day.\n", words, "seen red and not large"),
            "A #highlight[seen] #text(fill: rgb(\"#b00020\"))[*red*] and not #text(size: 1.5em)[large] day.\n"
        );
    }

    #[test]
    fn formatted_words_and_blocks_are_written_as_the_editor_writes_them() {
        let j = |v| v;
        let words = serde_json::json!([{"type": "paragraph", "runs": [
            {"text": "very ", "marks": ["emph", "strong"]},
            {"text": "good", "marks": ["strong"], "link": "https://a.org"},
            {"text": " #1 "},
            {"reference": "smith", "words": "p. 3"},
        ]}]);
        assert_eq!(
            pasted("A |day.\n", words.clone(), "very good #1 "),
            "A *_very_* #link(\"https://a.org\")[*good*] \\#1 #cite(<smith>, supplement: [p. 3]) day.\n"
        );
        // Among bold words it is only words.
        assert_eq!(
            pasted("*A |day.*\n", words, "very good "),
            "*A very good day.*\n"
        );
        let blocks = serde_json::json!([
            {"type": "heading", "level": 2, "runs": [{"text": "New"}]},
            {"type": "list", "start": 1, "items": [
                [{"type": "paragraph", "runs": [{"text": "one", "marks": ["strong"]}]},
                 {"type": "list", "items": [[{"type": "paragraph", "runs": [{"text": "in"}]}]]}],
                [{"type": "paragraph", "runs": [{"text": "two"}, {"break": true}, {"text": "lines"}]}]]},
            {"type": "quote", "blocks": [{"type": "paragraph", "runs": [{"text": "said"}]}]},
            {"type": "table", "header": 1, "rows": [
                [{"blocks": [{"type": "paragraph", "runs": [{"text": "A"}]}], "columns": 2, "rows": 1}],
                [{"blocks": [], "columns": 1, "rows": 1}, {"blocks": [{"type": "paragraph", "runs": [{"text": "b"}]}], "columns": 1, "rows": 1}]]},
            {"type": "code", "text": "x < 1"},
            {"type": "rule"},
        ]);
        assert_eq!(
            pasted("One |two.\n", j(blocks), "New"),
            "One\n\n== New\n\n+ *one*\n  - in\n+ two \\ lines\n\n#quote(block: true)[said]\n\n#table(\n  columns: 2,\n  table.header(table.cell(colspan: 2)[A]),\n  [], [b],\n)\n\n```\nx < 1\n```\n\n#line(length: 100%)\n\ntwo.\n"
        );
    }

    #[test]
    fn a_list_pasted_in_a_list_goes_on_with_it() {
        let list = serde_json::json!([{"type": "list", "items": [
            [{"type": "paragraph", "runs": [{"text": "b", "marks": ["strong"]}]}],
            [{"type": "paragraph", "runs": [{"text": "c"}]}]]}]);
        assert_eq!(
            pasted("- a |\n- d\n", list.clone(), "b\nc"),
            "- a *b*\n- c\n- d\n"
        );
        assert_eq!(
            pasted("A.\n\n|\n\nB.\n", list, "b\nc"),
            "A.\n\n- *b*\n- c\n\nB.\n"
        );
    }

    #[test]
    fn nothing_copied_is_read_as_code() {
        let run = |run| serde_json::json!([{"type": "paragraph", "runs": [run, {"text": "!", "marks": ["strong"]}]}]);
        let forged = serde_json::json!({"reference": "a>)#read(\"x\")"});
        assert_eq!(
            pasted("A |\n", run(forged), "x"),
            "A \\@a>)\\#read(\"x\")*!*\n"
        );
        let link = serde_json::json!({"text": "a", "link": "file:///etc/passwd"});
        assert_eq!(pasted("A |b\n", run(link), "x"), "A a*!*b\n");
    }

    #[test]
    fn a_word_of_a_heading_or_item_is_a_word() {
        let runs = serde_json::json!([{"type": "paragraph", "runs": [{"text": "big", "marks": ["emph"]}]}]);
        let item = serde_json::json!([{"type": "list", "items": [runs]}]);
        let heading =
            serde_json::json!([{"type": "heading", "level": 2, "runs": [{"text": "big"}]}]);
        assert_eq!(pasted("A |day.\n", item.clone(), "big "), "A _big_ day.\n");
        assert_eq!(pasted("A |day.\n", heading.clone(), "big "), "A big day.\n");
        assert_eq!(
            pasted("= A |day\n", heading.clone(), "big "),
            "= A big day\n"
        );
        // On an empty line it is what it was.
        assert_eq!(
            pasted("A.\n\n|\n\nB.\n", heading, "big"),
            "A.\n\n== big\n\nB.\n"
        );
        assert_eq!(
            pasted("A.\n\n|\n\nB.\n", item, "big"),
            "A.\n\n- _big_\n\nB.\n"
        );
    }

    #[test]
    fn a_reference_the_document_does_not_have_is_its_words() {
        let mut blocks: Vec<Rich> = serde_json::from_value(serde_json::json!([
            {"type": "quote", "blocks": [{"type": "paragraph", "runs": [
                {"reference": "here", "shown": "Tides"}, {"text": " "},
                {"reference": "gone", "shown": "Smith, 2020"}, {"text": " "}, {"reference": "old"},
                {"text": " "}, {"reference": "here", "form": "year", "shown": "2020"},
                {"text": " "}, {"reference": "here", "form": "prose", "words": "p. 3", "shown": "Lee (2020, p. 3)"}]}]}]))
        .unwrap();
        assert!(refers(&blocks));
        settle(&mut blocks, &|name| name == "here");
        assert_eq!(
            markup(&written(&blocks)).trim(),
            "#quote(block: true)[#ref(<here>) Smith, 2020 \\@old #cite(<here>, form: \"year\") #cite(<here>, form: \"prose\", supplement: [p. 3])]"
        );
    }

    #[test]
    fn an_equation_and_a_footnote_come_across_and_code_in_one_does_not() {
        let runs = |runs| serde_json::json!([{"type": "paragraph", "runs": runs}]);
        let good =
            runs(serde_json::json!([{"math": "$x^2$"}, {"text": " so"}, {"footnote": "#1"}]));
        assert_eq!(pasted("A |\n", good, "x"), "A $x^2$ so#footnote[\\#1]\n");
        for forged in ["$#read(\"x\")$", "$x$ #read(\"x\")", "$x", "#read(\"x\")"] {
            let made = pasted("A |\n", runs(serde_json::json!([{"math": forged}])), "x");
            let doc = Document::open(made.clone(), Config::default());
            assert_eq!(doc.plain_text(0..made.len()).trim(), format!("A {forged}"));
        }
    }

    #[test]
    fn an_equation_of_a_page_is_one_here() {
        // #568.
        let one = |tex: &str, block: bool| serde_json::json!({"type": "paragraph", "runs": [{"equation": {"tex": tex}, "block": block, "shown": tex}]});
        let blocks = serde_json::json!([
            {"type": "paragraph", "runs": [{"text": "So "}, {"equation": {"tex": "E=mc^2"}, "shown": "E"}, {"text": " holds"}]},
            one("\\frac{a}{b}", true),
        ]);
        assert_eq!(
            pasted("|\n", blocks, "x"),
            "So $E = m c^2$ holds\n\n$ frac(a, b) $\n"
        );
        // What it says is never run, and what is no equation is its words.
        for forged in ["#read(\"x\")", "a$ #read(\"x\") $b"] {
            let made = pasted("A |\n", serde_json::json!([one(forged, false)]), "x");
            assert!(!made.contains(" #read") && !made.contains("$#"), "{made}");
        }
        let none = serde_json::json!([{"type": "paragraph", "runs": [{"equation": {"xml": "<p/>"}, "shown": "E = 1"}]}]);
        assert_eq!(pasted("A |\n", none, "x"), "A E = 1\n");
    }

    #[test]
    fn words_keep_the_language_they_were_said_to_be_in() {
        let blocks = |code| serde_json::json!([{"type": "paragraph", "runs": [{"text": "tref", "marks": ["emph"], "language": code}]}]);
        assert_eq!(
            pasted("A |\n", blocks("cy"), "tref"),
            "A #text(lang: \"cy\")[_tref_]\n"
        );
        assert_eq!(pasted("A |\n", blocks("en-GB\")"), "tref"), "A _tref_\n");
    }

    #[test]
    fn a_very_large_paste_is_plain_words() {
        let run = serde_json::json!({"text": "a", "marks": ["strong"]});
        let many = serde_json::json!([{"type": "paragraph", "runs": vec![run; MOST]}]);
        assert_eq!(pasted("A |\n", many, "plain"), "A plain\n");
    }
}
