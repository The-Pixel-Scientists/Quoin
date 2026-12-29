// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a template draws along its pages, for Word (issue #357): a header, a
//! footer, a letterhead. Only the pages know what a template makes of them,
//! so it is read off those: the words by line, with where they stand, and
//! everything else as pictures.

use quoin_source::Running;
use typst::diag::FileResult;
use typst::foundations::{Bytes, Datetime, Duration, StyleChain};
use typst::introspection::{Location, Tag};
use typst::layout::{Abs, Frame, FrameItem, Point, Size, Transform};
use typst::pdf::{ArtifactElem, ArtifactKind};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook, FontStyle, TextItem};
use typst::utils::LazyHash;
use typst::visualize::Paint;
use typst::{Library, World};
use typst_layout::{Page, PagedDocument};

use crate::drawn::{self, Picture};
use crate::front;

/// What runs along the pages of a document.
pub(crate) struct Letterhead {
    pub(crate) rest: Sheet,
    /// The first page and the ones with an even number, where they are not as
    /// the rest.
    pub(crate) first: Option<Sheet>,
    pub(crate) even: Option<Sheet>,
}

/// What runs along one page.
#[derive(Clone)]
pub(crate) struct Sheet {
    pub(crate) height: f64,
    /// The header and the footer.
    pub(crate) edges: [Vec<Line>; 2],
    /// Everything that is not words, and where on the page it starts.
    pub(crate) drawings: Vec<(f64, f64, Picture)>,
    /// What tells one drawing from another.
    known: Vec<u128>,
}

/// Words on a line, in points from the top left of the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) base: f64,
    /// The highest of its letters.
    pub(crate) size: f64,
    /// Those that stand apart from each other.
    pub(crate) parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub(crate) start: f64,
    pub(crate) end: f64,
    pub(crate) runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub(crate) words: Vec<Words>,
    pub(crate) font: String,
    pub(crate) size: f64,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    /// Six digits, unless it is black.
    pub(crate) colour: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Words {
    Text(String),
    /// The number of the page, and Word's name for how it is written.
    Page(&'static str),
    /// How many pages there are.
    Pages,
}

/// How many pages are added to see what the next ones would have: enough for
/// a first page, and two each with odd and even numbers.
const MORE: usize = 5;

/// What the template of `world`'s document draws along its pages. `None`
/// where that is no more than `running` says: the document's own settings,
/// or a page number.
pub(crate) fn of(
    world: &dyn World,
    drawn: Option<&PagedDocument>,
    running: &Running,
    template: bool,
) -> Option<Letterhead> {
    let drawn = drawn?;
    let by_hand = running.header_by_hand || running.footer_by_hand || running.frame_by_hand;
    if !(template || by_hand) {
        return None;
    }
    let own = |page: &Page| {
        let mut sheet = Sheet::of(page);
        sheet.number(&Numbers::of(page, drawn.pages().len()), None);
        let runs = sheet.edges.iter().flatten().flat_map(Line::runs);
        let letters = |w: &Words| match w {
            Words::Text(text) => text.chars().any(char::is_alphanumeric),
            _ => false,
        };
        // One in the middle of the foot is where Word has it anyway.
        let up = |l: &Line| {
            l.runs()
                .any(|r| r.words.iter().any(|w| matches!(w, Words::Page(_))))
        };
        let moved = template && sheet.edges[0].iter().any(up);
        !sheet.drawings.is_empty() || moved || runs.flat_map(|r| &r.words).any(letters)
    };
    let pages = drawn.pages();
    // Where the first few have none, no more will.
    if !pages.iter().take(4).any(own) {
        return None;
    }
    let longer = More::of(world);
    let longer = typst::compile::<PagedDocument>(&longer).output.ok();
    let pages = longer.as_ref().map_or(pages, |d| d.pages());
    let total = pages.len();
    // A page and the one it is held against.
    let sheet = |n: usize, other: usize| {
        let page = pages.get(n.checked_sub(1)?)?;
        let mut sheet = Sheet::of(page);
        let other = other.checked_sub(1).and_then(|n| pages.get(n));
        let other = other.filter(|o| o.number != page.number);
        let other = other.map(|page| (Sheet::of(page), Numbers::of(page, total)));
        let other = other.as_ref().map(|(sheet, numbers)| (sheet, numbers));
        sheet.number(&Numbers::of(page, total), other);
        Some(sheet)
    };
    // The last two of a kind, which are the empty ones that were added.
    let rest = (3..=total).rev().find(|n| n % 2 == 1);
    let even = (2..=total).rev().find(|n| n % 2 == 0);
    let first = sheet(1, rest.or(even).unwrap_or(0))?;
    let before = |n: usize| sheet(n, n.saturating_sub(2));
    let rest = rest.or(even).and_then(before).unwrap_or(first.clone());
    let even = even.and_then(before).filter(|s| !s.is_as(&rest));
    let first = (!first.is_as(&rest)).then_some(first);
    Some(Letterhead { rest, first, even })
}

impl Letterhead {
    /// Every font in it.
    pub(crate) fn fonts(&self) -> Vec<String> {
        let sheets = [Some(&self.rest), self.first.as_ref(), self.even.as_ref()];
        let lines = sheets
            .into_iter()
            .flatten()
            .flat_map(|s| s.edges.iter().flatten());
        let runs = lines.flat_map(|l| &l.parts).flat_map(|p| &p.runs);
        runs.map(|r| r.font.clone()).collect()
    }
}

impl Sheet {
    fn of(page: &Page) -> Self {
        let mut found = Found::default();
        found.frame(&page.frame, Point::zero());
        let edges = [found.header, found.footer].map(lines);
        let mut drawings = Vec::new();
        let mut known = Vec::new();
        let edge = drawn::EDGE;
        for (min, max, items) in together(found.items) {
            let mut frame = Frame::soft((max - min).to_size());
            for (at, item) in items {
                frame.push(at - min, item);
            }
            known.push(typst::utils::hash128(&(min, &frame)));
            if let Some(picture) = drawn::drawing(&frame) {
                drawings.push((min.x.to_pt() - edge, min.y.to_pt() - edge, picture));
            }
        }
        Self {
            height: page.frame.height().to_pt(),
            edges,
            drawings,
            known,
        }
    }

    /// Finds the number of the page in its words.
    fn number(&mut self, numbers: &Numbers, other: Option<(&Self, &Numbers)>) {
        for (n, edge) in self.edges.iter_mut().enumerate() {
            for line in edge {
                let same = other.and_then(|(sheet, theirs)| {
                    let near = |l: &&Line| (l.base - line.base).abs() < 0.5;
                    Some((sheet.edges[n].iter().find(near)?, theirs))
                });
                line.number(numbers, same);
            }
        }
    }

    /// Whether it is no other than `rest`, but for its number.
    fn is_as(&self, rest: &Self) -> bool {
        // Digits are not all as wide as each other.
        let close = |a: f64, b: f64| (a - b).abs() < 8.0;
        let part = |(a, b): (&Part, &Part)| {
            a.runs == b.runs && close(a.start, b.start) && close(a.end, b.end)
        };
        let line = |(a, b): (&Line, &Line)| {
            (a.base - b.base).abs() < 0.5
                && a.parts.len() == b.parts.len()
                && a.parts.iter().zip(&b.parts).all(part)
        };
        let edge =
            |(a, b): (&Vec<Line>, &Vec<Line>)| a.len() == b.len() && a.iter().zip(b).all(line);
        self.known == rest.known && self.edges.iter().zip(&rest.edges).all(edge)
    }
}

/// How the number of a page and of all of them would be written.
struct Numbers {
    page: Vec<(String, &'static str)>,
    total: String,
}

impl Numbers {
    fn of(page: &Page, total: usize) -> Self {
        let n = page.number;
        let roman = roman(n);
        Self {
            page: vec![
                (n.to_string(), "Arabic"),
                (roman.to_uppercase(), "ROMAN"),
                (roman, "roman"),
            ],
            total: total.to_string(),
        }
    }

    fn way(&self, token: &str) -> Option<&'static str> {
        let found = self.page.iter().find(|(n, _)| n == token);
        found.map(|(_, way)| *way)
    }
}

/// Whole words and numbers, and what is between them.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let word = first.is_alphanumeric();
        let end = rest.find(|c: char| c.is_alphanumeric() != word);
        let (token, next) = rest.split_at(end.unwrap_or(rest.len()));
        out.push(token);
        rest = next;
    }
    out
}

impl Line {
    pub(crate) fn runs(&self) -> impl Iterator<Item = &Run> {
        self.parts.iter().flat_map(|p| &p.runs)
    }

    /// The words of its `n`th run, as they are on the page.
    fn text(&self, n: usize) -> Option<&str> {
        match &self.runs().nth(n)?.words[..] {
            [Words::Text(text)] => Some(text),
            _ => None,
        }
    }

    /// Tells the page's number from other words, such as the number of a
    /// house. `other` is the same line on another page, whose number is not
    /// the same.
    fn number(&mut self, numbers: &Numbers, other: Option<(&Line, &Numbers)>) {
        // With no other to go by, a line with little else on it, and not a
        // number that something is counted with.
        let texts = self.runs().filter_map(|r| match &r.words[..] {
            [Words::Text(text)] => Some(tokens(text)),
            _ => None,
        });
        let words: Vec<&str> = texts.flatten().filter(|t| is_word(t)).collect();
        let ours = |t: &&&str| numbers.way(t).is_some() || **t == numbers.total;
        let count = words.iter().filter(ours).count();
        let first = words.first().is_some_and(|t| numbers.way(t).is_some());
        let few = words.len() - count <= 2 && (!first || count > 1 || words.len() == 1);
        let mut numbered = false;
        for (n, run) in self.parts.iter_mut().flat_map(|p| &mut p.runs).enumerate() {
            let [Words::Text(text)] = &run.words[..] else {
                continue;
            };
            let there = other.map(|(line, _)| line.text(n).map_or(Vec::new(), tokens));
            let mut out = Vec::new();
            let mut plain = String::new();
            for (at, token) in tokens(text).into_iter().enumerate() {
                let way = numbers.way(token).filter(|way| match (&there, other) {
                    (Some(there), Some((_, theirs))) => {
                        there.get(at).and_then(|t| theirs.way(t)) == Some(*way)
                    }
                    _ => few,
                });
                let number = match way {
                    Some(way) if !numbered => Some(Words::Page(way)),
                    _ if numbered && token == numbers.total => Some(Words::Pages),
                    _ => None,
                };
                let Some(number) = number else {
                    plain.push_str(token);
                    continue;
                };
                numbered = true;
                if !plain.is_empty() {
                    out.push(Words::Text(std::mem::take(&mut plain)));
                }
                out.push(number);
            }
            if !plain.is_empty() {
                out.push(Words::Text(plain));
            }
            run.words = out;
        }
    }
}

fn is_word(token: &str) -> bool {
    token.starts_with(char::is_alphanumeric)
}

fn roman(mut n: u64) -> String {
    const VALUES: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    // Nobody has this many pages before the first.
    n = n.min(4000);
    for (value, letters) in VALUES {
        while n >= value {
            out.push_str(letters);
            n -= value;
        }
    }
    out
}

/// What there is along a page, and where.
#[derive(Default)]
struct Found {
    open: Vec<(Location, Option<ArtifactKind>)>,
    header: Vec<(Point, TextItem)>,
    footer: Vec<(Point, TextItem)>,
    items: Vec<(Point, FrameItem)>,
}

impl Found {
    fn within(&self) -> Option<ArtifactKind> {
        let kinds = self.open.iter().rev().filter_map(|(_, kind)| *kind);
        let edge = |k: &ArtifactKind| {
            matches!(
                k,
                ArtifactKind::Header | ArtifactKind::Footer | ArtifactKind::Background
            )
        };
        kinds.into_iter().find(edge)
    }

    fn frame(&mut self, frame: &Frame, from: Point) {
        for (at, item) in frame.items() {
            let at = from + *at;
            match item {
                FrameItem::Tag(Tag::Start(content, _)) => {
                    let Some(place) = content.location() else {
                        continue;
                    };
                    let artifact = content.to_packed::<ArtifactElem>();
                    let kind = artifact.map(|a| a.kind.get(StyleChain::default()));
                    self.open.push((place, kind));
                }
                FrameItem::Tag(Tag::End(place, ..)) => self.open.retain(|(o, _)| o != place),
                FrameItem::Group(group) => {
                    let moved = Transform::translate(group.transform.tx, group.transform.ty);
                    // A turned one, or one cut to a shape, is drawn whole.
                    let plain = group.transform == moved && group.clip.is_none();
                    if plain || self.within().is_none() {
                        self.frame(&group.frame, at + Point::new(moved.tx, moved.ty));
                    } else {
                        self.items.push((at, item.clone()));
                    }
                }
                FrameItem::Text(text) => match self.within() {
                    Some(ArtifactKind::Header) => self.header.push((at, text.clone())),
                    Some(ArtifactKind::Footer) => self.footer.push((at, text.clone())),
                    Some(_) => self.items.push((at, item.clone())),
                    None => {}
                },
                FrameItem::Shape(..) | FrameItem::Image(..) if self.within().is_some() => {
                    self.items.push((at, item.clone()));
                }
                _ => {}
            }
        }
    }
}

/// The corners of what `item` covers from `at`.
fn covers(at: Point, item: &FrameItem) -> (Point, Point) {
    let size = |size: Size| (at, at + size.to_point());
    match item {
        FrameItem::Shape(shape, _) => {
            let area = shape.bbox(true);
            (at + area.min, at + area.max)
        }
        FrameItem::Image(_, area, _) => size(*area),
        FrameItem::Text(text) => {
            let up = Point::with_y(text.size);
            (at - up, at + Point::new(text.width(), text.size * 0.3))
        }
        FrameItem::Group(group) => {
            let area = group.frame.size().to_point();
            let corners = [
                Point::zero(),
                Point::with_x(area.x),
                Point::with_y(area.y),
                area,
            ];
            let corners = corners.map(|c| at + c.transform(group.transform));
            let first = corners[0];
            corners
                .into_iter()
                .fold((first, first), |(min, max), c| (min.min(c), max.max(c)))
        }
        _ => (at, at),
    }
}

type Pile = (Point, Point, Vec<(Point, FrameItem)>);

/// Puts what touches in one picture, in the order it is drawn in.
fn together(items: Vec<(Point, FrameItem)>) -> Vec<Pile> {
    let mut piles: Vec<Pile> = Vec::new();
    let near = Abs::pt(1.0);
    for (at, item) in items {
        let (mut min, mut max) = covers(at, &item);
        let mut all = Vec::new();
        // What it touches may now touch another.
        while let Some(n) = piles.iter().position(|(a, b, _)| {
            a.x <= max.x + near && min.x <= b.x + near && a.y <= max.y + near && min.y <= b.y + near
        }) {
            let (a, b, others) = piles.remove(n);
            min = min.min(a);
            max = max.max(b);
            all.extend(others);
        }
        all.push((at, item));
        piles.push((min, max, all));
    }
    piles
}

fn lines(mut words: Vec<(Point, TextItem)>) -> Vec<Line> {
    words.retain(|(_, t)| !t.text.trim().is_empty() || t.width() > Abs::zero());
    words.sort_by(|(a, _), (b, _)| a.y.cmp(&b.y).then(a.x.cmp(&b.x)));
    let mut rows: Vec<Vec<(Point, TextItem)>> = Vec::new();
    for (at, text) in words {
        match rows.last_mut() {
            Some(row) if (at.y - row[0].0.y).to_pt() < text.size.to_pt() * 0.25 => {
                row.push((at, text));
            }
            _ => rows.push(vec![(at, text)]),
        }
    }
    rows.into_iter()
        .filter_map(|mut row| {
            row.sort_by_key(|(at, _)| at.x);
            let base = row[0].0.y.to_pt();
            let size = row.iter().map(|(_, t)| t.size.to_pt()).fold(0.0, f64::max);
            let mut parts: Vec<Part> = Vec::new();
            for (at, text) in &row {
                let (start, end) = (at.x.to_pt(), (at.x + text.width()).to_pt());
                let mut run = run(text);
                match parts.last_mut() {
                    // A little more than a space parts them.
                    Some(part) if start - part.end < size * 0.6 => {
                        if start - part.end > size * 0.12 {
                            let space = |w: &mut Words| {
                                if let Words::Text(text) = w {
                                    text.insert(0, ' ');
                                }
                            };
                            run.words.iter_mut().for_each(space);
                        }
                        part.end = part.end.max(end);
                        part.runs.push(run);
                    }
                    _ => parts.push(Part {
                        start,
                        end,
                        runs: vec![run],
                    }),
                }
            }
            let blank = |w: &Words| matches!(w, Words::Text(t) if t.trim().is_empty());
            parts.retain(|p| !p.runs.iter().flat_map(|r| &r.words).all(blank));
            (!parts.is_empty()).then_some(Line { base, size, parts })
        })
        .collect()
}

fn run(text: &TextItem) -> Run {
    let info = text.font.font().info();
    let colour = match &text.fill {
        Paint::Solid(colour) => {
            let [r, g, b, _] = colour.to_vec4_u8();
            let black = [r, g, b].iter().all(|c| *c <= 0x33);
            (!black).then(|| format!("{r:02X}{g:02X}{b:02X}"))
        }
        _ => None,
    };
    Run {
        words: vec![Words::Text(text.text.to_string())],
        font: info.family.clone(),
        size: text.size.to_pt(),
        bold: info.variant.weight.to_number() >= 600,
        italic: info.variant.style != FontStyle::Normal,
        colour,
    }
}

/// The document with a few empty pages after its writing.
struct More<'a> {
    world: &'a dyn World,
    main: Option<Source>,
}

impl<'a> More<'a> {
    fn of(world: &'a dyn World) -> Self {
        let main = world.source(world.main()).ok().map(|source| {
            let mut text = source.text().to_owned();
            let end = front::writing(world).map_or(text.len(), |w| w.end);
            text.insert_str(end, &format!("\n\n{}\n\n", "#pagebreak()\n".repeat(MORE)));
            Source::new(source.id(), text)
        });
        Self { world, main }
    }
}

impl World for More<'_> {
    fn library(&self) -> &LazyHash<Library> {
        self.world.library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.world.book()
    }

    fn main(&self) -> FileId {
        self.world.main()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        match &self.main {
            Some(main) if main.id() == id => Ok(main.clone()),
            _ => self.world.source(id),
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.world.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.world.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.world.today(offset)
    }
}
