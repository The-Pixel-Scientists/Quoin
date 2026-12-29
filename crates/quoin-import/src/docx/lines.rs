// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a table and the colours behind its cells (issue #416). A
//! table with lines all round its cells comes in with those of the document it
//! goes into. One that has fewer, or only some under places to write in, keeps
//! them, and so does one with the colours of one of Word's designs (issue #564).

use std::collections::HashMap;

use quoin_source::{Lines, Shades};
use roxmltree::Node;

use crate::model::{Block, Inline, Mark, Table, known_shades, of_pale, without_mark};
use crate::xml::{attr, child, elements, is_on};

/// The lines at the top, right, bottom and left of a table or cell, and
/// between its rows and its columns. `None` is for what nothing is said of.
type Said = [Option<bool>; 6];

const SIDES: [&[&str]; 6] = [
    &["top"],
    &["right", "end"],
    &["bottom"],
    &["left", "start"],
    &["insideH"],
    &["insideV"],
];

/// The lines of a style for tables.
#[derive(Debug, Default, Clone)]
pub(super) struct Style {
    said: Said,
    based_on: Option<String>,
    /// It has other looks for its first row, last column and the like.
    designed: bool,
    /// The colour behind its first row, and behind every other one.
    top: Option<[u8; 3]>,
    every: Option<[u8; 3]>,
    /// Which of its first column, last column and last row are bold.
    bold: [bool; 3],
    /// Its first row is.
    bold_top: bool,
}

pub(super) type TableStyles = HashMap<String, Style>;

impl Style {
    pub(super) fn read(style: Node) -> Self {
        let borders = child(style, "tblPr").and_then(|p| child(p, "tblBorders"));
        let part = |name: &str| {
            elements(style)
                .filter(|n| n.tag_name().name() == "tblStylePr")
                .find(|n| attr(*n, "type") == Some(name))
        };
        let behind = |name| shade(child(child(part(name)?, "tcPr")?, "shd")?);
        let bold = |name| {
            let b = part(name).and_then(|p| child(child(p, "rPr")?, "b"));
            b.is_some_and(is_on)
        };
        Self {
            top: behind("firstRow"),
            every: behind("band1Horz").or_else(|| behind("band2Horz")),
            bold_top: bold("firstRow"),
            bold: ["firstCol", "lastCol", "lastRow"].map(bold),
            said: said(borders),
            based_on: child(style, "basedOn")
                .and_then(|n| attr(n, "val"))
                .map(str::to_owned),
            designed: child(style, "tblStylePr").is_some(),
        }
    }
}

fn said(borders: Option<Node>) -> Said {
    SIDES.map(|names| {
        let line = names.iter().find_map(|name| child(borders?, name))?;
        Some(!matches!(attr(line, "val"), None | Some("nil" | "none")))
    })
}

fn over(first: Said, then: Said) -> Said {
    std::array::from_fn(|i| first[i].or(then[i]))
}

/// What the file says of a cell's lines, and the colour behind it.
#[derive(Debug, Default, Clone)]
pub(super) struct Cell {
    said: Said,
    fill: Option<[u8; 3]>,
}

impl Cell {
    pub(super) fn read(settings: Option<Node>) -> Self {
        let part = |name| settings.and_then(|s| child(s, name));
        Self {
            said: said(part("tcBorders")),
            fill: part("shd").and_then(shade),
        }
    }
}

/// The colour that `w:shd` puts behind words. White is the paper.
pub(super) fn shade(shd: Node) -> Option<[u8; 3]> {
    let fill = attr(shd, "fill").filter(|f| f.len() == 6)?;
    let n = u32::from_str_radix(fill, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    ([r, g, b] != [255; 3]).then_some([r, g, b])
}

/// A cell and the places it covers, counted from the top of the header.
pub(super) struct Placed {
    pub(super) cell: Cell,
    pub(super) row: usize,
    pub(super) column: usize,
    pub(super) rows: usize,
    pub(super) columns: usize,
}

/// Gives `table` the lines and colours that `node` has for it. `cells` are
/// those of `table`, in order.
pub(super) fn settle(table: &mut Table, node: Node, styles: &TableStyles, cells: &[Placed]) {
    let mut fills: Vec<Option<[u8; 3]>> = cells.iter().map(|c| c.cell.fill).collect();
    let each: Vec<_> = cells.iter().map(|c| (c.row, c.cell.fill)).collect();
    if let Some((shades, colour)) = known_shades(&each) {
        (table.shades, table.colour) = (shades, colour);
        fills.fill(None);
    }
    if let Some(design) = Design::of(node, styles) {
        design.settle(table, cells);
    }
    let edges = drawn(node, styles, cells);
    if let Some(edges) = &edges {
        table.lines = lines(edges, cells);
    }
    let all = table.header.iter_mut().chain(&mut table.rows).flatten();
    for (n, (cell, place)) in all.zip(cells).enumerate() {
        cell.fill = fills[n];
        if table.lines == Lines::None
            && let Some(edges) = &edges
        {
            // The cell above has the line between the two, and so has the
            // one to the left.
            let [top, right, bottom, left] = edges[n];
            cell.lines = [
                top && place.row == 0,
                right,
                bottom,
                left && place.column == 0,
            ];
        }
    }
}

/// Whether the first row of the table `node` stands out by its design.
pub(super) fn has_top(node: Node, styles: &TableStyles) -> bool {
    Design::of(node, styles).is_some_and(|d| d.top && (d.style.bold_top || d.style.top.is_some()))
}

/// What one of Word's designs gives a table, as far as the table has it on.
struct Design<'a> {
    style: &'a Style,
    top: bool,
    every: bool,
    bold: [bool; 3],
}

impl<'a> Design<'a> {
    fn of(node: Node, styles: &'a TableStyles) -> Option<Self> {
        let settings = child(node, "tblPr")?;
        let mut id = child(settings, "tblStyle").and_then(|s| attr(s, "val"))?;
        let mut deep = 0;
        let style = loop {
            let style = styles.get(id)?;
            deep += 1;
            if style.designed || deep > 20 {
                break style;
            }
            id = style.based_on.as_deref()?;
        };
        let look = child(settings, "tblLook");
        let bits = look.and_then(|l| u32::from_str_radix(attr(l, "val")?, 16).ok());
        // Newer files say each by its name too, and some only so.
        let has = |name: &str, bit: u32| match look.and_then(|l| attr(l, name)) {
            Some(said) => matches!(said, "1" | "true" | "on"),
            None => bits.unwrap_or(0x04a0) & bit != 0,
        };
        let [first, last, under] = style.bold;
        Some(Self {
            style,
            top: has("firstRow", 0x20),
            every: !has("noHBand", 0x200),
            bold: [
                first && has("firstColumn", 0x80),
                last && has("lastColumn", 0x100),
                under && has("lastRow", 0x40),
            ],
        })
    }

    fn settle(&self, table: &mut Table, cells: &[Placed]) {
        let top = self.style.top.filter(|_| self.top);
        let every = self.style.every.filter(|_| self.every);
        let shades = match (top, every) {
            (Some(_), Some(_)) => Shades::Both,
            (Some(_), None) => Shades::Top,
            (None, Some(_)) => Shades::Rows,
            (None, None) => Shades::Document,
        };
        // What somebody gave the cells themselves goes over the design.
        if table.shades == Shades::Document && shades != Shades::Document {
            table.shades = shades;
            let colour = top.or(every.map(of_pale));
            let grey = |c: &[u8; 3]| c.iter().all(|part| *part == c[0]) && c[0] > 150;
            table.colour = colour.filter(|c| !grey(c));
            let [.., rows, columns] = self.style.said;
            table.lines = match (rows, columns) {
                (_, Some(true)) => Lines::All,
                (Some(true), _) => Lines::Across,
                _ => Lines::None,
            };
        }
        let rows = cells.iter().map(|c| c.row + c.rows).max().unwrap_or(0);
        let columns = cells
            .iter()
            .map(|c| c.column + c.columns)
            .max()
            .unwrap_or(0);
        let heads = table.header.len();
        let all = table.header.iter_mut().chain(&mut table.rows).flatten();
        for (cell, place) in all.zip(cells).filter(|(_, p)| p.row >= heads) {
            let [first, last, under] = self.bold;
            let bold = first && place.column == 0
                || last && place.column + place.columns == columns
                || under && place.row + place.rows == rows;
            for b in cell.blocks.iter_mut().filter(|_| bold) {
                if let Block::Paragraph(runs) = b
                    && !crate::model::plain(runs).trim().is_empty()
                {
                    let words = without_mark(std::mem::take(runs), Mark::Strong);
                    *runs = vec![Inline::Marked(Mark::Strong, words)];
                }
            }
        }
    }
}

/// Whether there is a line at each side of each cell, or nothing where that
/// is the document's to say.
fn drawn(node: Node, styles: &TableStyles, cells: &[Placed]) -> Option<Vec<[bool; 4]>> {
    let settings = child(node, "tblPr")?;
    let mut whole = said(child(settings, "tblBorders"));
    let mut next = child(settings, "tblStyle").and_then(|s| attr(s, "val"));
    for _ in 0..20 {
        // What the table says of itself goes over any design.
        if whole.iter().all(Option::is_some) {
            break;
        }
        let Some(id) = next else { break };
        let style = styles.get(id)?;
        if style.designed {
            return None;
        }
        whole = over(whole, style.said);
        next = style.based_on.as_deref();
    }
    let rows = cells.iter().map(|c| c.row + c.rows).max()?;
    let columns = cells.iter().map(|c| c.column + c.columns).max()?;
    let side = |c: &Placed, i: usize| {
        let (outer, inner) = match i {
            0 => (c.row == 0, 4),
            1 => (c.column + c.columns == columns, 5),
            2 => (c.row + c.rows == rows, 4),
            _ => (c.column == 0, 5),
        };
        let whole = if outer { whole[i] } else { whole[inner] };
        c.cell.said[i].or(whole).unwrap_or(false)
    };
    let mut out: Vec<[bool; 4]> = Vec::new();
    let mut taken = HashMap::new();
    for (n, c) in cells.iter().enumerate() {
        out.push(std::array::from_fn(|i| side(c, i)));
        for row in c.row..c.row + c.rows {
            taken.extend((c.column..c.column + c.columns).map(|column| ((row, column), n)));
        }
    }
    // A line between two cells is there when one of them has it.
    for (n, c) in cells.iter().enumerate() {
        for column in c.column..c.column + c.columns {
            if let Some(&under) = taken.get(&(c.row + c.rows, column)) {
                let on = out[n][2] || out[under][0];
                (out[n][2], out[under][0]) = (on, on);
            }
        }
        for row in c.row..c.row + c.rows {
            if let Some(&beside) = taken.get(&(row, c.column + c.columns)) {
                let on = out[n][1] || out[beside][3];
                (out[n][1], out[beside][3]) = (on, on);
            }
        }
    }
    Some(out)
}

/// Which lines a table has that has them at these `edges`.
fn lines(edges: &[[bool; 4]], cells: &[Placed]) -> Lines {
    let all = |i: usize, on: bool| edges.iter().all(|e| e[i] == on);
    let upright = || all(1, false) && all(3, false);
    if upright() && all(0, true) && all(2, true) {
        return Lines::Across;
    }
    let under_first =
        |(e, c): (&[bool; 4], &Placed)| e[0] == (c.row == 1) && e[2] == (c.row + c.rows == 1);
    if upright() && edges.len() > 1 && edges.iter().zip(cells).all(under_first) {
        return Lines::Top;
    }
    // Each line to write on is also at the top of the cell under it.
    let to_write_on = |(e, c): (&[bool; 4], &Placed)| {
        !e[1] && !e[3] && e[2] == (c.column % 2 == 1) && !(e[0] && c.row == 0)
    };
    if !all(2, false) && edges.iter().zip(cells).all(to_write_on) {
        return Lines::Signing;
    }
    let on = edges.iter().flatten().filter(|on| **on).count();
    // One with most of its lines is better with those of the document.
    if on >= edges.len() * 3 {
        Lines::Document
    } else {
        Lines::None
    }
}
