// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Word documents (#24), written from Typst's HTML document rather than
//! from the source, so what a template computes (numbering, generated
//! text) comes across as the reader sees it. Footnotes are Word's own, so
//! Word numbers them and sets them at the foot of the page. The page
//! layout does not come across: Word lays out the text itself, with its own styles
//! named as Word expects (Heading 1, Title, List Paragraph, Caption), so
//! a house template in Word can restyle it.
//!
//! A .docx is a zip of a few XML parts. Quoin writes only what it needs:
//! the document, its styles and settings, list numbering, footnotes, links
//! and pictures.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Cursor, Write};

use quoin_source::{Language, NextPage, Running, StyleLook};
use typst::model::{Document as _, DocumentInfo};
use typst::{Library, World};
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::across;
use crate::behind::Behind;
use crate::boxes;
use crate::colours;
use crate::docx_cites::{self, Cites};
use crate::docx_contents::{self, FIELD_END, Pages, field_start};
use crate::docx_edges::{self, Drawn};
use crate::docx_fonts;
use crate::docx_language;
use crate::docx_lists::{self, Clauses, Forms};
use crate::docx_numbers::{self, Counted, Numbers};
use crate::docx_sides;
use crate::docx_sizes;
use crate::docx_tables;
use crate::dom::{
    Counter, attr, collapse, collect_rows, ends_in_words, escape, figure_alt, find_title,
    has_blocks, is_block, is_on_its_own, lay_cells, span, tag, text_of, words_of,
};
use crate::drawn::{self, Picture};
use crate::dress::Sheet;
use crate::front;
use crate::index;
use crate::laid_out;
use crate::letterhead::Letterhead;
use crate::look::Look;
use crate::maths;
use crate::numbers::Form;
use crate::own_styles;
use crate::page_refs;
use crate::remarks::{self, Remark, Remarks};
use crate::rows;
use crate::rules;
use crate::sizes::{self, Wide};
use crate::spaces;
use crate::table_look;
use crate::turns::{self, Count, Paper, Turn};

/// Writes `document` as the bytes of a .docx file. `world` holds the
/// fonts for the pictures drawn on the way, `running` is what the document's
/// settings have along the pages, `letterhead` what a template has and
/// `behind` the picture under the words.
pub(crate) fn docx(
    document: &HtmlDocument,
    world: &dyn World,
    (running, letterhead, behind): (&Running, Option<&Letterhead>, Option<Behind>),
    (pages, indexes): (Pages, Vec<Vec<index::Line>>),
    look: &Look,
    mut paper: Paper,
    remarks: &[Remark],
) -> Result<Vec<u8>, String> {
    let mut found = Found::default();
    found.look(document.root(), Place::Text);
    found.targets.retain(|id| found.ids.contains(id));
    let drawn = letterhead.map(|l| {
        let mark = (running.mark.as_str(), paper.shorter());
        let (drawn, distances) = docx_edges::drawn(l, paper.sides(), mark);
        paper.edges = Some(distances);
        drawn
    });
    let numbers = Numbers::of(document);
    let counted = docx_edges::counted(running, found.counts);
    let mut edges = docx_edges::edges(
        running,
        paper.text_width(paper.side),
        paper.shorter(),
        counted,
    );
    let alone = behind.as_ref().is_some_and(|b| b.first);
    let mut first = docx_edges::first(running, &edges, paper.shorter(), alone);
    if let Some(behind) = &behind {
        let placed = |n: usize| behind.in_word(n, BEHIND, paper.points(paper.side));
        if !behind.first {
            docx_edges::put_behind(&mut edges[0], &placed(1));
        }
        if behind.first || running.bare_first {
            docx_edges::put_behind(&mut first[0], &placed(2));
        }
    }
    let mut w = Writer {
        world,
        bare: found.counts_on && paper.starts_bare,
        drawn: drawn.unwrap_or_default(),
        letters: letterhead.map(Letterhead::fonts).unwrap_or_default(),
        running,
        edges,
        first,
        behind,
        sideways: [paper.usual; 2],
        counted,
        figures: [running.numbers.clone(), running.numbers.clone()],
        starts: (NextPage::Any, None),
        turned: false,
        section: 0,
        across: false,
        runs_on: false,
        split: None,
        closed: None,
        caption_below: false,
        keep: false,
        on_dark: None,
        kept: false,
        ended: None,
        paper,
        bookmarks: bookmark_names(&found.targets),
        marked: HashSet::new(),
        new_page: false,
        new_column: false,
        waiting: Vec::new(),
        notes: found.notes,
        marks: found.marks,
        written: HashMap::new(),
        note_format: found.series.first().map_or("decimal", |m| note_format(m)),
        series: found.series,
        in_note: false,
        in_heading: false,
        in_contents: false,
        headings: found.headings,
        pages,
        indexes,
        footnotes: String::new(),
        note_rels: Vec::new(),
        language: attr(document.root(), "lang").map(str::to_owned),
        rtl: attr(document.root(), "dir") == Some("rtl"),
        body: String::new(),
        paragraph: None,
        lists: Vec::new(),
        nums: Vec::new(),
        forms: Vec::new(),
        clauses: Clauses::of(&numbers),
        listed: false,
        counters: Vec::new(),
        rels: Vec::new(),
        media: Vec::new(),
        title: None,
        pre: false,
        pending_style: None,
        own: None,
        in_box: false,
        boxes: BTreeSet::new(),
        look,
        side: None,
        pictures: 0,
        room: None,
        on_top: false,
        flowed: None,
        figure_alt: None,
        cites: Cites::of(document, world),
        numbers,
        swallow: 0,
        info: document.info().clone(),
        remarks: Remarks::new(remarks),
        remarks_in_note: String::new(),
    };
    w.block(document.root());
    w.finish_paragraph();
    w.package()
}

/// What has to be known before the writing starts.
#[derive(Default)]
struct Found<'a> {
    /// The ids that links lead to, in the order they are met.
    targets: Vec<&'a str>,
    /// Every id there is.
    ids: HashSet<&'a str>,
    /// The footnotes' text, by the id their marks lead to.
    notes: HashMap<&'a str, &'a HtmlElement>,
    /// How many marks in the text lead to each footnote.
    marks: HashMap<&'a str, usize>,
    /// The footnotes' marks in the order they count up: a, b, c. Some may
    /// belong to the contents list, which Word's notes leave out.
    series: Vec<String>,
    /// The headings in the text: how deep each is, and its id.
    headings: Vec<(usize, Option<&'a str>)>,
    /// The pages count from the start again somewhere.
    counts: bool,
    /// The same, where a template says it.
    counts_on: bool,
}

impl<'a> Found<'a> {
    fn look(&mut self, el: &'a HtmlElement, place: Place) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            self.ids.extend(attr(e, "id"));
            self.counts |= turns::count(e).is_some();
            self.counts_on |= turns::count(e).is_some_and(|c| c.within);
            let mut place = place;
            match (attr(e, "role"), place) {
                (Some("doc-endnotes"), _) => place = Place::Notes,
                (Some("doc-toc"), _) => place = Place::Contents,
                (Some("doc-noteref"), Place::Contents) => continue,
                (Some("doc-noteref"), _) => {
                    if let Some(id) = leads_to(e) {
                        *self.marks.entry(id).or_default() += 1;
                    }
                    continue;
                }
                (Some("doc-backlink"), Place::Notes) => {
                    self.series.push(text_of(e).trim().to_owned());
                    continue;
                }
                _ => {}
            }
            if place == Place::Text
                && let Some(level) = docx_contents::level(e)
            {
                self.headings.push((level, attr(e, "id")));
            }
            if place == Place::Notes
                && tag(e) == "li"
                && let Some(id) = attr(e, "id")
            {
                self.notes.insert(id, e);
            }
            if tag(e) == "a"
                && let Some(id) = leads_to(e)
                && !self.targets.contains(&id)
            {
                self.targets.push(id);
            }
            self.look(e, place);
        }
    }
}

/// Where in the document the look is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Text,
    /// The contents list, which leaves out the headings' footnotes.
    Contents,
    Notes,
}

/// The id that `el`, or the first link in it, leads to in this document.
/// Typst puts a footnote mark's role on the raised text around its link.
pub(crate) fn leads_to(el: &HtmlElement) -> Option<&str> {
    if tag(el) == "a" {
        return attr(el, "href")?.strip_prefix('#');
    }
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) => leads_to(e),
        _ => None,
    })
}

/// A bookmark name for each id. Word allows letters, digits and
/// underscores, starting with a letter, at most 40 of them, and takes
/// `Plan` and `plan` for the same name.
fn bookmark_names(ids: &[&str]) -> HashMap<String, String> {
    let mut used = HashSet::new();
    ids.iter()
        .map(|id| {
            let mut base: String = id
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            if !base.starts_with(char::is_alphabetic) {
                base.insert_str(0, "to_");
            }
            let mut name: String = base.chars().take(40).collect();
            let mut n = 2;
            while !used.insert(name.to_lowercase()) {
                let end = format!("_{n}");
                name = base.chars().take(40 - end.len()).collect::<String>() + &end;
                n += 1;
            }
            ((*id).to_owned(), name)
        })
        .collect()
}

/// The way Word counts footnotes, going by the first mark of the series.
fn note_format(mark: &str) -> &'static str {
    match mark {
        "a" => "lowerLetter",
        "A" => "upperLetter",
        "i" => "lowerRoman",
        "I" => "upperRoman",
        "*" => "chicago",
        _ => "decimal",
    }
}

type Rel = (String, &'static str, String, bool);

/// A place in a table that a cell above reaches down into.
#[derive(Clone, Default)]
struct Reach<'a> {
    /// Rows still to cover.
    down: usize,
    /// Columns the cell covers.
    across: usize,
    look: docx_tables::Cell<'a>,
}

/// The abstract numberings in numbering.xml, by id.
#[derive(Clone, Copy)]
enum ListKind {
    Bullet = 0,
    Number = 1,
    /// `list-style-type: none`, as Typst's outline writes: the text
    /// carries its own numbers, so Word only indents.
    Plain = 2,
}

/// A numbering instance: a run of items that count on from one another.
#[derive(Clone, Copy)]
struct Num {
    /// Which abstract numbering it follows.
    kind: ListKind,
    /// Which of the forms the document has for lists of its own, if any.
    form: Option<usize>,
    level: usize,
    start: i64,
    /// The way of counting headings that it is in, for clauses.
    way: Option<usize>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct RunStyle {
    bold: bool,
    italic: bool,
    code: bool,
    sup: bool,
    sub: bool,
    strike: bool,
    underline: bool,
    highlight: bool,
    small_caps: bool,
    colour: Option<[u8; 6]>,
    size: Option<colours::Size>,
    /// The one its words are in, where it is not the document's.
    language: Option<Language>,
    /// The document's own style they are in, if any.
    own: Option<usize>,
}

/// Typst's library for a Word document, which has pages where a web page
/// has none.
pub(crate) fn library(row: Option<usize>) -> Library {
    let mut library = crate::html_library(Some("word"), row);
    turns::keep(&mut library);
    docx_cites::keep(&mut library);
    library
}

/// What goes up to the side of the text, with a tab.
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// A line to write on.
    Line,
    /// Nothing, and the words after it are at the right.
    Gap,
    /// Dots up to the words at the right.
    Dots,
}

pub(crate) struct Paragraph {
    style: Option<&'static str>,
    /// One of the document's own styles, where it has none of those.
    own: Option<usize>,
    /// List numbering instance and level.
    number: Option<(usize, usize)>,
    /// It starts a page.
    new_page: bool,
    /// `center` or `right`, where the document says so.
    side: Option<&'static str>,
    /// Its first line starts where the others do, whatever its style says.
    flush: bool,
    /// How deep in lists it is, where a box to tick hangs in front of it.
    boxed: Option<usize>,
    /// How many lists it is in.
    inside: usize,
    /// Bookmarks at its start, and the box to tick.
    marks: String,
    /// What its last line goes up to the side of the text with, and that of
    /// the line before it that has the most.
    stops: Vec<Stop>,
    most_stops: Vec<Stop>,
    /// Where in `xml` the last tab of each line ends, and how many tabs the
    /// line has.
    lines: Vec<(usize, usize)>,
    pub(crate) xml: String,
    /// The run properties of the last run, so text in the same style joins it.
    pub(crate) last: Option<String>,
}

impl Paragraph {
    fn stop(&mut self, stop: Stop) {
        self.stops.push(stop);
        self.last = None;
        if self.stops.len() > 1 {
            self.lines.pop();
        }
        self.lines.push((self.xml.len(), self.stops.len()));
    }

    fn end_line(&mut self) {
        let line = std::mem::take(&mut self.stops);
        if line.len() > self.most_stops.len() {
            self.most_stops = line;
        }
    }
}

pub(crate) struct Writer<'a> {
    /// The headers and footers that a template draws, which take the place
    /// of `edges`.
    drawn: Vec<Drawn>,
    /// Whether the pages have no numbers yet.
    bare: bool,
    /// The fonts in them.
    letters: Vec<String>,
    running: &'a Running,
    /// The insides of the header and the footer, on the pages as most are.
    edges: [Option<String>; 2],
    /// Those of the first page, where it has its own.
    first: [Option<String>; 2],
    behind: Option<Behind>,
    paper: Paper,
    /// Whether the pages lie on their side here, and in the main file.
    sideways: [bool; 2],
    /// Whether the pages count from the start again somewhere, how the numbers
    /// look here and in the main file, and the page that the section starts
    /// on, with its number where that is not the next.
    counted: bool,
    figures: [Option<String>; 2],
    starts: (NextPage, Option<usize>),
    /// Whether any pages lie otherwise than most.
    turned: bool,
    /// Where in the body the section starts.
    section: usize,
    /// Whether that section goes across the columns, and whether it carries
    /// on down the same page.
    across: bool,
    runs_on: bool,
    /// How many columns the section is in, where that is its own (#501).
    split: Option<usize>,
    /// Where the empty paragraph that ends the section before starts, if it
    /// has one, and that section's settings.
    closed: Option<(usize, String)>,
    /// Whether the caption of the figure being written is its last part.
    caption_below: bool,
    /// Whether paragraphs stay on the page of the one after them.
    keep: bool,
    /// The colour of words with a dark one behind them, here (issue #549).
    on_dark: Option<[u8; 6]>,
    /// Whether all of it is to be on one page (issue #455).
    kept: bool,
    /// The end of the body when the last paragraph was written, where that
    /// paragraph starts, and where its settings end if it has any.
    ended: Option<(usize, usize, Option<usize>)>,
    world: &'a dyn World,
    pub(crate) body: String,
    paragraph: Option<Paragraph>,
    /// Lists being written: numbering instance of each, innermost last.
    lists: Vec<usize>,
    /// Numbering instances, whose ids count from 1.
    nums: Vec<Num>,
    /// The ways of counting other than 1, 2, 3 with a full stop.
    forms: Vec<Forms>,
    clauses: Clauses,
    /// Whether the item being written has had a numbered list in it.
    listed: bool,
    /// The numbers of each open list's items.
    counters: Vec<Counter>,
    /// Relationships beyond the fixed ones: (id, kind, target, external).
    rels: Vec<Rel>,
    media: Vec<(String, Vec<u8>)>,
    title: Option<String>,
    /// Inside <pre>: keep line breaks and spaces.
    pre: bool,
    /// The style for paragraphs started here, such as inside a figure.
    pending_style: Option<&'static str>,
    /// The document's own style that paragraphs started here are in.
    own: Option<usize>,
    /// Whether they are in a box that the style is round (#454).
    in_box: bool,
    /// The styles that are so, and have letters of their own.
    boxes: BTreeSet<usize>,
    look: &'a Look,
    /// The side the paragraphs started here are set to.
    side: Option<&'static str>,
    pictures: usize,
    cites: Cites,
    pub(crate) numbers: Numbers,
    /// Letters to leave out, as Word writes them itself.
    swallow: usize,
    info: DocumentInfo,
    remarks: Remarks<'a>,
    /// The marks of comments on a footnote's words. Word takes none in
    /// there, so they go on its number.
    remarks_in_note: String,
    /// How wide the place is that a picture beside another has.
    room: Option<usize>,
    /// Whether the next paragraph is the first in a panel, which has room
    /// over it already.
    on_top: bool,
    /// Where the last paragraph of the text itself ended.
    flowed: Option<usize>,
    /// The alt text of the figure being written, for what is drawn in it.
    figure_alt: Option<String>,
    /// The bookmark for each id a link leads to.
    pub(crate) bookmarks: HashMap<String, String>,
    pub(crate) headings: Vec<(usize, Option<&'a str>)>,
    pub(crate) pages: Pages,
    /// The lines of each index that is still to come.
    pub(crate) indexes: Vec<Vec<index::Line>>,
    /// Ids whose bookmark is in the document.
    marked: HashSet<String>,
    /// The next paragraph starts a page.
    new_page: bool,
    /// The next paragraph starts a column (#458).
    new_column: bool,
    /// Bookmarks for the next paragraph.
    waiting: Vec<String>,
    notes: HashMap<&'a str, &'a HtmlElement>,
    marks: HashMap<&'a str, usize>,
    /// The number in Word of each footnote written so far.
    written: HashMap<String, usize>,
    note_format: &'static str,
    /// The marks footnotes count up through.
    series: Vec<String>,
    /// Writing a footnote's text.
    in_note: bool,
    /// Inside a heading, whose words all go on one line.
    in_heading: bool,
    /// Writing the contents, which leave out the headings' footnotes.
    in_contents: bool,
    /// The footnotes, for footnotes.xml, and their own relationships.
    footnotes: String,
    note_rels: Vec<Rel>,
    language: Option<String>,
    /// Whether the document runs from the right.
    rtl: bool,
}

impl Writer<'_> {
    /// Marks the place of `el`, if a link leads there.
    fn bookmark(&mut self, el: &HtmlElement) {
        let Some(id) = attr(el, "id") else { return };
        let Some(name) = self.bookmarks.get(id) else {
            return;
        };
        if !self.marked.insert(id.to_owned()) {
            return;
        }
        let n = self.marked.len();
        let xml = format!(
            "<w:bookmarkStart w:id=\"{n}\" w:name=\"{name}\"/><w:bookmarkEnd w:id=\"{n}\"/>"
        );
        match &mut self.paragraph {
            Some(p) if p.xml.is_empty() => p.marks.push_str(&xml),
            Some(p) => {
                p.xml.push_str(&xml);
                p.last = None;
            }
            None => self.waiting.push(xml),
        }
    }

    pub(crate) fn start_paragraph(&mut self, style: Option<&'static str>) {
        self.finish_paragraph();
        let number = match (style, self.lists.last()) {
            (Some("ListParagraph"), Some(&num)) => {
                let level = self.lists.len() - 1;
                Some(match self.nums[num - 1].way {
                    Some(way) => (way + 1, self.clauses.first(way) + level),
                    None => (self.numbers.ways() + num, level),
                })
            }
            _ => None,
        };
        self.paragraph = Some(Paragraph {
            style,
            own: self.own.filter(|_| style.is_none()),
            number,
            new_page: !self.in_note && std::mem::take(&mut self.new_page),
            side: self.side.filter(|_| !self.in_note),
            marks: self.column_break().to_string() + &self.waiting.drain(..).collect::<String>(),
            xml: String::new(),
            last: None,
            flush: false,
            boxed: None,
            stops: Vec::new(),
            most_stops: Vec::new(),
            lines: Vec::new(),
            inside: self.lists.len(),
        });
    }

    /// Starts an item to tick off with a box that Word ticks at a click.
    fn tick_box(&mut self, ticked: bool) {
        let level = self.lists.len().saturating_sub(1);
        let p = self.paragraph();
        p.number = None;
        p.boxed = Some(level);
        let (value, sign) = if ticked { (1, '☑') } else { (0, '☐') };
        let _ = write!(
            p.marks,
            "<w:sdt><w:sdtPr><w14:checkbox><w14:checked w14:val=\"{value}\"/>\
             <w14:checkedState w14:val=\"2611\" w14:font=\"Segoe UI Symbol\"/>\
             <w14:uncheckedState w14:val=\"2610\" w14:font=\"Segoe UI Symbol\"/></w14:checkbox></w:sdtPr>\
             <w:sdtContent><w:r><w:rPr><w:rFonts w:ascii=\"Segoe UI Symbol\" w:hAnsi=\"Segoe UI Symbol\" \
             w:eastAsia=\"Segoe UI Symbol\" w:cs=\"Segoe UI Symbol\"/></w:rPr><w:t>{sign}</w:t></w:r>\
             </w:sdtContent></w:sdt><w:r><w:tab/></w:r>"
        );
    }

    /// Whether a paragraph here is one of the text itself, which starts
    /// further in after another where the document has it so (#374).
    fn flows(&self) -> bool {
        self.look.is_indented()
            && self.own.is_none()
            && self.side.is_none()
            && self.room.is_none()
            && !self.in_note
    }

    pub(crate) fn finish_paragraph(&mut self) {
        let Some(mut p) = self.paragraph.take() else {
            return;
        };
        let start = self.body.len();
        let mut settings = None;
        self.body.push_str("<w:p>");
        let own = p.own.map(|i| match self.in_box {
            true => own_styles::word_id_within(&self.look.own[i].name),
            false => own_styles::word_id(&self.look.own[i].name),
        });
        let named = p.style.map(str::to_owned).or(own);
        let kept = self.kept && !self.in_note;
        let keep = self.keep && !self.in_note || kept;
        let on_top = std::mem::take(&mut self.on_top);
        p.end_line();
        // A line with fewer gaps than another goes past the stops in between.
        let most = p.most_stops.len();
        if p.most_stops.iter().all(|s| *s != Stop::Line) {
            for (at, has) in p.lines.iter().rev() {
                p.xml
                    .insert_str(*at, &"<w:r><w:tab/></w:r>".repeat(most - has));
            }
        }
        if on_top
            || named.is_some()
            || p.number.is_some()
            || p.new_page
            || p.side.is_some()
            || keep
            || !p.most_stops.is_empty()
        {
            self.body.push_str("<w:pPr>");
            if let Some(style) = named {
                let _ = write!(self.body, "<w:pStyle w:val=\"{style}\"/>");
            }
            if keep {
                self.body.push_str(KEEP);
            }
            if kept {
                self.body.push_str("<w:keepLines/>");
            }
            if p.new_page {
                self.body.push_str("<w:pageBreakBefore/>");
            }
            if let Some((num, level)) = p.number {
                let _ = write!(
                    self.body,
                    "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                    level.min(8),
                    num
                );
            }
            if !p.most_stops.is_empty() {
                // They share a line evenly, as they do on the pages.
                let (all, many) = (self.text_width(), p.most_stops.len());
                let middle = many == 2 && !p.most_stops.contains(&Stop::Line);
                self.body.push_str("<w:tabs>");
                for (n, stop) in p.most_stops.iter().enumerate() {
                    let side = if middle && n == 0 { "center" } else { "right" };
                    let leader = match stop {
                        Stop::Line => " w:leader=\"underscore\"",
                        Stop::Gap => "",
                        Stop::Dots => " w:leader=\"dot\"",
                    };
                    let at = all * (n + 1) / many;
                    let _ = write!(
                        self.body,
                        "<w:tab w:val=\"{side}\"{leader} w:pos=\"{at}\"/>"
                    );
                }
                self.body.push_str("</w:tabs>");
            }
            if on_top {
                self.body.push_str("<w:spacing w:before=\"0\"/>");
            }
            if p.flush {
                self.body.push_str("<w:ind w:firstLine=\"0\"/>");
            }
            if let Some(level) = p.boxed {
                let left = 360 * (level.min(8) + 1);
                let _ = write!(self.body, "<w:ind w:left=\"{left}\" w:hanging=\"360\"/>");
            } else if p.inside > 0 && matches!(p.style, Some("ListContinue" | "Figure" | "Caption"))
            {
                // Under the words of the item it is in.
                let left = 720 * p.inside.min(9);
                let _ = write!(self.body, "<w:ind w:left=\"{left}\"/>");
            }
            if let Some(side) = p.side {
                let _ = write!(self.body, "<w:jc w:val=\"{side}\"/>");
            }
            settings = Some(self.body.len());
            if let Some(colour) = self.on_dark.filter(|_| p.number.is_some()) {
                // The sign of an item is as the end of its paragraph is.
                let colour = colours::digits(colour);
                let _ = write!(self.body, "<w:rPr><w:color w:val=\"{colour}\"/></w:rPr>");
            }
            self.body.push_str("</w:pPr>");
        }
        self.body.push_str(&p.marks);
        self.body.push_str(&p.xml);
        self.body.push_str("</w:p>");
        self.ended = Some((self.body.len(), start, settings));
    }

    /// Has the last paragraph written since `start`, or the last row when
    /// that is a table's, go on another page than what comes next.
    fn let_go(&mut self, start: usize) {
        let row = self.body[start..].rfind("<w:tr>");
        let last = match (self.ended, row) {
            (Some((end, last, _)), _) if end == self.body.len() => last,
            (_, Some(row)) => start + row,
            _ => return,
        };
        let without = self.body[last..].replace(KEEP, "");
        let gone = self.body.len() - last - without.len();
        self.body.replace_range(last.., &without);
        if let Some((end, _, settings)) = &mut self.ended {
            *end -= gone;
            if let Some(settings) = settings {
                *settings -= gone;
            }
        }
    }

    /// Has the line that was just written show under another one: of
    /// paragraphs in a row with the same border Word draws only the last.
    fn rule_apart(&mut self) {
        const STYLE: &str = "<w:pStyle w:val=\"Rule\"/>";
        let Some(this) = self.body.rfind("<w:p>") else {
            return;
        };
        let (above, this) = self.body.split_at(this);
        let before = above.rfind("<w:p>").map(|at| &above[at..]);
        if !before.is_some_and(|p| p.contains(STYLE) && !p.contains("<w:pBdr>")) {
            return;
        }
        let after = ["<w:spacing", "<w:ind", "<w:jc", "</w:pPr>"];
        let place = after.iter().filter_map(|tag| this.find(tag)).min();
        if let Some(place) = place {
            let at = above.len() + place;
            self.body.insert_str(at, "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"2\" w:color=\"auto\"/></w:pBdr>");
        }
    }

    /// Puts space between the paragraphs of the cell that was written from
    /// `start` on, where a table's style has none.
    fn space_in_cell(&mut self, start: usize) {
        let after = (self.look.between() * 0.75).round();
        let cell = &self.body[start..];
        if after <= 0.0 || cell.contains("<w:tbl>") {
            return;
        }
        let mut out = String::with_capacity(cell.len());
        let mut parts = cell.split_inclusive("</w:p>").peekable();
        while let Some(part) = parts.next() {
            const ITEM: &str = "<w:pStyle w:val=\"ListParagraph\"/>";
            // The last item of a list has as much under it as a paragraph.
            let last = part.contains(ITEM) && !parts.peek().is_some_and(|p| p.contains(ITEM));
            let last = last || part.contains("<w:pStyle w:val=\"Rule\"/>");
            let own = part.contains("<w:spacing") || part.contains("<w:pStyle") && !last;
            let place = ["<w:ind", "<w:contextualSpacing", "<w:jc", "</w:pPr>"];
            let place = place.iter().filter_map(|tag| part.find(tag)).min();
            let start = part.find("<w:p>").map(|at| at + "<w:p>".len());
            let spacing = format!("<w:spacing w:after=\"{after}\"/>");
            match (place, start) {
                _ if own || parts.peek().is_none() => out.push_str(part),
                (Some(at), _) => {
                    let (before, rest) = part.split_at(at);
                    out.extend([before, &spacing, rest]);
                }
                (None, Some(at)) => {
                    let (before, rest) = part.split_at(at);
                    out.extend([before, "<w:pPr>", &spacing, "</w:pPr>", rest]);
                }
                (None, None) => out.push_str(part),
            }
        }
        self.body.truncate(start);
        self.body.push_str(&out);
    }

    /// Between the margins of the page, or across a column, in twentieths of
    /// a point.
    fn text_width(&self) -> usize {
        if let Some(room) = self.room {
            room
        } else if let Some(columns) = self.split {
            let all = self.paper.text_width(self.sideways[0]);
            (all - (GAP * (columns - 1)).min(all / 2)) / columns
        } else if self.across {
            self.paper.text_width(self.sideways[0])
        } else {
            self.paper.column(self.sideways[0])[0]
        }
    }

    /// The same for the words of an item, which start further in.
    fn line_width(&self) -> usize {
        let inside = self.lists.len().min(9);
        self.text_width().saturating_sub(720 * inside).max(720)
    }

    /// The settings of the section that the writing is in.
    fn section(&self) -> String {
        let mut out = String::from("<w:sectPr>");
        for edge in self.drawn.iter().filter(|_| !self.bare) {
            // The first page is in the first section.
            if edge.pages == "first" && self.section > 0 {
                continue;
            }
            let name = if edge.top { "header" } else { "footer" };
            let _ = write!(
                out,
                "<w:{name}Reference w:type=\"{0}\" r:id=\"r{name}-{0}\"/>",
                edge.pages
            );
        }
        let other = if self.sideways[0] == self.paper.side {
            ""
        } else {
            "2"
        };
        for (inside, name) in self.edges.iter().zip(["header", "footer"]) {
            if inside.is_some() && self.drawn.is_empty() && !self.bare {
                let _ = write!(
                    out,
                    "<w:{name}Reference w:type=\"default\" r:id=\"r{name}{other}\"/>"
                );
            }
        }
        let first = self.first.iter().any(Option::is_some);
        let own = self.drawn.is_empty() && (self.running.bare_first || first);
        for (inside, name) in self.first.iter().zip(["header", "footer"]) {
            if self.section == 0 && self.drawn.is_empty() && inside.is_some() {
                let _ = write!(
                    out,
                    "<w:{name}Reference w:type=\"first\" r:id=\"r{name}3\"/>"
                );
            }
        }
        if !self.notes.is_empty() {
            let _ = write!(
                out,
                "<w:footnotePr><w:numFmt w:val=\"{}\"/></w:footnotePr>",
                self.note_format
            );
        }
        let kind = match self.starts.0 {
            _ if self.runs_on => Some("continuous"),
            NextPage::Any => None,
            NextPage::Odd => Some("oddPage"),
            NextPage::Even => Some("evenPage"),
        };
        if let Some(kind) = kind {
            let _ = write!(out, "<w:type w:val=\"{kind}\"/>");
        }
        let numbers = match self.counted {
            true => docx_edges::numbered(self.figures[0].as_deref(), self.starts.1),
            false => String::new(),
        };
        let borders = docx_edges::borders(self.running.frame);
        out += &self
            .paper
            .section(self.sideways[0], self.across, &borders, &numbers);
        if let Some(columns) = self.split {
            let _ = write!(out, "<w:cols w:num=\"{columns}\" w:space=\"{GAP}\"/>");
        }
        // Only in the first section, where the first page is.
        if self.section == 0 && (own || self.drawn.iter().any(|e| e.pages == "first")) {
            out.push_str("<w:titlePg/>");
        }
        out + "</w:sectPr>"
    }

    /// Starts a page, and a section where it lies otherwise than the one
    /// before.
    fn turn(&mut self, turn: Turn) {
        self.finish_paragraph();
        let (side, main) = match turn {
            Turn::To { side, within: true } => (side, self.sideways[1]),
            Turn::To { side, .. } => (side, side),
            Turn::Back => (self.sideways[1], self.sideways[1]),
        };
        // A chapter's own numbers end with it.
        let figures = match turn {
            Turn::Back => self.figures[1].clone(),
            Turn::To { .. } => self.figures[0].clone(),
        };
        if side == self.sideways[0] && (figures == self.figures[0] || !self.counted) {
            self.sideways[1] = main;
            self.new_page = self.runs_on || self.body.len() > self.section;
            return;
        }
        self.end_section();
        self.runs_on = false;
        self.new_page = false;
        self.turned |= side != self.sideways[0];
        self.sideways = [side, main];
        self.figures[0] = figures;
    }

    /// Goes over to a section whose pages count from the start again (#447).
    fn count_from(&mut self, count: Count) {
        self.finish_paragraph();
        self.end_section();
        self.runs_on = false;
        self.new_page = false;
        self.starts = (count.next, Some(count.from));
        self.bare = false;
        if let Some(look) = count.look {
            if !count.within {
                self.figures[1] = Some(look.clone());
            }
            self.figures[0] = Some(look);
        }
    }

    /// Goes over to a section that is `across` all the columns, or not, on
    /// the same page.
    fn go_across(&mut self, across: bool) {
        self.finish_paragraph();
        self.runs_on |= self.end_section();
        self.across = across;
    }

    /// Writes the part `el` in as many `columns`, in a section on the same page.
    fn in_columns(&mut self, el: &HtmlElement, columns: usize) {
        let around = self.across;
        self.go_across(true);
        self.split = Some(columns);
        self.children(el);
        self.go_across(around);
        self.split = None;
    }

    /// What starts the next column, where the next paragraph is to.
    fn column_break(&mut self) -> &'static str {
        match !self.in_note && std::mem::take(&mut self.new_column) {
            true => "<w:r><w:br w:type=\"column\"/></w:r>",
            false => "",
        }
    }

    /// The same before a table, which cannot have that itself.
    fn column_break_before(&mut self) {
        let new = self.column_break();
        if !new.is_empty() {
            let _ = write!(
                self.body,
                "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/></w:pPr>{new}</w:p>"
            );
        }
    }

    /// Ends the section, unless nothing is in it yet.
    fn end_section(&mut self) -> bool {
        let any = self.body.len() > self.section;
        if any {
            let section = self.section();
            self.starts = (NextPage::Any, None);
            self.closed = None;
            // The last paragraph of a section says so.
            match self.ended.filter(|(end, ..)| *end == self.body.len()) {
                Some((_, _, Some(settings))) => self.body.insert_str(settings, &section),
                Some((_, start, None)) => {
                    let settings = format!("<w:pPr>{section}</w:pPr>");
                    self.body.insert_str(start + "<w:p>".len(), &settings);
                }
                None => {
                    // One is already there after a table.
                    if self.body.ends_with("<w:p/>") {
                        self.body.truncate(self.body.len() - "<w:p/>".len());
                    }
                    let at = self.body.len();
                    let _ = write!(self.body, "<w:p><w:pPr>{section}</w:pPr></w:p>");
                    self.closed = Some((at, section));
                }
            }
        }
        self.section = self.body.len();
        any
    }

    /// The paragraph inline content goes into, starting one if needed.
    pub(crate) fn paragraph(&mut self) -> &mut Paragraph {
        if self.paragraph.is_none() {
            let style = self.pending_style;
            self.start_paragraph(style);
        }
        self.paragraph.as_mut().unwrap()
    }

    fn text(&mut self, text: &str, style: RunStyle) {
        let text = match self.swallow {
            0 => text,
            n => {
                let end = text.char_indices().nth(n).map_or(text.len(), |(at, _)| at);
                self.swallow -= text[..end].chars().count();
                &text[end..]
            }
        };
        if text.is_empty() {
            return;
        }
        // Outside <pre>, whitespace between blocks is only formatting.
        if !self.pre && self.paragraph.is_none() && text.trim().is_empty() {
            return;
        }
        let mut props = String::new();
        // Word takes one of these for a run, and wants it first.
        if style.code {
            props.push_str("<w:rStyle w:val=\"Code\"/>");
        } else if let Some(own) = style.own {
            let id = own_styles::word_id(&self.look.own[own].name);
            let _ = write!(props, "<w:rStyle w:val=\"{id}\"/>");
        }
        if style.bold {
            props.push_str("<w:b/>");
        }
        if style.italic {
            props.push_str("<w:i/>");
        }
        if style.small_caps {
            props.push_str("<w:smallCaps/>");
        }
        if style.strike {
            props.push_str("<w:strike/>");
        }
        if let Some(colour) = style.colour.or(self.on_dark) {
            let _ = write!(props, "<w:color w:val=\"{}\"/>", colours::digits(colour));
        }
        if let Some(size) = style.size {
            docx_sizes::put(&mut props, size);
        }
        if style.highlight {
            props.push_str("<w:highlight w:val=\"yellow\"/>");
        }
        if style.underline {
            props.push_str("<w:u w:val=\"single\"/>");
        }
        if style.sup {
            props.push_str("<w:vertAlign w:val=\"superscript\"/>");
        } else if style.sub {
            props.push_str("<w:vertAlign w:val=\"subscript\"/>");
        }
        if let Some(tag) = style.language.and_then(|l| docx_language::tag(l.code())) {
            props.push_str(&docx_language::set(&tag));
        }
        let pre = self.pre;
        let p = self.paragraph();
        let text = if pre {
            text.to_owned()
        } else {
            collapse(text, p.xml.is_empty())
        };
        if text.is_empty() {
            return;
        }
        if !pre && p.last.as_deref() == Some(props.as_str()) {
            // Same style as the run before: carry on in it.
            p.xml.truncate(p.xml.len() - "</w:t></w:r>".len());
            p.xml.push_str(&escape(&text));
            p.xml.push_str("</w:t></w:r>");
            return;
        }
        p.last = (!pre).then(|| props.clone());
        p.xml.push_str("<w:r>");
        if !props.is_empty() {
            let _ = write!(p.xml, "<w:rPr>{props}</w:rPr>");
        }
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                p.xml.push_str("<w:br/>");
            }
            let _ = write!(p.xml, "<w:t xml:space=\"preserve\">{}</w:t>", escape(line));
        }
        p.xml.push_str("</w:r>");
    }

    fn block(&mut self, el: &HtmlElement) {
        let name = tag(el);
        // The footnotes went where their marks are.
        if attr(el, "role") == Some("doc-endnotes") {
            return;
        }
        if let Some(starts) = front::turn(el)
            && self.look.sheet().is_some_and(Sheet::has_above)
        {
            self.go_across(starts);
        }
        self.bookmark(el);
        let outside = self.in_contents;
        self.in_contents |= attr(el, "role") == Some("doc-toc");
        if attr(el, "role") == Some("doc-bibliography") {
            self.works(el);
        } else if attr(el, "role") != Some("doc-toc") || !self.contents(el) {
            self.block_named(el, &name);
        }
        self.in_contents = outside;
    }

    /// The list of works, which is one field under its heading.
    fn works(&mut self, el: &HtmlElement) {
        self.finish_paragraph();
        for child in &el.children {
            let HtmlNode::Element(c) = child else {
                self.inline(child, RunStyle::default());
                continue;
            };
            let at = self.body.len();
            self.block(c);
            self.finish_paragraph();
            let list = !matches!(tag(c).as_bytes(), [b'h', b'1'..=b'6']);
            let Some(field) = self.cites.list().filter(|_| list) else {
                continue;
            };
            if let (Some(first), Some(last)) =
                (first_words(&self.body[at..]), self.body.rfind("</w:p>"))
                && at + first <= last
            {
                self.body.insert_str(last, FIELD_END);
                self.body.insert_str(at + first, &field);
            }
        }
    }

    fn block_named(&mut self, el: &HtmlElement, name: &str) {
        match name {
            "head" => {
                self.title = find_title(el);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                // Typst keeps <h1> for the document's title.
                let style = match name.as_bytes()[1] - b'0' {
                    1 => "Title",
                    2 => "Heading1",
                    3 => "Heading2",
                    4 => "Heading3",
                    5 => "Heading4",
                    _ => "Heading5",
                };
                let across = name == "h1" && self.look.title_across && self.look.columns > 1;
                if across {
                    self.go_across(true);
                }
                self.start_paragraph(Some(style));
                let counted = self.numbers.counted(el);
                if let Some(counted) = &counted {
                    self.clauses.under(counted);
                }
                let number = match counted {
                    Some(Counted::Heading {
                        way,
                        level,
                        letters,
                    }) => {
                        self.swallow = letters;
                        // The style has the first way.
                        (way > 0).then_some((way + 1, level))
                    }
                    // None, whatever the style says.
                    _ => (self.numbers.ways() > 0 && name != "h1").then_some((0, 0)),
                };
                self.paragraph().number = number;
                self.in_heading = true;
                self.inlines(el, RunStyle::default());
                self.in_heading = false;
                self.swallow = 0;
                self.finish_paragraph();
                if across {
                    self.go_across(false);
                }
            }
            "p" | "dt" | "dd" => {
                // What a term means is in under it, and it is bold, as on the page.
                let style = if self.lists.is_empty() && name != "dd" {
                    self.pending_style
                } else {
                    Some("ListContinue")
                };
                let flows = name == "p" && style.is_none() && self.flows();
                // A page break before it is in its own settings.
                let follows = self.look.all_indented
                    || self.flowed == Some(self.body.len()) && !self.new_page;
                self.start_paragraph(if flows { Some("BodyText") } else { style });
                if let Some(p) = &mut self.paragraph {
                    p.flush = flows && !follows;
                }
                let bold = name == "dt";
                self.inlines(
                    el,
                    RunStyle {
                        bold,
                        ..RunStyle::default()
                    },
                );
                self.finish_paragraph();
                self.flowed = flows.then_some(self.body.len());
            }
            "ul" | "ol" => {
                self.finish_paragraph();
                let kind = if attr(el, "style").is_some_and(|s| s.contains("list-style-type: none"))
                {
                    ListKind::Plain
                } else if name == "ol" {
                    ListKind::Number
                } else {
                    ListKind::Bullet
                };
                let level = self.lists.len().min(8);
                let number = matches!(kind, ListKind::Number);
                let way = (number && level == 0 && !self.in_note)
                    .then(|| self.clauses.join(el))
                    .flatten();
                let mut counter = Counter::of(el);
                if way.is_some() {
                    counter.goes_on();
                }
                match self.lists.last() {
                    Some(&list) if number && self.is_level_of(list, level, el) => {
                        self.lists.push(list);
                    }
                    _ => {
                        let forms = number.then(|| docx_lists::forms(el, level));
                        let form = forms.filter(|forms| !forms.is_empty()).map(|forms| {
                            let known = self.forms.iter().position(|f| *f == forms);
                            known.unwrap_or_else(|| {
                                self.forms.push(forms);
                                self.forms.len() - 1
                            })
                        });
                        self.nums.push(Num {
                            kind,
                            form,
                            level,
                            start: 1,
                            way,
                        });
                        self.lists.push(self.nums.len());
                    }
                }
                self.listed |= number;
                self.counters.push(counter);
                self.children(el);
                self.counters.pop();
                self.lists.pop();
                self.finish_paragraph();
            }
            "li" => {
                self.count(el);
                self.start_paragraph(Some("ListParagraph"));
                if let Some(ticked) = boxes::ticked(el) {
                    self.tick_box(ticked);
                }
                // An item's first paragraph carries its number; later ones continue it.
                let mut first = true;
                let around = std::mem::take(&mut self.listed);
                self.item(&el.children, &mut first);
                self.listed = around;
                self.finish_paragraph();
            }
            "table" => {
                self.finish_paragraph();
                self.table(el);
            }
            "figure" => {
                // What stands above the columns is across them already.
                let across = across::is(el) && !self.across;
                self.finish_paragraph();
                if across {
                    self.go_across(true);
                }
                let before = self.pending_style.replace("Figure");
                let captions = el.children.iter().filter_map(|c| match c {
                    HtmlNode::Element(e) => Some(tag(e) == "figcaption"),
                    _ => None,
                });
                let below = captions.skip(1).any(|caption| caption);
                let outside = std::mem::replace(&mut self.caption_below, below);
                self.children(el);
                self.finish_paragraph();
                self.caption_below = outside;
                self.pending_style = before;
                self.figure_alt = None;
                if across {
                    self.go_across(false);
                }
            }
            "figcaption" => {
                // Right under its table, without the empty paragraph a
                // table is usually followed by.
                if self.body.ends_with("</w:tbl><w:p/>") {
                    self.body.truncate(self.body.len() - "<w:p/>".len());
                }
                self.start_paragraph(Some("Caption"));
                if let Some(Counted::Caption {
                    place,
                    name,
                    number,
                    passed,
                }) = self.numbers.counted(el)
                {
                    let start = docx_numbers::caption(place, &name, &number, passed);
                    self.paragraph().xml.push_str(&start);
                    self.swallow = name.chars().count() + number.chars().count();
                }
                self.inlines(el, RunStyle::default());
                self.swallow = 0;
                let before = std::mem::replace(&mut self.keep, !self.caption_below);
                self.finish_paragraph();
                self.keep = before;
            }
            "blockquote" => {
                self.finish_paragraph();
                let before = self.pending_style.replace("Quote");
                self.children(el);
                self.finish_paragraph();
                self.pending_style = before;
            }
            "pre" => {
                self.start_paragraph(Some("CodeBlock"));
                let before = std::mem::replace(&mut self.pre, true);
                self.inlines(
                    el,
                    RunStyle {
                        code: true,
                        ..RunStyle::default()
                    },
                );
                self.pre = before;
                self.finish_paragraph();
            }
            // The paragraph after it says so, which leaves no empty line at
            // the top of the page.
            "div" if let Some(space) = spaces::of(el) => {
                self.finish_paragraph();
                // One line that is exactly as high, which holds at the top of
                // a page and before a table too.
                let high = (space.high * 20.0).round().clamp(0.0, 31_680.0);
                if high > 0.0 {
                    let page = match std::mem::take(&mut self.new_page) {
                        true => "<w:pageBreakBefore/>",
                        false => "",
                    };
                    let _ = write!(
                        self.body,
                        "<w:p><w:pPr>{page}<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{high}\" w:lineRule=\"exact\"/></w:pPr></w:p>"
                    );
                }
            }
            "div" if let Some(next) = turns::page_break(el) => {
                self.finish_paragraph();
                match next {
                    NextPage::Any => self.new_page = true,
                    // Only a section can say which side it starts on.
                    side => {
                        self.end_section();
                        self.runs_on = false;
                        self.new_page = false;
                        self.starts.0 = side;
                    }
                }
            }
            "div"
                if let Some(columns) = laid_out::columns(el)
                    && !(self.in_note || self.in_box || self.split.is_some())
                    && self.room.is_none()
                    && self.lists.is_empty() =>
            {
                self.in_columns(el, columns);
            }
            "div" if turns::is_column_break(el) => {
                self.finish_paragraph();
                self.new_column = !self.in_note;
            }
            "div" if turns::turn(el).is_some() => {
                turns::turn(el).into_iter().for_each(|turn| self.turn(turn));
            }
            "div" if let Some(count) = turns::count(el) => self.count_from(count),
            "div" if laid_out::side(el).is_some() => {
                self.finish_paragraph();
                let before = std::mem::replace(&mut self.side, laid_out::side(el));
                self.children(el);
                self.finish_paragraph();
                self.side = before;
                // Words in the middle or at a side are a paragraph as well.
                self.flowed = ends_in_words(el).then_some(self.body.len());
            }
            "div" if let Some(columns) = laid_out::beside(el) => {
                self.finish_paragraph();
                self.beside(el, columns);
            }
            "div" if let Some(colour) = front::panel(el) => {
                self.finish_paragraph();
                let across = across::is(el) && !self.across && self.look.columns > 1;
                if across {
                    self.go_across(true);
                }
                self.panel(el, colour);
                if across {
                    self.go_across(false);
                }
            }
            "div" if own_styles::of(el, &self.look.own).is_some() => {
                self.finish_paragraph();
                let own = own_styles::of(el, &self.look.own);
                let round = own.and_then(|i| own_styles::round(el, &self.look.own[i]));
                let before = std::mem::replace(&mut self.own, own);
                match round.filter(|_| !self.in_box) {
                    Some(look) => self.boxed(el, look),
                    None => self.children(el),
                }
                self.finish_paragraph();
                self.own = before;
            }
            "div" if rules::is_kept(el) => {
                self.finish_paragraph();
                let start = self.body.len();
                let outside = std::mem::replace(&mut self.kept, true);
                self.children(el);
                self.finish_paragraph();
                self.kept = outside;
                if !outside {
                    self.let_go(start);
                }
            }
            "div" if index::is_index(el) => {
                if !self.index(el) {
                    self.children(el);
                }
            }
            "div" if let Some(row) = rows::of(el) => {
                self.finish_paragraph();
                let across = self.room.is_none() && !self.across && self.look.columns > 1;
                if across {
                    self.go_across(true);
                }
                self.row(&row);
                if across {
                    self.go_across(false);
                }
            }
            "hr" if let Some(line) = rows::line(el) => {
                self.finish_paragraph();
                let line = line.border("bottom", 1);
                let _ = write!(
                    self.body,
                    "<w:p><w:pPr><w:pBdr>{line}</w:pBdr><w:spacing w:before=\"0\" w:line=\"120\" w:lineRule=\"exact\"/></w:pPr></w:p>"
                );
            }
            "hr" => {
                self.start_paragraph(Some("Rule"));
                self.finish_paragraph();
                self.rule_apart();
            }
            _ => {
                self.children(el);
                if name == "div" {
                    self.finish_paragraph();
                }
            }
        }
    }

    /// Counts an item. One that is not the next one starts Word's numbers
    /// again from there.
    fn count(&mut self, item: &HtmlElement) {
        let level = self.lists.len().saturating_sub(1).min(8);
        let (Some(list), Some(counter)) = (self.lists.last_mut(), self.counters.last_mut()) else {
            return;
        };
        if let Some(start) = counter.count(item) {
            let now = self.nums[*list - 1];
            // In a list of its own, the headings' numbers are words.
            let form = match now.way {
                Some(way) => {
                    self.forms.push(self.clauses.forms(way).to_vec());
                    Some(self.forms.len() - 1)
                }
                None => now.form,
            };
            self.nums.push(Num {
                start,
                level,
                form,
                way: None,
                ..now
            });
            *list = self.nums.len();
        }
    }

    /// Whether the numbered list `el`, `level` lists deep, can be a level of
    /// the one around it, `list`. It then starts anew at each item there, so
    /// only the first in an item can.
    fn is_level_of(&self, list: usize, level: usize, el: &HtmlElement) -> bool {
        let Num {
            kind, form, way, ..
        } = self.nums[list - 1];
        let deepest = 8 - way.map_or(0, |way| self.clauses.first(way));
        if self.listed || !matches!(kind, ListKind::Number) || level > deepest {
            return false;
        }
        let forms = match (way, form) {
            (Some(way), _) => self.clauses.forms(way),
            (None, Some(form)) => &self.forms[form],
            (None, None) => &[],
        };
        let own = Form::of(el);
        forms
            .get(level)
            .map_or_else(|| own == Form::default(), |form| *form == own)
    }

    /// A list item's content. Typst wraps an item with several blocks in a
    /// <div>, which is looked through so the first paragraph still carries
    /// the number.
    fn item(&mut self, nodes: &[HtmlNode], first: &mut bool) {
        for child in nodes {
            match child {
                HtmlNode::Element(c) if tag(c) == "div" => {
                    self.bookmark(c);
                    self.item(&c.children, first);
                }
                HtmlNode::Element(c) if *first && tag(c) == "p" && !has_blocks(c) => {
                    self.bookmark(c);
                    self.inlines(c, RunStyle::default());
                    *first = false;
                }
                HtmlNode::Element(c) if is_block(c) => {
                    *first = false;
                    self.finish_paragraph();
                    self.block(c);
                }
                // A picture under the words has a line of its own.
                HtmlNode::Element(c) if !*first && tag(c) == "img" && is_on_its_own(c) => {
                    self.start_paragraph(Some("ListContinue"));
                    self.picture(c);
                    self.finish_paragraph();
                }
                other => {
                    self.inline(other, RunStyle::default());
                    if self.paragraph.as_ref().is_some_and(|p| !p.xml.is_empty()) {
                        *first = false;
                    }
                }
            }
        }
    }

    fn children(&mut self, el: &HtmlElement) {
        for child in &el.children {
            match child {
                HtmlNode::Element(c) if is_block(c) => {
                    self.finish_paragraph();
                    self.block(c);
                }
                other => self.inline(other, RunStyle::default()),
            }
        }
    }

    pub(crate) fn inlines(&mut self, el: &HtmlElement, style: RunStyle) {
        for child in &el.children {
            self.inline(child, style);
        }
    }

    pub(crate) fn inline(&mut self, node: &HtmlNode, style: RunStyle) {
        match node {
            HtmlNode::Tag(_) => {
                if let Some(alt) = figure_alt(node) {
                    self.figure_alt = Some(alt);
                }
            }
            HtmlNode::Text(text, _) => self.text(text, style),
            HtmlNode::Frame(frame) => {
                if let Some(picture) = drawn::drawing(&frame.inner) {
                    let alt = self.figure_alt.clone().unwrap_or_default();
                    self.place(picture, &alt);
                }
            }
            HtmlNode::Element(el) => {
                let name = tag(el);
                let mut s = style;
                match attr(el, "role") {
                    Some("doc-noteref") => {
                        if let Some(id) = leads_to(el)
                            && !self.in_contents
                        {
                            self.note(id);
                        }
                        return;
                    }
                    // The way back to the mark, which Word has of its own.
                    Some("doc-backlink") if self.in_note => return,
                    _ => {}
                }
                if !is_block(el) {
                    self.bookmark(el);
                }
                match name.as_str() {
                    "strong" | "b" => s.bold = true,
                    "em" | "i" => s.italic = true,
                    "code" | "kbd" | "samp" => s.code = true,
                    "sup" => s.sup = true,
                    "sub" => s.sub = true,
                    "s" | "del" => s.strike = true,
                    "u" | "ins" => s.underline = true,
                    "mark" => s.highlight = true,
                    "span" if let Some(mark) = attr(el, remarks::MARK) => {
                        let xml = self.remarks.write(mark);
                        if self.in_note {
                            self.remarks_in_note.push_str(&xml);
                        } else {
                            let p = self.paragraph();
                            p.xml.push_str(&xml);
                            p.last = None;
                        }
                        return;
                    }
                    "span"
                        if !self.in_contents
                            && let Some(field) = self.cites.field(el) =>
                    {
                        let p = self.paragraph();
                        p.xml.push_str(&field);
                        p.last = None;
                        self.inlines(el, s);
                        let p = self.paragraph();
                        p.xml.push_str(FIELD_END);
                        p.last = None;
                        return;
                    }
                    // A tab with a line before it, up to the side of the text.
                    "span" if let Some(high) = rules::fills(el) => {
                        let size = (high.clamp(8.0, 72.0) * 2.0).round();
                        let p = self.paragraph();
                        let _ = write!(
                            p.xml,
                            "<w:r><w:rPr><w:sz w:val=\"{size}\"/></w:rPr><w:tab/></w:r>"
                        );
                        p.stop(Stop::Line);
                        return;
                    }
                    "span" if let Some(high) = rules::to_draw_in(el) => {
                        self.empty_box(high);
                        return;
                    }
                    "span" if rules::is_gap(el) => {
                        let p = self.paragraph();
                        p.xml.push_str("<w:r><w:tab/></w:r>");
                        p.stop(match rules::is_dots(el) {
                            true => Stop::Dots,
                            false => Stop::Gap,
                        });
                        return;
                    }
                    "span" if rules::is_tab(el) => {
                        let p = self.paragraph();
                        p.xml.push_str("<w:r><w:tab/></w:r>");
                        p.last = None;
                        return;
                    }
                    "span" if let Some(entry) = index::entry(el) => {
                        if !self.in_contents {
                            let p = self.paragraph();
                            p.xml.push_str(&index::word_mark(&entry));
                            p.last = None;
                        }
                        return;
                    }
                    "span" => {
                        // Typst writes some text styles as inline CSS.
                        let css = attr(el, "style").unwrap_or("");
                        s.underline |= css.contains("underline");
                        s.strike |= css.contains("line-through");
                        s.bold |=
                            css.contains("font-weight: bold") || css.contains("font-weight: 700");
                        s.italic |= css.contains("font-style: italic");
                        s.small_caps |= css.contains("small-caps");
                        s.colour = colours::of(el).or(s.colour);
                        s.size = colours::size_of(el).or(s.size);
                        s.language = colours::language_of(el).or(s.language);
                        s.own = own_styles::of(el, &self.look.own).or(s.own);
                    }
                    "br" => {
                        let p = self.paragraph();
                        p.xml.push_str("<w:r><w:br/></w:r>");
                        p.last = None;
                        p.end_line();
                        return;
                    }
                    "img" => {
                        self.picture(el);
                        return;
                    }
                    "a" => {
                        self.link(el, s);
                        return;
                    }
                    "math" => {
                        self.equation(el);
                        return;
                    }
                    "div" if self.in_heading => {
                        let p = self.paragraph();
                        p.side = laid_out::side(el).or(p.side);
                        if !p.xml.is_empty() {
                            self.text(" ", s);
                        }
                    }
                    _ if is_block(el) => {
                        self.finish_paragraph();
                        self.block(el);
                        return;
                    }
                    _ => {}
                }
                self.inlines(el, s);
            }
        }
    }

    fn link(&mut self, el: &HtmlElement, style: RunStyle) {
        let href = attr(el, "href").unwrap_or("");
        let only_words = (el.children.iter()).all(|c| !matches!(c, HtmlNode::Element(_)));
        if let Some((before, page)) = page_refs::halves(el)
            && let Some(name) = href.strip_prefix('#').and_then(|id| self.bookmarks.get(id))
        {
            let field = field_start(&format!("PAGEREF {name} \\h"));
            self.text(&before, style);
            let p = self.paragraph();
            p.xml.push_str(&field);
            p.last = None;
            self.text(&page, style);
            let p = self.paragraph();
            p.xml.push_str(FIELD_END);
            p.last = None;
            return;
        }
        if let Some(id) = href.strip_prefix('#')
            && only_words
            && !self.in_contents
            && let words = text_of(el)
            && let Some((before, field, shown)) =
                self.numbers.pointer(id, &words, self.bookmarks.get(id))
        {
            self.text(before, style);
            let p = self.paragraph();
            p.xml.push_str(&field);
            p.last = None;
            self.text(shown, style);
            let p = self.paragraph();
            p.xml.push_str(FIELD_END);
            p.last = None;
            return;
        }
        let inner = {
            // Write the link's runs into a paragraph of their own, then move them in.
            let outer = self.paragraph.take();
            self.paragraph = Some(Paragraph {
                style: None,
                own: None,
                number: None,
                new_page: false,
                side: self.side,
                marks: String::new(),
                xml: String::new(),
                last: None,
                flush: false,
                boxed: None,
                stops: Vec::new(),
                most_stops: Vec::new(),
                lines: Vec::new(),
                inside: 0,
            });
            self.inlines(el, style);
            let inner = self.paragraph.take().map(|p| p.marks + &p.xml);
            let inner = inner.unwrap_or_default();
            self.paragraph = outer;
            inner
        };
        // Only a way out of the document looks like one, as on the pages.
        let plain = href.starts_with('#');
        let styled = |inner: String| {
            inner
                .replace(
                    "<w:r><w:rPr>",
                    "<w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/>",
                )
                .replace(
                    "<w:r><w:t ",
                    "<w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/></w:rPr><w:t ",
                )
        };
        let inner = if plain { inner } else { styled(inner) };
        self.paragraph().last = None;
        if let Some(name) = href.strip_prefix('#').and_then(|a| self.bookmarks.get(a)) {
            let xml = format!("<w:hyperlink w:anchor=\"{name}\">{inner}</w:hyperlink>");
            self.paragraph().xml.push_str(&xml);
        } else if href.starts_with("http://")
            || href.starts_with("https://")
            || href.starts_with("mailto:")
        {
            let id = format!("rLink{}", self.rels.len() + 1);
            let p = self.paragraph();
            let _ = write!(p.xml, "<w:hyperlink r:id=\"{id}\">{inner}</w:hyperlink>");
            self.rels.push((id, REL_LINK, href.to_owned(), true));
        } else {
            self.paragraph().xml.push_str(&inner);
        }
    }

    /// A footnote's mark in the text. The first one takes the note with it;
    /// Word has no second mark for the same note, so a later one is a field
    /// that repeats the first one's number.
    fn note(&mut self, id: &str) {
        let Some((&id, &text)) = self.notes.get_key_value(id) else {
            return;
        };
        if let Some(n) = self.written.get(id) {
            let xml = format!(
                "<w:fldSimple w:instr=\" NOTEREF _Note{n} \\f \\h \"><w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:t>{}</w:t></w:r></w:fldSimple>",
                match self.series.get(n - 1) {
                    Some(mark) if self.note_format != "decimal" => escape(mark),
                    _ => n.to_string(),
                }
            );
            let p = self.paragraph();
            p.xml.push_str(&xml);
            p.last = None;
            return;
        }
        if self.in_note {
            // Word allows no footnote inside a footnote. Its words go on
            // the line instead, so none are lost.
            let words = words_of(text);
            self.text(&format!(" [{}]", words.trim()), RunStyle::default());
            return;
        }
        let n = self.written.len() + 1;
        self.written.insert(id.to_owned(), n);
        let mut xml = format!(
            "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteReference w:id=\"{n}\"/></w:r>"
        );
        if self.marks.get(id).is_some_and(|m| *m > 1) {
            // Set apart from the other bookmarks, whose ids count up from 1.
            let at = self.bookmarks.len() + n;
            xml = format!(
                "<w:bookmarkStart w:id=\"{at}\" w:name=\"_Note{n}\"/>{xml}<w:bookmarkEnd w:id=\"{at}\"/>"
            );
        }
        let p = self.paragraph();
        p.xml.push_str(&xml);
        p.last = None;
        self.footnote(n, text);
        let remarks = std::mem::take(&mut self.remarks_in_note);
        self.paragraph().xml.push_str(&remarks);
    }

    /// The text of footnote `n`, for footnotes.xml.
    fn footnote(&mut self, n: usize, el: &HtmlElement) {
        let body = std::mem::take(&mut self.body);
        let paragraph = self.paragraph.take();
        let lists = std::mem::take(&mut self.lists);
        let style = self.pending_style.replace("FootnoteText");
        let waiting = std::mem::take(&mut self.waiting);
        let pre = std::mem::replace(&mut self.pre, false);
        std::mem::swap(&mut self.rels, &mut self.note_rels);
        self.in_note = true;

        self.start_paragraph(Some("FootnoteText"));
        self.bookmark(el);
        if let Some(p) = &mut self.paragraph {
            p.marks.push_str("<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r>");
        }
        // The first paragraph carries on after the mark, as a list item's
        // does after its number.
        self.item(&el.children, &mut true);
        self.finish_paragraph();

        self.in_note = false;
        std::mem::swap(&mut self.rels, &mut self.note_rels);
        self.pre = pre;
        self.waiting = waiting;
        self.pending_style = style;
        self.lists = lists;
        self.paragraph = paragraph;
        let text = std::mem::replace(&mut self.body, body);
        let _ = write!(
            self.footnotes,
            "<w:footnote w:id=\"{n}\">{text}</w:footnote>"
        );
    }

    /// An equation Word can edit, on its own line when it had one.
    fn equation(&mut self, el: &HtmlElement) {
        let xml = maths::omml(el, maths::Office::Word);
        if maths::is_display(el) {
            self.start_paragraph(self.pending_style);
            let _ = write!(self.paragraph().xml, "<m:oMathPara>{xml}</m:oMathPara>");
            self.finish_paragraph();
        } else {
            let p = self.paragraph();
            p.xml.push_str(&xml);
            p.last = None;
        }
    }

    fn picture(&mut self, el: &HtmlElement) {
        let alt = attr(el, "alt").unwrap_or("");
        match drawn::shown(el, self.world) {
            Some(mut picture) => {
                if let Some(Wide::Share(share)) = sizes::wide(el) {
                    let width = share * self.line_width() as f64 / 20.0;
                    picture.height *= width / picture.width;
                    picture.width = width;
                }
                self.place(picture, alt);
            }
            // One that is not in the document, or will not draw.
            None => self.text(
                &format!("[Picture: {alt}]"),
                RunStyle {
                    italic: true,
                    ..RunStyle::default()
                },
            ),
        }
    }

    /// A text box with nothing in it, as wide as the writing and `high`
    /// points high, which stands in the line as a letter does.
    fn empty_box(&mut self, high: f64) {
        self.pictures += 1;
        let n = self.pictures;
        // The line round it is half outside, on both sides.
        let cx = (self.line_width() as u64 * 635).saturating_sub(6350);
        let cy = (high * 12_700.0).round() as u64;
        let xml = format!(
            "<w:r><mc:AlternateContent><mc:Choice xmlns:wps=\"{SHAPES}\" Requires=\"wps\"><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Box {n}\" descr=\"\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"{SHAPES}\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/>\
<wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln w=\"6350\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln></wps:spPr>\
<wps:txbx><w:txbxContent><w:p/></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice></mc:AlternateContent></w:r>"
        );
        let p = self.paragraph();
        p.xml.push_str(&xml);
        p.last = None;
    }

    fn place(&mut self, picture: Picture, alt: &str) {
        self.pictures += 1;
        let n = self.pictures;
        let name = format!("picture{n}.{}", picture.ext);
        let id = format!("rPic{n}");
        self.rels
            .push((id.clone(), REL_IMAGE, format!("media/{name}"), false));
        self.media.push((name, picture.bytes));
        // At most as wide as the words. A twentieth of a point is 635 of
        // Word's units.
        let emu = |points: f64| (points * 12_700.0).round() as u64;
        let (mut cx, mut cy) = (emu(picture.width), emu(picture.height));
        let most = self.line_width() as u64 * 635;
        if cx > most {
            cy = cy * most / cx;
            cx = most;
        }
        let alt = escape(alt);
        let xml = format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>{}</wp:inline></w:drawing></w:r>",
            graphic(n, &id, &alt, "", [cx, cy])
        );
        let p = self.paragraph();
        p.xml.push_str(&xml);
        p.last = None;
    }

    fn table(&mut self, el: &HtmlElement) {
        self.column_break_before();
        let mut rows: Vec<Vec<(bool, &HtmlElement)>> = Vec::new();
        collect_rows(el, &mut rows);
        let (columns, placed) = lay_cells(&rows);
        // How much room the words of each column want, in letters.
        let mut wants = vec![[LEAST; 2]; columns];
        for cell in placed.iter().flatten().filter(|c| c.across == 1) {
            // Words on their side want no more than a letter does.
            let want = match table_look::turned(cell.cell) {
                Some(_) => [LEAST; 2],
                None => letters(&words_of(cell.cell)),
            };
            wants[cell.at] = [0, 1].map(|i| wants[cell.at][i].max(want[i]));
        }
        // Under the words of the item it is in.
        let inside = 720 * self.lists.len().min(9);
        let room = self.line_width();
        // Most letters are about half as wide as they are high.
        let letter = self.look.points() * 10.0;
        for cell in placed.iter().flatten().filter(|c| c.across == 1) {
            let Some(picture) = sizes::widest(cell.cell) else {
                continue;
            };
            // One wider than its share is made smaller sooner than the words
            // beside it break.
            let wide = (picture * 20.0).min(room as f64) as usize + 2 * CELL_EDGE;
            let least = wide.min(room / columns);
            let want = [least, wide].map(|w| (w as f64 / letter).ceil() as usize);
            wants[cell.at] = [0, 1].map(|i| wants[cell.at][i].max(want[i]));
        }
        if columns == 0 {
            return;
        }
        let mut reach = vec![Reach::default(); columns];
        let mut look = docx_tables::Table::of(el, &placed, columns);
        let fits = match look.fits() {
            // Word leaves 108 at each side of a cell.
            true => wants.iter().map(|w| w[1] * letter as usize + 240).collect(),
            false => widths(&wants, (room as f64 / letter) as usize, room),
        };
        let (wide, known) = look.columns(el, room, &fits);
        self.body
            .push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/>");
        let in_item = inside > 0;
        self.body.push_str(&look.width(in_item.then_some(room)));
        // In the middle of the page with its caption, as it is drawn.
        if self.pending_style == Some("Figure") && !(in_item && look.is_wide()) {
            self.body.push_str("<w:jc w:val=\"center\"/>");
        } else if in_item {
            let _ = write!(self.body, "<w:tblInd w:w=\"{inside}\" w:type=\"dxa\"/>");
        }
        self.body.push_str(&look.lines());
        if known {
            self.body.push_str("<w:tblLayout w:type=\"fixed\"/>");
        }
        // The style may have a line of its own under the header.
        if look.has_lines() {
            self.body
                .push_str("<w:tblLook w:val=\"0000\" w:firstRow=\"0\"/>");
        } else if rows[0].iter().all(|(head, _)| *head) {
            self.body
                .push_str("<w:tblLook w:val=\"0020\" w:firstRow=\"1\"/>");
        }
        self.body.push_str("</w:tblPr><w:tblGrid>");
        // Word fits the columns to their words. The widths are for the other
        // programs, which keep to them.
        for width in &wide {
            let _ = write!(self.body, "<w:gridCol w:w=\"{width}\"/>");
        }
        self.body.push_str("</w:tblGrid>");
        // A figure is on one page, as Typst has it, unless it is a long one.
        let last = rows.len() - 1;
        let whole = self.pending_style == Some("Figure") && rows.len() <= ON_ONE_PAGE;
        let outside = self.keep;
        // What is in a cell starts from its own side, and is no wider.
        let style = self.pending_style.take();
        let outer_room = self.room;
        for (n, row) in rows.into_iter().enumerate() {
            self.keep = whole && (n < last || self.caption_below);
            let header = row.iter().all(|(h, _)| *h);
            self.body.push_str("<w:tr>");
            let height = look.height(n).unwrap_or_default();
            if header || !height.is_empty() {
                let header = if header { "<w:tblHeader/>" } else { "" };
                let _ = write!(self.body, "<w:trPr>{height}{header}</w:trPr>");
            }
            let mut cells = row.iter();
            let mut at = 0;
            while at < columns {
                if reach[at].down > 0 {
                    // Covered by a cell above, which Word wants said again.
                    let across = reach[at].across;
                    reach[at].down -= 1;
                    let (wide, own) = (look.wide(at, across), &reach[at].look);
                    let own = look.cell(own, n..n + 1 + reach[at].down, at..at + across);
                    let _ = write!(self.body, "<w:tc><w:tcPr>{wide}");
                    if across > 1 {
                        let _ = write!(self.body, "<w:gridSpan w:val=\"{across}\"/>");
                    }
                    let _ = write!(self.body, "<w:vMerge/>{own}</w:tcPr><w:p/></w:tc>");
                    at += across;
                    continue;
                }
                let Some((is_head, cell)) = cells.next() else {
                    self.body.push_str("<w:tc><w:p/></w:tc>");
                    at += 1;
                    continue;
                };
                let across = span(cell, "colspan").min(columns - at);
                let own_room: usize = wide[at..at + across].iter().sum();
                self.room = Some(own_room.saturating_sub(2 * CELL_EDGE));
                let down = span(cell, "rowspan");
                let own = docx_tables::Cell::of(cell);
                let asks = look.wide(at, across);
                let said = look.cell(&own, n..n + down, at..at + across);
                reach[at] = Reach {
                    down: down - 1,
                    across,
                    look: own,
                };
                at += across;
                self.body.push_str("<w:tc>");
                if across > 1 || down > 1 || !(asks.is_empty() && said.is_empty()) {
                    let _ = write!(self.body, "<w:tcPr>{asks}");
                    if across > 1 {
                        let _ = write!(self.body, "<w:gridSpan w:val=\"{across}\"/>");
                    }
                    if down > 1 {
                        self.body.push_str("<w:vMerge w:val=\"restart\"/>");
                    }
                    let _ = write!(self.body, "{said}</w:tcPr>");
                }
                let lists = std::mem::take(&mut self.lists);
                let side = self.side;
                self.side = laid_out::side(cell).or(side);
                let outer = self.on_dark;
                self.on_dark = table_look::is_on_dark(cell).then_some(*b"ffffff");
                self.bookmark(cell);
                let start = self.body.len();
                if has_blocks(cell) {
                    self.children(cell);
                } else {
                    self.start_paragraph(None);
                    self.inlines(
                        cell,
                        RunStyle {
                            bold: *is_head,
                            ..RunStyle::default()
                        },
                    );
                }
                self.finish_paragraph();
                self.space_in_cell(start);
                self.on_dark = outer;
                // A cell must hold at least one paragraph.
                if self.body.len() == start {
                    self.body.push_str("<w:p/>");
                }
                self.lists = lists;
                self.side = side;
                self.body.push_str("</w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.keep = outside;
        self.pending_style = style;
        self.room = outer_room;
        self.body.push_str("</w:tbl>");
        // Word needs a paragraph between a table and whatever follows.
        self.body.push_str("<w:p/>");
    }

    /// Pictures next to each other, `columns` in a row: a table with no
    /// lines, as Word has nothing else that keeps each with its caption.
    fn beside(&mut self, el: &HtmlElement, columns: usize) {
        // The edges of a cell are as wide in each, whatever is in it.
        let edges = 2 * CELL_EDGE;
        let room = self.text_width().saturating_sub(edges * columns) as f64;
        let widths = laid_out::shares(el, columns).into_iter();
        let widths: Vec<_> = widths.map(|s| (room * s) as usize + edges).collect();
        self.body.push_str(
            "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>",
        );
        for width in &widths {
            let _ = write!(self.body, "<w:gridCol w:w=\"{width}\"/>");
        }
        self.body.push_str("</w:tblGrid>");
        let outside = self.room;
        let lists = std::mem::take(&mut self.lists);
        let pictures: Vec<_> = laid_out::pictures(el).collect();
        for row in pictures.chunks(columns) {
            self.body.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for (at, width) in widths.iter().enumerate() {
                self.room = Some(width - edges);
                let _ = write!(
                    self.body,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>"
                );
                let start = self.body.len();
                if let Some(picture) = row.get(at) {
                    self.children(picture);
                    self.finish_paragraph();
                }
                // A cell must end with a paragraph.
                if self.body.len() == start {
                    self.body.push_str("<w:p/>");
                }
                self.body.push_str("</w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.lists = lists;
        self.room = outside;
        self.body.push_str("</w:tbl><w:p/>");
    }

    /// Parts of a template that stand next to each other (issue #556): a
    /// table with no lines but their own.
    fn row(&mut self, row: &rows::Row) {
        let gutter = (row.gutter * 20.0) as usize * (row.cells.len() - 1);
        let room = self.text_width().saturating_sub(gutter) as f64;
        let gutter = (row.gutter * 20.0) as usize;
        let page = match std::mem::take(&mut self.new_page) {
            true => {
                "<w:p><w:pPr><w:pageBreakBefore/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/></w:pPr></w:p>"
            }
            false => "",
        };
        self.body.push_str(page);
        self.body.push_str(
            "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>",
        );
        for (n, cell) in row.cells.iter().enumerate() {
            if n > 0 && gutter > 0 {
                let _ = write!(self.body, "<w:gridCol w:w=\"{gutter}\"/>");
            }
            let _ = write!(self.body, "<w:gridCol w:w=\"{:.0}\"/>", room * cell.share);
        }
        self.body
            .push_str("</w:tblGrid><w:tr><w:trPr><w:cantSplit/>");
        if row.whole_page {
            // Less a little for the line that Word needs under a table.
            let high = self.paper.text_height(self.sideways[0]).saturating_sub(120);
            let _ = write!(
                self.body,
                "<w:trHeight w:val=\"{high}\" w:hRule=\"atLeast\"/>"
            );
        }
        self.body.push_str("</w:trPr>");
        let outside = self.room;
        let lists = std::mem::take(&mut self.lists);
        for (n, cell) in row.cells.iter().enumerate() {
            if n > 0 && gutter > 0 {
                let _ = write!(
                    self.body,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{gutter}\" w:type=\"dxa\"/></w:tcPr><w:p/></w:tc>"
                );
            }
            self.row_cell(cell, (room * cell.share) as usize);
        }
        self.lists = lists;
        self.room = outside;
        self.body.push_str("</w:tr></w:tbl><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/></w:pPr></w:p>");
    }

    fn row_cell(&mut self, cell: &rows::Cell, width: usize) {
        let _ = write!(
            self.body,
            "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>"
        );
        let line = |stroke: &Option<rows::Stroke>, side| match stroke {
            Some(stroke) => stroke.border(side, 0),
            None => String::new(),
        };
        let top = line(&cell.top.as_ref().or(cell.frame.as_ref()).cloned(), "top");
        let rest = ["left", "bottom", "right"].map(|side| line(&cell.frame, side));
        let lines = top + &rest.concat();
        if !lines.is_empty() {
            let _ = write!(self.body, "<w:tcBorders>{lines}</w:tcBorders>");
        }
        if let Some(fill) = &cell.fill {
            let _ = write!(
                self.body,
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>"
            );
        }
        let [side, top, bottom] = PANEL_EDGES;
        let side = if cell.is_panel() { side } else { 0 };
        if side > 0 {
            let _ = write!(
                self.body,
                "<w:tcMar><w:top w:w=\"{top}\" w:type=\"dxa\"/><w:left w:w=\"{side}\" w:type=\"dxa\"/><w:bottom w:w=\"{bottom}\" w:type=\"dxa\"/><w:right w:w=\"{side}\" w:type=\"dxa\"/></w:tcMar>"
            );
        } else if cell.top.is_some() {
            let _ = write!(
                self.body,
                "<w:tcMar><w:top w:w=\"{}\" w:type=\"dxa\"/></w:tcMar>",
                bottom
            );
        }
        if let Some(down) = cell.down {
            let _ = write!(self.body, "<w:vAlign w:val=\"{down}\"/>");
        }
        self.body.push_str("</w:tcPr>");
        self.room = Some(width.saturating_sub(2 * side));
        let start = self.body.len();
        self.on_top = true;
        self.children(cell.inside);
        self.finish_paragraph();
        self.on_top = false;
        // A cell must end with a paragraph.
        if self.body.len() == start || self.body.ends_with("</w:tbl>") {
            self.body.push_str("<w:p/>");
        }
        self.body.push_str("</w:tc>");
    }

    /// What a template stands on a panel of `colour`: a table of one row,
    /// which is the only box in Word that lists and headings can share.
    fn panel(&mut self, el: &HtmlElement, colour: &str) {
        let width = self.text_width();
        let mut cells = front::cells(el);
        if cells.is_empty() {
            cells.push((1.0, el));
        }
        let cells = cells
            .into_iter()
            .map(|(share, e)| ((width as f64 * share) as usize, e));
        let cells: Vec<_> = cells.collect();
        let _ = write!(
            self.body,
            "<w:tbl><w:tblPr><w:tblW w:w=\"{width}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>"
        );
        for (width, _) in &cells {
            let _ = write!(self.body, "<w:gridCol w:w=\"{width}\"/>");
        }
        self.body.push_str("</w:tblGrid><w:tr>");
        let [side, top, bottom] = PANEL_EDGES;
        let outside = self.room;
        for (width, inside) in cells {
            let _ = write!(
                self.body,
                "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{colour}\"/><w:tcMar><w:top w:w=\"{top}\" w:type=\"dxa\"/><w:left w:w=\"{side}\" w:type=\"dxa\"/><w:bottom w:w=\"{bottom}\" w:type=\"dxa\"/><w:right w:w=\"{side}\" w:type=\"dxa\"/></w:tcMar></w:tcPr>"
            );
            self.room = Some(width.saturating_sub(2 * side));
            let start = self.body.len();
            self.on_top = true;
            self.children(inside);
            self.finish_paragraph();
            self.on_top = false;
            // A cell must end with a paragraph.
            if self.body.len() == start {
                self.body.push_str("<w:p/>");
            }
            self.body.push_str("</w:tc>");
        }
        self.room = outside;
        self.body.push_str("</w:tr></w:tbl>");
        self.under_panel();
    }

    /// Word needs a paragraph between two tables. This one is the gap between
    /// two panels.
    fn under_panel(&mut self) {
        let keep = if self.kept { KEEP } else { "" };
        let _ = write!(
            self.body,
            "<w:p><w:pPr>{keep}<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"exact\"/></w:pPr></w:p>"
        );
    }

    /// What a style of the document's own is once round: a table of one cell,
    /// with its colour behind and its line down the side.
    fn boxed(&mut self, el: &HtmlElement, look: &StyleLook) {
        self.column_break_before();
        let indent = look.indent.unwrap_or(0.0) / 2.54 * 1440.0;
        let width = self.text_width().saturating_sub(indent as usize);
        let _ = write!(
            self.body,
            "<w:tbl><w:tblPr><w:tblW w:w=\"{width}\" w:type=\"dxa\"/><w:tblInd w:w=\"{indent:.0}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"{width}\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>"
        );
        if let Some(bar) = &look.bar {
            let _ = write!(
                self.body,
                "<w:tcBorders><w:left w:val=\"single\" w:sz=\"16\" w:space=\"0\" w:color=\"{}\"/></w:tcBorders>",
                own_styles::digits(bar)
            );
        }
        if let Some(fill) = &look.fill {
            let _ = write!(
                self.body,
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>",
                own_styles::digits(fill)
            );
        }
        let [side, top, bottom] = BOX_EDGES;
        let _ = write!(
            self.body,
            "<w:tcMar><w:top w:w=\"{top}\" w:type=\"dxa\"/><w:left w:w=\"{side}\" w:type=\"dxa\"/><w:bottom w:w=\"{bottom}\" w:type=\"dxa\"/><w:right w:w=\"{side}\" w:type=\"dxa\"/></w:tcMar></w:tcPr>"
        );
        match own_styles::is_plain_within(look) {
            true => self.own = None,
            false => self.boxes.extend(self.own),
        }
        let outside = self.room.replace(width.saturating_sub(2 * side));
        let start = self.body.len();
        (self.on_top, self.in_box) = (true, true);
        let light = look.on_dark();
        let light = light.and_then(|c| c.trim_start_matches('#').as_bytes().try_into().ok());
        let outer = std::mem::replace(&mut self.on_dark, light);
        self.children(el);
        self.finish_paragraph();
        self.on_dark = outer;
        (self.on_top, self.in_box) = (false, false);
        // A cell must end with a paragraph.
        if self.body.len() == start || self.body.ends_with("</w:tbl>") {
            self.under_panel();
        }
        self.room = outside;
        self.body.push_str("</w:tc></w:tr></w:tbl>");
        self.under_panel();
    }

    /// What the file says of itself.
    fn core(&self) -> String {
        let mut out = String::from(CORE);
        let mut put = |name: &str, words: &str| {
            if !words.is_empty() {
                let _ = write!(out, "<{name}>{}</{name}>", escape(words));
            }
        };
        put("dc:title", self.title.as_deref().unwrap_or_default());
        put("dc:creator", &self.info.author.join("; "));
        put("cp:keywords", &self.info.keywords.join(", "));
        let about = self.info.description.as_deref();
        put("dc:description", about.unwrap_or_default());
        out.push_str("</cp:coreProperties>");
        out
    }

    fn package(mut self) -> Result<Vec<u8>, String> {
        let look = self.look;
        use zip::write::SimpleFileOptions;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let rtl = self.rtl;
        let edges = self.edges.iter().flatten();
        let sides = rtl
            || [&self.body, &self.footnotes]
                .into_iter()
                .chain(edges)
                .any(|xml| docx_sides::any(xml));
        // The page numbers of a contents list stand at the edge of the words.
        let edge = self.paper.column(self.paper.side)[0];
        let language = self.language.as_deref();
        let language = language.map(docx_language::set).unwrap_or_default();
        let styles = own_styles::in_word(&look.in_word(STYLES), &look.own, &self.boxes);
        let styles = self.numbers.in_styles(styles);
        let styles = styles
            .replace("{language}", &language)
            .replace("w:pos=\"9016\"", &format!("w:pos=\"{edge}\""));
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            let sized = docx_sizes::settle(name, bytes, &styles);
            let bytes = sized.as_deref().map_or(bytes, str::as_bytes);
            let settled = sides
                .then(|| docx_sides::settle(name, bytes, rtl))
                .flatten();
            zip.write_all(settled.as_deref().map_or(bytes, str::as_bytes))
                .map_err(|e| e.to_string())
        };

        let mut types = String::from(CONTENT_TYPES_HEAD);
        for ext in ["png", "jpeg", "gif"] {
            let along = self.drawn.iter().flat_map(|e| &e.pictures);
            let along = along.chain(self.behind.as_ref().map(|b| &b.picture));
            let along = along.map(|p| p.ext);
            let media = self.media.iter().map(|(n, _)| n.as_str());
            if media.chain(along).any(|n| n.ends_with(ext)) {
                let _ = write!(
                    types,
                    "<Default Extension=\"{ext}\" ContentType=\"image/{ext}\"/>"
                );
            }
        }
        types.push_str(CONTENT_TYPES_TAIL);
        if !self.footnotes.is_empty() {
            types.push_str(CONTENT_TYPE_FOOTNOTES);
        }
        let mut rels = format!("{RELS_HEAD}{DOC_RELS}");
        let names = [
            ("header", "1", "", "hdr"),
            ("footer", "1", "", "ftr"),
            ("header", "2", "2", "hdr"),
            ("footer", "2", "2", "ftr"),
            ("header", "3", "3", "hdr"),
            ("footer", "3", "3", "ftr"),
        ];
        let mut turned = match self.turned {
            true => docx_edges::edges(
                self.running,
                self.paper.text_width(!self.paper.side),
                self.paper.shorter(),
                self.counted,
            ),
            false => [None, None],
        };
        let mut pictures: Vec<Rel> = Vec::new();
        if let Some(behind) = self.behind.as_ref().filter(|_| self.drawn.is_empty()) {
            if self.turned && !behind.first {
                let placed = behind.in_word(3, BEHIND, self.paper.points(!self.paper.side));
                docx_edges::put_behind(&mut turned[0], &placed);
            }
            let media = format!("media/behind.{}", behind.picture.ext);
            put(&format!("word/{media}"), &behind.picture.bytes)?;
            pictures.push((BEHIND.to_string(), REL_IMAGE, media, false));
        }
        let pictures = relationships(&pictures);
        for edge in &self.drawn {
            let (name, tag) = match edge.top {
                true => ("header", "hdr"),
                false => ("footer", "ftr"),
            };
            let file = format!("{name}-{}.xml", edge.pages);
            let _ = write!(
                types,
                "<Override PartName=\"/word/{file}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{name}+xml\"/>"
            );
            let _ = write!(
                rels,
                "<Relationship Id=\"r{name}-{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{name}\" Target=\"{file}\"/>",
                edge.pages
            );
            let part = format!("{XML_HEAD}<w:{tag} {NAMESPACES}>{}</w:{tag}>", edge.inside);
            put(&format!("word/{file}"), part.as_bytes())?;
            let mut pictures: Vec<Rel> = Vec::new();
            for (i, picture) in edge.pictures.iter().enumerate() {
                let n = edge.from + i;
                let media = format!("media/edge{n}.{}", picture.ext);
                put(&format!("word/{media}"), &picture.bytes)?;
                pictures.push((format!("rEdge{n}"), REL_IMAGE, media, false));
            }
            if !pictures.is_empty() {
                let inside = relationships(&pictures);
                let inside = format!("{RELS_HEAD}{inside}</Relationships>");
                put(&format!("word/_rels/{file}.rels"), inside.as_bytes())?;
            }
        }
        for (inside, (name, n, id, tag)) in self
            .edges
            .iter()
            .chain(&turned)
            .chain(&self.first)
            .zip(names)
        {
            let Some(inside) = inside.as_ref().filter(|_| self.drawn.is_empty()) else {
                continue;
            };
            let _ = write!(
                types,
                "<Override PartName=\"/word/{name}{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{name}+xml\"/>"
            );
            let _ = write!(
                rels,
                "<Relationship Id=\"r{name}{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{name}\" Target=\"{name}{n}.xml\"/>"
            );
            let part = format!("{XML_HEAD}<w:{tag} {NAMESPACES}>{inside}</w:{tag}>");
            put(&format!("word/{name}{n}.xml"), part.as_bytes())?;
            if inside.contains(BEHIND) {
                let inside = format!("{RELS_HEAD}{pictures}</Relationships>");
                put(&format!("word/_rels/{name}{n}.xml.rels"), inside.as_bytes())?;
            }
        }
        if let Some(marks) = self.remarks.lost() {
            // On the first words there are, or on a line of their own.
            let at = first_words(&self.body);
            match at {
                Some(at) => self.body.insert_str(at, &marks),
                None => {
                    let _ = write!(self.body, "<w:p>{marks}</w:p>");
                }
            }
        }
        if let Some((comments, extended)) = self.remarks.parts() {
            let office = "application/vnd.openxmlformats-officedocument.wordprocessingml";
            let _ = write!(
                types,
                "<Override PartName=\"/word/comments.xml\" ContentType=\"{office}.comments+xml\"/><Override PartName=\"/word/commentsExtended.xml\" ContentType=\"{office}.commentsExtended+xml\"/>"
            );
            rels.push_str(REL_COMMENTS);
            let part =
                format!("{XML_HEAD}<w:comments {COMMENT_NAMESPACES}>{comments}</w:comments>");
            put("word/comments.xml", part.as_bytes())?;
            let part = format!(
                "{XML_HEAD}<w15:commentsEx {COMMENT_NAMESPACES}>{extended}</w15:commentsEx>"
            );
            put("word/commentsExtended.xml", part.as_bytes())?;
        }
        let mut names = self.look.fonts();
        names.extend(self.letters.iter().map(|f| (f.clone(), false)));
        let fonts = docx_fonts::carried(&names);
        if !fonts.files.is_empty() {
            types.push_str(CONTENT_TYPES_FONTS);
            rels.push_str(REL_FONTS);
            let table = format!("{XML_HEAD}<w:fonts {NAMESPACES}>{}</w:fonts>", fonts.table);
            put("word/fontTable.xml", table.as_bytes())?;
            let table_rels = format!("{RELS_HEAD}{}</Relationships>", fonts.rels);
            put("word/_rels/fontTable.xml.rels", table_rels.as_bytes())?;
            for (name, bytes) in &fonts.files {
                put(&format!("word/fonts/{name}"), bytes)?;
            }
        }
        let mut package_rels = PACKAGE_RELS.to_owned();
        if let Some(properties) = self.cites.properties() {
            types.push_str(CONTENT_TYPE_CUSTOM);
            package_rels.push_str(REL_CUSTOM);
            put("docProps/custom.xml", properties.as_bytes())?;
        }
        types.push_str("</Types>");
        package_rels.push_str("</Relationships>");
        put("[Content_Types].xml", types.as_bytes())?;
        put("_rels/.rels", package_rels.as_bytes())?;
        put("docProps/core.xml", self.core().as_bytes())?;

        if !self.footnotes.is_empty() {
            rels.push_str(REL_FOOTNOTES);
        }
        rels.push_str(&relationships(&self.rels));
        rels.push_str("</Relationships>");
        put("word/_rels/document.xml.rels", rels.as_bytes())?;

        let mut settings = String::from(SETTINGS_HEAD);
        if !fonts.files.is_empty() {
            settings = settings.replacen(
                "<w:defaultTabStop",
                "<w:embedTrueTypeFonts/><w:defaultTabStop",
                1,
            );
        }
        if self.paper.facing {
            let before = "<w:defaultTabStop";
            settings = settings.replacen(before, &format!("<w:mirrorMargins/>{before}"), 1);
        }
        if !self.footnotes.is_empty() {
            settings.push_str(
                "<w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr>",
            );
            let footnotes = format!(
                "{XML_HEAD}<w:footnotes {NAMESPACES}>{FOOTNOTE_LINES}{}</w:footnotes>",
                self.footnotes
            );
            put("word/footnotes.xml", footnotes.as_bytes())?;
            if !self.note_rels.is_empty() {
                let rels = format!(
                    "{RELS_HEAD}{}</Relationships>",
                    relationships(&self.note_rels)
                );
                put("word/_rels/footnotes.xml.rels", rels.as_bytes())?;
            }
        }
        settings.push_str(SETTINGS_TAIL);
        if self.drawn.iter().any(|e| e.pages == "even") {
            let after = "<w:defaultTabStop w:val=\"720\"/>";
            settings = settings.replacen(after, &format!("{after}<w:evenAndOddHeaders/>"), 1);
        }
        let settings = self.look.in_settings(&settings);
        put("word/settings.xml", settings.as_bytes())?;

        let mut section = self.section();
        // The last section has at least one paragraph. After a table across
        // the columns that would be on a page of its own, so the table's
        // section is the last.
        if self.runs_on && self.body.len() == self.section {
            if let Some((at, before)) = self.closed.take() {
                self.body.truncate(at);
                section = before;
            }
            if !self.body.ends_with("</w:p>") {
                self.body.push_str("<w:p/>");
            }
        }
        // Places with nothing after them to belong to.
        let waiting: String = self.waiting.concat();
        let paper = self.look.paper.as_ref();
        let paper = paper.map(|c| format!("<w:background w:color=\"{c}\"/>"));
        let paper = paper.unwrap_or_default();
        let document = format!(
            "{XML_HEAD}<w:document {NAMESPACES}>{paper}<w:body>{}{waiting}{}</w:body></w:document>",
            self.body, section
        );
        put("word/document.xml", document.as_bytes())?;
        put("word/styles.xml", styles.as_bytes())?;

        let mut numbering = numbering_head(&self.forms, self.look.bullet());
        let (ways, first) = (self.numbers.ways(), KINDS.len() + self.forms.len());
        numbering.push_str(&self.numbers.abstracts(first, &self.clauses));
        for way in 0..ways {
            let _ = write!(
                numbering,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/></w:num>",
                way + 1,
                first + way
            );
        }
        for (i, num) in self.nums.iter().enumerate() {
            if num.way.is_some() {
                continue;
            }
            let Num { level, start, .. } = num;
            let abstract_id = num
                .form
                .map_or(num.kind as usize, |form| KINDS.len() + form);
            let _ = write!(
                numbering,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{abstract_id}\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
                ways + i + 1
            );
        }
        numbering.push_str("</w:numbering>");
        put("word/numbering.xml", numbering.as_bytes())?;

        for (name, bytes) in &self.media {
            put(&format!("word/media/{name}"), bytes)?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// The picture `id` as Word draws it, `cx` by `cy` of its units. Its number
/// is `n`, and `alt` is escaped already.
/// The picture `id`, less what `cut` says is over at its sides.
fn graphic(n: usize, id: &str, alt: &str, cut: &str, [cx, cy]: [u64; 2]) -> String {
    format!(
        "<wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{id}\"/>{cut}<a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
</a:graphicData></a:graphic>"
    )
}

/// The picture with the number `n` of those along the pages, behind the
/// words, `x` and `y` points from the top left of the page.
pub(crate) fn placed(picture: &Picture, n: usize, at: [f64; 2]) -> String {
    let size = [picture.width, picture.height];
    anchored((n, &format!("rEdge{n}")), size, at, [0.0; 2])
}

/// The picture `id` behind the words, `size` in points and `x` and `y` from
/// the top left of the page. `cut` is how much of it is over at both sides,
/// and at the top and the foot, in thousandths of a percent.
pub(crate) fn anchored(
    (n, id): (usize, &str),
    size: [f64; 2],
    [x, y]: [f64; 2],
    cut: [f64; 2],
) -> String {
    let emu = |points: f64| (points * 12_700.0).round() as i64;
    let size = size.map(|p| emu(p).max(0) as u64);
    let cut = match cut {
        [0.0, 0.0] => String::new(),
        [a, d] => format!("<a:srcRect l=\"{a}\" t=\"{d}\" r=\"{a}\" b=\"{d}\"/>"),
    };
    // Far from the numbers of the pictures in the text.
    let graphic = graphic(100_000 + n, id, "", &cut, size);
    let at = |way: &str, points: f64| {
        format!(
            "<wp:position{way} relativeFrom=\"page\"><wp:posOffset>{}</wp:posOffset></wp:position{way}>",
            emu(points)
        )
    };
    format!(
        "<w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"{n}\" behindDoc=\"1\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>{}{}<wp:extent cx=\"{}\" cy=\"{}\"/><wp:wrapNone/>{graphic}</wp:anchor></w:drawing></w:r>",
        at("H", x),
        at("V", y),
        size[0],
        size[1]
    )
}

/// Where the first paragraph's words start in `body`, after its settings.
fn first_words(body: &str) -> Option<usize> {
    let at = body.find("<w:p>")? + "<w:p>".len();
    let settings = "</w:pPr>";
    Some(if body[at..].starts_with("<w:pPr>") {
        at + body[at..].find(settings)? + settings.len()
    } else {
        at
    })
}

fn relationships(rels: &[Rel]) -> String {
    let mut out = String::new();
    for (id, kind, target, external) in rels {
        let mode = if *external {
            " TargetMode=\"External\""
        } else {
            ""
        };
        let _ = write!(
            out,
            "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
            escape(target)
        );
    }
    out
}

/// The gap between the columns of a part of the page, in twentieths of a point.
const GAP: usize = 440;
const REL_LINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
/// What a header calls the picture behind the pages.
const BEHIND: &str = "rBehind";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

const CONTENT_TYPES_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#;
const CONTENT_TYPES_TAIL: &str = r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#;
const CONTENT_TYPE_FOOTNOTES: &str = r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#;

const PACKAGE_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#;
const REL_CUSTOM: &str = r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties" Target="docProps/custom.xml"/>"#;
const CONTENT_TYPE_CUSTOM: &str = r#"<Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/>"#;

const CORE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">"#;

const RELS_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#;
const DOC_RELS: &str = r#"<Relationship Id="rStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rNumbering" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rSettings" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#;
const REL_FOOTNOTES: &str = r#"<Relationship Id="rFootnotes" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#;

const REL_FONTS: &str = r#"<Relationship Id="rFontTable" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>"#;
const CONTENT_TYPES_FONTS: &str = r#"<Default Extension="odttf" ContentType="application/vnd.openxmlformats-officedocument.obfuscatedFont"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>"#;

const REL_COMMENTS: &str = r#"<Relationship Id="rComments" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rCommentsExtended" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#;
/// A reader that does not know the later two passes over them.
const COMMENT_NAMESPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" mc:Ignorable="w14 w15""#;

const XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// The most rows a table has that is kept on one page.
const ON_ONE_PAGE: usize = 30;
/// The room beside, over and under the words in a panel, in twentieths of a
/// point. A paragraph has some under it already.
const PANEL_EDGES: [usize; 3] = [280, 220, 100];
/// The same in a box, 8 points, less what Word leaves under its last paragraph.
const BOX_EDGES: [usize; 3] = [160, 160, 60];
/// Has a paragraph on the page that the next one starts on.
const KEEP: &str = "<w:keepNext/>";
/// The room Word leaves at each side of a cell, as the styles say.
const CELL_EDGE: usize = 108;
/// The least room a table's column has, in letters.
const LEAST: usize = 4;

/// The room a cell's words need and the room they want: the longest word of
/// any, and all of a short cell on one line, with the space on either side.
fn letters(words: &str) -> [usize; 2] {
    const SHORT: usize = 24;
    let count = |s: &str| s.chars().count();
    let longest = words.split_whitespace().map(count).max().unwrap_or(0);
    // A web address would leave the other columns nothing.
    let needs = longest.min(2 * SHORT);
    [needs + 2, needs.max(count(words.trim()).min(SHORT)) + 2]
}

/// The width of each column of a table `room` wide, which has that many
/// `letters` in a line. Where there is too little for what the columns want,
/// each has what it needs first, so that no word is broken.
fn widths(wants: &[[usize; 2]], letters: usize, room: usize) -> Vec<usize> {
    let all = |i: usize| -> usize { wants.iter().map(|w| w[i]).sum() };
    let [needed, wanted] = [all(0), all(1)];
    if wanted <= letters {
        wants.iter().map(|w| w[1] * room / wanted).collect()
    } else if needed <= letters && needed < wanted {
        let (each, more) = (room / letters, room - needed * (room / letters));
        let more = |w: &[usize; 2]| more * (w[1] - w[0]) / (wanted - needed);
        wants.iter().map(|w| w[0] * each + more(w)).collect()
    } else {
        wants.iter().map(|w| w[0] * room / needed).collect()
    }
}

/// What Word calls its own shapes and text boxes.
const SHAPES: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

const NAMESPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" mc:Ignorable="w14""#;

/// The line above a page's footnotes, and above one carried over. Word
/// expects both, with these ids.
const FOOTNOTE_LINES: &str = r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#;

/// Word opens a document with no `compatibilityMode` in Compatibility
/// Mode. 15 is every Word since 2013. A line that ends where the writer
/// broke it is not pulled out to the margin in a justified paragraph.
const SETTINGS_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:defaultTabStop w:val="720"/><w:characterSpacingControl w:val="doNotCompress"/>"#;
const SETTINGS_TAIL: &str = r#"<w:compat><w:doNotExpandShiftReturn/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/><w:compatSetting w:name="overrideTableStyleFontSizeAndJustification" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/><w:compatSetting w:name="enableOpenTypeFeatures" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/><w:compatSetting w:name="doNotFlipMirrorIndents" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/><w:compatSetting w:name="differentiateMultirowTableHeaders" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/></w:compat></w:settings>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="22"/>{language}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:rPr><w:sz w:val="52"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC1"><w:name w:val="toc 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="0" w:right="480"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC2"><w:name w:val="toc 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="240" w:right="480"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC3"><w:name w:val="toc 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="480" w:right="480"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC4"><w:name w:val="toc 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="720" w:right="480"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="TOC5"><w:name w:val="toc 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="39"/><w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="960" w:right="480"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Index1"><w:name w:val="index 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="99"/><w:pPr><w:spacing w:after="60"/><w:ind w:left="220" w:hanging="220"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Index2"><w:name w:val="index 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="99"/><w:pPr><w:spacing w:after="60"/><w:ind w:left="440" w:hanging="220"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="ListContinue"><w:name w:val="List Continue"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="720"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="120"/><w:jc w:val="center"/></w:pPr><w:rPr><w:i/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Figure"><w:name w:val="Figure"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:jc w:val="center"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:ind w:left="720" w:right="720"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="CodeBlock"><w:name w:val="Code Block"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Rule"><w:name w:val="Rule"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="auto"/></w:pBdr></w:pPr></w:style>
<w:style w:type="character" w:styleId="Code"><w:name w:val="Code"/><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="FootnoteText"><w:name w:val="footnote text"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/><w:pPr><w:tabs><w:tab w:val="center" w:pos="4513"/><w:tab w:val="right" w:pos="9026"/></w:tabs><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/><w:pPr><w:tabs><w:tab w:val="center" w:pos="4513"/><w:tab w:val="right" w:pos="9026"/></w:tabs><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:style>
<w:style w:type="character" w:styleId="FootnoteReference"><w:name w:val="footnote reference"/><w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style>
<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr></w:style>
</w:styles>"#;

const KINDS: [ListKind; 3] = [ListKind::Bullet, ListKind::Number, ListKind::Plain];

/// Bullets, numbers and plain indents, nine levels each, then numbers again
/// for each of `forms`.
fn numbering_head(forms: &[Forms], bullet: Option<char>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
    );
    const BULLETS: [&str; 3] = ["\u{2022}", "\u{25e6}", "\u{25aa}"];
    let own = forms.iter().map(|form| (ListKind::Number, Some(form)));
    for (id, (kind, own)) in KINDS.map(|k| (k, None)).into_iter().chain(own).enumerate() {
        let _ = write!(
            out,
            "<w:abstractNum w:abstractNumId=\"{}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>",
            id
        );
        for level in 0..9 {
            let (format, text, indent) = match kind {
                ListKind::Bullet => (
                    "bullet",
                    match bullet {
                        Some(sign) => sign.into(),
                        None => BULLETS[level % 3].to_owned(),
                    },
                    "w:hanging=\"360\"",
                ),
                // As the pages have it, at every level.
                ListKind::Number => {
                    let (format, text) = docx_lists::level(own.unwrap_or(&Vec::new()), level);
                    (format, text, "w:hanging=\"360\"")
                }
                ListKind::Plain => ("none", String::new(), "w:firstLine=\"0\""),
            };
            // No number, so no tab after one either.
            let after = match kind {
                ListKind::Plain => "<w:suff w:val=\"nothing\"/>",
                _ => "",
            };
            let left = match kind {
                ListKind::Plain => 360 * level,
                _ => 720 * (level + 1),
            };
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>{after}<w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" {indent}/></w:pPr></w:lvl>"
            );
        }
        out.push_str("</w:abstractNum>");
    }
    out
}
