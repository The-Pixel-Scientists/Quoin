// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written but cannot be read on the pages (issue #359): rows of a
//! table drawn on top of each other at the foot of a page, and words past
//! the edge of the paper. Typst says nothing of either.
//!
//! It reads the pages as they are drawn, so it knows of what a template or
//! a package does too.

use std::collections::{BTreeMap, HashSet};
use std::ops::ControlFlow;

use serde::Serialize;
use typst::foundations::{NativeElement, Smart, StyleChain};
use typst::introspection::{Introspector, Location, Tag};
use typst::layout::{Abs, Frame, FrameItem, Point, Size, Transform};
use typst::model::{FigureElem, TableCell, TableElem};
use typst::pdf::ArtifactElem;
use typst::syntax::{Span, VirtualRoot};
use typst::text::TextItem;
use typst::{World, WorldExt};
use typst_layout::PagedDocument;

use crate::{Diagnostic, Level, QuoinWorld, file_name, project_file};

/// What a person can have Quoin do about a problem.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Fix {
    /// Let long tables in figures go on over the pages.
    LongTables,
    /// Put back the list of sources, read from this file.
    Sources(String),
    /// Point it at something else, which is for the person to choose.
    Pointer,
    /// Get the font Aptos from Microsoft, whose page for it only Quoin's shell
    /// has the address of.
    Aptos,
}

/// As many places as are told of.
const MOST: usize = 20;

/// How far past the edge of the paper words may stand and still be read, in
/// points. The room a font leaves beside a letter is not ink.
const EDGE: f64 = 2.0;

/// Rows this close, in points, are on top of each other.
const CLOSE: f64 = 1.0;

/// What is lost on the pages of `document`, as warnings.
pub(crate) fn lost(document: &PagedDocument, world: &QuoinWorld) -> Vec<Diagnostic> {
    let mut walk = Walk::default();
    for (page, drawn) in document.pages().iter().enumerate() {
        walk.page = page;
        walk.size = drawn.frame.size();
        walk.frame(&drawn.frame, Transform::identity());
        walk.end_of_page();
    }
    let mut out = Vec::new();
    for (table, rows) in &walk.tables {
        out.push(of_table(document, world, *table, *rows));
    }
    for (page, side, span) in &walk.past {
        let mut warning = warning(
            world,
            *span,
            format!("Words run off the {} of page {}.", side.name(), page + 1),
        );
        warning.hints.push(side.hint().into());
        out.push(warning);
    }
    out.truncate(MOST);
    out
}

fn warning(world: &QuoinWorld, span: Span, message: String) -> Diagnostic {
    // What a package writes is not for the person to go to.
    let id = span.id();
    let id = id.filter(|id| matches!(id.root(), VirtualRoot::Project));
    let range = id.and_then(|_| world.range(span));
    Diagnostic {
        severity: Level::Warning,
        message,
        file: id.map(file_name),
        range: range.map(|r| (r.start, r.end)),
        hints: Vec::new(),
        package: None,
        fix: None,
    }
}

/// The table at `span` that has `rows` on top of each other.
fn of_table(document: &PagedDocument, world: &QuoinWorld, span: Span, rows: usize) -> Diagnostic {
    let mut warning = warning(
        world,
        span,
        format!(
            "The last {rows} rows of this table are on top of each other at the foot of the page."
        ),
    );
    let floats = document
        .introspector()
        .query(&FigureElem::ELEM.select())
        .iter()
        .filter_map(|c| c.to_packed::<FigureElem>().cloned())
        .find(|figure| {
            let mut is_it = |inside: typst::foundations::Content| match inside.span() == span {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            };
            figure.body.traverse(&mut is_it).is_break()
        })
        .map(|figure| figure.placement.get(StyleChain::default()).is_some());
    match floats {
        Some(false) if !goes_on(world) => warning.fix = Some(Fix::LongTables),
        Some(true) => warning.hints.push(
            "It is set to go to the top or the foot of a page, or across all the columns, so it has to fit on one page. Turn that off, or share its rows between two tables.".into(),
        ),
        _ => warning.hints.push(
            "It is in something that has to stay on one page. Take it out of that, or share its rows between two tables.".into(),
        ),
    }
    warning
}

/// Whether the document lets long tables go on already, by itself or by its
/// template. One that does not is in something else that stays whole.
fn goes_on(world: &QuoinWorld) -> bool {
    let kit = project_file("template/kit.typ").ok();
    [Some(world.main()), kit]
        .into_iter()
        .flatten()
        .filter_map(|id| world.source(id).ok())
        .any(|s| {
            s.text()
                .contains("show figure.where(kind: table): it => context")
        })
}

/// A side of the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Edge {
    Left,
    Right,
    Top,
    Foot,
}

impl Edge {
    fn name(self) -> &'static str {
        match self {
            Edge::Left => "left-hand side",
            Edge::Right => "right-hand side",
            Edge::Top => "top",
            Edge::Foot => "foot",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Edge::Left | Edge::Right => {
                "A table with many columns can have a page on its side, or narrower columns. A long line of code or maths can be broken in two."
            }
            Edge::Top | Edge::Foot => {
                "Something here is longer than the page and has to stay on one. Break it in two."
            }
        }
    }
}

/// An element that is open.
struct Open {
    at: Location,
    kind: Kind,
}

enum Kind {
    Table(Span),
    /// The row and the column of a cell that is in one row alone.
    Cell(Option<(usize, usize)>),
    /// Such as a page's header, or a mark behind the words.
    Decoration,
}

/// Where the first line of a cell is, by its table and place in it.
type Lines = BTreeMap<(usize, usize, usize), f64>;

#[derive(Default)]
struct Walk {
    open: Vec<Open>,
    page: usize,
    size: Size,
    /// On this page, by the number of the table in `found`.
    lines: Lines,
    found: Vec<Span>,
    /// How many rows of each table are lost.
    tables: Vec<(Span, usize)>,
    past: Vec<(usize, Edge, Span)>,
    said: HashSet<(usize, Edge)>,
}

impl Walk {
    fn frame(&mut self, frame: &Frame, by: Transform) {
        for (at, item) in frame.items() {
            match item {
                // What a frame on the page cuts off is said where the frame is.
                FrameItem::Group(group) if group.clip.is_some() => {}
                FrameItem::Group(group) => {
                    let there = by
                        .pre_concat(Transform::translate(at.x, at.y))
                        .pre_concat(group.transform);
                    self.frame(&group.frame, there);
                }
                FrameItem::Text(text) => self.text(text, *at, by),
                FrameItem::Tag(Tag::Start(content, _)) => {
                    let Some(at) = content.location() else {
                        continue;
                    };
                    let kind = if content.is::<TableElem>() {
                        Kind::Table(content.span())
                    } else if let Some(cell) = content.to_packed::<TableCell>() {
                        let styles = StyleChain::default();
                        let place = match (cell.y.get(styles), cell.x.get(styles)) {
                            (Smart::Custom(y), Smart::Custom(x)) => Some((y, x)),
                            _ => None,
                        };
                        let one = cell.rowspan.get(styles).get() == 1;
                        Kind::Cell(place.filter(|_| one))
                    } else if content.is::<ArtifactElem>() {
                        Kind::Decoration
                    } else {
                        continue;
                    };
                    self.open.push(Open { at, kind });
                }
                FrameItem::Tag(Tag::End(at, ..)) => {
                    if let Some(n) = self.open.iter().rposition(|o| o.at == *at) {
                        self.open.remove(n);
                    }
                }
                _ => {}
            }
        }
    }

    fn text(&mut self, text: &TextItem, at: Point, by: Transform) {
        let span = text.glyphs.first().map_or(Span::detached(), |g| g.span.0);
        let start = at.transform(by);
        let end = Point::new(at.x + text.width(), at.y).transform(by);
        if self.open.iter().any(|o| matches!(o.kind, Kind::Decoration)) {
            return;
        }
        if let Some((n, place)) = self.cell() {
            let line = self.lines.entry((n, place.1, place.0)).or_insert(f64::MAX);
            *line = line.min(start.y.to_pt());
        }
        let edge = Abs::pt(EDGE);
        let (left, right) = (start.x.min(end.x), start.x.max(end.x));
        let (top, foot) = (start.y.min(end.y), start.y.max(end.y));
        let side = if right > self.size.x + edge {
            Edge::Right
        } else if left < -edge {
            Edge::Left
        } else if foot > self.size.y + edge {
            Edge::Foot
        } else if top < -edge {
            Edge::Top
        } else {
            return;
        };
        if self.said.insert((self.page, side)) {
            self.past.push((self.page, side, span));
        }
    }

    /// The table and the place in it that words are in now.
    fn cell(&mut self) -> Option<(usize, (usize, usize))> {
        let within = self.open.iter().rev();
        let mut inner = within.filter(|o| !matches!(o.kind, Kind::Decoration));
        let Kind::Cell(Some(place)) = inner.next()?.kind else {
            return None;
        };
        let Kind::Table(span) = inner.next()?.kind else {
            return None;
        };
        let n = self.found.iter().position(|s| *s == span);
        let n = n.unwrap_or_else(|| {
            self.found.push(span);
            self.found.len() - 1
        });
        Some((n, place))
    }

    /// Counts the rows of each table that are on top of another.
    fn end_of_page(&mut self) {
        let lines = std::mem::take(&mut self.lines);
        let mut rows: BTreeMap<usize, HashSet<usize>> = BTreeMap::new();
        let mut before: Option<((usize, usize, usize), f64)> = None;
        for (place, line) in lines {
            if let Some((was, over)) = before
                && (was.0, was.1) == (place.0, place.1)
                && (line - over).abs() < CLOSE
            {
                rows.entry(place.0).or_default().extend([was.2, place.2]);
            }
            before = Some((place, line));
        }
        for (table, rows) in rows {
            self.tables.push((self.found[table], rows.len()));
        }
    }
}
