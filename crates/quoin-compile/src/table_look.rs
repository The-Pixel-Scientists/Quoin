// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a table, the colours behind its cells and the widths of its
//! columns (issue #416), which Typst's HTML leaves out. By the time a table
//! is shown Typst knows them all, whether they come from the table, a cell,
//! a line put in by hand or a rule, so they are read there and go with the
//! table on a box round it. [`settle`] gives them to the cells.
//!
//! A table that has nobody's lines but Typst's own, or those of one of
//! Quoin's templates, says nothing of them: each format has a look for it.

use std::fmt::Write as _;
use std::sync::Arc;

use typst::foundations::{Content, NativeElement, Packed, SequenceElem, Smart, StyleChain};
use typst::layout::resolve::{Cell, CellGrid, Entry, Line as OwnLine, LinePosition};
use typst::layout::{Abs, RotateElem, Sizing, VAlignment};
use typst::model::{TableCell, TableElem};
use typst::text::SpaceElem;
use typst::utils::Numeric;
use typst::visualize::{DashLength, Paint, Stroke};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, HtmlTag};

use crate::dom::{attr, tag};

const COLUMNS: HtmlAttr = HtmlAttr::constant("data-columns");
const ROWS: HtmlAttr = HtmlAttr::constant("data-rows");
const HEIGHT: HtmlAttr = HtmlAttr::constant("data-height");
const STANDS: HtmlAttr = HtmlAttr::constant("data-stands");
const CELLS: HtmlAttr = HtmlAttr::constant("data-cells");
const LINES: HtmlAttr = HtmlAttr::constant("data-lines");
const FILL: HtmlAttr = HtmlAttr::constant("data-fill");
const LIGHT: HtmlAttr = HtmlAttr::constant("data-light");
const TURNED: HtmlAttr = HtmlAttr::constant("data-turned");

/// A line at one side of a cell.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) points: f64,
    /// `solid`, `dashed` or `dotted`, as Word and web pages both have it.
    pub(crate) kind: &'static str,
    /// Six digits.
    pub(crate) colour: String,
}

/// The lines at the top, right, bottom and left of a cell.
pub(crate) type Edges = [Option<Line>; 4];

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Width {
    /// As its words need.
    Auto,
    /// Of what is left by the others.
    Part(f64),
    /// Of the whole table, from 0 to 1.
    Share(f64),
    Points(f64),
}

/// `table` in a box that says how it looks.
pub(crate) fn told(table: &Packed<TableElem>) -> Option<Content> {
    let grid = table.grid.as_ref()?;
    let wide = grid.non_gutter_column_count();
    let step = if grid.has_gutter { 2 } else { 1 };
    let said = |tracks: &[Sizing]| {
        let all = tracks.iter().step_by(step).map(|t| width(t).written());
        all.collect::<Vec<_>>().join(" ")
    };
    let own = !is_usual(grid);
    let mut told = HtmlElem::new(typst_html::tag::div).with_attr(COLUMNS, said(&grid.cols));
    let rows = grid.rows.iter().step_by(step).enumerate();
    let rows = rows.map(|(y, row)| match width(row) {
        Width::Auto => roomy(grid, y).map_or(Width::Auto, Width::Points),
        high => high,
    });
    let rows: Vec<_> = rows.map(|r| r.written()).collect();
    let rows = rows.join(" ");
    if rows.contains("pt") {
        told = told.with_attr(ROWS, rows);
    }
    let mut cells: Vec<String> = Vec::new();
    let mut some = own;
    for (n, entry) in grid.entries.iter().enumerate() {
        let Entry::Cell(cell) = entry else { continue };
        let (x, y) = (n % wide, n / wide);
        let mut look = stands(cell).to_owned();
        if let Some(way) = way(cell) {
            look.push('^');
            look.push_str(way);
        }
        look.push('/');
        look.extend(cell.fill.as_ref().map(digits));
        some |= look != "/";
        if own {
            let (across, down) = (cell.colspan.get(), cell.rowspan.get());
            let edges = [
                level(grid, x, y),
                upright(grid, x + across, y),
                level(grid, x, y + down),
                upright(grid, x, y),
            ];
            for edge in edges {
                look.push('/');
                if let Some(line) = edge {
                    let _ = write!(look, "{} {} {}", line.points, line.kind, line.colour);
                }
            }
        }
        cells.push(look);
    }
    if some {
        told = told.with_attr(CELLS, cells.join("|"));
    }
    Some(told.with_body(Some(table.clone().pack())).pack())
}

/// How high the row `y` is with one line of words, in points, where they have
/// more room over and under them than usual (issue #487).
fn roomy(grid: &CellGrid, y: usize) -> Option<f64> {
    let wide = grid.non_gutter_column_count();
    let cells = grid.entries.iter().skip(y * wide).take(wide);
    let room = cells.filter_map(|e| room(e.as_cell()?));
    room.max_by(f64::total_cmp).map(|room| room + 7.0)
}

/// The room over and under the words of `cell` together, in points, where it
/// is much more than the usual 10.
fn room(cell: &Cell) -> Option<f64> {
    let inset = cell.body.to_packed::<TableCell>()?;
    let inset = inset.inset.get(StyleChain::default()).custom()?;
    let sides = [inset.top, inset.bottom].into_iter().flatten();
    let room: f64 = sides.map(|s| s.abs.at(Abs::pt(11.0)).to_pt()).sum();
    (room >= 15.0).then_some(room)
}

/// `middle` or `bottom`, where the words of a cell are not at its top.
fn stands(cell: &Cell) -> &'static str {
    let align = cell.body.to_packed::<TableCell>();
    let align = align.and_then(|c| c.align.get(StyleChain::default()).custom()?.y());
    match align {
        Some(VAlignment::Horizon) => "middle",
        Some(VAlignment::Bottom) => "bottom",
        // With as much room under them as over them.
        None if room(cell).is_some() => "middle",
        _ => "",
    }
}

/// `up` or `down`, where the words of a cell are on their side and read that
/// way (issue #542).
fn way(cell: &Cell) -> Option<&'static str> {
    let body = &cell.body.to_packed::<TableCell>()?.body;
    let turn = match body.to_packed::<SequenceElem>() {
        Some(all) => {
            let mut words = all.children.iter().filter(|c| !c.is::<SpaceElem>());
            words.next().filter(|_| words.next().is_none())?
        }
        None => body,
    };
    let turn = turn.to_packed::<RotateElem>()?;
    let styles = StyleChain::default();
    let turns = turn.angle.get(styles).to_deg().round() as i64;
    match (turn.reflow.get(styles), turns.rem_euclid(360)) {
        (true, 270) => Some("up"),
        (true, 90) => Some("down"),
        _ => None,
    }
}

fn width(track: &Sizing) -> Width {
    match track {
        Sizing::Auto => Width::Auto,
        Sizing::Fr(fr) => Width::Part(fr.get()),
        Sizing::Rel(rel) if rel.abs.is_zero() => Width::Share(rel.rel.get()),
        // Of a share and a length together, the length is near enough. Most
        // text is 11 points high.
        Sizing::Rel(rel) => Width::Points(rel.abs.at(Abs::pt(11.0)).to_pt().max(0.0)),
    }
}

impl Width {
    fn written(&self) -> String {
        match self {
            Self::Auto => "auto".into(),
            Self::Part(n) => format!("{n}fr"),
            Self::Share(n) => format!("{n}%"),
            Self::Points(n) => format!("{n}pt"),
        }
    }

    fn read(text: &str) -> Self {
        let number = |unit: &str| text.strip_suffix(unit)?.parse::<f64>().ok();
        (number("fr").map(Self::Part))
            .or_else(|| number("%").map(Self::Share))
            .or_else(|| number("pt").map(Self::Points))
            .unwrap_or(Self::Auto)
    }
}

/// Typst's own lines all round each cell, or those that Quoin's templates
/// set: a firm one over the table and under its first row, thin ones under
/// the others, and none down it.
fn is_usual(grid: &CellGrid) -> bool {
    if grid
        .hlines
        .iter()
        .chain(&grid.vlines)
        .any(|l| !l.is_empty())
    {
        return false;
    }
    let wide = grid.non_gutter_column_count();
    let is = |stroke: &Option<Arc<Stroke<Abs>>>, points: f64| {
        let points_of = |s: &Stroke<Abs>| s.thickness.unwrap_or(Abs::pt(1.0)).to_pt();
        stroke
            .as_ref()
            .is_some_and(|s| (points_of(s) - points).abs() < 0.01)
    };
    let black = |s: &Option<Arc<Stroke<Abs>>>| {
        (s.as_ref()).is_some_and(|s| match &s.paint {
            Smart::Auto => true,
            Smart::Custom(paint) => digits(paint) == "000000",
        })
    };
    let cells = || {
        let entries = grid.entries.iter().enumerate();
        entries.filter_map(|(n, e)| Some((n / wide, e.as_cell()?)))
    };
    let plain = |c: &Cell| {
        let s = &c.stroke;
        [&s.top, &s.right, &s.bottom, &s.left]
            .into_iter()
            .all(|s| is(s, 1.0) && black(s))
    };
    let of_template = |row: usize, c: &Cell| {
        let s = &c.stroke;
        let over = if row <= 1 {
            is(&s.top, 0.7)
        } else {
            s.top.is_none()
        };
        s.left.is_none() && s.right.is_none() && over && is(&s.bottom, 0.4)
    };
    cells().all(|(_, c)| plain(c)) || cells().all(|(row, c)| of_template(row, c))
}

/// The cell that covers a place, by its number, without gaps between.
fn at(grid: &CellGrid, x: usize, y: usize) -> Option<(usize, &Cell)> {
    let wide = grid.non_gutter_column_count();
    let n = (x < wide).then_some(y * wide + x)?;
    let n = match grid.entries.get(n)? {
        Entry::Cell(_) => n,
        Entry::Merged { parent } => *parent,
    };
    Some((n, grid.entries[n].as_cell()?))
}

type Drawn = Option<Arc<Stroke<Abs>>>;

/// The line over the place in column `x` and row `y`.
fn level(grid: &CellGrid, x: usize, y: usize) -> Option<Line> {
    let above = y.checked_sub(1).and_then(|y| at(grid, x, y));
    let below = at(grid, x, y);
    let above = above.map(|(_, c)| (&c.stroke.bottom, c.stroke_overridden.bottom));
    let below = below.map(|(_, c)| (&c.stroke.top, c.stroke_overridden.top));
    between(above, below, by_hand(&grid.hlines, y, x))
}

/// The line before the place in column `x` and row `y`.
fn upright(grid: &CellGrid, x: usize, y: usize) -> Option<Line> {
    let before = x.checked_sub(1).and_then(|x| at(grid, x, y));
    let after = at(grid, x, y);
    let before = before.map(|(_, c)| (&c.stroke.right, c.stroke_overridden.right));
    let after = after.map(|(_, c)| (&c.stroke.left, c.stroke_overridden.left));
    between(before, after, by_hand(&grid.vlines, x, y))
}

/// The line put in by hand at `index` where it passes `place`. The inner
/// `None` is for one that takes the others away.
fn by_hand(all: &[Vec<OwnLine>], index: usize, place: usize) -> Option<&Drawn> {
    let lines = all.iter().flatten().rev();
    let mut here = lines.filter(|l| {
        let after = usize::from(l.position == LinePosition::After);
        let past = l.end.is_none_or(|end| place < end.get());
        l.index + after == index && l.start <= place && past
    });
    here.next().map(|l| &l.stroke)
}

/// The line that is drawn where two cells meet: one put in by hand, or else
/// that of the cell with a line of its own, or else the second's.
fn between(
    first: Option<(&Drawn, bool)>,
    second: Option<(&Drawn, bool)>,
    own: Option<&Drawn>,
) -> Option<Line> {
    let (first, firm) = first.map_or((None, false), |(s, own)| (s.as_ref(), own));
    let (second, firmer) = second.map_or((None, false), |(s, own)| (s.as_ref(), own));
    let mut order = if firm && !firmer {
        [None, first, second]
    } else {
        [None, second, first]
    };
    match own {
        Some(None) => return None,
        Some(Some(line)) => order[0] = Some(line),
        None => {}
    }
    let strokes: Vec<_> = order.into_iter().flatten().collect();
    if strokes.is_empty() {
        return None;
    }
    // What one leaves open the next may say.
    let points = strokes.iter().find_map(|s| s.thickness.custom());
    let paint = strokes.iter().find_map(|s| s.paint.as_ref().custom());
    let dash = strokes.iter().find_map(|s| s.dash.as_ref().custom());
    let kind = match dash.and_then(Option::as_ref) {
        None => "solid",
        Some(d) if d.array.first() == Some(&DashLength::LineWidth) => "dotted",
        Some(_) => "dashed",
    };
    let points = points.map_or(1.0, Abs::to_pt);
    (points > 0.0).then(|| Line {
        points: (points * 100.0).round() / 100.0,
        kind,
        colour: paint.map_or("000000".into(), digits),
    })
}

/// The six digits of `paint` on white paper. A gradient has no one colour,
/// and is grey.
fn digits(paint: &Paint) -> String {
    let Paint::Solid(colour) = paint else {
        return "BFBFBF".into();
    };
    let colour = colour.to_rgb();
    let on_white = |c: f32| ((c * colour.alpha + 1.0 - colour.alpha) * 255.0).round() as u8;
    let [r, g, b] = [colour.red, colour.green, colour.blue].map(on_white);
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Takes the boxes away, and gives each table and cell what they say.
/// Where `light`, the words of dark cells are white.
pub(crate) fn settle(document: &mut HtmlDocument, light: bool) {
    settle_in(document.root_mut(), light);
}

fn settle_in(el: &mut HtmlElement, light: bool) {
    for child in el.children.make_mut() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        settle_in(e, light);
        let Some(columns) = attr(e, "data-columns").map(str::to_owned) else {
            continue;
        };
        let cells = attr(e, "data-cells").map(str::to_owned);
        let held = e.children.iter().find_map(|c| match c {
            HtmlNode::Element(table) if tag(table) == "table" => Some(table.clone()),
            _ => None,
        });
        let Some(mut table) = held else { continue };
        table.attrs.push(COLUMNS, columns);
        if let Some(cells) = cells {
            give(&mut table, &mut cells.split('|'), light);
        }
        if let Some(rows) = attr(e, "data-rows").map(str::to_owned) {
            heighten(&mut table, &mut rows.split(' '));
        }
        // Signs of where things are stand beside the table, and stay.
        let nodes = e.children.make_mut().iter_mut();
        for node in nodes {
            if matches!(node, HtmlNode::Element(t) if tag(t) == "table") {
                *node = HtmlNode::Element(table.clone());
            }
        }
        if let [HtmlNode::Element(only)] = &e.children[..] {
            *child = HtmlNode::Element(only.clone());
        } else {
            e.attrs
                .0
                .retain(|(n, _)| ![COLUMNS, CELLS, ROWS].contains(n));
        }
    }
}

/// Gives the cells of a table, which are in order, what each is `told`.
fn give<'a>(el: &mut HtmlElement, told: &mut impl Iterator<Item = &'a str>, light: bool) {
    for child in el.children.make_mut() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        if !matches!(&*tag(e), "td" | "th") {
            give(e, told, light);
            continue;
        }
        let Some(told) = told.next() else { return };
        let mut told = told.splitn(3, '/');
        let (stands, way) = told
            .next()
            .map(|t| t.split_once('^').unwrap_or((t, "")))
            .unwrap_or_default();
        for (name, it) in [
            (STANDS, stands),
            (TURNED, way),
            (FILL, told.next().unwrap_or_default()),
        ] {
            if !it.is_empty() {
                e.attrs.push(name, it);
            }
        }
        if light && fill(e).is_some_and(|f| quoin_source::is_dark(parts(f))) {
            e.attrs.push(LIGHT, "yes");
        }
        if !way.is_empty() {
            // The cell says it, so that its words are as those of any other.
            let boxed = e.children.iter().find_map(|c| match c {
                HtmlNode::Element(words) if tag(words) == "div" => Some(words.children.clone()),
                _ => None,
            });
            e.children = boxed.unwrap_or_else(|| e.children.clone());
        }
        if let Some(lines) = told.next() {
            e.attrs.push(LINES, lines);
        }
    }
}

/// Gives the rows of a table that have a height of their own that height.
fn heighten<'a>(el: &mut HtmlElement, told: &mut impl Iterator<Item = &'a str>) {
    for child in el.children.make_mut() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        if &*tag(e) != "tr" {
            heighten(e, told);
        } else if let Width::Points(points) = told.next().map_or(Width::Auto, Width::read) {
            e.attrs.push(HEIGHT, format!("{points:.1}"));
        }
    }
}

/// How high a row is at the least, in points, when it says.
pub(crate) fn height(row: &HtmlElement) -> Option<f64> {
    attr(row, "data-height")?.parse().ok()
}

/// The same for each row of a table.
pub(crate) fn heights(table: &HtmlElement) -> Vec<Option<f64>> {
    let mut out = Vec::new();
    for child in &table.children {
        match child {
            HtmlNode::Element(row) if &*tag(row) == "tr" => out.push(height(row)),
            HtmlNode::Element(part) if &*tag(part) != "caption" => out.extend(heights(part)),
            _ => {}
        }
    }
    out
}

/// `middle` or `bottom`, where the words of a cell are not at its top.
pub(crate) fn standing(cell: &HtmlElement) -> Option<&str> {
    attr(cell, "data-stands")
}

/// `up` or `down`, where the words of a cell are on their side and read that
/// way.
pub(crate) fn turned(cell: &HtmlElement) -> Option<&str> {
    attr(cell, "data-turned")
}

/// Makes the `down` rows from `row` on as high as `letters` on their side
/// want, for the formats whose rows do not grow with such words.
pub(crate) fn grow(heights: &mut [Option<f64>], row: usize, down: usize, letters: usize) {
    /// As high as a row with one line of words is anyway.
    const LINE: f64 = 16.0;
    let last = (row + down).min(heights.len());
    let Some(rows) = heights.get_mut(row..last).filter(|r| !r.is_empty()) else {
        return;
    };
    let tall = (letters as f64 * 5.8 + 12.0) / rows.len() as f64;
    for high in rows {
        let now = high.unwrap_or(LINE);
        if tall > now {
            *high = Some(tall);
        }
    }
}

/// The lines round a cell, or nothing where its table has the usual ones.
pub(crate) fn lines(cell: &HtmlElement) -> Option<Edges> {
    let mut edges = attr(cell, "data-lines")?.split('/').map(|line| {
        let mut parts = line.split(' ');
        Some(Line {
            points: parts.next()?.parse().ok()?,
            kind: match parts.next()? {
                "dotted" => "dotted",
                "dashed" => "dashed",
                _ => "solid",
            },
            colour: parts.next()?.to_owned(),
        })
    });
    Some(std::array::from_fn(|_| edges.next().flatten()))
}

/// The six digits of the colour behind a cell.
pub(crate) fn fill(cell: &HtmlElement) -> Option<&str> {
    attr(cell, "data-fill")
}

/// Whether the words of `cell` are white, as what is behind them is dark.
pub(crate) fn is_on_dark(cell: &HtmlElement) -> bool {
    attr(cell, "data-light").is_some()
}

/// The red, green and blue of a colour of six digits.
fn parts(digits: &str) -> [u8; 3] {
    let n = u32::from_str_radix(digits, 16).unwrap_or(0xffffff);
    let [_, r, g, b] = n.to_be_bytes();
    [r, g, b]
}

/// How wide the columns of a table are. Nothing when all of them only fit
/// their words.
pub(crate) fn widths(table: &HtmlElement) -> Option<Vec<Width>> {
    let widths = attr(table, "data-columns")?.split(' ').map(Width::read);
    let widths: Vec<_> = widths.collect();
    widths.iter().any(|w| *w != Width::Auto).then_some(widths)
}

/// The share of the width of a table that each of its columns has, of 1, in
/// a table `points` wide. Nothing when one of them fits its words.
pub(crate) fn shares(table: &HtmlElement, points: f64) -> Option<Vec<f64>> {
    let widths = widths(table)?;
    let fixed = |w: &Width| match w {
        Width::Share(n) => Some(*n),
        Width::Points(n) => Some(n / points),
        Width::Part(_) => Some(0.0),
        Width::Auto => None,
    };
    let taken = widths.iter().map(fixed).sum::<Option<f64>>()?;
    let parts: f64 = widths
        .iter()
        .filter_map(|w| match w {
            Width::Part(n) => Some(n),
            _ => None,
        })
        .sum();
    let left = (1.0 - taken).max(0.0);
    let share = |w: &Width| match w {
        Width::Part(n) if parts > 0.0 => left * n / parts,
        w => fixed(w).unwrap_or(0.0),
    };
    let shares: Vec<f64> = widths.iter().map(share).collect();
    (shares.iter().all(|s| *s > 0.0)).then_some(shares)
}

/// How wide each column is in a table `room` points wide. One that fits its
/// words has what those want, by `fits`, and the others share what is left.
pub(crate) fn laid(widths: &[Width], room: f64, fits: &[f64]) -> Vec<f64> {
    let own = |(width, fits): (&Width, &f64)| match width {
        Width::Auto => fits.min(room / 2.0),
        Width::Share(n) => n * room,
        Width::Points(n) => *n,
        Width::Part(_) => 0.0,
    };
    let own: Vec<f64> = widths.iter().zip(fits).map(own).collect();
    let part = |w: &Width| match w {
        Width::Part(n) => Some(*n),
        _ => None,
    };
    let parts: f64 = widths.iter().filter_map(part).sum();
    let left = room - own.iter().sum::<f64>();
    let least = room / widths.len() as f64 / 3.0;
    let of = |(width, own): (&Width, f64)| match part(width) {
        Some(n) => (left * n / parts).max(least),
        None => own,
    };
    widths.iter().zip(own).map(of).collect()
}

/// Says it all in the style sheet's words, for a web page or an EPUB.
pub(crate) fn as_css(el: &mut HtmlElement) {
    if tag(el) == "table" {
        if let Some(widths) = widths(el) {
            size(el, &widths);
        }
        let own = has_lines(el);
        el.attrs.0.retain(|(n, _)| *n != COLUMNS);
        if own {
            style(el, "border: none");
        }
    }
    if let Some(points) = height(el) {
        el.attrs.0.retain(|(n, _)| *n != HEIGHT);
        style(el, &format!("height: {points}pt"));
    }
    if matches!(&*tag(el), "td" | "th") {
        let mut css = Vec::new();
        if let Some(edges) = lines(el) {
            css.push("border: none".into());
            let sides = ["top", "right", "bottom", "left"];
            for (side, edge) in sides.into_iter().zip(edges) {
                css.extend(edge.map(|e| format!("border-{side}: {}", e.in_css())));
            }
        }
        if let Some(fill) = fill(el) {
            css.push(format!("background: #{}", fill.to_lowercase()));
            // The page may be dark, and this is not.
            if is_on_dark(el) {
                css.push("color: #ffffff".into());
            } else if is_light(fill) {
                css.push("color: #1f2328".into());
            }
            css.push("print-color-adjust: exact".into());
        }
        css.extend(standing(el).map(|s| format!("vertical-align: {s}")));
        // Few can lay words out upwards, so those are turned about.
        let way = turned(el).map(|way| match way {
            "up" => "display: inline-block; writing-mode: vertical-rl; transform: rotate(180deg)",
            _ => "display: inline-block; writing-mode: vertical-rl",
        });
        if let Some(way) = way {
            let mut words = HtmlElement::new(typst_html::tag::div);
            words.attrs.push(typst_html::attr::style, way);
            words.children = std::mem::take(&mut el.children);
            el.children.push(HtmlNode::Element(words));
        }
        el.attrs
            .0
            .retain(|(n, _)| ![LINES, FILL, STANDS, TURNED, LIGHT].contains(n));
        if !css.is_empty() {
            style(el, &css.join("; "));
        }
    }
    for child in el.children.make_mut() {
        if let HtmlNode::Element(e) = child {
            as_css(e);
        }
    }
}

impl Line {
    fn in_css(&self) -> String {
        // A black one turns light where the page is dark.
        let colour = match self.colour.as_str() {
            "000000" => "currentcolor".to_owned(),
            colour => format!("#{}", colour.to_lowercase()),
        };
        format!("{}pt {} {colour}", self.points, self.kind)
    }
}

fn has_lines(el: &HtmlElement) -> bool {
    el.children.iter().any(|c| match c {
        HtmlNode::Element(e) if matches!(&*tag(e), "td" | "th") => attr(e, "data-lines").is_some(),
        HtmlNode::Element(e) => has_lines(e),
        _ => false,
    })
}

/// Whether black words are easy to read on a colour.
fn is_light(digits: &str) -> bool {
    let [r, g, b] = parts(digits).map(f64::from);
    0.299 * r + 0.587 * g + 0.114 * b > 140.0
}

fn style(el: &mut HtmlElement, css: &str) {
    let css = match attr(el, "style") {
        Some(was) => format!("{was}; {css}"),
        None => css.to_owned(),
    };
    el.attrs.0.retain(|(n, _)| *n != typst_html::attr::style);
    el.attrs.push(typst_html::attr::style, css);
}

/// Gives a table its columns' widths. Those that fit their words keep some
/// room beside the ones that share what is left.
fn size(table: &mut HtmlElement, widths: &[Width]) {
    let parts = widths.iter().filter_map(|w| match w {
        Width::Part(n) => Some(*n),
        _ => None,
    });
    let parts: f64 = parts.sum();
    let own = |w: &Width| match w {
        Width::Share(n) => Some(*n),
        _ => None,
    };
    // A browser goes by shares only in a table that has a width itself.
    let taken: Option<f64> = widths.iter().map(own).sum();
    let taken = taken.map(|n| n.clamp(0.05, 1.0));
    let others = widths.iter().filter(|w| !matches!(w, Width::Part(_)));
    let left = (100.0 - 15.0 * others.count() as f64).max(40.0);
    let mut columns = HtmlElement::new(HtmlTag::constant("colgroup"));
    for width in widths {
        let mut column = HtmlElement::new(HtmlTag::constant("col"));
        let css = match width {
            Width::Auto => None,
            Width::Part(n) => Some(format!("{:.1}%", left * n / parts.max(0.001))),
            Width::Share(n) => Some(format!("{:.1}%", n * 100.0 / taken.unwrap_or(1.0))),
            Width::Points(n) => Some(format!("{n:.1}pt")),
        };
        if let Some(css) = css {
            style(&mut column, &format!("width: {css}"));
        }
        columns.children.push(HtmlNode::Element(column));
    }
    let rest = std::mem::take(&mut table.children);
    let columns = HtmlNode::Element(columns);
    table.children = std::iter::once(columns).chain(rest).collect();
    if parts > 0.0 {
        style(table, "width: 100%");
    } else if let Some(taken) = taken {
        style(table, &format!("width: {:.1}%", taken * 100.0));
    }
}
