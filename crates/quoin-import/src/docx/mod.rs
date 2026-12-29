// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads Word documents (#26): what is written and how it is structured,
//! not how Word laid it out.
//!
//! Word has no lists, captions or tables of contents as such, only
//! paragraphs that say what they are through their style, their numbering
//! or a field. So a story (the body, a cell, a footnote) is read twice
//! over: first each paragraph into a [`Piece`] that says what it is, then
//! the pieces into blocks, where neighbours make lists, code and figures.

mod behind;
mod blocks;
mod charts;
mod cite;
mod clauses;
mod columns;
mod edges;
mod equations;
mod forms;
mod indents;
mod lines;
mod links;
mod next_line;
mod package;
mod remarks;
mod reviewed;
mod runs;
mod sizes;
mod spoken;
mod styles;
mod table;
mod tabs;
mod template;
mod typed;

pub(crate) use blocks::split_caption;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;

use quoin_source::{Frame, LEVEL, NextPage, Restart, Running, StyleLook};
use roxmltree::{Document, Node, NodeId};
use zip::ZipArchive;

use crate::edges::{Edge, settle};
use crate::letters;
use crate::model::{
    Align, Apart, Block, Doc, Inline, Mark, Page, PageSize, Style as DocStyle, on_page,
    on_page_mut, plain, without_mark,
};
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;
use crate::xml::{attr, child, elements, is_on};

use blocks::is_hex;
use package::{Package, Relation};
use remarks::without_signs;
pub use remarks::{Remark, Said};
pub use reviewed::{Returned, returned};
use runs::Field;
pub(crate) use styles::style_name;
use styles::{Numbering, Styles, twips};
pub use table::lift_alignment;
pub use template::{Template, template};

/// Tables in tables and the like, nested deeper than this, are left out,
/// so a file made to nest without end cannot exhaust the stack.
const MAX_DEPTH: usize = 12;

const NOT_WORD: &str =
    "That is not a Word document Quoin can read. Open it in Word and save it as a .docx file.";

/// Whether a file that starts with `bytes` is not in Word's old format, as
/// any document with a password is.
pub(crate) fn is_open(bytes: &[u8]) -> Result<(), &'static str> {
    match bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        true => Err(
            "That document has a password or is in Word's older .doc format. Open it in Word, take off the password, and save it as a .docx file.",
        ),
        false => Ok(()),
    }
}

/// A Word file, and the name of its main part.
fn opened(bytes: Vec<u8>) -> Result<(Package, String), String> {
    is_open(&bytes)?;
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

/// The words of a document, for the letters they are in.
fn words_in(body: Node) -> String {
    let texts = body.descendants().filter(|n| n.tag_name().name() == "t");
    texts.filter_map(|n| n.text()).collect()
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

    let tree = Document::parse(&text).map_err(|_| NOT_WORD)?;
    let body = child(tree.root_element(), "body").ok_or(NOT_WORD)?;
    let language = styles.language(&words_in(body));
    let spoken = spoken::Spoken::read(body, language.as_deref());
    let works = cite::Works::read(&mut package);
    let mut word = Word {
        package,
        pictures,
        notes,
        styles,
        numbering,
        relations: HashMap::new(),
        footnotes: HashMap::new(),
        noted: noted(body),
        fields: Vec::new(),
        counts: HashMap::new(),
        levels: clauses::Levels::default(),
        under: None,
        styled: Vec::new(),
        bullets: Vec::new(),
        dropped: None,
        usual: None,
        spoken,
        among: None,
        depth: 0,
        keeping: false,
        indents: indents::Indents::default(),
        next_line: false,
        apart: Vec::new(),
        outline: false,
        heads: None,
        heads_in: None,
        schedules: None,
        appendix: false,
        over_captions: None,
        index: None,
        boxes: Vec::new(),
        waiting: Vec::new(),
        labels: HashMap::new(),
        equations: equations::Counted::default(),
        centred_title: false,
        heading_sides: BTreeMap::new(),
        ruled: None,
        captions_above: None,
        after_cover: None,
        title_across: false,
        works,
        signs,
        signs_waiting: String::new(),
        sections: Vec::new(),
        text_width: tabs::text_width(body),
        tabs: Default::default(),
        keeps_tabs: false,
        cover: false,
        size: Page::default().size,
        columns: 1,
        page_columns: 1,
        from_right: letters::from_right(language.as_deref()),
        english: language.as_ref().is_none_or(|l| l.starts_with("en")),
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
    word.usual = sizes::usual(body, &word.styles);
    let page = word.page(body);
    let marked = body.descendants().any(|n| {
        n.tag_name().name() == "instrText"
            && n.text().is_some_and(|t| t.trim_start().starts_with("XE "))
    });
    if marked {
        word.index.get_or_insert(1);
    }
    word.size = page.size.clone();
    word.page_columns = page.columns;
    let first = word.sections.first().and_then(|s| s.split);
    word.columns = first.unwrap_or(page.columns);
    word.find_clauses(body);
    let hyphens = word
        .setting("autoHyphenation")
        .map(|on| on && !word.styles.whole_words);
    let mut blocks = word.story(body);
    let indent = word.indents.first_line(word.styles.text_size());
    let all_indented = word.indents.of_all();
    word.indents.settle(&mut blocks, indent.is_some());
    if all_indented {
        word.keep_level(&mut blocks);
    }
    let mut doc = Doc {
        blocks,
        page,
        text_size: word.styles.text_size(),
        justified: word.styles.justified(),
        hyphens,
        indent,
        all_indented,
        apart: apart(&word.apart),
        language,
        index: word.index.is_some(),
        charts: word.pictures.has_numbers(),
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
        doc.detail = get("title");
        doc.authors = get("creator")
            .map(|c| c.split(';').map(|a| a.trim().to_string()).collect())
            .unwrap_or_default();
    }
    word.finish(&mut doc);
    doc.list_contents_to(contents_levels(body).unwrap_or(0));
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

/// How many levels of heading the table of contents in `body` lists, from a
/// field such as `TOC \\o "1-3" \\h`.
fn contents_levels(body: Node) -> Option<usize> {
    let is_toc = |t: &str| t.trim_start().starts_with("TOC");
    let levels = |field: &str| {
        let (_, rest) = field.split_once("\\o")?;
        let (_, last) = rest.split('"').nth(1)?.split_once('-')?;
        last.trim().parse().ok()
    };
    let mut nodes = body.descendants();
    while let Some(n) = nodes.next() {
        let mut field = match n.tag_name().name() {
            "fldSimple" => attr(n, "instr").unwrap_or_default().to_string(),
            "instrText" => n.text().unwrap_or_default().to_string(),
            _ => continue,
        };
        if !is_toc(&field) {
            continue;
        }
        // Word may break it up over several runs.
        if n.tag_name().name() == "instrText" {
            let rest = nodes
                .by_ref()
                .take_while(|n| n.tag_name().name() != "fldChar")
                .filter(|n| n.tag_name().name() == "instrText");
            field.extend(rest.filter_map(|n| n.text()));
        }
        if let Some(levels) = levels(&field) {
            return Some(levels);
        }
    }
    None
}

/// A part of the file with its own paper, which its last paragraph names.
struct Section {
    id: NodeId,
    /// Whether it lies on its side.
    side: bool,
    /// Whether it goes on from the one before on the same page.
    runs_on: bool,
    /// Whether it has one column where the document has more.
    single: bool,
    /// How many columns it has, where the document has one (issue #501).
    split: Option<usize>,
    /// The side its first page is on.
    next: NextPage,
    /// How its pages count, where they start again.
    count: Option<Restart>,
}

/// How far apart the lines of more than half of the text are.
fn apart(all: &[(f64, usize)]) -> Apart {
    let letters = |of: &dyn Fn(Apart) -> bool| -> usize {
        let these = all.iter().filter(|(times, _)| of(Apart::nearest(*times)));
        these.map(|(_, letters)| letters).sum()
    };
    let whole = letters(&|_| true);
    [Apart::OneAndAHalf, Apart::Double]
        .into_iter()
        .find(|a| letters(&|b| b == *a) * 2 > whole)
        .unwrap_or_default()
}

/// Whether a setting such as `titlePg` is there and on.
fn is_set(node: Node, name: &str) -> bool {
    child(node, name).is_some_and(is_on)
}

/// The first footnote or endnote marked in each bookmark of `body` that a
/// field marks again.
fn noted(body: Node) -> HashMap<String, (String, String)> {
    let mut open: Vec<(&str, &str)> = Vec::new();
    let mut found = HashMap::new();
    let mut fields = String::new();
    for n in body.descendants() {
        match n.tag_name().name() {
            "bookmarkStart" => open.extend(attr(n, "id").zip(attr(n, "name"))),
            "bookmarkEnd" => open.retain(|(id, _)| Some(*id) != attr(n, "id")),
            "instrText" => fields.push_str(n.text().unwrap_or_default()),
            "fldSimple" => fields.push_str(attr(n, "instr").unwrap_or_default()),
            name @ ("footnoteReference" | "endnoteReference") => {
                let note = (name.trim_end_matches("Reference"), attr(n, "id"));
                let (kind, Some(id)) = note else { continue };
                for (_, bookmark) in open.drain(..) {
                    found.insert(bookmark.to_string(), (kind.to_string(), id.to_string()));
                }
            }
            _ => {}
        }
    }
    let fields: HashSet<&str> = fields.split_whitespace().collect();
    match fields.iter().any(|f| f.eq_ignore_ascii_case("NOTEREF")) {
        true => found.retain(|name, _| fields.contains(name.as_str())),
        false => found.clear(),
    }
    found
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
    /// The note whose mark is in each bookmark, by the name of that.
    noted: HashMap<String, (String, String)>,
    fields: Vec<Field>,
    /// The last number given at each level of each list.
    counts: HashMap<String, Vec<Option<u64>>>,
    /// What the levels of its lists hold, where their styles do not say.
    levels: clauses::Levels,
    /// The list that the last numbered heading counts in, and its level.
    under: Option<(String, usize)>,
    /// Ids of the document's own styles, as they are first used, with the
    /// names they get.
    styled: Vec<(String, DocStyle)>,
    /// The sign of each bulleted item at the first level.
    bullets: Vec<char>,
    /// A large first letter, which Word keeps in a paragraph of its own before
    /// the one it starts.
    dropped: Option<String>,
    /// The size most words here have, and that of the paragraph being read,
    /// where one that differs from it shows.
    usual: Option<f64>,
    /// Languages that some of the words are in.
    spoken: spoken::Spoken,
    among: Option<f64>,
    depth: usize,
    /// Whether what was read last is on one page with what comes next.
    keeping: bool,
    /// How far in the paragraphs of the text itself are.
    indents: indents::Indents,
    /// Whether the paragraph being read is a line right under the one before.
    next_line: bool,
    /// How far apart the lines of each paragraph of the text are, and how many
    /// letters it has.
    apart: Vec<(f64, usize)>,
    /// The table of contents is written.
    outline: bool,
    /// How the last numbered heading of the first level counts.
    heads: Option<char>,
    /// The list that the headings before any appendix count in, and how many
    /// levels of it. Empty when they are not all in one.
    heads_in: Option<(String, usize)>,
    /// The list of the schedules, whose headings count apart from the others.
    schedules: Option<String>,
    /// The headings are those of an appendix.
    appendix: bool,
    /// The title over a list of figures or tables that comes next.
    over_captions: Option<String>,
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
    /// How wide the text of a page is, in twentieths of a point.
    text_width: i64,
    /// The paragraph last looked at for its tabs, and what those are for.
    tabs: (Option<NodeId>, HashMap<NodeId, tabs::Tab>),
    /// Whether what is read now lines words up with them.
    keeps_tabs: bool,
    /// Whether that is on the cover that Word puts in front.
    cover: bool,
    /// The document's paper.
    size: PageSize,
    /// How many columns the text is in, from 1, and most of the document.
    columns: usize,
    page_columns: usize,
    /// The label that what each bookmark is on got.
    labels: HashMap<String, (String, Target)>,
    equations: equations::Counted,
    centred_title: bool,
    /// Where the headings of each level stand, when all of it do.
    heading_sides: BTreeMap<u8, Option<Align>>,
    /// Whether each main heading has a line under it, where all of them do.
    ruled: Option<bool>,
    /// Whether the captions of tables are above them, where all are.
    captions_above: Option<bool>,
    /// The number of the page after the cover, which Word counts from none.
    after_cover: Option<usize>,
    /// The title is in a section with one column, over those of the rest.
    title_across: bool,
    /// The document is in a language that runs from the right.
    from_right: bool,
    english: bool,
    works: cite::Works,
}

/// What a label is on. Typst can name all but a place in a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Place,
    Figure,
    /// The picture or the table of a figure, or something in it, with the
    /// name its caption has, such as "Table".
    Shown(String),
    Equation,
    /// An item in a numbered list.
    Item,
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
        if self.depth == 0
            && let Some(last) = self.sections.last()
            && (last.single || last.split.is_some())
        {
            pieces.push(blocks::Piece::Ends(last.single, last.split));
        }
        let mut blocks = self.assemble(pieces);
        if self.depth > 0 {
            // Typst breaks pages only between them, not in a cell or a note,
            // and the works cited go at the end instead.
            blocks.retain(|b| {
                use Block::{Bibliography, ColumnBreak, NewPage, PageBreak, Turn};
                !matches!(
                    b,
                    PageBreak | ColumnBreak | NewPage(..) | Turn(_) | Bibliography { .. }
                )
            });
            blocks = typed::lists(blocks);
        }
        blocks
    }

    /// A label for a heading or a figure, which `bookmarks` then point at.
    fn label(&mut self, words: &str, target: Target, bookmarks: &[String]) -> String {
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
        match &target {
            Target::Place | Target::Item => {}
            Target::Figure | Target::Shown(_) => base = format!("fig-{base}"),
            Target::Equation => base = "equation".into(),
        }
        let taken: HashSet<&String> = self.labels.values().map(|(label, _)| label).collect();
        let mut label = base.clone();
        let mut n = 2;
        while taken.contains(&label) || self.has_number(&label) {
            label = format!("{base}-{n}");
            n += 1;
        }
        self.point(bookmarks, &label, &target);
        label
    }

    /// Has what points to `bookmarks` point to `label`.
    fn point(&mut self, bookmarks: &[String], label: &str, target: &Target) {
        for b in bookmarks {
            let to = (label.to_string(), target.clone());
            self.labels.insert(b.clone(), to);
        }
    }

    /// The name of the function for one of the document's own styles, or
    /// `None` when it looks like ordinary text.
    /// The side of the page that a paragraph is to be put on, or `None` when
    /// it is where the document's language starts. Word takes left for where
    /// a line starts, so in one from the right it is on the right. `words`
    /// says whether those of the paragraph run from there.
    fn side(&self, set: Option<Align>, from_right: bool, words: Option<bool>) -> Option<Align> {
        if set == Some(Align::Centre) {
            return set;
        }
        let far = set == Some(Align::Right);
        let on_right = far != from_right;
        // Many a file forgets to say which way a paragraph runs.
        let meant = far || words == Some(from_right);
        let side = if on_right { Align::Right } else { Align::Left };
        (on_right != self.from_right && meant).then_some(side)
    }

    fn own_style(&mut self, id: &str, character: bool) -> Option<String> {
        if let Some((_, s)) = self.styled.iter().find(|(i, _)| i == id) {
            return Some(s.name.clone());
        }
        let look = self.styles.look(id);
        let look = look.own(character, self.styles.text_size())?;
        let base = style_name(&self.styles.by_id.get(id)?.shown);
        // Quoin writes one box as a table and another as a paragraph.
        let of_a_table = |(i, s): &&mut (String, DocStyle)| i.is_empty() && s.look == look;
        if let Some((i, s)) = self.styled.iter_mut().find(of_a_table)
            && !character
        {
            *i = id.to_string();
            return Some(s.name.clone());
        }
        Some(self.new_style(id, base, character, look))
    }

    /// The style of paragraphs whose lines after the first are `cm` further
    /// in, as in a list of references (issue #435), and all of them `indent`.
    fn hanging_style(&mut self, cm: f64, indent: f64) -> String {
        let [cm, indent] = [cm, indent].map(|n| (n * 100.0).round() / 100.0);
        // No name in a Word file has a space at its start.
        let id = format!(" hanging {cm} {indent}");
        if let Some((_, s)) = self.styled.iter().find(|(i, _)| *i == id) {
            return s.name.clone();
        }
        let look = StyleLook {
            hang: Some(cm),
            indent: Some(indent).filter(|i| (0.3..=8.0).contains(i)),
            ..StyleLook::default()
        };
        self.new_style(&id, "hanging-indent".into(), false, look)
    }

    /// A style of the document's own, called `base` or something like it.
    fn new_style(&mut self, id: &str, base: String, character: bool, look: StyleLook) -> String {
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
                next: None,
            },
        ));
        name
    }

    /// Puts those of `blocks` that start where the others do in a style of
    /// their own, as the document has its paragraphs start further in.
    fn keep_level(&mut self, blocks: &mut [Block]) {
        let these = self.indents.level(blocks);
        if these.is_empty() {
            return;
        }
        let name = self.new_style(" level", LEVEL.into(), false, StyleLook::default());
        for n in these {
            if let Block::Paragraph(body) = &mut blocks[n] {
                let body = std::mem::take(body);
                let style = name.clone();
                blocks[n] = Block::Styled { style, body };
            }
        }
    }

    /// Reads where the numbers of the pages start again, and says whether
    /// they do.
    fn starts_again(&mut self, sections: &[Node]) -> bool {
        let mut look = sections.first().map_or("1", |s| figures(*s));
        let starts = sections.first().and_then(|s| child(*s, "pgNumType"));
        let starts = starts.and_then(|n| attr(n, "start")?.parse().ok());
        self.after_cover = starts.filter(|n: &usize| *n == 0).map(|n| n + 1);
        let mut same = true;
        let mut side = self.sections.first().is_some_and(|s| s.side);
        for (section, node) in self.sections.iter_mut().zip(sections).skip(1) {
            let from = child(*node, "pgNumType").and_then(|n| attr(n, "start"));
            let turned = std::mem::replace(&mut side, section.side) != section.side;
            let own = figures(*node);
            match from.and_then(|from| from.parse().ok()) {
                Some(from) if !section.runs_on && !turned => {
                    let look = (std::mem::replace(&mut look, own) != own).then_some(own);
                    let look = look.map(|l| format!("\"{l}\""));
                    section.count = Some(Restart { from, look });
                }
                _ => same &= own == look,
            }
        }
        let any = self.sections.iter().any(|s| s.count.is_some());
        if any && !same {
            self.notes.add(Kind::Sections, "");
        }
        any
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
        let on_side = |s: &Node| {
            let size = child(*s, "pgSz");
            let get = |name: &str| size.and_then(|s| twips(s, name));
            matches!((get("w"), get("h")), (Some(w), Some(h)) if w > h)
        };
        // The last of those that lie as the first does, which is how the
        // document starts.
        let first = sections.first().map(on_side);
        let same = sections.iter().rposition(|s| Some(on_side(s)) == first);
        let columns = |s: &Node| {
            let n = child(*s, "cols").and_then(|c| attr(c, "num"));
            n.map_or(1, |n| n.parse().unwrap_or(1).clamp(1, 9))
        };
        let last = same.map_or(1, |at| columns(&sections[at]));
        // Where only the end of a document is in columns, most of it is not.
        let mut words = [0, 0];
        if last > 1 {
            let ends = |s: &Node| {
                let paragraph = s.ancestors().find(|a| a.tag_name().name() == "p");
                paragraph.map_or(s.range(), |p| p.range()).end
            };
            let ends: Vec<usize> = sections.iter().map(ends).collect();
            let text = (body.descendants()).filter(|n| n.tag_name().name() == "t");
            for t in text.filter(|t| !t.ancestors().any(|a| a.tag_name().name() == "tbl")) {
                let at = ends.partition_point(|end| *end < t.range().start);
                let one = sections.get(at).is_some_and(|s| columns(s) == 1);
                words[usize::from(one)] += t.text().map_or(0, str::len);
            }
        }
        // More than a title in one column before the rest, such as who wrote a
        // paper and its abstract, runs across them only where they are a part.
        let apart = |s: &Node| {
            let first = |n: &Node| n.range().end <= s.range().end && n.tag_name().name() == "p";
            let words = |n: &Node| {
                let mut text = n.descendants().filter(|n| n.tag_name().name() == "t");
                text.any(|t| t.text().is_some_and(|t| !t.trim().is_empty()))
            };
            let paragraphs = body.children().filter(first).filter(words);
            columns(s) == 1 && paragraphs.count() > 1
        };
        let front = (2..=3).contains(&last) && sections.first().is_some_and(apart);
        let most = if words[1] > words[0] || front {
            1
        } else {
            last
        };
        let single = |s: &Node| most > 1 && columns(s) == 1;
        // A document has them in two or three.
        let split = |s: &Node| Some(columns(s)).filter(|n| most == 1 && (2..=3).contains(n));
        let shape = |s: &Node| -> Vec<Option<String>> {
            let get =
                |name: &str, a: &str| child(*s, name).and_then(|n| attr(n, a)).map(str::to_string);
            let paper = either(vec![get("pgSz", "w"), get("pgSz", "h")]);
            let sides = ["left", "right", "top", "bottom"];
            let margins = either(sides.iter().map(|s| get("pgMar", s)).collect());
            // What has one column is seen to where it stands.
            let columns = match single(s) || split(s).is_some() {
                true => most,
                false => columns(s),
            };
            [paper, margins, vec![Some(columns.to_string())]].concat()
        };
        if sections.windows(2).any(|w| shape(&w[0]) != shape(&w[1])) {
            self.notes.add(Kind::Sections, "");
        }
        let kind = |s: &Node| child(*s, "type").and_then(|t| attr(t, "val").map(str::to_owned));
        let own = |s: &Node| Section {
            id: s.id(),
            side: on_side(s),
            runs_on: kind(s).as_deref() == Some("continuous"),
            single: single(s),
            split: split(s),
            next: match kind(s).as_deref() {
                Some("oddPage") => NextPage::Odd,
                Some("evenPage") => NextPage::Even,
                _ => NextPage::Any,
            },
            count: None,
        };
        self.sections = sections.iter().map(own).collect();
        let starts = self.starts_again(&sections);
        let Some(at) = same else {
            return Page {
                running: Running::default(),
                ..Default::default()
            };
        };
        let last = &sections[at];
        let running = self.running(&sections, at, starts);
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
            facing: self.has_setting("mirrorMargins"),
            running,
            columns: most,
            title_across: false,
            lines: child(*last, "lnNumType").is_some(),
            fill: self.paper_colour(body),
        }
    }

    /// The colour of the paper, where Word shows it.
    fn paper_colour(&mut self, body: Node) -> Option<String> {
        let background = child(body.parent()?, "background")?;
        let colour = attr(background, "color").filter(|c| c.len() == 6 && is_hex(c))?;
        let white = colour.eq_ignore_ascii_case("ffffff");
        (!white && self.has_setting("displayBackgroundShape")).then(|| colour.to_string())
    }

    /// Whether the document's settings say `name`.
    fn has_setting(&mut self, name: &str) -> bool {
        self.setting(name) == Some(true)
    }

    /// What the document's settings say of `name`, if anything.
    fn setting(&mut self, name: &str) -> Option<bool> {
        let settings = self.relations.values().find(|r| r.kind == "settings");
        let settings = settings.map(|r| r.target.clone());
        let settings = settings.and_then(|t| self.package.part(&t));
        let settings = settings?;
        let settings = Document::parse(&settings).ok()?;
        child(settings.root_element(), name).map(is_on)
    }

    /// The header, the footer and the page number of section `at`, which
    /// all pages get, and notes on what the others have.
    fn running(&mut self, sections: &[Node], at: usize, starts: bool) -> Running {
        let facing = self.has_setting("evenAndOddHeaders");
        // A section without one of its own goes on with that of the one
        // before.
        let mut now: HashMap<(&str, &str), String> = HashMap::new();
        let mut chosen = [None, None];
        let mut others: Vec<String> = Vec::new();
        // What the first page of all has instead, where it has its own.
        let mut opening: Option<Vec<String>> = None;
        for (i, s) in sections.iter().enumerate() {
            for r in elements(*s) {
                let kind = r.tag_name().name();
                let part = attr(r, "id").and_then(|id| self.relations.get(id));
                if let ("headerReference" | "footerReference", Some(part)) = (kind, part) {
                    let which = attr(r, "type").unwrap_or("default");
                    now.insert((kind, which), part.target.clone());
                }
            }
            let kinds = ["headerReference", "footerReference"];
            if i == at {
                chosen = kinds.map(|k| now.get(&(k, "default")).cloned());
            }
            let used = [
                ("default", true),
                ("first", is_set(*s, "titlePg")),
                ("even", facing),
            ];
            if i == 0 && is_set(*s, "titlePg") {
                let own = kinds.iter().filter_map(|k| now.get(&(*k, "first")));
                opening = Some(own.cloned().collect());
            }
            for (which, _) in used.into_iter().filter(|(_, used)| *used) {
                others.extend(kinds.iter().filter_map(|k| now.get(&(*k, which)).cloned()));
            }
        }
        others.retain(|o| !chosen.contains(&Some(o.clone())));
        let mut read = |part: &String| {
            let text = self.package.part(part);
            let mut edge = text.map_or_else(Edge::default, |t| Edge::read(&t, &self.styles));
            if let Some(under) = &mut edge.behind {
                // Each part of the file has names of its own for pictures.
                let named = self.package.relations(part).remove(&under.picture);
                let own = named.filter(|r| !r.external).map(|r| r.target);
                under.picture = own.unwrap_or_default();
            }
            edge
        };
        let mut most = chosen.map(|c| c.as_ref().map(&mut read).unwrap_or_default());
        let mut others: Vec<Edge> = others.iter().map(&mut read).collect();
        let mut opening: Option<Vec<Edge>> = opening.map(|own| own.iter().map(&mut read).collect());
        let size = child(sections[at], "pgSz");
        let size = ["w", "h"].map(|n| size.and_then(|s| twips(s, n)).unwrap_or(f64::MAX));
        let own = opening.as_deref_mut().unwrap_or_default();
        let behind = self.behind(&mut most, own, &mut others, size);
        let [header, footer] = most;

        let blank = |e: &Edge| e.words.is_empty() && e.number.is_none() && !e.pictures;
        let bare_first = opening.as_ref().is_some_and(|own| own.iter().all(blank));
        // Often it has its own only for the letterhead behind it.
        let says = |all: &[&Edge]| -> Vec<_> {
            let words = all.iter().filter(|e| !blank(e));
            words.map(|e| (e.words.clone(), e.number)).collect()
        };
        let same = opening
            .as_ref()
            .is_some_and(|own| says(&own.iter().collect::<Vec<_>>()) == says(&[&header, &footer]));
        let first = !bare_first
            && !same
            && is_set(sections[at], "titlePg")
            && !(header.words.is_empty() && footer.words.is_empty());
        if first {
            self.notes.add(Kind::EveryPage, "");
        }
        // Those further on say so themselves where they start again.
        let sign = figures(sections[if starts { 0 } else { at }]);
        // One on the pages of some sections, or on the first of each.
        let mut lines = sections.iter().map(|s| {
            let borders = child(*s, "pgBorders")?;
            let some = attr(borders, "display").is_some_and(|d| d != "allPages");
            frame(borders).filter(|_| !some)
        });
        let first = lines.next().flatten();
        let all = first.filter(|line| lines.all(|other| other.as_ref() == Some(line)));
        let any = |s: &Node| child(*s, "pgBorders").and_then(frame).is_some();
        if all.is_none() && sections.iter().any(any) {
            self.notes.add(Kind::PageLine, "");
        }
        let (frame, frame_colour) = all.unzip();
        Running {
            bare_first,
            frame,
            frame_colour: frame_colour.flatten(),
            behind,
            ..settle(header, footer, &others, sign, self.notes)
        }
    }

    /// What can only be settled with the whole document read.
    fn finish(&mut self, doc: &mut Doc) {
        doc.centred_title = self.centred_title;
        let sides = std::mem::take(&mut self.heading_sides).into_iter();
        doc.heading_sides = sides.filter_map(|(level, a)| Some((level, a?))).collect();
        doc.ruled = self.ruled == Some(true);
        doc.captions_above = self.captions_above == Some(true);
        if let Some(from) = self.after_cover {
            let breaks = |b: &&mut Block| matches!(b, Block::PageBreak | Block::NewPage(..));
            if let Some(first @ Block::PageBreak) = doc.blocks.iter_mut().find(breaks) {
                let count = Restart { from, look: None };
                *first = Block::NewPage(NextPage::Any, Some(count));
            }
        }
        doc.page.title_across = self.title_across;
        title_by_its_words(doc);
        // Only the first title is one.
        let mut titled = false;
        for b in on_page_mut(&mut doc.blocks) {
            if let Block::Heading { level, .. } = b
                && *level == 0
                && std::mem::replace(&mut titled, true)
            {
                *level = 1;
            }
        }
        // Numbers that are Word's own are Typst's to write.
        let numbered = |b: &Block| {
            matches!(
                b,
                Block::Heading {
                    level: 1..,
                    unnumbered: false,
                    ..
                }
            )
        };
        doc.numbered = on_page(&doc.blocks).any(numbered);
        doc.pattern = (self.heads_in.as_ref())
            .filter(|_| doc.numbered)
            .and_then(|(id, levels)| self.numbering.pattern(id, *levels));
        if !self.english {
            // Typst has its own words for figures and tables there.
            usual_names(&mut doc.blocks);
        }
        if !doc.numbered {
            no_numbers(&mut doc.blocks);
            doc.numbered = drop_typed_numbers(&mut doc.blocks);
        }

        tidy_page_breaks(&mut doc.blocks);

        self.settle_links(doc);
        self.works.settle(doc, self.pictures, self.notes);
        doc.heading_colour = self.styles.heading_colour();
        doc.bullet = own_bullet(&self.bullets);
        let named = |id: &str| {
            let there = self.styled.iter().find(|(i, s)| i == id && !s.character);
            Some(there?.1.name.clone())
        };
        doc.styles = (self.styled.iter())
            .map(|(id, s)| DocStyle {
                next: self.styles.after(id, named).filter(|_| !s.character),
                ..s.clone()
            })
            .collect();
    }
}

/// The sign that all the bulleted items have, where it is one to choose in
/// Quoin's settings.
fn own_bullet(signs: &[char]) -> Option<char> {
    let first = match signs.first()? {
        '-' | '−' | '—' => '–',
        '■' | '◼' | '\u{f0a7}' => '▪',
        '◦' | 'o' => '○',
        '✔' => '✓',
        '➔' | '➢' => '→',
        other => *other,
    };
    let same = signs.iter().all(|s| s == &signs[0]);
    (same && "–▪○✓→".contains(first)).then_some(first)
}

/// Takes the names of figures away, for Typst to write.
fn usual_names(blocks: &mut [Block]) {
    for block in blocks {
        match block {
            Block::Figure { kind, content, .. } => {
                *kind = None;
                usual_names(std::slice::from_mut(content));
            }
            Block::Table(t) => {
                let cells = t.header.iter_mut().chain(&mut t.rows).flatten();
                cells.for_each(|c| usual_names(&mut c.blocks));
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| usual_names(i)),
            Block::Terms(terms) => terms.iter_mut().for_each(|(_, b)| usual_names(b)),
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                usual_names(inner)
            }
            _ => {}
        }
    }
}

/// Has no heading say that it has no number, where none has one.
fn no_numbers(blocks: &mut [Block]) {
    for b in blocks {
        match b {
            Block::Heading { unnumbered, .. } => *unnumbered = false,
            Block::Table(t) => {
                let cells = t.header.iter_mut().chain(&mut t.rows).flatten();
                cells.for_each(|c| no_numbers(&mut c.blocks));
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| no_numbers(i)),
            Block::Terms(terms) => terms.iter_mut().for_each(|(_, b)| no_numbers(b)),
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                no_numbers(inner)
            }
            _ => {}
        }
    }
}

/// The first words are the title when the file's own title says the same,
/// whatever they look like.
fn title_by_its_words(doc: &mut Doc) {
    let is_title = |b: &Block| matches!(b, Block::Heading { level: 0, .. });
    let Some(name) = doc.detail.as_deref() else {
        return;
    };
    if doc.blocks.iter().any(is_title) {
        return;
    }
    let same = |runs: &[Inline]| {
        let (words, name) = (without_signs(&plain(runs)), name.to_lowercase());
        words
            .to_lowercase()
            .split_whitespace()
            .eq(name.split_whitespace())
    };
    for b in &mut doc.blocks {
        let mut centred = false;
        let first = match &mut *b {
            Block::PageBreak | Block::NewPage(..) | Block::Space(_) | Block::Picture(_) => continue,
            Block::Aligned(side, inner) => match inner.as_mut_slice() {
                [only] => {
                    centred = *side == Align::Centre;
                    only
                }
                _ => return,
            },
            other => other,
        };
        let (Block::Paragraph(runs) | Block::Styled { body: runs, .. }) = first else {
            return;
        };
        if same(runs) {
            doc.centred_title = centred;
            let body = without_mark(std::mem::take(runs), Mark::Strong);
            *b = Block::Heading {
                level: 0,
                body,
                label: None,
                unnumbered: false,
            };
        }
        return;
    }
}

/// Takes numbers typed at the start of headings away, for Typst to write.
/// Only when each is the number Typst would give it. Headings with none,
/// such as a bibliography's, stay without, if most have one.
fn drop_typed_numbers(blocks: &mut [Block]) -> bool {
    let mut counts = [0usize; 7];
    // How much to take off each heading, or `None` for one with no number.
    let mut starts: Vec<Option<usize>> = Vec::new();
    for b in on_page(blocks) {
        let Block::Heading { level, body, .. } = b else {
            continue;
        };
        let level = usize::from(*level);
        if level == 0 {
            continue;
        }
        let words = without_signs(&plain(body));
        let words = words.trim_start();
        if !words.starts_with(|c: char| c.is_ascii_digit()) {
            starts.push(None);
            continue;
        }
        counts[level] += 1;
        counts[level + 1..].fill(0);
        let number: Vec<String> = counts[1..=level].iter().map(usize::to_string).collect();
        match words.strip_prefix(&number.join(".")) {
            Some(rest) if rest.starts_with(['.', ')', ' ', '\u{a0}', ':']) => {
                let rest = rest.trim_start_matches(['.', ')', ' ', '\u{a0}', ':']);
                starts.push(Some(words.chars().count() - rest.chars().count()));
            }
            _ => return false,
        }
    }
    // One heading that starts with a 1 may mean something else by it.
    let numbered = starts.iter().flatten().count();
    if numbered < 2 || numbered * 2 < starts.len() {
        return false;
    }
    let mut starts = starts.into_iter();
    for b in on_page_mut(blocks) {
        if let Block::Heading {
            level,
            body,
            unnumbered,
            ..
        } = b
            && *level > 0
        {
            match starts.next().flatten() {
                Some(mut length) => drop_start(body, &mut length, &mut false),
                None => *unnumbered = true,
            }
        }
    }
    true
}

/// Takes this many characters off the front, not counting space before
/// the first. The signs of comments stay.
fn drop_start(runs: &mut Vec<Inline>, length: &mut usize, begun: &mut bool) {
    let mut at = 0;
    while *length > 0 {
        match runs.get_mut(at) {
            Some(Inline::Text(t)) => {
                t.retain(|c| {
                    if remarks::is_sign(c) || *length == 0 {
                        return true;
                    }
                    if *begun || !c.is_whitespace() {
                        *begun = true;
                        *length -= 1;
                    }
                    false
                });
                if !t.is_empty() {
                    at += 1;
                    continue;
                }
            }
            Some(
                Inline::Marked(_, body) | Inline::Coloured(_, body) | Inline::Styled { body, .. },
            ) => {
                drop_start(body, length, begun);
                if !body.is_empty() {
                    at += 1;
                    continue;
                }
            }
            _ => return,
        }
        runs.remove(at);
    }
}

/// One break where there are several in a row, and none at either end. One
/// that turns the pages counts for more than one that does not.
fn tidy_page_breaks(blocks: &mut Vec<Block>) {
    let is = |b: &Block| matches!(b, Block::PageBreak | Block::NewPage(..) | Block::Turn(_));
    let mut tidy: Vec<Block> = Vec::with_capacity(blocks.len());
    for b in blocks.drain(..) {
        match tidy.last() {
            None if matches!(b, Block::PageBreak | Block::NewPage(_, None)) => {}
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

/// How the pages of a section are numbered, as Typst has it.
fn figures(section: Node) -> &'static str {
    let format = child(section, "pgNumType").and_then(|n| attr(n, "fmt"));
    match format {
        Some("lowerRoman") => "i",
        Some("upperRoman") => "I",
        Some("lowerLetter") => "a",
        Some("upperLetter") => "A",
        _ => "1",
    }
}

/// The line round the pages of a section, where it goes all the way round,
/// and its colour.
fn frame(borders: Node) -> Option<(Frame, Option<String>)> {
    let sides = ["top", "left", "bottom", "right"].map(|side| {
        let line = child(borders, side)?;
        let kind = attr(line, "val").filter(|v| !matches!(*v, "none" | "nil"))?;
        let thick: f64 = attr(line, "sz").and_then(|s| s.parse().ok()).unwrap_or(4.0);
        let colour = attr(line, "color").and_then(styles::any_colour);
        Some((kind, thick, colour))
    });
    let [Some((kind, thick, colour)), Some(_), Some(_), Some(_)] = sides else {
        return None;
    };
    // In eighths of a point. Pictures in a row, which Word has as well, are
    // measured in whole ones, and most are wide.
    let frame = match kind {
        "double" | "triple" => Frame::Double,
        _ if thick >= 14.0 => Frame::Thick,
        _ => Frame::Thin,
    };
    let colour = colour.filter(|c| c != "000000");
    Some((frame, colour.map(|c| format!("#{c}"))))
}

/// A paper size by its name, where it has one.
pub(crate) fn paper(width: f64, height: f64) -> PageSize {
    const SIZES: &[(&str, f64, f64)] = &[
        ("a4", 21.0, 29.7),
        ("us-letter", 21.59, 27.94),
        ("a5", 14.8, 21.0),
        ("a3", 29.7, 42.0),
        ("us-legal", 21.59, 35.56),
        ("iso-b5", 17.6, 25.0),
        ("a6", 10.5, 14.8),
        ("us-trade", 15.24, 22.86),
        ("us-digest", 13.97, 21.59),
        ("uk-book-a", 11.1, 17.8),
        ("uk-book-b", 12.9, 19.8),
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
    use super::runs::{instruction, symbol};
    use super::styles::style_name;
    use super::usual_names;
    use crate::model::{Block, Inline};

    #[test]
    fn typst_names_the_figures_in_a_table_too() {
        let figure = || Block::Figure {
            content: Box::new(Block::Paragraph(Vec::new())),
            caption: None,
            label: None,
            kind: Some("abbildung".into()),
            across: false,
        };
        let mut blocks = [Block::List {
            start: None,
            loose: false,
            form: Default::default(),
            items: vec![vec![Block::Quote(vec![figure()])]],
        }];
        usual_names(&mut blocks);
        assert!(!format!("{blocks:?}").contains("abbildung"));
    }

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
