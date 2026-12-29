// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! PowerPoint slides, written from Typst's HTML document. Headings make
//! the slides: the title opens the deck, and each heading of the first two
//! levels starts a slide. A heading with nothing under it but smaller
//! headings divides the deck.
//!
//! A slide holds far less than a page. Text that does not fit carries on
//! on another slide with the same title and a count, so nothing is lost
//! and nothing runs off the bottom. A picture stands beside the text
//! before it, a table under it. Footnotes go to the speaker notes.
//!
//! Titles and text sit in the placeholders PowerPoint knows, so another
//! design can be put on the slides there.

mod layout;
mod theme;
mod write;

use std::collections::HashMap;
use std::fmt::Write as _;

use quoin_source::Language;
use typst::World;
use typst::model::Document;
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::colours;
use crate::dom::{
    attr, collapse, collect_rows, dividing_level, figure_alt, has_blocks, is_block, tag, text_of,
};
use crate::drawn::{self, Picture};
use crate::equation_numbers;
use crate::laid_out;
use crate::maths;
use crate::numbers::Form;
use crate::table_look::{self, Edges, Width};
use layout::{CODE_ACROSS, lay_out};
use write::Deck;

/// Writes `document` as the bytes of a .pptx file. `world` holds the
/// fonts for the pictures drawn on the way.
pub(crate) fn pptx(
    document: &HtmlDocument,
    look: &crate::look::Look,
    world: &dyn World,
) -> Result<Vec<u8>, String> {
    let root = document.root();
    let mut reader = Reader {
        world,
        sections: vec![Section::new(0)],
        notes: HashMap::new(),
        count: 0,
        figure_alt: None,
        divides: dividing_level(root),
    };
    find_notes(root, false, &mut reader.notes);
    if let Some(body) = root.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "body" => Some(e),
        _ => None,
    }) {
        reader.blocks(&body.children, Kind::Body, true);
    }

    let info = document.info();
    let title = info.title.as_deref().map(str::trim).unwrap_or("");
    let authors = info.author.join(", ");
    let slides = lay_out(reader.sections, title, &authors);
    let deck = Deck {
        slides,
        notes: reader.notes,
        lang: attr(root, "lang").unwrap_or("en").to_owned(),
        rtl: attr(root, "dir") == Some("rtl"),
        media: Vec::new(),
        places: HashMap::new(),
    };
    deck.package(title, &theme::theme(look))
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    code: bool,
    underline: bool,
    strike: bool,
    highlight: bool,
    colour: Option<[u8; 6]>,
    size: Option<colours::Size>,
    language: Option<Language>,
    sup: bool,
    sub: bool,
}

#[derive(Clone)]
struct Run {
    text: String,
    look: Look,
    link: Option<String>,
    /// The equation this is, when `text` is only its words.
    maths: Option<String>,
}

impl Run {
    /// Its size, where 1 is that of the text round it.
    fn share(&self) -> f64 {
        match self.look.size {
            Some(size) => size.among(TEXT) / TEXT,
            None => 1.0,
        }
    }

    /// In letters of the text round it.
    fn width(&self) -> f64 {
        width(&self.text) * self.share()
    }
}

/// How large the text of a page usually is, in points. That of a slide is
/// larger, and so is a size that was meant for a page.
const TEXT: f64 = 11.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Body,
    /// A heading too small to start a slide.
    Heading,
    Quote,
    Code,
    Maths,
    Bullet {
        level: usize,
    },
    /// An item with its number, and the list it is in.
    Number {
        level: usize,
        value: usize,
        list: usize,
        /// PowerPoint's name for how it counts.
        form: &'static str,
    },
    /// More of a list item, or an item with no mark.
    Under {
        level: usize,
    },
}

/// PowerPoint has these ways of counting and no others.
fn counting(form: &Form) -> &'static str {
    let brackets = match (form.before.trim(), form.after.trim()) {
        ("(", ")") => 0,
        (_, ")") => 1,
        _ => 2,
    };
    let all = match form.kind {
        'a' => ["alphaLcParenBoth", "alphaLcParenR", "alphaLcPeriod"],
        'A' => ["alphaUcParenBoth", "alphaUcParenR", "alphaUcPeriod"],
        'i' => ["romanLcParenBoth", "romanLcParenR", "romanLcPeriod"],
        'I' => ["romanUcParenBoth", "romanUcParenR", "romanUcPeriod"],
        _ => ["arabicParenBoth", "arabicParenR", "arabicPeriod"],
    };
    all[brackets]
}

impl Kind {
    fn level(self) -> usize {
        match self {
            Kind::Bullet { level } | Kind::Number { level, .. } | Kind::Under { level } => level,
            _ => 0,
        }
    }
}

#[derive(Clone)]
struct Para {
    kind: Kind,
    runs: Vec<Run>,
    /// Link targets this holds.
    ids: Vec<String>,
    /// Footnotes marked in it.
    notes: Vec<String>,
}

impl Para {
    fn new(kind: Kind) -> Self {
        Para {
            kind,
            runs: Vec::new(),
            ids: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn plain(kind: Kind, text: &str) -> Self {
        let mut para = Para::new(kind);
        para.runs.push(Run {
            text: text.to_owned(),
            look: Look::default(),
            link: None,
            maths: None,
        });
        para
    }

    fn is_empty(&self) -> bool {
        self.runs
            .iter()
            .all(|r| r.maths.is_none() && r.text.trim().is_empty())
    }

    fn width(&self) -> f64 {
        self.runs.iter().map(Run::width).sum()
    }

    /// Lines it takes where `across` letters fit side by side.
    fn lines(&self, across: f64) -> f64 {
        match self.kind {
            Kind::Code => {
                let text: String = self.runs.iter().map(|r| r.text.as_str()).collect();
                let across = across * CODE_ACROSS;
                0.4 + 0.75
                    * text
                        .split('\n')
                        .map(|l| (width(l) / across).ceil().max(1.0))
                        .sum::<f64>()
            }
            Kind::Maths => 2.4,
            kind => {
                let across = across - 4.0 * kind.level() as f64;
                let high = self.runs.iter().map(Run::share).fold(1.0, f64::max);
                (self.width() / across).ceil().max(1.0) * high + 0.35
            }
        }
    }
}

/// Letters' width, counting the wide ones of East Asian scripts as nearly two.
fn width(text: &str) -> f64 {
    text.chars()
        .map(|c| if c >= '\u{2e80}' { 1.9 } else { 1.0 })
        .sum()
}

#[derive(Clone)]
struct Cell {
    paras: Vec<Para>,
    head: bool,
    across: usize,
    down: usize,
    /// Its lines, where the table has any but the usual ones.
    lines: Option<Edges>,
    /// Six digits.
    fill: Option<String>,
    /// `ctr` or `b`, where its words are not at the top.
    anchor: Option<&'static str>,
    /// `vert270` or `vert`, where its words are on their side.
    vert: Option<&'static str>,
}

struct Table {
    rows: Vec<Vec<Cell>>,
    /// Of its columns, where the document says.
    widths: Option<Vec<Width>>,
    /// Points that a row is high at the least.
    heights: Vec<Option<f64>>,
}

enum Piece {
    Text(Para),
    Picture(Picture, String, Option<Para>),
    Table(Table, Option<Para>),
    /// Pictures side by side, how much of a row each column has, and what they
    /// have for a caption together.
    Row(Vec<Beside>, Vec<f64>, Option<Para>),
}

/// One of the pictures side by side, with its alt text and its caption.
struct Beside {
    picture: Picture,
    alt: String,
    caption: Option<Para>,
}

/// A heading and what stands under it. Level 0 is the title.
struct Section {
    level: u8,
    title: Option<Para>,
    pieces: Vec<Piece>,
}

impl Section {
    fn new(level: u8) -> Self {
        Section {
            level,
            title: None,
            pieces: Vec::new(),
        }
    }
}

/// The footnotes' text, by the id their marks link to.
fn find_notes(el: &HtmlElement, inside: bool, out: &mut HashMap<String, String>) {
    let inside = inside || attr(el, "role") == Some("doc-endnotes");
    if inside
        && tag(el) == "li"
        && let Some(id) = attr(el, "id")
    {
        let mut text = String::new();
        for child in &el.children {
            match child {
                // The mark, which stands against the text in the page.
                HtmlNode::Element(e) if attr(e, "role") == Some("doc-backlink") => {
                    let _ = write!(text, "{} ", text_of(e).trim());
                }
                HtmlNode::Element(e) => text.push_str(&words(e)),
                HtmlNode::Text(t, _) => text.push_str(t),
                _ => {}
            }
        }
        out.insert(id.to_owned(), collapse(&text, true).trim_end().to_owned());
        return;
    }
    for child in &el.children {
        if let HtmlNode::Element(e) = child {
            find_notes(e, inside, out);
        }
    }
}

/// An element's text, with its equations on the line.
fn words(el: &HtmlElement) -> String {
    if tag(el) == "math" {
        return maths::line(el);
    }
    el.children
        .iter()
        .map(|c| match c {
            HtmlNode::Text(t, _) => t.to_string(),
            HtmlNode::Element(e) => words(e),
            _ => String::new(),
        })
        .collect()
}

struct Reader<'a> {
    world: &'a dyn World,
    sections: Vec<Section>,
    notes: HashMap<String, String>,
    /// Lists read so far, so each has a number.
    count: usize,
    /// The alt text of the figure being read, for what is drawn in it.
    figure_alt: Option<String>,
    /// The heading level the document is divided at.
    divides: u8,
}

impl Reader<'_> {
    fn push(&mut self, piece: Piece) {
        if matches!(&piece, Piece::Text(p) if p.is_empty()) {
            return;
        }
        self.sections.last_mut().unwrap().pieces.push(piece);
    }

    /// Reads `nodes`, whose loose text makes paragraphs of `kind`. Only at
    /// the `top` do headings start slides.
    fn blocks(&mut self, nodes: &[HtmlNode], kind: Kind, top: bool) {
        let mut para = Para::new(kind);
        // Pictures standing in the text come after the paragraph they are in.
        let mut drawn = Vec::new();
        for node in nodes {
            match node {
                HtmlNode::Element(el) if is_block(el) => {
                    self.finish(&mut para, &mut drawn, kind);
                    self.block(el, kind, top);
                }
                HtmlNode::Element(el) if tag(el) == "math" && maths::is_display(el) => {
                    self.finish(&mut para, &mut drawn, kind);
                    self.push(Piece::Text(display(el)));
                }
                other => self.inline(other, Look::default(), None, &mut para, &mut drawn),
            }
        }
        self.finish(&mut para, &mut drawn, kind);
    }

    fn finish(&mut self, para: &mut Para, drawn: &mut Vec<Piece>, kind: Kind) {
        let next = match kind {
            // Only an item's first paragraph has its mark.
            Kind::Bullet { level } | Kind::Number { level, .. } if !para.is_empty() => {
                Kind::Under { level }
            }
            _ => para.kind,
        };
        let done = std::mem::replace(para, Para::new(next));
        self.push(Piece::Text(done));
        for piece in drawn.drain(..) {
            self.push(piece);
        }
    }

    fn block(&mut self, el: &HtmlElement, kind: Kind, top: bool) {
        let name = tag(el);
        match (name.as_str(), attr(el, "role")) {
            // PowerPoint has its own outline, and the notes are placed
            // where their marks are.
            ("nav", Some("doc-toc")) | (_, Some("doc-endnotes")) => {}
            ("head", _) => {}
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", _) => {
                let mut title = Para::new(Kind::Heading);
                let mut drawn = Vec::new();
                note_id(el, &mut title);
                for c in &el.children {
                    self.inline(c, Look::default(), None, &mut title, &mut drawn);
                }
                let level = (name.as_bytes()[1] - b'1').saturating_sub(self.divides - 2);
                if top && level <= 2 {
                    let mut section = Section::new(level);
                    section.title = Some(title);
                    self.sections.push(section);
                } else {
                    self.push(Piece::Text(title));
                }
                for piece in drawn {
                    self.push(piece);
                }
            }
            ("ul" | "ol" | "dl", _) => self.list(el, &name, kind),
            ("table", _) => {
                let table = self.table(el);
                if let Some(table) = table {
                    self.push(Piece::Table(table, None));
                }
            }
            ("figure", _) => {
                self.figure(el);
                self.figure_alt = None;
            }
            ("div", _) if let Some(columns) = laid_out::beside(el) => {
                let from = self.sections.last().unwrap().pieces.len();
                self.blocks(&el.children, Kind::Body, false);
                let pieces = &mut self.sections.last_mut().unwrap().pieces;
                // Together on one slide, unless one of them is something else.
                if pieces[from..]
                    .iter()
                    .all(|p| matches!(p, Piece::Picture(..)))
                {
                    let row: Vec<Beside> = pieces
                        .drain(from..)
                        .filter_map(|piece| match piece {
                            Piece::Picture(picture, alt, caption) => Some(Beside {
                                picture,
                                alt,
                                caption,
                            }),
                            _ => None,
                        })
                        .collect();
                    if !row.is_empty() {
                        let shares = laid_out::shares(el, columns);
                        self.push(Piece::Row(row, shares, None));
                    }
                }
            }
            ("blockquote", _) => self.blocks(&el.children, Kind::Quote, false),
            ("pre", _) => {
                let mut para = Para::new(Kind::Code);
                note_id(el, &mut para);
                para.runs.push(Run {
                    text: text_of(el).trim_matches('\n').to_owned(),
                    look: Look::default(),
                    link: None,
                    maths: None,
                });
                self.push(Piece::Text(para));
            }
            ("hr", _) => {}
            ("p", _) if !has_blocks(el) => self.blocks(&el.children, kind, false),
            _ => {
                // A wrapper: its headings still start slides.
                self.blocks(&el.children, kind, top);
            }
        }
    }

    fn list(&mut self, el: &HtmlElement, name: &str, around: Kind) {
        let level = match around {
            Kind::Bullet { level } | Kind::Number { level, .. } | Kind::Under { level } => {
                (level + 1).min(4)
            }
            _ => 0,
        };
        let plain = attr(el, "style").is_some_and(|s| s.contains("list-style-type: none"));
        self.count += 1;
        let list = self.count;
        let form = counting(&Form::of(el));
        let mut value = attr(el, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
        for child in &el.children {
            let HtmlNode::Element(item) = child else {
                continue;
            };
            let kind = match (tag(item).as_str(), name) {
                ("dt", _) => {
                    let mut term = Para::new(Kind::Under { level });
                    note_id(item, &mut term);
                    let look = Look {
                        bold: true,
                        ..Look::default()
                    };
                    let mut drawn = Vec::new();
                    for c in &item.children {
                        self.inline(c, look, None, &mut term, &mut drawn);
                    }
                    self.push(Piece::Text(term));
                    continue;
                }
                ("dd", _) => Kind::Under { level: level + 1 },
                _ if plain => Kind::Under { level },
                (_, "ol") => {
                    value = attr(item, "value")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(value);
                    value += 1;
                    Kind::Number {
                        level,
                        value: value - 1,
                        list,
                        form,
                    }
                }
                _ => Kind::Bullet { level },
            };
            let from = self.sections.last().unwrap().pieces.len();
            self.item(&item.children, kind);
            if let Some(Piece::Text(first)) = self.sections.last_mut().unwrap().pieces.get_mut(from)
            {
                note_id(item, first);
            }
        }
    }

    /// A list item. Typst wraps one with several blocks in a `<div>`, and
    /// the first paragraph in it still carries the mark.
    fn item(&mut self, nodes: &[HtmlNode], kind: Kind) {
        let before = self.sections.last().unwrap().pieces.len();
        let mut rest = kind;
        let mut loose = Vec::new();
        for node in nodes {
            match node {
                HtmlNode::Element(el) if is_block(el) => {
                    self.blocks(&std::mem::take(&mut loose), rest, false);
                    if self.sections.last().unwrap().pieces.len() > before {
                        rest = Kind::Under {
                            level: kind.level(),
                        };
                    }
                    if tag(el) == "div" {
                        self.item(&el.children, rest);
                    } else {
                        self.block(el, rest, false);
                    }
                    if self.sections.last().unwrap().pieces.len() > before {
                        rest = Kind::Under {
                            level: kind.level(),
                        };
                    }
                }
                other => loose.push(other.clone()),
            }
        }
        self.blocks(&loose, rest, false);
    }

    /// A figure: whatever it holds, with its caption beside the picture or
    /// table.
    fn figure(&mut self, el: &HtmlElement) {
        let from = self.sections.last().unwrap().pieces.len();
        let mut caption = None;
        let mut rest = Vec::new();
        for node in &el.children {
            match node {
                HtmlNode::Element(e) if tag(e) == "figcaption" => {
                    let mut para = Para::new(Kind::Body);
                    let mut drawn = Vec::new();
                    for c in &e.children {
                        self.inline(c, Look::default(), None, &mut para, &mut drawn);
                    }
                    caption = Some(para);
                }
                other => rest.push(other.clone()),
            }
        }
        self.blocks(&rest, Kind::Body, false);
        let mut caption = caption.unwrap_or_else(|| Para::new(Kind::Body));
        note_id(el, &mut caption);
        let pieces = &mut self.sections.last_mut().unwrap().pieces;
        let last = pieces[from..]
            .iter_mut()
            .rev()
            .find(|p| !matches!(p, Piece::Text(_)));
        match last {
            Some(
                Piece::Picture(_, _, place) | Piece::Table(_, place) | Piece::Row(_, _, place),
            ) => *place = Some(caption),
            _ => self.push(Piece::Text(caption)),
        }
    }

    fn table(&mut self, el: &HtmlElement) -> Option<Table> {
        let mut rows = Vec::new();
        collect_rows(el, &mut rows);
        let rows: Vec<Vec<Cell>> = rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|(head, cell)| {
                        let span = |name| {
                            attr(cell, name)
                                .and_then(|n| n.parse().ok())
                                .unwrap_or(1)
                                .clamp(1, 200)
                        };
                        let mut paras = self.aside(&cell.children);
                        if table_look::is_on_dark(cell) {
                            let runs = paras.iter_mut().flat_map(|p| &mut p.runs);
                            runs.for_each(|r| r.look.colour = r.look.colour.or(Some(*b"ffffff")));
                        }
                        Cell {
                            paras,
                            head,
                            across: span("colspan"),
                            down: span("rowspan"),
                            lines: table_look::lines(cell),
                            fill: table_look::fill(cell).map(str::to_owned),
                            anchor: table_look::standing(cell).map(|s| match s {
                                "middle" => "ctr",
                                _ => "b",
                            }),
                            vert: table_look::turned(cell).map(|way| match way {
                                "up" => "vert270",
                                _ => "vert",
                            }),
                        }
                    })
                    .collect()
            })
            .collect();
        let mut heights = table_look::heights(el);
        for (n, row) in rows.iter().enumerate() {
            for cell in row.iter().filter(|c| c.vert.is_some()) {
                let letters: f64 = cell.paras.iter().map(Para::width).sum();
                table_look::grow(&mut heights, n, cell.down, letters as usize);
            }
        }
        rows.iter().any(|r| !r.is_empty()).then(|| Table {
            rows,
            widths: table_look::widths(el),
            heights,
        })
    }

    /// The paragraphs of a table's cell. A picture in one is named, since
    /// PowerPoint's cells hold only text.
    fn aside(&mut self, nodes: &[HtmlNode]) -> Vec<Para> {
        self.sections.push(Section::new(9));
        self.blocks(nodes, Kind::Body, false);
        let section = self.sections.pop().unwrap();
        let mut out = Vec::new();
        for piece in section.pieces {
            match piece {
                Piece::Text(para) => out.push(para),
                Piece::Picture(_, alt, _) => out.push(Para::plain(Kind::Body, &alt)),
                Piece::Row(row, ..) => {
                    out.extend(row.iter().map(|b| Para::plain(Kind::Body, &b.alt)));
                }
                Piece::Table(table, _) => {
                    for cell in table.rows.into_iter().flatten() {
                        out.extend(cell.paras);
                    }
                }
            }
        }
        out
    }

    fn inline(
        &mut self,
        node: &HtmlNode,
        look: Look,
        link: Option<&str>,
        para: &mut Para,
        drawn: &mut Vec<Piece>,
    ) {
        match node {
            HtmlNode::Tag(_) => {
                if let Some(alt) = figure_alt(node) {
                    self.figure_alt = Some(alt);
                }
            }
            HtmlNode::Text(text, _) => say(para, text, look, link),
            HtmlNode::Frame(frame) => {
                if let Some(picture) = drawn::drawing(&frame.inner) {
                    let alt = self.figure_alt.clone().unwrap_or_default();
                    drawn.push(Piece::Picture(picture, alt, None));
                }
            }
            HtmlNode::Element(el) => {
                let mut look = look;
                let mut link = link;
                note_id(el, para);
                match tag(el).as_str() {
                    "strong" | "b" => look.bold = true,
                    "em" | "i" => look.italic = true,
                    "code" | "kbd" | "samp" => look.code = true,
                    "s" | "del" => look.strike = true,
                    "u" | "ins" => look.underline = true,
                    "mark" => look.highlight = true,
                    "sub" => look.sub = true,
                    "sup" => {
                        look.sup = true;
                        if attr(el, "role") == Some("doc-noteref") {
                            for c in &el.children {
                                if let HtmlNode::Element(a) = c
                                    && let Some(id) =
                                        attr(a, "href").and_then(|h| h.strip_prefix('#'))
                                {
                                    para.notes.push(id.to_owned());
                                }
                            }
                            say(para, &text_of(el), look, None);
                            return;
                        }
                    }
                    "span" => {
                        let css = attr(el, "style").unwrap_or("");
                        look.underline |= css.contains("underline");
                        look.strike |= css.contains("line-through");
                        look.bold |=
                            css.contains("font-weight: bold") || css.contains("font-weight: 700");
                        look.italic |= css.contains("font-style: italic");
                        look.colour = colours::of(el).or(look.colour);
                        look.size = colours::size_of(el).or(look.size);
                        look.language = colours::language_of(el).or(look.language);
                    }
                    "br" => {
                        para.runs.push(Run {
                            text: "\n".into(),
                            look,
                            link: None,
                            maths: None,
                        });
                        return;
                    }
                    "a" => link = attr(el, "href").or(link),
                    "img" => {
                        let alt = attr(el, "alt").unwrap_or("").to_owned();
                        match drawn::shown(el, self.world) {
                            Some(picture) => drawn.push(Piece::Picture(picture, alt, None)),
                            None => say(para, &alt, look, link),
                        }
                        return;
                    }
                    "math" => {
                        para.runs.push(Run {
                            text: maths::line(el),
                            look,
                            link: None,
                            maths: Some(maths::omml(el, maths::Office::PowerPoint)),
                        });
                        return;
                    }
                    "script" | "style" | "template" => return,
                    _ => {}
                }
                for c in &el.children {
                    self.inline(c, look, link, para, drawn);
                }
            }
        }
    }
}

fn note_id(el: &HtmlElement, para: &mut Para) {
    if let Some(id) = attr(el, "id") {
        para.ids.push(id.to_owned());
    }
}

fn display(el: &HtmlElement) -> Para {
    let mut para = Para::new(Kind::Maths);
    note_id(el, &mut para);
    // Its number is what a cross-reference to it says, so programs that show
    // the text rather than the equation have that too.
    let text = match equation_numbers::of(el) {
        Some(number) => format!("{} {number}", maths::line(el)),
        None => maths::line(el),
    };
    para.runs.push(Run {
        text,
        look: Look::default(),
        link: None,
        maths: Some(maths::omml(el, maths::Office::PowerPoint)),
    });
    para
}

fn say(para: &mut Para, text: &str, look: Look, link: Option<&str>) {
    let start = match para.runs.last() {
        None => true,
        Some(last) => last.maths.is_none() && last.text.ends_with([' ', '\n']),
    };
    let text = collapse(text, start);
    if text.is_empty() {
        return;
    }
    if let Some(last) = para.runs.last_mut()
        && last.maths.is_none()
        && last.look == look
        && last.link.as_deref() == link
    {
        last.text.push_str(&text);
        return;
    }
    para.runs.push(Run {
        text,
        look,
        link: link.map(str::to_owned),
        maths: None,
    });
}
