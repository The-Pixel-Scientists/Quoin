// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paragraphs into blocks, where neighbours make lists, code, quotes and
//! figures.

use std::collections::HashMap;

use roxmltree::Node;

use super::cite::Works;
use super::columns::Columns;
use super::indents::Place;
use super::lines::shade;
use super::next_line::{goes_on, is_close, is_line, is_name};
use super::runs::{Field, Line, Wrap, instruction, tag};
use super::styles::{Look, Role, list_of, outline_level, twips};
use super::{MAX_DEPTH, Target, Word, equations, forms, sizes, words_in};
use crate::boxes::{NAME, look};
use crate::letters;
use crate::model::{
    Align, BOXES, Block, Captioned, Form, Inline, Mark, PageSize, Space, Style, boxed_item,
    cross_boxes, named, own_name, plain, settle_addresses, settle_after_rules, settle_gaps,
    settle_rules, settle_spaces, settle_tabs, take_box, without_mark,
};
use crate::notes::Kind;
use crate::omml;
use crate::xml::{attr, child, elements, is_on};
use quoin_source::{COLUMNS, NextPage, StyleLook, TOGETHER};

/// How far in what goes on under a list item stands, in centimetres.
pub(super) const SET_IN: f64 = 0.6;

/// A paragraph, or something else in a story, by what it is.
#[derive(Debug)]
pub(super) enum Piece {
    Block(Block),
    Item {
        list: String,
        level: usize,
        /// How far in it stands, in centimetres.
        indent: f64,
        /// The item's number and how it shows, or `None` for a bullet.
        number: Option<(u64, Form)>,
        blocks: Vec<Block>,
    },
    /// Set in under the list item before it.
    More(Block),
    Code(String),
    Quote(Block),
    Caption {
        /// "Figure" or "Table", which Typst writes for itself.
        name: String,
        /// Without its name and number.
        rest: Vec<Inline>,
        /// With them, for a caption beside nothing.
        whole: Vec<Inline>,
        bookmarks: Vec<String>,
    },
    /// Only pictures, for a caption to go with, and the bookmarks on them.
    Pictures {
        runs: Vec<Inline>,
        bookmarks: Vec<String>,
        /// Set in as far as what is under a list item.
        set_in: bool,
    },
    /// Words with tabs between them, and what they are where no table comes
    /// of it.
    Columns(Columns, Box<Piece>),
    /// The bookmarks are those in its first cell.
    Table {
        table: Block,
        bookmarks: Vec<String>,
        /// Set in as far as what is under a list item.
        set_in: bool,
    },
    /// The end of a section, whether that had one column where the document
    /// has more, and how many it had where the document has one.
    Ends(bool, Option<usize>),
}

/// Whether somebody took out the end of the paragraph `node` with changes
/// tracked, so that the one after it goes on with its words.
fn runs_on(node: Node) -> bool {
    let end = child(node, "pPr").and_then(|p| child(p, "rPr"));
    let gone = end.is_some_and(|e| child(e, "del").or_else(|| child(e, "moveFrom")).is_some());
    let next = node.next_siblings().skip(1).find(|n| !is_between(*n));
    gone && next.is_some_and(|n| n.tag_name().name() == "p")
        && child(node, "pPr").is_some_and(|p| child(p, "sectPr").is_none())
}

/// The paragraphs that run on into `node`, the first of them first.
fn run_into<'a, 'b>(node: Node<'a, 'b>) -> Vec<Node<'a, 'b>> {
    let before = node.prev_siblings().skip(1).filter(|n| !is_between(*n));
    let mut found: Vec<_> = before
        .take_while(|n| n.tag_name().name() == "p" && runs_on(*n))
        .collect();
    found.reverse();
    found
}

/// Whether `node` between two paragraphs is no more than a sign for
/// something else, or space in the file.
fn is_between(node: Node) -> bool {
    let name = node.tag_name().name();
    !node.is_element()
        || ["bookmark", "comment", "move", "proofErr", "perm"]
            .iter()
            .any(|s| name.starts_with(s))
}

impl Word<'_> {
    pub(super) fn pieces(&mut self, node: Node, out: &mut Vec<Piece>) {
        // Wrappers around blocks nest too, though never deep in real files.
        self.depth += 1;
        if self.depth <= MAX_DEPTH * 3 {
            for n in elements(node) {
                // Only on the page itself, and not in a cell or a note.
                let (starts, ends) = keeps(n);
                if starts && self.depth == 2 && !self.keeping {
                    self.keeping = true;
                    out.push(Piece::Block(Block::Boxed(TOGETHER.into(), Vec::new())));
                }
                let kept = std::mem::take(&mut self.keeping);
                self.piece(n, out);
                self.keeping = kept && !ends;
                if kept && ends {
                    out.push(Piece::Block(Block::Boxed(String::new(), Vec::new())));
                }
            }
        }
        self.depth -= 1;
    }

    /// Reads `n`, which stands on its own.
    fn piece(&mut self, n: Node, out: &mut Vec<Piece>) {
        match n.tag_name().name() {
            "p" => self.paragraph(n, out),
            "tbl" => {
                // One before a table waits for the paragraph in its
                // first cell, which has no use for it.
                let mut bookmarks = std::mem::take(&mut self.waiting);
                let counted = self.equations.clone();
                let in_works = self.in_works();
                let lists = self.works.lists;
                let mut table = self.table(n);
                // Word lays out a numbered list of works as one.
                let new = self.works.lists > lists;
                if (in_works || new) && is_blank(&table) {
                    if new {
                        out.push(Piece::Block(Works::list()));
                    }
                    return;
                }
                if let Some(look) = box_look(n)
                    && let Block::Table(t) = &mut table
                    && let Some(cell) = t.header.iter_mut().chain(&mut t.rows).flatten().next()
                    && !cell.blocks.is_empty()
                {
                    let inside = std::mem::take(&mut cell.blocks);
                    let style = self.box_style(look);
                    self.waiting = bookmarks;
                    out.push(Piece::Block(Block::Boxed(style, inside)));
                    return;
                }
                if let Some(high) = answer_box(&table).filter(|_| is_lined(n)) {
                    self.waiting = bookmarks;
                    let empty = Inline::Call(quoin_source::empty_box(high));
                    out.push(Piece::Block(Block::Paragraph(vec![empty])));
                    return;
                }
                let table = match unboxed(table, n) {
                    Ok(blocks) => {
                        self.notes.add(Kind::Boxes, "");
                        self.waiting = bookmarks;
                        out.extend(blocks.into_iter().map(Piece::Block));
                        return;
                    }
                    Err(table) => table,
                };
                if let Block::Table(t) = &table
                    && let Some(found) = equations::in_table(t)
                {
                    self.equations = counted;
                    for ((typst, numbered), row) in found.into_iter().zip(all(n, "tr")) {
                        bookmarks.extend(bookmarks_in(row));
                        let equation = self.equation(typst, numbered, &bookmarks);
                        bookmarks.clear();
                        out.push(Piece::Block(equation));
                    }
                } else {
                    // Word has nowhere better than the first cell for
                    // one on the whole table.
                    bookmarks.extend(all(n, "tc").take(1).flat_map(bookmarks_in));
                    let set_in = child(n, "tblPr")
                        .and_then(|p| child(p, "tblInd"))
                        .filter(|i| attr(*i, "type") == Some("dxa"))
                        .and_then(|i| attr(i, "w")?.parse::<f64>().ok())
                        .is_some_and(|w| w / 1440.0 * 2.54 > SET_IN);
                    out.push(Piece::Table {
                        table,
                        bookmarks,
                        set_in,
                    });
                }
            }
            "sdt" => {
                let gallery = child(n, "sdtPr")
                    .and_then(|p| child(p, "docPartObj"))
                    .and_then(|p| child(p, "docPartGallery"))
                    .and_then(|g| attr(g, "val"));
                if gallery == Some("Table of Contents") {
                    let first = all(n, "p").next();
                    if first.is_some_and(|p| self.starts_page(p)) {
                        out.push(Piece::Block(Block::PageBreak));
                    }
                    self.contents(out);
                } else if tag(n).is_some_and(|t| self.works.is_list_tag(t, self.notes)) {
                    out.push(Piece::Block(Works::list()));
                } else if let Some(inside) = child(n, "sdtContent") {
                    if gallery == Some("Cover Pages") {
                        self.cover(inside, out);
                    } else {
                        self.pieces(inside, out);
                    }
                }
            }
            "AlternateContent" => {
                if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                    self.pieces(inside, out);
                }
            }
            "ins" | "moveTo" => {
                self.notes.add(Kind::TrackedChanges, "");
                self.pieces(n, out);
            }
            "del" | "moveFrom" => self.notes.add(Kind::TrackedChanges, ""),
            name @ ("commentRangeStart" | "commentRangeEnd") => {
                let sign = self.sign(n, name == "commentRangeEnd");
                self.signs_waiting.push_str(&sign);
            }
            "bookmarkStart" => {
                self.waiting.extend(attr(n, "name").map(str::to_string));
            }
            "customXml" | "smartTag" => self.pieces(n, out),
            "oMathPara" | "oMath" => {
                if let Some(m) = omml::convert(n) {
                    let equation = self.equation(m, omml::has_number(n), &[]);
                    out.push(Piece::Block(equation));
                }
            }
            _ => {}
        }
    }

    /// The cover from Word's own gallery in `node`, with its title and what
    /// is under that first. Their text boxes come in any order.
    fn cover(&mut self, node: Node, out: &mut Vec<Piece>) {
        let mut found = Vec::new();
        let outside = std::mem::replace(&mut self.cover, true);
        self.pieces(node, &mut found);
        self.cover = outside;
        found.sort_by_key(|p| match p {
            Piece::Block(Block::Heading { level: 0, .. }) => 0,
            Piece::Block(Block::Paragraph(runs))
                if matches!(&runs[..], [Inline::Marked(Mark::Emphasis, _)]) =>
            {
                1
            }
            _ => 2,
        });
        out.extend(found);
    }

    /// The style of the document's own for a box that looks like `look`.
    pub(super) fn box_style(&mut self, look: StyleLook) -> String {
        let same = |(_, s): &&(String, Style)| s.look == look && !s.character;
        match self.styled.iter().find(same) {
            Some((_, style)) => style.name.clone(),
            None => self.new_style("", NAME.into(), false, look),
        }
    }

    /// Typst makes the lists of figures and tables too, from `field`, such
    /// as `TOC \\c "Figure"`. A list of other things stays as it is.
    fn captions(&mut self, field: &str, out: &mut Vec<Piece>) -> bool {
        let words = instruction(field);
        let mut of = words
            .iter()
            .skip_while(|w| !matches!(&w[..], "\\c" | "\\a"));
        let name = of.nth(1).cloned().unwrap_or_default();
        let of = match (name.to_lowercase().as_str(), own_name(&name)) {
            ("figure" | "figures", _) => Captioned::Pictures,
            ("table" | "tables", _) => Captioned::Tables,
            (_, Some(name)) if self.english => Captioned::Named(name),
            _ => return false,
        };
        out.push(Piece::Block(Block::Captions {
            of,
            title: self.over_captions.take().filter(|t| !t.trim().is_empty()),
        }));
        true
    }

    /// Typst makes the table of contents, once.
    pub(super) fn contents(&mut self, out: &mut Vec<Piece>) {
        if std::mem::replace(&mut self.outline, true) {
            return;
        }
        // Typst writes the heading over it too (issue #554).
        let over = match out.last() {
            Some(Piece::Block(Block::Heading { body, .. } | Block::Paragraph(body))) => plain(body),
            _ => String::new(),
        };
        let said = over.trim().trim_end_matches(':').to_lowercase();
        let title = quoin_source::CONTENTS.contains(&said.as_str());
        let title = title.then(|| out.pop()).map(|_| over.trim().to_string());
        out.push(Piece::Block(Block::Outline {
            depth: None,
            title: title.filter(|_| !(self.english && said == "contents")),
        }));
    }

    /// The field of the contents list that the words here are in.
    fn contents_field(&self) -> Option<String> {
        let of = |f: &&Field| f.showing && f.instruction.trim_start().starts_with("TOC");
        self.fields.iter().find(of).map(|f| f.instruction.clone())
    }

    /// Typst makes the index too, from the words marked for it.
    fn index(&mut self, out: &mut Vec<Piece>) {
        let same = matches!(out.last(), Some(Piece::Block(Block::Index(_))));
        if let Some(columns) = self.index.filter(|_| !same) {
            out.push(Piece::Block(Block::Index(columns)));
        }
    }

    fn in_works(&self) -> bool {
        self.fields.iter().any(|f| f.works)
    }

    fn in_field(&self, name: &str) -> bool {
        self.fields
            .iter()
            .any(|f| f.showing && f.instruction.trim_start().starts_with(name))
    }

    /// Whether a paragraph says that it starts a page.
    fn starts_page(&self, paragraph: Node) -> bool {
        let settings = child(paragraph, "pPr");
        let style = settings.and_then(|p| child(p, "pStyle"));
        let style = style
            .and_then(|s| attr(s, "val"))
            .or(self.styles.normal.as_deref());
        settings
            .and_then(|p| child(p, "pageBreakBefore"))
            .map_or_else(|| self.styles.starts_page(style), is_on)
    }

    /// What a paragraph is by its style and its settings.
    pub(super) fn role_of(&self, style: Option<&str>, settings: Option<Node>) -> Role {
        let role = style.map_or(Role::Body, |s| self.styles.role(s));
        match settings.and_then(outline_level) {
            Some(level) if role == Role::Body => Role::Heading(level),
            _ => role,
        }
    }

    pub(super) fn paragraph(&mut self, node: Node, out: &mut Vec<Piece>) {
        if runs_on(node) {
            self.notes.add(Kind::TrackedChanges, "");
            return;
        }
        if sizes::is_drop_cap(node) {
            self.dropped = Some(words_in(node)).filter(|w| !w.is_empty());
            return;
        }
        let settings = child(node, "pPr");
        let style = settings
            .and_then(|p| child(p, "pStyle"))
            .and_then(|s| attr(s, "val"))
            .map(str::to_string)
            .or_else(|| self.styles.normal.clone());
        let role = self.role_of(style.as_deref(), settings);
        let on_cover = self.cover.then(|| forms::on_cover(node)).flatten();
        let role = on_cover.unwrap_or(role);
        let role = self.role_in_list(role, self.list_of(style.as_deref(), settings).as_ref());

        let was_contents = self.contents_field();
        let was_works = self.in_works();
        let was_index = self.index.is_some() && self.in_field("INDEX");
        let mut line = Line {
            bookmarks: std::mem::take(&mut self.waiting),
            ..Default::default()
        };
        line.sign_start(&std::mem::take(&mut self.signs_waiting));
        if was_index || was_works {
            line.open.push((Wrap::Dropped, Vec::new()));
        }
        // In a heading, a list or a cell one is no more than a space.
        let words = matches!(role, Role::Body | Role::Own(_)) && self.depth <= 3;
        let keeps = words && self.list_of(style.as_deref(), settings).is_none();
        let outside = std::mem::replace(&mut self.keeps_tabs, keeps);
        if let Some(letter) = self.dropped.take() {
            line.push(Inline::Text(letter));
        }
        let among = sizes::round(node, &role, &self.styles, self.usual);
        let among = std::mem::replace(&mut self.among, among);
        for before in run_into(node) {
            self.runs(before, &mut line, 0);
        }
        self.runs(node, &mut line, 0);
        self.among = among;
        self.keeps_tabs = outside;
        line.signs_alone();
        line.close_to(0);
        settle_rules(&mut line.done);
        settle_gaps(&mut line.done);
        settle_addresses(&mut line.done);
        let tab = |r: &&Inline| **r == Inline::Tab;
        line.set_in =
            line.done.first() == Some(&Inline::Tab) && line.done.iter().filter(tab).count() == 1;
        let columns = (keeps && role == Role::Body && line.breaks.is_empty())
            .then(|| Columns::of(&line.done, &self.column_stops(node)))
            .flatten();
        settle_tabs(&mut line.done);
        if keeps && matches!(role, Role::Body | Role::Own(_)) {
            settle_spaces(&mut line.done);
        }
        settle_after_rules(&mut line.done);
        for f in &mut self.fields {
            f.wraps = 0;
        }
        let boxes = std::mem::take(&mut self.boxes);
        let begins = was_contents.is_none();
        let field = was_contents.or(line.contents.take());
        if field.is_some() || role == Role::Contents {
            // One of captions was put in where it began.
            let of_captions = match &field {
                Some(f) => f.contains("\\c") && (!begins || self.captions(f, out)),
                None => {
                    let next = lists_captions(node);
                    self.over_captions = next.then_some(plain(&line.done));
                    next
                }
            };
            if !of_captions {
                self.contents(out);
            }
            self.section_end(settings, out);
            return;
        }

        if self.starts_page(node) {
            out.push(Piece::Block(Block::PageBreak));
        }
        // The lines of the index and of the works cited are made again, and
        // words beside them stay.
        let works = was_works || line.works.is_some();
        if was_index || line.index.is_some() || works {
            let start = line.index.or(line.works).unwrap_or(0);
            let after = line.done.split_off(start);
            let before = Line {
                done: std::mem::replace(&mut line.done, after),
                ..Default::default()
            };
            self.place(before, role.clone(), style.as_deref(), settings, out);
            if line.works.is_some() {
                out.push(Piece::Block(Works::list()));
            } else if !works {
                self.index(out);
            }
        } else if self.index.is_some() && role == Role::Index {
            self.index(out);
            line.done.clear();
        }
        // The words before a new page stay on the one before.
        let (mut later, mut gone) = (Vec::new(), 0);
        for (at, next) in std::mem::take(&mut line.breaks) {
            let at = at.saturating_sub(gone).min(line.done.len());
            let (before, after) = line.done.split_at(at);
            if is_empty(after) || !is_empty(before) && !matches!(role, Role::Body | Role::Own(_)) {
                later.push(broken_off(next));
                continue;
            }
            if !is_empty(before) {
                let after = line.done.split_off(at);
                let before = Line {
                    done: std::mem::replace(&mut line.done, after),
                    ..Default::default()
                };
                gone += at;
                self.place(before, role.clone(), style.as_deref(), settings, out);
            }
            out.push(broken_off(next));
        }
        let (over, under) = self.ruled(node, &line, &role, style.as_deref());
        if over {
            out.push(Piece::Block(Block::Rule));
        }
        let space = (is_empty(&line.done) && !under)
            .then(|| space_of(node))
            .flatten();
        self.next_line = self.is_next_line(node);
        self.place(line, role, style.as_deref(), settings, out);
        self.next_line = false;
        if let Some(columns) = columns
            && let Some(Piece::Block(Block::Paragraph(_)) | Piece::More(Block::Paragraph(_))) =
                out.last()
            && let Some(as_it_is) = out.pop()
        {
            out.push(Piece::Columns(columns, Box::new(as_it_is)));
        }
        out.extend(space.map(|s| Piece::Block(Block::Space(s))));
        if under {
            out.push(Piece::Block(Block::Rule));
        }
        out.extend(later);
        out.extend(boxes.into_iter().map(Piece::Block));
        self.section_end(settings, out);
    }

    /// Whether a line goes across the page over the paragraph `node`, and
    /// under it. Word draws one as a shape, or as a border of the paragraph
    /// beside it, which is empty when the line stands on its own.
    fn ruled(&self, node: Node, line: &Line, role: &Role, style: Option<&str>) -> (bool, bool) {
        const NONE: (bool, bool) = (false, false);
        let shape =
            |n: Node| n.tag_name().name() == "rect" && attr(n, "hr").is_some_and(|v| v != "f");
        if node.descendants().any(shape) {
            return (false, true);
        }
        let of = |n: Node| child(n, "pPr").and_then(|p| Look::read(None, Some(p)).lines);
        let own = of(node);
        if is_empty(&line.done) {
            let lines = own.or_else(|| self.styles.look(style?).lines);
            return (false, lines.is_some_and(|(over, under)| over || under));
        }
        let Some((over, under)) = own.filter(|_| *role == Role::Body) else {
            return NONE;
        };
        // Paragraphs in a row with the same borders share the lines.
        let beside = |n: Option<Node>| n.and_then(of) == own;
        let before = node.prev_siblings().skip(1).find(Node::is_element);
        let after = node.next_siblings().skip(1).find(Node::is_element);
        (over && !beside(before), under && !beside(after))
    }

    /// The new page that a paragraph's settings ask for after it, which may
    /// lie otherwise than the one before.
    fn section_end(&mut self, settings: Option<Node>, out: &mut Vec<Piece>) {
        let Some(section) = settings.and_then(|p| child(p, "sectPr")) else {
            return;
        };
        let at = self.sections.iter().position(|s| s.id == section.id());
        let Some([here, next, ..]) = at.and_then(|n| self.sections.get(n..)) else {
            return;
        };
        // A list, say, goes on over any other.
        if here.single || next.single || here.split.is_some() || next.split.is_some() {
            out.push(Piece::Ends(here.single, here.split));
        }
        self.columns = next.split.unwrap_or(self.page_columns);
        if here.side != next.side {
            // A size of its own is turned from what it is.
            let own = matches!(self.size, PageSize::Custom(..)) && self.sections[0].side;
            out.push(Piece::Block(Block::Turn(next.side != own)));
        } else if !next.runs_on {
            out.push(Piece::Block(match (next.next, &next.count) {
                (NextPage::Any, None) => Block::PageBreak,
                (side, count) => Block::NewPage(side, count.clone()),
            }));
        }
    }

    /// The list a paragraph is in, and at which level.
    pub(super) fn list_of(
        &self,
        style: Option<&str>,
        settings: Option<Node>,
    ) -> Option<(String, usize)> {
        settings
            .and_then(list_of)
            .or_else(|| {
                let chain = self.styles.chain(style?);
                chain.into_iter().find_map(|s| s.list.clone())
            })
            // List 0 takes a paragraph out of the list its style is in.
            .filter(|(id, _)| id != "0")
    }

    /// Turns a paragraph's runs into the piece its style makes them.
    pub(super) fn place(
        &mut self,
        line: Line,
        role: Role,
        style: Option<&str>,
        settings: Option<Node>,
        out: &mut Vec<Piece>,
    ) {
        let Line {
            done: mut runs,
            mut bookmarks,
            caption,
            numbered,
            set_in,
            ..
        } = line;
        let empty = is_empty(&runs);
        if role == Role::Code {
            // Empty lines are part of code.
            out.push(Piece::Code(lines(&runs)));
            return;
        }
        if empty {
            // "Schedule 1" may be all that a heading says.
            if let Role::Heading(level) = role
                && let Some((id, at)) = self.list_of(style, settings)
                && self.is_schedule(&id, at, level)
                && let Some(number) = self.count_schedule(&id, at)
            {
                let label =
                    (!bookmarks.is_empty()).then(|| self.label(&number, Target::Place, &bookmarks));
                out.push(Piece::Block(Block::Heading {
                    level,
                    body: vec![Inline::Text(number)],
                    label,
                    unnumbered: true,
                }));
            }
            return;
        }

        let maths: Vec<&Inline> = runs
            .iter()
            .filter(|r| !matches!(r, Inline::Text(t) if t.trim().is_empty()))
            .collect();
        if maths.iter().all(|r| matches!(r, Inline::DisplayMath(_))) {
            for m in runs {
                if let Inline::DisplayMath(m) = m {
                    // The bookmarks are at the first of them.
                    let bookmarks = std::mem::take(&mut bookmarks);
                    let equation = self.equation(m, numbered, &bookmarks);
                    out.push(Piece::Block(equation));
                }
            }
            return;
        }
        if let Some(m) = equations::with_number(&runs) {
            let equation = self.equation(m, true, &bookmarks);
            out.push(Piece::Block(equation));
            return;
        }
        self.count_among_words(&runs);

        // A picture that the words go round is one of its own, before them.
        let floats = |r: &Inline| matches!(r, Inline::Picture(p) if p.side != Align::Auto);
        let heading = matches!(role, Role::Title | Role::Heading(_));
        if runs.iter().any(floats)
            && !only_pictures(&runs)
            && (heading || self.list_of(style, settings).is_none())
        {
            let (floating, rest) = runs.into_iter().partition(floats);
            runs = rest;
            out.push(Piece::Pictures {
                runs: floating,
                bookmarks: Vec::new(),
                set_in: false,
            });
        }

        match role {
            Role::Title | Role::Heading(_) => {
                // Headings are bold already.
                let mut body = without_mark(runs, Mark::Strong);
                // Zero is the title, until all the headings are known.
                let level = if let Role::Heading(l) = role { l } else { 0 };
                if plain(&body).chars().any(char::is_alphanumeric) {
                    let own = settings.and_then(|s| Look::read(None, Some(s)).align);
                    let align = own.or_else(|| self.styles.look(style?).align);
                    if level == 0 {
                        self.centred_title |= align == Some(Align::Centre);
                    } else {
                        let align = align.filter(|a| *a != Align::Left);
                        let same = self.heading_sides.entry(level).or_insert(align);
                        *same = same.filter(|_| *same == align);
                    }
                    if level == 1 {
                        let own = settings.and_then(|s| Look::read(None, Some(s)).lines);
                        let lines = own.or_else(|| self.styles.look(style?).lines);
                        let under = lines.is_some_and(|(_, under)| under);
                        self.ruled = Some(under && self.ruled != Some(false));
                    }
                }
                let label = (!bookmarks.is_empty())
                    .then(|| self.label(&plain(&body), Target::Place, &bookmarks));
                let list = self.list_of(style, settings);
                let form = list.as_ref().and_then(|(id, at)| {
                    let levels = self.numbering.lists.get(id)?;
                    Some(levels.get(*at)?.as_ref()?.1.kind)
                });
                if let Some((id, at)) = list.as_ref().filter(|_| form.is_some())
                    && self.is_schedule(id, *at, level)
                    && form != Some('A')
                    && let Some(mut number) = self.count_schedule(id, *at)
                {
                    if number.ends_with(char::is_alphanumeric) {
                        let named = number.starts_with(char::is_alphabetic);
                        number.push_str(if named { ":" } else { "." });
                    }
                    body.insert(0, Inline::Text(number + " "));
                    out.push(Piece::Block(Block::Heading {
                        level,
                        body,
                        label,
                        unnumbered: true,
                    }));
                    return;
                }
                if level == 1
                    && let Some(form) = form
                    && self.heads.replace(form).is_some_and(|b| b != 'A')
                    && form == 'A'
                {
                    out.push(Piece::Block(Block::Appendix));
                    self.appendix = true;
                }
                if let Some((id, at)) = list.as_ref().filter(|_| form.is_some()) {
                    self.count_heading(id, *at);
                }
                if let Some((id, at)) = list.filter(|_| form.is_some() && !self.appendix) {
                    let same = at + 1 == usize::from(level);
                    let heads = self.heads_in.get_or_insert_with(|| (id.clone(), 0));
                    match same && heads.0 == id {
                        true => heads.1 = heads.1.max(at + 1),
                        false => heads.0.clear(),
                    }
                }
                out.push(Piece::Block(Block::Heading {
                    level,
                    body,
                    label,
                    unnumbered: form.is_none(),
                }));
                return;
            }
            Role::Caption => {
                let (name, rest) = split_caption(&runs, caption);
                out.push(Piece::Caption {
                    name,
                    rest,
                    whole: runs,
                    bookmarks,
                });
                return;
            }
            _ => {}
        }

        // One in a cell or a form is more often an answer than a thing to do.
        let boxed = self.depth <= 3 && plain(&runs).matches(BOXES).count() == 1;
        let list = self.list_of(style, settings);
        let list = list.map(|(id, level)| {
            let clause = self.is_clause(&id, level);
            let number = self.count(&id, level);
            let number = number.map(|(n, form)| (n, form.clause(clause)));
            (number, id, level)
        });
        let numbered = matches!(list, Some((Some(_), ..)));
        let ticked = (boxed && !numbered).then(|| take_box(&mut runs)).flatten();
        if ticked.is_none() {
            cross_boxes(&mut runs);
        }
        if let Some((number, id, level)) = list {
            let of_list = self.numbering.box_at(&id, level);
            let ticked = ticked.or(of_list).filter(|_| !numbered);
            if !numbered && ticked.is_none() && level == 0 {
                let sign = self.numbering.texts.get(&id).and_then(|t| t.first());
                self.bullets
                    .extend(sign.and_then(|(s, _)| s.chars().next()));
            }
            let indent = settings
                .and_then(|s| Look::read(None, Some(s)).indent)
                .or_else(|| self.numbering.indents.get(&id)?.get(level).copied())
                .or_else(|| self.styles.look(style?).indent)
                .unwrap_or(0.0);
            if numbered && !bookmarks.is_empty() {
                let name = self.label(&plain(&runs), Target::Item, &bookmarks);
                named(&mut runs, name);
            }
            let under = last_line(&mut runs).map(pictures);
            let first = match only_pictures(&runs) {
                true => pictures(runs),
                false => Block::Paragraph(runs),
            };
            let mut blocks = vec![first];
            if let Some(done) = ticked {
                boxed_item(done, &mut blocks);
            }
            blocks.extend(under);
            out.push(Piece::Item {
                list: id,
                level,
                indent,
                number,
                blocks,
            });
            return;
        }
        if let Some(done) = ticked {
            let look = Look::read(None, settings).indent;
            let indent = look.or_else(|| self.styles.look(style?).indent);
            let indent = indent.unwrap_or(0.0);
            let mut blocks = vec![Block::Paragraph(runs)];
            boxed_item(done, &mut blocks);
            out.push(Piece::Item {
                // Which is under which, only where they stand can say.
                list: format!("boxes {indent:.1}"),
                level: 0,
                indent,
                number: None,
                blocks,
            });
            return;
        }

        if runs.iter().all(|r| {
            matches!(r, Inline::Picture(_)) || matches!(r, Inline::Text(t) if t.trim().is_empty())
        }) {
            let look = Look::read(None, settings);
            let look = look.over(style.map(|s| self.styles.look(s)).unwrap_or_default());
            let indent = look.indent;
            let side = look.align;
            for r in &mut runs {
                if let (Inline::Picture(p), Some(side)) = (r, side)
                    && p.side == Align::Auto
                {
                    p.side = side;
                }
            }
            out.push(Piece::Pictures {
                runs,
                bookmarks,
                set_in: indent.is_some_and(|i| i > SET_IN),
            });
            return;
        }

        let direct = Look::read(None, settings);
        let words = plain(&runs);
        if self.depth <= 3 && matches!(role, Role::Body | Role::Own(_)) {
            let normal = self.styles.normal.as_deref();
            let of = |s: Option<&str>| s.and_then(|s| self.styles.look(s).apart);
            let apart = direct.apart.or_else(|| of(style)).or_else(|| of(normal));
            let apart = apart.or(self.styles.apart).unwrap_or(1.0);
            self.apart.push((apart, words.chars().count()));
        }
        let words = letters::starts_from_right(&words);
        let paragraph = match role {
            Role::Quote => {
                out.push(Piece::Quote(Block::Paragraph(without_mark(
                    runs,
                    Mark::Emphasis,
                ))));
                return;
            }
            Role::Subtitle => Block::Paragraph(vec![Inline::Marked(Mark::Emphasis, runs)]),
            Role::Own(id) => match self.own_style(&id, false) {
                Some(name) => Block::Styled {
                    style: name,
                    body: runs,
                },
                None => Block::Paragraph(runs),
            },
            // A cell or a note is deeper.
            // Answers to tick are often set as a list would be.
            Role::Body if self.depth <= 3 && !plain(&runs).starts_with(['☐', '☑', '☒']) => {
                let under = style.map(|s| self.styles.look(s)).unwrap_or_default();
                let whole = direct.clone().over(under);
                let hangs = whole.hangs();
                let hung = hangs.unwrap_or_default();
                let left = whole.indent.unwrap_or(0.0) - hung;
                match settings.and_then(paragraph_box) {
                    Some(look) => Block::Styled {
                        style: self.box_style(look),
                        body: runs,
                    },
                    // All of its lines are further in then, as those of the
                    // one before are after its first.
                    None if hangs.is_some() && set_in => {
                        if bookmarks.is_empty()
                            && let Some(Piece::Block(Block::Styled { style, body })) =
                                out.last_mut()
                            && *style == self.hanging_style(hung, left)
                            && is_label(body)
                        {
                            body.push(Inline::LineBreak);
                            body.append(&mut runs);
                            return;
                        }
                        Block::Paragraph(runs)
                    }
                    None if hangs.is_some() => Block::Styled {
                        style: self.hanging_style(hung, left),
                        body: runs,
                    },
                    None => Block::Paragraph(runs),
                }
            }
            _ => Block::Paragraph(runs),
        };
        let styled = matches!(paragraph, Block::Styled { .. });
        let of_style = style.map(|s| self.styles.look(s)).unwrap_or_default();
        // Its own style's function sets the side already.
        let align = direct.align.or(of_style.align.filter(|_| !styled));
        let from_right = direct.from_right.or(of_style.from_right);
        let from_right = from_right.unwrap_or(self.styles.from_right);
        let align = self.side(align, from_right, words);
        let mut paragraph = paragraph;
        if self.next_line
            && matches!(align, None | Some(Align::Right | Align::Centre))
            && let Block::Paragraph(runs) = &mut paragraph
        {
            let (last, before) = match out.as_mut_slice() {
                [.., before, Piece::Block(last)] => (Some(last), Some(before)),
                [Piece::Block(last)] => (Some(last), None),
                _ => (None, None),
            };
            let room = matches!(before, Some(Piece::Block(Block::Space(_))));
            let side = match last {
                Some(Block::Aligned(side, _)) => Some(*side),
                _ => None,
            };
            if side == align
                && let Some(words) = goes_on(last, runs, room || self.depth > 3)
            {
                words.push(Inline::LineBreak);
                words.append(runs);
                return;
            }
        }
        let paragraph = match align {
            Some(side) => Block::Aligned(side, vec![paragraph]),
            None => paragraph,
        };
        let indent = direct
            .indent
            .or_else(|| style.and_then(|s| self.styles.look(s).indent))
            .unwrap_or(0.0);
        // The first of a chapter has its first line where the others start.
        let follows = matches!(out.last(), Some(Piece::Block(Block::Paragraph(_))));
        let last = match out.last() {
            Some(Piece::Columns(_, as_it_is)) => Some(as_it_is.as_ref()),
            last => last,
        };
        let after_item = match last {
            Some(Piece::Item { .. } | Piece::More(_)) => true,
            // A picture in an item, with words under it.
            Some(Piece::Pictures { set_in: true, .. }) => {
                let rest = out
                    .iter()
                    .rev()
                    .find(|p| !matches!(p, Piece::Pictures { .. }));
                matches!(rest, Some(Piece::Item { .. } | Piece::More(_)))
            }
            _ => false,
        };
        let more = after_item && indent > SET_IN && !styled;
        // A cell or a note is deeper.
        if self.depth <= 3
            && align.is_none()
            && let Block::Paragraph(runs) | Block::Styled { body: runs, .. } = &paragraph
        {
            let normal = self.styles.normal.as_ref();
            let normal = normal.and_then(|id| Some(&self.styles.by_id.get(id)?.look));
            let first = direct.first.or(of_style.first);
            let place = Place {
                left: indent,
                right: direct.ends.or(of_style.ends).unwrap_or(0.0),
                first: first.or(normal.and_then(|n| n.first)).unwrap_or(0.0),
            };
            let words = plain(runs);
            if !more && !styled && self.indents.is_quotation(&words, &place) {
                out.push(Piece::Quote(paragraph));
                return;
            }
            self.indents.add(&words, &place, follows);
        }
        if more {
            out.push(Piece::More(paragraph));
        } else {
            out.push(Piece::Block(paragraph));
        }
    }

    /// The next number in a list, or `None` for a bullet.
    pub(super) fn count(&mut self, id: &str, level: usize) -> Option<(u64, Form)> {
        let level = level.min(8);
        let levels = self.numbering.lists.get(id);
        let start = levels.and_then(|l| l.get(level)).cloned().flatten();
        let counts = self
            .counts
            .entry(id.to_string())
            .or_insert_with(|| vec![None; 9]);
        // A higher level starts those below it again.
        counts[level + 1..].fill(None);
        if start.is_none() && levels.is_some_and(|l| l.get(level).is_some()) {
            counts[level] = None;
            return None;
        }
        let (start, form) = start.unwrap_or((1, Form::default()));
        let next = counts[level].map_or(start, |n| n.saturating_add(1));
        counts[level] = Some(next);
        Some((next, form))
    }

    /// Pieces into blocks: neighbours become lists, code, quotes and
    /// figures.
    /// Has the picture or table in a section with one column run across those
    /// of the document, when nothing else is in the section.
    fn across(&mut self, blocks: &mut [Block]) {
        let mut blocks = blocks;
        if let [Block::Heading { level: 0, .. }, rest @ ..] = blocks {
            self.title_across = true;
            blocks = rest;
        }
        let breaks = |b: &&mut Block| {
            matches!(
                b,
                Block::PageBreak | Block::ColumnBreak | Block::NewPage(..) | Block::Turn(_)
            )
        };
        let mut all = blocks.iter_mut().filter(|b| !breaks(b));
        let (one, more) = (all.next(), all.next());
        let one = match one {
            Some(Block::Aligned(_, inside)) if inside.len() == 1 => inside.first_mut(),
            one => one,
        };
        match (one, more) {
            (None, _) => {}
            // One that floats has to fit on a page, or its last rows are lost.
            (Some(block), None) if rows(block) > ROWS_ACROSS => {
                self.notes.add(Kind::LongAcross, "");
            }
            (Some(Block::Figure { across, .. }), None) => *across = true,
            (Some(block @ (Block::Picture(_) | Block::Table(_))), None) => {
                *block = Block::Figure {
                    content: Box::new(std::mem::replace(block, Block::Rule)),
                    caption: None,
                    label: None,
                    kind: None,
                    across: true,
                };
            }
            _ => self.notes.add(Kind::Sections, ""),
        }
    }

    /// The pieces, with the pictures between two items of a list in the first
    /// of the two. Word counts on past them, and the next item would start a
    /// list of its own.
    fn in_items(&mut self, pieces: Vec<Piece>) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::new();
        let mut pieces = pieces.into_iter().peekable();
        // The lists that have an item in the row before.
        let mut lists: Vec<String> = Vec::new();
        while let Some(piece) = pieces.next() {
            match &piece {
                Piece::Item { list, .. } => lists.push(list.clone()),
                Piece::More(_) => {}
                Piece::Pictures { set_in, .. } | Piece::Table { set_in, .. }
                    if !lists.is_empty() =>
                {
                    let set_in = *set_in;
                    let is_table = matches!(piece, Piece::Table { .. });
                    let mut row = vec![piece];
                    while let Some(more) = pieces.next_if(|p| {
                        matches!(p, Piece::Pictures { .. }) && !is_table
                            || matches!(p, Piece::Caption { .. })
                    }) {
                        row.push(more);
                    }
                    let goes_on = matches!(
                        pieces.peek(),
                        Some(Piece::Item { list, level, number, .. })
                            if lists.contains(list)
                                && (*level > 0 || number.as_ref().is_some_and(|(n, _)| *n > 1))
                    );
                    if set_in || goes_on && !is_table {
                        out.extend(self.assemble(row).into_iter().map(Piece::More));
                    } else {
                        lists.clear();
                        out.extend(row);
                    }
                    continue;
                }
                _ => lists.clear(),
            }
            out.push(piece);
        }
        out
    }

    pub(super) fn assemble(&mut self, pieces: Vec<Piece>) -> Vec<Block> {
        let pieces = self.settle_columns(pieces);
        let pieces = self.in_items(pieces);
        let mut out: Vec<Block> = Vec::new();
        let mut above = captions_above(&pieces).into_iter();
        let mut pieces = pieces.into_iter().peekable();
        // The bookmarks on the last block, for the figure it may become.
        let mut on_last: Vec<String> = Vec::new();
        // Where the section begins.
        let mut section = 0;
        while let Some(piece) = pieces.next() {
            let on_before = std::mem::take(&mut on_last);
            match piece {
                Piece::Block(b) => out.push(b),
                Piece::Ends(single, split) => {
                    if single {
                        self.across(&mut out[section..]);
                    }
                    if let Some(columns) = split {
                        // What starts the section on a page comes before.
                        let starts = |b: &&Block| {
                            matches!(b, Block::PageBreak | Block::NewPage(..) | Block::Turn(_))
                        };
                        let before = out[section..].iter().take_while(starts).count();
                        let inside = out.split_off(section + before);
                        out.push(Block::Boxed(COLUMNS[columns - 2].into(), inside));
                    }
                    section = out.len();
                }
                Piece::More(b) => out.push(b),
                Piece::Columns(_, as_it_is) => out.extend(self.assemble(vec![*as_it_is])),
                Piece::Code(text) => {
                    let mut all = text;
                    while let Some(Piece::Code(_)) = pieces.peek() {
                        if let Some(Piece::Code(more)) = pieces.next() {
                            all.push('\n');
                            all.push_str(&more);
                        }
                    }
                    let text = all.trim_matches('\n').to_string();
                    if !text.trim().is_empty() {
                        out.push(Block::Code {
                            language: None,
                            text,
                        });
                    }
                }
                Piece::Quote(b) => {
                    let mut all = vec![b];
                    while let Some(Piece::Quote(_)) = pieces.peek() {
                        if let Some(Piece::Quote(more)) = pieces.next() {
                            all.push(more);
                        }
                    }
                    out.push(Block::Quote(all));
                }
                Piece::Pictures {
                    runs, bookmarks, ..
                } => {
                    out.push(pictures(runs));
                    on_last = bookmarks;
                }
                Piece::Table {
                    table, bookmarks, ..
                } => {
                    out.push(table);
                    on_last = bookmarks;
                }
                Piece::Caption {
                    name,
                    rest,
                    whole,
                    bookmarks,
                } => {
                    let takes = |b: &Block| {
                        matches!(b, Block::Picture(_) | Block::Table(_))
                            || matches!(b, Block::Paragraph(runs) if only_pictures(runs))
                    };
                    let before = out.last().is_some_and(takes);
                    let table_after = matches!(pieces.peek(), Some(Piece::Table { .. }));
                    let after =
                        table_after || matches!(pieces.peek(), Some(Piece::Pictures { .. }));
                    // Table captions go above, and everything else below,
                    // unless the document has them otherwise or only the
                    // other side has something.
                    let usual = || name.eq_ignore_ascii_case("table") && table_after;
                    let above = above.next().flatten().unwrap_or_else(usual);
                    let above = after && (!before || above);
                    // The bookmarks on what the caption is of.
                    let mut shown = Vec::new();
                    let content = if above {
                        let (content, on_it) = match pieces.next() {
                            Some(Piece::Table {
                                table,
                                bookmarks: on_it,
                                ..
                            }) => (Some(table), on_it),
                            Some(Piece::Pictures {
                                runs, bookmarks, ..
                            }) => (Some(pictures(runs)), bookmarks),
                            _ => (None, Vec::new()),
                        };
                        shown = on_it;
                        content
                    } else if before {
                        shown = on_before;
                        out.pop()
                    } else {
                        None
                    };
                    if let Some(Block::Table(_)) = content {
                        let all = self.captions_above.get_or_insert(above);
                        *all &= above;
                    }
                    match content {
                        Some(content) => {
                            let words = plain(&rest);
                            let kind = own_name(&name);
                            let mut label = (!bookmarks.is_empty())
                                .then(|| self.label(&words, Target::Figure, &bookmarks));
                            if !shown.is_empty() {
                                let target = Target::Shown(name);
                                match &label {
                                    Some(label) => self.point(&shown, label, &target),
                                    None => label = Some(self.label(&words, target, &shown)),
                                }
                            }
                            out.push(Block::Figure {
                                content: Box::new(content),
                                caption: Some(rest),
                                label,
                                kind,
                                across: false,
                            });
                        }
                        None => out.push(Block::Paragraph(vec![Inline::Marked(
                            Mark::Emphasis,
                            whole,
                        )])),
                    }
                }
                Piece::Item {
                    list: id,
                    level,
                    indent,
                    number,
                    blocks,
                } => {
                    let mut above = vec![(id, level, indent)];
                    let mut items = vec![(0, number, blocks)];
                    loop {
                        match pieces.peek() {
                            Some(Piece::Item { .. }) => {
                                if let Some(Piece::Item {
                                    list,
                                    level,
                                    indent,
                                    number,
                                    blocks,
                                }) = pieces.next()
                                {
                                    let depth = depth_of(&mut above, list, level, indent);
                                    items.push((depth, number, blocks));
                                }
                            }
                            Some(Piece::More(_)) => {
                                if let (Some(Piece::More(b)), Some(item)) =
                                    (pieces.next(), items.last_mut())
                                {
                                    item.2.push(b);
                                }
                            }
                            _ => break,
                        }
                    }
                    let mut items = items.into_iter().peekable();
                    while items.peek().is_some() {
                        out.push(list(&mut items, 0));
                    }
                }
            }
        }
        out
    }
}

pub(super) fn all<'a, 'b: 'a>(
    node: Node<'a, 'b>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'b>> {
    node.descendants()
        .filter(move |n| n.tag_name().name() == name)
}

/// Whether a list of figures or tables begins in the paragraph after `node`,
/// which is then its title.
fn lists_captions(node: Node) -> bool {
    let after = node.next_siblings().skip(1).find(Node::is_element);
    let field = after.filter(|n| n.tag_name().name() == "p").map(|n| {
        let words = all(n, "instrText").filter_map(|i| i.text());
        words.collect::<String>()
    });
    field.is_some_and(|f| f.trim_start().starts_with("TOC") && f.contains("\\c"))
}

/// The names of the bookmarks that start in `node`.
fn bookmarks_in<'a>(node: Node<'a, '_>) -> impl Iterator<Item = String> + 'a {
    all(node, "bookmarkStart").filter_map(|n| attr(n, "name").map(str::to_string))
}

/// The runs' text with their line breaks, for code.
pub(super) fn lines(runs: &[Inline]) -> String {
    runs.iter()
        .map(|r| match r {
            Inline::LineBreak => "\n".to_string(),
            other => plain(std::slice::from_ref(other)),
        })
        .collect()
}

pub(super) fn only_pictures(runs: &[Inline]) -> bool {
    runs.iter().any(|r| matches!(r, Inline::Picture(_)))
        && runs.iter().all(|r| match r {
            Inline::Picture(_) => true,
            Inline::Text(t) => t.trim().is_empty(),
            _ => false,
        })
}

pub(super) fn pictures(mut runs: Vec<Inline>) -> Block {
    runs.retain(|r| matches!(r, Inline::Picture(_)));
    match runs.as_slice() {
        [Inline::Picture(p)] => Block::Picture(p.clone()),
        _ => {
            let spaced: Vec<Inline> = runs
                .into_iter()
                .flat_map(|r| [r, Inline::Text(" ".into())])
                .collect();
            Block::Paragraph(spaced)
        }
    }
}

/// What stands between two parts of a paragraph.
fn broken_off(block: Block) -> Piece {
    match block {
        Block::Picture(chart) => Piece::Pictures {
            runs: vec![Inline::Picture(chart)],
            bookmarks: Vec::new(),
            set_in: false,
        },
        other => Piece::Block(other),
    }
}

/// Whether each caption is above what it is of, where its neighbours tell.
/// Of tables that follow one another, the last has its caption after it or
/// the first before it.
fn captions_above(pieces: &[Piece]) -> Vec<Option<bool>> {
    let name = |p: &Piece| match p {
        Piece::Caption { name, .. } => Some(name.to_lowercase()),
        _ => None,
    };
    let is_caption = |p: &Piece| matches!(p, Piece::Caption { .. });
    let in_row = |p: &Piece| {
        let has_one = matches!(p, Piece::Table { .. } | Piece::Pictures { .. });
        has_one || is_caption(p)
    };
    let mut out = Vec::new();
    // Rows where each caption is beside what one can be of.
    for row in pieces.chunk_by(|a, b| in_row(a) && in_row(b) && is_caption(a) != is_caption(b)) {
        let ends = [row.first(), row.last()].map(|p| p.is_some_and(is_caption));
        let above = match ends {
            [true, false] => Some(true),
            [false, true] => Some(false),
            _ => None,
        };
        out.extend(row.iter().filter_map(name).map(|name| (name, above)));
    }
    // A table with no caption among them leaves it to the others.
    let mut more: HashMap<&str, i64> = HashMap::new();
    for (name, above) in &out {
        *more.entry(name).or_default() += above.map_or(0, |above| if above { 1 } else { -1 });
    }
    let most = |name: &str| more.get(name).filter(|n| **n != 0).map(|n| *n > 0);
    out.iter().map(|(n, a)| a.or_else(|| most(n))).collect()
}

/// A caption's name, and the caption without its name and number. Word
/// writes "Figure " and then a field that counts; some people type it.
pub(super) fn split_caption(
    runs: &[Inline],
    field: Option<(String, usize)>,
) -> (String, Vec<Inline>) {
    let mut rest: Vec<Inline>;
    let name;
    if let Some((counted, taken)) = field {
        name = counted;
        rest = runs[taken.min(runs.len())..].to_vec();
    } else {
        let Some(Inline::Text(first)) = runs.first() else {
            return (String::new(), runs.to_vec());
        };
        let words = first.trim_start();
        let known = ["Figure", "Fig.", "Fig", "Table", "Chart"]
            .into_iter()
            .find(|n| {
                words
                    .get(..n.len())
                    .is_some_and(|w| w.eq_ignore_ascii_case(n))
            });
        let Some(known) = known else {
            return (String::new(), runs.to_vec());
        };
        let after = words[known.len()..].trim_start();
        let number = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .unwrap_or(after.len());
        if !after.starts_with(|c: char| c.is_ascii_digit()) {
            return (known.into(), runs.to_vec());
        }
        name = known.to_string();
        rest = runs.to_vec();
        rest[0] = Inline::Text(after[number..].to_string());
    }
    // What stands between the number and the words.
    if let Some(Inline::Text(t)) = rest.first_mut() {
        *t = t
            .trim_start_matches([':', '.', '-', '–', '—', '|', ' ', '\u{a0}'])
            .to_string();
    }
    (name, rest)
}

/// How deep an item nests under those above it, which it joins. In its own
/// list the level says; across lists only where each stands on the page.
pub(super) fn depth_of(
    above: &mut Vec<(String, usize, f64)>,
    list: String,
    level: usize,
    indent: f64,
) -> usize {
    let order = |top: &(String, usize, f64)| {
        if top.0 == list {
            level.cmp(&top.1)
        } else if (indent - top.2).abs() < 0.2 {
            std::cmp::Ordering::Equal
        } else {
            indent.total_cmp(&top.2)
        }
    };
    while above.len() > 1 && above.last().is_some_and(|top| order(top).is_lt()) {
        above.pop();
    }
    if above.last().is_some_and(|top| !order(top).is_gt()) {
        above.pop();
    }
    above.push((list, level, indent));
    above.len() - 1
}

type Item = (usize, Option<(u64, Form)>, Vec<Block>);
pub(super) type Items = std::iter::Peekable<std::vec::IntoIter<Item>>;

/// The list the next item starts. Deeper items after it nest in it; it
/// ends at a shallower one, or one of another kind.
pub(super) fn list(items: &mut Items, depth: usize) -> Block {
    let (level, first) = items.peek().map_or((0, None), |(l, n, _)| (*l, n.clone()));
    let mut out: Vec<Vec<Block>> = Vec::new();
    let mut last = None;
    while let Some((l, n, _)) = items.peek() {
        if *l > level && depth < MAX_DEPTH {
            let inner = list(items, depth + 1);
            match out.last_mut() {
                Some(item) => item.push(inner),
                None => out.push(vec![inner]),
            }
            continue;
        }
        let same = n.as_ref().map(|n| &n.1) == first.as_ref().map(|n| &n.1);
        let n = n.as_ref().map(|n| n.0);
        // A number that does not follow on starts another list.
        let follows = match (last, n) {
            (Some(Some(before)), Some(now)) => now == before + 1,
            _ => true,
        };
        if *l < level || !same || !follows {
            break;
        }
        let Some((_, _, blocks)) = items.next() else {
            break;
        };
        last = Some(n);
        out.push(blocks);
    }
    let (start, form) = first.unzip();
    Block::List {
        start,
        form: form.unwrap_or_default(),
        loose: false,
        items: out,
    }
}

/// The most rows a table that runs across the columns can have, as in the
/// editor.
const ROWS_ACROSS: usize = 30;

/// How many rows the table in `block` has, on its own or as a figure.
fn rows(block: &Block) -> usize {
    match block {
        Block::Table(t) => t.header.len() + t.rows.len(),
        Block::Figure { content, .. } => rows(content),
        _ => 0,
    }
}

/// Whether a paragraph or a table is to be on the same page as what comes
/// after it with all of its lines, as Quoin says it of what is kept together,
/// and whether that ends with it.
fn keeps(node: Node) -> (bool, bool) {
    let is = |p: Option<Node>, name: &str| {
        let settings = p.and_then(|p| child(p, "pPr"));
        settings.is_some_and(|s| child(s, name).is_some_and(is_on))
    };
    let (first, last) = match node.tag_name().name() {
        "p" => (Some(node), Some(node)),
        "tbl" => (all(node, "p").next(), all(node, "p").last()),
        _ => return (false, false),
    };
    let starts = is(first, "keepNext") && is(first, "keepLines");
    (starts, !is(last, "keepNext"))
}

/// How the box looks that `table` is, when it has one cell with a colour
/// behind it, or a line down its left side alone.
fn box_look(table: Node) -> Option<StyleLook> {
    let of = |node, name| elements(node).filter(move |n: &Node| n.tag_name().name() == name);
    let mut cells = of(table, "tr").flat_map(|row| of(row, "tc"));
    let cell = child(cells.next()?, "tcPr");
    if cells.next().is_some() {
        return None;
    }
    let settings = child(table, "tblPr");
    let fill = [cell, settings]
        .into_iter()
        .find_map(|p| child(p?, "shd").and_then(shade));
    let line = |names: [&str; 2]| {
        let own = cell.and_then(|p| child(p, "tcBorders"));
        let all = settings.and_then(|p| child(p, "tblBorders"));
        let of = |lines: Node<'_, '_>| names.iter().find_map(|n| line_of(lines, n));
        own.and_then(of).or_else(|| all.and_then(of)).flatten()
    };
    let around = [["top"; 2], ["bottom"; 2], ["right", "end"]];
    let bar =
        line(["left", "start"]).filter(|_| around.into_iter().all(|side| line(side).is_none()));
    if fill.is_none() && bar.is_none() {
        return None;
    }
    let fill = fill.map(|[r, g, b]| format!("{r:02x}{g:02x}{b:02x}"));
    let mut look = look(fill.as_deref(), bar.as_deref());
    let indent = settings.and_then(|p| child(p, "tblInd"));
    look.indent = indent
        .and_then(|n| attr(n, "w"))
        .and_then(|w| w.parse::<f64>().ok())
        .map(|twips| (twips / 1440.0 * 2.54 * 100.0).round() / 100.0)
        .filter(|cm| (0.3..=8.0).contains(cm));
    Some(look)
}

/// The same for a paragraph that has a colour behind it, lines all round it,
/// or one down its left side alone, whatever its style.
fn paragraph_box(settings: Node) -> Option<StyleLook> {
    let fill = child(settings, "shd").and_then(shade);
    let lines = child(settings, "pBdr");
    let line = |name| lines.and_then(|l| line_of(l, name)).flatten();
    let [top, right, bottom, left] = ["top", "right", "bottom", "left"].map(line);
    let sides = [&top, &right, &bottom].map(Option::is_some);
    let round = sides == [true; 3] && left.is_some();
    let bar = left.filter(|_| sides == [false; 3]);
    let fill = fill.map(|[r, g, b]| format!("{r:02x}{g:02x}{b:02x}"));
    (round || fill.is_some() || bar.is_some()).then(|| look(fill.as_deref(), bar.as_deref()))
}

/// What is said of the line called `name` in `lines`: its colour, or that
/// there is none.
fn line_of(lines: Node, name: &str) -> Option<Option<String>> {
    let line = child(lines, name)?;
    if matches!(attr(line, "val"), None | Some("nil" | "none")) {
        return Some(None);
    }
    let colour = attr(line, "color").filter(|c| c.len() == 6 && is_hex(c));
    Some(Some(colour.unwrap_or("000000").to_string()))
}

pub(super) fn is_hex(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What is in `table`, drawn as `node`, when it is no table but a box: one
/// cell with no lines round it, or with a heading in it, which belongs with
/// the other headings.
fn unboxed(table: Block, node: Node) -> Result<Vec<Block>, Block> {
    let Block::Table(mut t) = table else {
        return Err(table);
    };
    let one = t.header.is_empty() && matches!(&t.rows[..], [row] if row.len() == 1);
    let headed = || {
        let heads = |b: &Block| matches!(b, Block::Heading { .. });
        t.rows[0][0].blocks.iter().any(heads)
    };
    if one && (!is_lined(node) || headed()) {
        return Ok(std::mem::take(&mut t.rows[0][0].blocks));
    }
    Err(Block::Table(t))
}

/// Whether a table of one cell has lines round it, or may have them from its
/// style.
fn is_lined(table: Node) -> bool {
    let settings = child(table, "tblPr");
    let borders = settings.and_then(|p| child(p, "tblBorders"));
    let cell = all(table, "tcBorders").next();
    let lines = borders.into_iter().chain(cell).flat_map(elements);
    let drawn = |n: Node| !matches!(attr(n, "val"), None | Some("nil" | "none"));
    settings.is_some_and(|p| child(p, "tblStyle").is_some()) || lines.into_iter().any(drawn)
}

/// How high `table` is, in centimetres, when it is one empty cell with room
/// for an answer.
fn answer_box(table: &Block) -> Option<f64> {
    let Block::Table(t) = table else {
        return None;
    };
    let mut cells = t.header.iter().chain(&t.rows).flatten();
    match (&cells.next()?.blocks[..], cells.next()) {
        ([Block::Space(Space::High(high))], None) => {
            quoin_source::BOX_HIGH.contains(high).then_some(*high)
        }
        _ => None,
    }
}

/// Whether a table has nothing in it.
fn is_blank(table: &Block) -> bool {
    let Block::Table(t) = table else {
        return false;
    };
    let mut cells = t.header.iter().chain(&t.rows).flatten();
    // Space only holds a row open.
    cells.all(|c| c.blocks.iter().all(|b| matches!(b, Block::Space(_))))
}

/// The pictures on the last line of `runs`, when only they are there. They
/// stand under the words, and not in them.
fn last_line(runs: &mut Vec<Inline>) -> Option<Vec<Inline>> {
    let end = runs.iter().rposition(|r| matches!(r, Inline::LineBreak))?;
    if is_empty(&runs[..end]) || !only_pictures(&runs[end + 1..]) {
        return None;
    }
    let pictures = runs.split_off(end + 1);
    while runs
        .last()
        .is_some_and(|r| is_empty(std::slice::from_ref(r)))
    {
        runs.pop();
    }
    Some(pictures)
}

/// The empty space that an empty paragraph is there for: a line that is
/// high, as Quoin writes it, or the last of several paragraphs in a row.
/// Fewer only stand between paragraphs, which have their own space.
fn space_of(node: Node) -> Option<Space> {
    const SOME: usize = 4;
    // So many are there to get to the next page.
    const MANY: usize = 25;
    let holds = |n: Node| {
        const NOTHING: [&str; 9] = [
            "p",
            "pPr",
            "rPr",
            "r",
            "proofErr",
            "bookmarkStart",
            "bookmarkEnd",
            "t",
            "lastRenderedPageBreak",
        ];
        let settings = |n: Node| n.ancestors().any(|a| a.tag_name().name() == "pPr");
        n.descendants().filter(Node::is_element).any(|n| {
            let name = n.tag_name().name();
            name == "sectPr"
                || !settings(n)
                    && (!NOTHING.contains(&name) || n.text().is_some_and(|t| !t.trim().is_empty()))
        })
    };
    let empty = |n: &Node| n.tag_name().name() == "p" && !holds(*n);
    if !empty(&node) || node.parent_element()?.tag_name().name() != "body" {
        return None;
    }
    let spacing = child(node, "pPr").and_then(|p| child(p, "spacing"));
    let exact = spacing.filter(|s| attr(*s, "lineRule") == Some("exact"));
    if let Some(high) = exact.and_then(|s| twips(s, "line")) {
        // One of 12 points stands under a letterhead.
        return (high > 0.43).then_some(Space::High(high));
    }
    let next = node.next_siblings().skip(1).find(Node::is_element);
    if next.is_some_and(|n| empty(&n)) {
        return None;
    }
    let before = node.prev_siblings().filter(Node::is_element);
    let lines = before.take_while(empty).count();
    // Room for a name to be signed is between two short lines.
    let mut upper = node.prev_siblings().filter(Node::is_element);
    let upper = upper.find(|n| !empty(n));
    let short = |n: Option<Node>| n.is_some_and(|n| is_line(n) || is_name(n));
    let signed = lines > 2 && short(upper) && short(next)
        || lines == 2 && next.is_some() && upper.is_some_and(is_close);
    (signed && lines <= MANY || (SOME..=MANY).contains(&lines)).then_some(Space::Lines(lines))
}

/// Whether `runs` start with words and a tab, as "Present:" has names after
/// it, and with no number.
fn is_label(runs: &[Inline]) -> bool {
    let tab = runs.iter().position(|r| *r == Inline::Tab);
    tab.is_some_and(|at| {
        let words = plain(&runs[..at]);
        words.chars().filter(|c| c.is_alphabetic()).count() > 2
    })
}

/// Whether `runs` print nothing.
fn is_empty(runs: &[Inline]) -> bool {
    runs.iter().all(|r| match r {
        Inline::Text(t) => t.trim().is_empty(),
        Inline::LineBreak => true,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_are_on_the_side_their_neighbours_say() {
        let sides = |row: &str| {
            let pieces: Vec<Piece> = row
                .chars()
                .map(|c| match c {
                    'T' => Piece::Table {
                        table: Block::Rule,
                        bookmarks: Vec::new(),
                        set_in: false,
                    },
                    'P' => Piece::Pictures {
                        runs: Vec::new(),
                        bookmarks: Vec::new(),
                        set_in: false,
                    },
                    't' | 'f' => Piece::Caption {
                        name: c.to_string(),
                        rest: Vec::new(),
                        whole: Vec::new(),
                        bookmarks: Vec::new(),
                    },
                    _ => Piece::Block(Block::Rule),
                })
                .collect();
            let sign = |a: &Option<bool>| match a {
                Some(true) => '^',
                Some(false) => 'v',
                None => '?',
            };
            captions_above(&pieces).iter().map(sign).collect::<String>()
        };
        assert_eq!(sides("tTtT"), "^^");
        assert_eq!(sides("TtTt"), "vv");
        assert_eq!(sides("PftT"), "v^");
        // One with no caption goes by the others of its kind.
        assert_eq!(sides("TtT"), "?");
        assert_eq!(sides("TtT.tT.Pf.Pf"), "^^vv");
        assert_eq!(sides(".t."), "?");
    }
}
