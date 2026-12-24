// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads Word documents (#26): what is written and how it is structured,
//! not how Word laid it out.
//!
//! Word has no lists, captions or tables of contents as such, only
//! paragraphs that say what they are through their style, their numbering
//! or a field. So a story (the body, a cell, a footnote) is read twice
//! over: first each paragraph into a [`Piece`] that says what it is, then
//! the pieces into blocks, where neighbours make lists, code and figures.

mod blocks;
mod package;
mod remarks;
mod reviewed;
mod runs;
mod styles;
mod table;
mod template;

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use roxmltree::{Document, Node, NodeId};
use zip::ZipArchive;

use crate::model::{
    Block, Doc, Inline, Numbered, Page, PageSize, Reference, Style as DocStyle, each_label,
    each_run, each_runs, plain,
};
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;
use crate::xml::{attr, child, elements};

use package::{Package, Relation};
pub use remarks::{Remark, Said};
pub use reviewed::{Returned, returned};
use runs::{Field, is_page_field};
use styles::{Numbering, Styles, style_name, twips};
pub use template::{Template, template};

/// Tables in tables and the like, nested deeper than this, are left out,
/// so a file made to nest without end cannot exhaust the stack.
const MAX_DEPTH: usize = 12;

const NOT_WORD: &str =
    "That is not a Word document Quoin can read. Open it in Word and save it as a .docx file.";

/// A Word file, and the name of its main part.
fn opened(bytes: Vec<u8>) -> Result<(Package, String), String> {
    // Word's old format, and any document with a password.
    if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err("That document has a password or is in Word's older .doc format. Open it in Word, take off the password, and save it as a .docx file.".into());
    }
    let mut package = Package {
        zip: ZipArchive::new(Cursor::new(bytes)).map_err(|_| NOT_WORD)?,
    };
    let main = package
        .relations("")
        .into_values()
        .find(|r| r.kind == "officeDocument")
        .map_or_else(|| "word/document.xml".into(), |r| r.target);
    Ok((package, main))
}

/// Reads a Word file, and with `signs` puts them at the ends of the words
/// that its comments are on.
fn read_with(
    bytes: Vec<u8>,
    pictures: &mut Pictures,
    notes: &mut Notes,
    signs: HashMap<String, usize>,
) -> Result<Doc, String> {
    let (mut package, main) = opened(bytes)?;
    let text = package.part(&main).ok_or(NOT_WORD)?;
    let relations = package.relations(&main);
    let other = |package: &mut Package, kind: &str| -> Option<(String, String)> {
        let target = relations.values().find(|r| r.kind == kind)?.target.clone();
        Some((package.part(&target)?, target))
    };
    let styles = other(&mut package, "styles")
        .map(|(t, _)| Styles::read(&t))
        .unwrap_or_default();
    let numbering = other(&mut package, "numbering")
        .map(|(t, _)| Numbering::read(&t))
        .unwrap_or_default();

    let mut word = Word {
        package,
        pictures,
        notes,
        styles,
        numbering,
        relations: HashMap::new(),
        footnotes: HashMap::new(),
        fields: Vec::new(),
        counts: HashMap::new(),
        styled: Vec::new(),
        depth: 0,
        outline: false,
        index: None,
        boxes: Vec::new(),
        waiting: Vec::new(),
        labels: HashMap::new(),
        signs,
        signs_waiting: String::new(),
        sections: Vec::new(),
        size: Page::default().size,
    };
    for (kind, element) in [("footnotes", "footnote"), ("endnotes", "endnote")] {
        if let Some((text, target)) = other(&mut word.package, kind) {
            word.relations = word.package.relations(&target);
            word.depth = 1;
            word.read_notes(&text, element);
            word.depth = 0;
        }
    }

    word.relations = relations;
    let tree = Document::parse(&text).map_err(|_| NOT_WORD)?;
    let body = child(tree.root_element(), "body").ok_or(NOT_WORD)?;
    let page = word.page(body);
    let marked = body.descendants().any(|n| {
        n.tag_name().name() == "instrText"
            && n.text().is_some_and(|t| t.trim_start().starts_with("XE "))
    });
    if marked {
        word.index.get_or_insert(1);
    }
    word.size = page.size.clone();
    let mut doc = Doc {
        blocks: word.story(body),
        page,
        text_size: word.styles.text_size(),
        justified: word.styles.justified(),
        language: word.styles.language.clone(),
        index: word.index.is_some(),
        ..Default::default()
    };
    if let Some(core) = word.package.part("docProps/core.xml")
        && let Ok(core) = Document::parse(&core)
    {
        let get = |name: &str| {
            child(core.root_element(), name)
                .and_then(|n| n.text())
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
        };
        doc.name = get("title");
        doc.authors = get("creator")
            .map(|c| c.split(';').map(|a| a.trim().to_string()).collect())
            .unwrap_or_default();
    }
    word.finish(&mut doc);
    Ok(doc)
}

/// Reads a Word file. `write` is how the document is written, for finding
/// the words its comments are on.
pub fn read(
    bytes: Vec<u8>,
    pictures: &mut Pictures,
    notes: &mut Notes,
    write: impl Fn(Doc) -> String,
) -> Result<(Doc, Vec<Remark>), String> {
    let mut found = comments(&bytes).unwrap_or_default();
    let doc = read_with(bytes.clone(), pictures, notes, HashMap::new())?;
    if !found.remarks.is_empty() {
        let mut aside = (Pictures::default(), Notes::default());
        let ids = std::mem::take(&mut found.by_id);
        let signed = read_with(bytes, &mut aside.0, &mut aside.1, ids)?;
        remarks::settle(&mut found.remarks, &write(doc.clone()), &write(signed));
        for (n, _) in found
            .remarks
            .iter()
            .enumerate()
            .filter(|(_, r)| r.at.is_none())
        {
            notes.add(Kind::Comments, n.to_string());
        }
    }
    Ok((doc, found.remarks))
}

fn comments(bytes: &[u8]) -> Option<remarks::Found> {
    let zip = ZipArchive::new(Cursor::new(bytes.to_vec())).ok()?;
    let mut package = Package { zip };
    let main = package.relations("").into_values();
    let main = main
        .into_iter()
        .find(|r| r.kind == "officeDocument")?
        .target;
    let parts = package.relations(&main);
    let mut part = |kind: &str| {
        let target = &parts.values().find(|r| r.kind == kind)?.target;
        package.part(target)
    };
    let extended = part("commentsExtended");
    Some(remarks::read(&part("comments")?, extended.as_deref()))
}

/// A part of the file with its own paper, which its last paragraph names.
struct Section {
    id: NodeId,
    /// Whether it lies on its side.
    side: bool,
    /// Whether it goes on from the one before on the same page.
    runs_on: bool,
}

struct Word<'a> {
    package: Package,
    pictures: &'a mut Pictures,
    notes: &'a mut Notes,
    styles: Styles,
    numbering: Numbering,
    /// Of the part being read.
    relations: HashMap<String, Relation>,
    /// By element name and id.
    footnotes: HashMap<(String, String), Vec<Block>>,
    fields: Vec<Field>,
    /// The last number given at each level of each list.
    counts: HashMap<String, Vec<Option<u64>>>,
    /// Ids of the document's own styles, as they are first used, with the
    /// names they get.
    styled: Vec<(String, DocStyle)>,
    depth: usize,
    /// The table of contents is written.
    outline: bool,
    /// The columns of the index, when the document marks words for one.
    index: Option<u8>,
    /// Text boxes found in the paragraph being read.
    boxes: Vec<Block>,
    /// Bookmarks between paragraphs, which go on the next one.
    waiting: Vec<String>,
    /// Which comment each of Word's ids is of, when they are wanted.
    signs: HashMap<String, usize>,
    /// Signs between paragraphs, which go in the next one.
    signs_waiting: String,
    sections: Vec<Section>,
    /// The document's paper.
    size: PageSize,
    /// What each bookmark is on, by the label that got.
    labels: HashMap<String, Target>,
}

#[derive(Debug, Clone)]
struct Target {
    label: String,
    /// A figure or table, which Typst can name in a reference.
    figure: bool,
}

impl Word<'_> {
    fn read_notes(&mut self, text: &str, element: &str) {
        let Ok(tree) = Document::parse(text) else {
            return;
        };
        for n in elements(tree.root_element()).filter(|n| n.tag_name().name() == element) {
            // Word keeps the lines between notes and text among them.
            if attr(n, "type").is_some_and(|t| t != "normal") {
                continue;
            }
            let Some(id) = attr(n, "id") else { continue };
            let body = self.story(n);
            self.footnotes.insert((element.into(), id.into()), body);
        }
    }

    /// The blocks in a body, a cell, a note or a text box.
    pub(super) fn story(&mut self, node: Node) -> Vec<Block> {
        if self.depth >= MAX_DEPTH {
            return Vec::new();
        }
        self.depth += 1;
        let mut pieces = Vec::new();
        self.pieces(node, &mut pieces);
        self.depth -= 1;
        let mut blocks = self.assemble(pieces);
        if self.depth > 0 {
            // Typst breaks pages only between them, not in a cell or a note.
            blocks.retain(|b| !matches!(b, Block::PageBreak | Block::Turn(_)));
        }
        blocks
    }

    /// A label for a heading or a figure, which `bookmarks` then point at.
    fn label(&mut self, words: &str, figure: bool, bookmarks: &[String]) -> String {
        let mut base: String = words
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            // Headings often start with a number, which may change.
            .skip_while(|w| w.chars().all(|c| c.is_ascii_digit()))
            .filter(|w| !w.is_empty())
            .take(6)
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .filter(|c| typst_syntax::is_id_continue(*c))
            .collect();
        if base.is_empty() {
            base = "part".into();
        }
        if figure {
            base = format!("fig-{base}");
        }
        let taken: HashSet<&String> = self.labels.values().map(|t| &t.label).collect();
        let mut label = base.clone();
        let mut n = 2;
        while taken.contains(&label) {
            label = format!("{base}-{n}");
            n += 1;
        }
        for b in bookmarks {
            self.labels.insert(
                b.clone(),
                Target {
                    label: label.clone(),
                    figure,
                },
            );
        }
        label
    }

    /// The name of the function for one of the document's own styles, or
    /// `None` when it looks like ordinary text.
    fn own_style(&mut self, id: &str, character: bool) -> Option<String> {
        if let Some((_, s)) = self.styled.iter().find(|(i, _)| i == id) {
            return Some(s.name.clone());
        }
        let look = self.styles.look(id);
        let look = look.own(character, self.styles.text_size())?;
        let base = style_name(&self.styles.by_id.get(id)?.shown);
        let mut name = base.clone();
        let mut n = 2;
        while self.styled.iter().any(|(_, s)| s.name == name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        self.styled.push((
            id.to_string(),
            DocStyle {
                name: name.clone(),
                character,
                look,
            },
        ));
        Some(name)
    }

    fn page(&mut self, body: Node) -> Page {
        let sections: Vec<Node> = body
            .descendants()
            .filter(|n| n.tag_name().name() == "sectPr")
            // One in a change is how it was before that.
            .filter(|n| !n.ancestors().any(|a| a.tag_name().name() == "sectPrChange"))
            .collect();
        // Pages on their side are the same paper, with its margins turned.
        let either = |mut sides: Vec<Option<String>>| {
            sides.sort();
            sides
        };
        let shape = |s: &Node| -> Vec<Option<String>> {
            let get =
                |name: &str, a: &str| child(*s, name).and_then(|n| attr(n, a)).map(str::to_string);
            let paper = either(vec![get("pgSz", "w"), get("pgSz", "h")]);
            let sides = ["left", "right", "top", "bottom"];
            let margins = either(sides.iter().map(|s| get("pgMar", s)).collect());
            let columns = get("cols", "num").filter(|n| n != "1");
            [paper, margins, vec![columns]].concat()
        };
        if sections.windows(2).any(|w| shape(&w[0]) != shape(&w[1])) {
            self.notes.add(Kind::Sections, "");
        }
        let mut numbered = false;
        for s in &sections {
            for r in elements(*s) {
                let name = r.tag_name().name();
                if !matches!(name, "headerReference" | "footerReference") {
                    continue;
                }
                let Some(part) = attr(r, "id").and_then(|id| self.relations.get(id)).cloned()
                else {
                    continue;
                };
                let Some(text) = self.package.part(&part.target) else {
                    continue;
                };
                let Ok(tree) = Document::parse(&text) else {
                    continue;
                };
                let mut words = String::new();
                for n in tree.descendants() {
                    match n.tag_name().name() {
                        "instrText" => {
                            numbered |= is_page_field(n.text().unwrap_or_default());
                        }
                        "fldSimple" => {
                            numbered |= is_page_field(attr(n, "instr").unwrap_or_default());
                        }
                        "t" => words.push_str(n.text().unwrap_or_default()),
                        "p" => words.push(' '),
                        _ => {}
                    }
                }
                let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                // "Page 3 of 12" is the page number and nothing more.
                let bare = words.to_lowercase().replace("page", "").replace("of", "");
                if bare.chars().any(char::is_alphabetic) {
                    self.notes.add(Kind::HeadersFooters, format!("“{words}”"));
                }
            }
        }
        let on_side = |s: &Node| {
            let size = child(*s, "pgSz");
            let get = |name: &str| size.and_then(|s| twips(s, name));
            matches!((get("w"), get("h")), (Some(w), Some(h)) if w > h)
        };
        let kind = |s: &Node| child(*s, "type").and_then(|t| attr(t, "val").map(str::to_owned));
        let own = |s: &Node| Section {
            id: s.id(),
            side: on_side(s),
            runs_on: kind(s).as_deref() == Some("continuous"),
        };
        self.sections = sections.iter().map(own).collect();
        // The last of those that lie as the first does, which is how the
        // document starts.
        let same = sections
            .iter()
            .rfind(|s| on_side(s) == self.sections[0].side);
        let Some(last) = same else {
            return Page {
                numbered,
                ..Default::default()
            };
        };
        let size = child(*last, "pgSz");
        let get = |name: &str| size.and_then(|s| twips(s, name)).filter(|v| *v > 1.0);
        let size = match (get("w"), get("h")) {
            (Some(w), Some(h)) => paper(w, h),
            _ => Page::default().size,
        };
        let margins = child(*last, "pgMar").and_then(|m| {
            let side = |name: &str| twips(m, name).map(f64::abs).filter(|v| *v < 20.0);
            Some([side("top")?, side("right")?, side("bottom")?, side("left")?])
        });
        Page {
            size,
            margins,
            numbered,
        }
    }

    /// What can only be settled with the whole document read.
    fn finish(&mut self, doc: &mut Doc) {
        // Under a title the sections go down a level, as in Quoin's own
        // starters. Only the first title is one.
        let mut titled = false;
        for b in &mut doc.blocks {
            if let Block::Heading { level, .. } = b
                && *level == 0
            {
                *level = if titled { 2 } else { 1 };
                titled = true;
            } else if let Block::Heading { level, .. } = b {
                // Marked for the pass below.
                *level += 10;
            }
        }
        for b in &mut doc.blocks {
            if let Block::Heading { level, .. } = b
                && *level > 10
            {
                *level = (*level - 10 + u8::from(titled)).min(6);
            }
        }
        // Numbers that belong to the heading styles are Typst's to write.
        let numbered = (1..=6).any(|l| {
            self.styles.by_id.values().any(|s| {
                s.name == format!("heading {l}")
                    && s.list.as_ref().is_some_and(|(id, level)| {
                        self.numbering
                            .lists
                            .get(id)
                            .and_then(|l| l.get(*level))
                            .is_some_and(Option::is_some)
                    })
            })
        });
        let numbered = numbered || drop_typed_numbers(&mut doc.blocks, titled);
        doc.numbered = numbered.then_some(if titled {
            Numbered::BelowTitle
        } else {
            Numbered::All
        });

        tidy_page_breaks(&mut doc.blocks);

        let mut used = HashSet::new();
        let labels = &self.labels;
        let own_notes = &mut *self.notes;
        each_runs(&mut doc.blocks, &mut |runs| {
            each_run(runs, &mut |run| match run {
                Inline::Link { url, body } if url.trim().is_empty() || url.len() > 8000 => {
                    *run = Inline::Text(plain(body));
                }
                Inline::Jump { label, body } => {
                    let words = plain(body);
                    match labels.get(label.as_str()) {
                        Some(t) => {
                            used.insert(t.label.clone());
                            // "Figure 3" keeps up with its number; "see
                            // below" stays as it is.
                            let counts = words.trim().ends_with(|c: char| c.is_ascii_digit());
                            if t.figure && counts {
                                *run = Inline::Reference(t.label.clone(), Reference::Full);
                            } else {
                                *label = t.label.clone();
                            }
                        }
                        None => {
                            // Word hides its own names behind a "_".
                            if !label.starts_with('_') {
                                own_notes.add(Kind::LinkBroken, words.trim());
                            }
                            *run = Inline::Text(words);
                        }
                    }
                }
                _ => {}
            })
        });
        each_label(&mut doc.blocks, &mut |label| {
            if label.as_ref().is_some_and(|l| !used.contains(l)) {
                *label = None;
            }
        });
        doc.heading_colour = self.styles.heading_colour();
        doc.styles = self.styled.iter().map(|(_, s)| s.clone()).collect();
    }
}

/// Takes numbers typed at the start of headings away, for Typst to write.
/// Only when every heading has the number Typst would give it.
fn drop_typed_numbers(blocks: &mut [Block], titled: bool) -> bool {
    let mut counts = [0usize; 7];
    let mut starts = Vec::new();
    for b in blocks.iter() {
        let Block::Heading { level, body, .. } = b else {
            continue;
        };
        let level = usize::from(*level);
        if titled && level == 1 {
            continue;
        }
        counts[level] += 1;
        counts[level + 1..].fill(0);
        let number: Vec<String> = counts[1 + usize::from(titled)..=level]
            .iter()
            .map(usize::to_string)
            .collect();
        let words = plain(body);
        let words = words.trim_start();
        match words.strip_prefix(&number.join(".")) {
            Some(rest) if rest.starts_with(['.', ')', ' ', '\u{a0}', ':']) => {
                let rest = rest.trim_start_matches(['.', ')', ' ', '\u{a0}', ':']);
                starts.push(words.chars().count() - rest.chars().count());
            }
            _ => return false,
        }
    }
    // One heading that starts with a 1 may mean something else by it.
    if starts.len() < 2 {
        return false;
    }
    let mut starts = starts.into_iter();
    for b in blocks {
        if let Block::Heading { level, body, .. } = b
            && !(titled && *level == 1)
            && let Some(mut length) = starts.next()
        {
            drop_start(body, &mut length);
        }
    }
    true
}

/// Takes this many characters off the front, not counting space before.
fn drop_start(runs: &mut Vec<Inline>, length: &mut usize) {
    let mut first = true;
    while *length > 0 {
        match runs.first_mut() {
            Some(Inline::Text(t)) => {
                if std::mem::take(&mut first) {
                    *t = t.trim_start().to_string();
                }
                let taken = t.chars().count().min(*length);
                *t = t.chars().skip(taken).collect();
                *length -= taken;
                if !t.is_empty() {
                    return;
                }
            }
            Some(
                Inline::Marked(_, body) | Inline::Coloured(_, body) | Inline::Styled { body, .. },
            ) => {
                drop_start(body, length);
                if !body.is_empty() {
                    return;
                }
            }
            _ => return,
        }
        runs.remove(0);
    }
}

/// One break where there are several in a row, and none at either end. One
/// that turns the pages counts for more than one that does not.
fn tidy_page_breaks(blocks: &mut Vec<Block>) {
    let is = |b: &Block| matches!(b, Block::PageBreak | Block::Turn(_));
    let mut tidy: Vec<Block> = Vec::with_capacity(blocks.len());
    for b in blocks.drain(..) {
        match tidy.last() {
            None if b == Block::PageBreak => {}
            Some(last) if is(last) && b == Block::PageBreak => {}
            Some(last) if is(last) && is(&b) => {
                tidy.pop();
                tidy.push(b);
            }
            _ => tidy.push(b),
        }
    }
    while tidy.last().is_some_and(is) {
        tidy.pop();
    }
    *blocks = tidy;
}

/// A paper size by its name, where it has one.
fn paper(width: f64, height: f64) -> PageSize {
    const SIZES: &[(&str, f64, f64)] = &[
        ("a4", 21.0, 29.7),
        ("us-letter", 21.59, 27.94),
        ("a5", 14.8, 21.0),
        ("a3", 29.7, 42.0),
        ("us-legal", 21.59, 35.56),
        ("iso-b5", 17.6, 25.0),
    ];
    let near = |a: f64, b: f64| (a - b).abs() < 0.12;
    for (name, w, h) in SIZES {
        if near(width, *w) && near(height, *h) {
            return PageSize::Named(name, false);
        }
        if near(width, *h) && near(height, *w) {
            return PageSize::Named(name, true);
        }
    }
    PageSize::Custom(width.min(200.0), height.min(200.0))
}

#[cfg(test)]
mod tests {
    use super::blocks::split_caption;
    use super::package::resolve;
    use super::runs::{instruction, is_page_field, symbol};
    use super::styles::style_name;
    use crate::model::Inline;

    #[test]
    fn style_names_are_functions_of_their_own() {
        assert_eq!(style_name("Key message"), "key-message");
        assert_eq!(style_name("Table (small)"), "table-small");
        assert_eq!(style_name("Table"), "style-table");
        assert_eq!(style_name("2nd level"), "style-2nd-level");
        assert_eq!(style_name("if"), "style-if");
        assert_eq!(style_name("***"), "style");
    }

    #[test]
    fn captions_lose_what_typst_writes() {
        let t = |s: &str| vec![Inline::Text(s.into())];
        assert_eq!(
            split_caption(&t("Figure 2.1: The quay"), None),
            ("Figure".into(), t("The quay"))
        );
        assert_eq!(
            split_caption(&t("Tables we made"), None),
            ("Table".into(), t("Tables we made"))
        );
        assert_eq!(
            split_caption(&t("The quay"), None),
            ("".into(), t("The quay"))
        );
    }

    #[test]
    fn field_instructions() {
        assert_eq!(
            instruction(" HYPERLINK \"a b\" \\l \"c\" "),
            ["HYPERLINK", "a b", "\\l", "c"]
        );
        assert!(is_page_field(" PAGE  \\* MERGEFORMAT") && !is_page_field("NUMPAGES"));
    }

    #[test]
    fn parts_are_found_from_where_they_are_mentioned() {
        assert_eq!(resolve("word", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("word", "/media/a.png"), "media/a.png");
        assert_eq!(resolve("word", "../../a"), "a");
    }

    #[test]
    fn symbols() {
        assert_eq!(symbol(Some("Wingdings"), Some("F0FC")), '✓');
        assert_eq!(symbol(Some("Symbol"), Some("F061")), 'α');
        assert_eq!(symbol(Some("Symbol"), Some("F057")), 'Ω');
        assert_eq!(symbol(Some("Arial"), Some("2022")), '•');
        assert_eq!(symbol(None, None), '□');
    }
}
