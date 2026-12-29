// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a table and the colours behind its cells (issue #416). A
//! table with lines all round its cells, or with the look of one of Word's
//! designs, comes in with those of the document it goes into. One that has
//! fewer, or only some under places to write in, keeps them.

use std::collections::HashMap;

use quoin_source::{Lines, Shades};
use roxmltree::Node;

use crate::model::{Block, Inline, Table};
use crate::xml::{attr, child};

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

const WHITE: &str = "ffffff";

/// The lines of a style for tables.
#[derive(Debug, Default, Clone)]
pub(super) struct Style {
    said: Said,
    based_on: Option<String>,
    /// It has other looks for its first row, last column and the like.
    designed: bool,
}

pub(super) type TableStyles = HashMap<String, Style>;

impl Style {
    pub(super) fn read(style: Node) -> Self {
        let borders = child(style, "tblPr").and_then(|p| child(p, "tblBorders"));
        Self {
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
    let shades = [Shades::Top, Shades::Rows, Shades::Both];
    let as_known = |s: &Shades| {
        let mut each = cells.iter().zip(&fills);
        each.all(|(c, fill)| match (fill, s.behind(c.row)) {
            (Some(fill), Some(grey)) => fill.iter().all(|part| part.abs_diff(grey) <= 12),
            (fill, grey) => fill.is_none() && grey.is_none(),
        })
    };
    if fills.iter().any(Option::is_some)
        && let Some(known) = shades.into_iter().find(as_known)
    {
        table.shades = known;
        fills.fill(None);
    }
    let edges = drawn(node, styles, cells);
    if let Some(edges) = &edges {
        table.lines = lines(edges, cells);
    }
    let all = table.header.iter_mut().chain(&mut table.rows).flatten();
    for (n, (cell, place)) in all.zip(cells).enumerate() {
        cell.fill = fills[n];
        if cell.fill.is_some_and(is_dark) {
            lighten(&mut cell.blocks);
        }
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

/// Whether white words are easier to read on a colour than black ones.
fn is_dark(colour: [u8; 3]) -> bool {
    let [r, g, b] = colour.map(|part| (f64::from(part) / 255.0).powf(2.2));
    0.2126 * r + 0.7152 * g + 0.0722 * b < 0.179
}

/// Makes the words of a dark cell white, as Word does with those that have
/// no colour of their own. White ones came in as plain.
fn lighten(blocks: &mut [Block]) {
    for block in blocks {
        match block {
            Block::Paragraph(runs) | Block::Heading { body: runs, .. } => {
                let mut out: Vec<Inline> = Vec::new();
                for run in std::mem::take(runs) {
                    match (out.last_mut(), run) {
                        (_, run @ Inline::Coloured(..)) => out.push(run),
                        (Some(Inline::Coloured(c, light)), run) if c == WHITE => light.push(run),
                        (_, run) => out.push(Inline::Coloured(WHITE.into(), vec![run])),
                    }
                }
                *runs = out;
            }
            Block::List { items, .. } => items.iter_mut().for_each(|i| lighten(i)),
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                lighten(inner)
            }
            _ => {}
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
