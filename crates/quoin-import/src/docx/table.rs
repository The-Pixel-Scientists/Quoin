// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables, whose merged cells Word spreads over the grid.

use quoin_source::{Room, Way};
use roxmltree::Node;

use super::Word;
use super::lines::{self, Placed};
use super::sizes;
use super::styles::twips;
use crate::model::{Align, Block, Cell, Inline, Mark, Space, Table, plain, shares, without_mark};
use crate::notes::Kind;
use crate::typst::is_row;
use crate::xml::{attr, child, elements, is_on};

/// How high an empty line is, and a row that has room for an answer rather
/// than for one line of writing, in centimetres.
const LINE: f64 = 0.5;
const ANSWER: f64 = 1.6;

/// How high the empty paragraph `p` is, which may say so itself.
fn line_high(p: Node) -> f64 {
    let spacing = child(p, "pPr").and_then(|p| child(p, "spacing"));
    let exact = spacing.filter(|s| attr(*s, "lineRule") == Some("exact"));
    let said = exact.and_then(|s| twips(s, "line"));
    said.filter(|cm| *cm > 2.0 * LINE).unwrap_or(LINE)
}

impl Word<'_> {
    pub(super) fn table(&mut self, node: Node) -> Block {
        let grid: Vec<f64> = child(node, "tblGrid")
            .into_iter()
            .flat_map(elements)
            .filter(|n| n.tag_name().name() == "gridCol")
            .map(|n| twips(n, "w").unwrap_or(0.0))
            .collect();
        struct Row {
            header: bool,
            /// Cells with the column each starts in, and whether it goes on
            /// from the one above.
            cells: Vec<(usize, Cell, bool)>,
            /// What the file says of the lines and colour of each, by the
            /// column it starts in.
            looks: Vec<(usize, lines::Cell)>,
            width: usize,
            /// In points, where it is higher than its words may need.
            high: Option<f64>,
        }
        let mut rows: Vec<Row> = Vec::new();
        let mut stack: Vec<Node> = vec![node];
        let mut trs = Vec::new();
        // Rows may sit inside wrappers.
        while let Some(n) = stack.pop() {
            let mut inner = Vec::new();
            for c in elements(n) {
                match c.tag_name().name() {
                    "tr" => trs.push(c),
                    "sdt" | "sdtContent" | "customXml" | "ins" => inner.push(c),
                    _ => {}
                }
            }
            stack.extend(inner.into_iter().rev());
        }
        trs.sort_by_key(|n| n.range().start);
        // One set smaller all over is only a table.
        let usual = sizes::usual(node, &self.styles).or(self.usual);
        let usual = std::mem::replace(&mut self.usual, usual);
        let many = trs.len() > 1;
        for tr in trs {
            let settings = child(tr, "trPr");
            if settings.and_then(|s| child(s, "del")).is_some() {
                self.notes.add(Kind::TrackedChanges, "");
                continue;
            }
            let number = |name: &str| {
                settings
                    .and_then(|s| child(s, name))
                    .and_then(|n| attr(n, "val"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0)
                    .min(200)
            };
            let mut at = number("gridBefore");
            let mut cells = Vec::new();
            let mut looks = Vec::new();
            // How high the empty lines are in a cell with nothing else.
            let mut empty = 0.0_f64;
            for blank in 0..at {
                cells.push((blank, Cell::new(Vec::new()), false));
            }
            let tcs = elements(tr).flat_map(|n| match n.tag_name().name() {
                "tc" => vec![n],
                "sdt" => child(n, "sdtContent")
                    .into_iter()
                    .flat_map(elements)
                    .filter(|n| n.tag_name().name() == "tc")
                    .collect(),
                _ => Vec::new(),
            });
            for tc in tcs {
                let settings = child(tc, "tcPr");
                let span = settings
                    .and_then(|s| child(s, "gridSpan"))
                    .and_then(|n| attr(n, "val"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 200);
                looks.push((at, lines::Cell::read(settings)));
                let merge = settings.and_then(|s| child(s, "vMerge"));
                let goes_on = merge.is_some_and(|m| attr(m, "val") != Some("restart"));
                let mut cell = Cell::new(self.story(tc));
                cell.columns = span;
                let way = settings
                    .and_then(|s| child(s, "textDirection"))
                    .and_then(|d| attr(d, "val"));
                cell.turned = match way {
                    Some("btLr") => Some(Way::Up),
                    Some("tbRl" | "tbRlV" | "tbLrV") => Some(Way::Down),
                    _ => None,
                };
                if cell.blocks.is_empty() {
                    let lines = elements(tc).filter(|n| n.tag_name().name() == "p");
                    let high: Vec<f64> = lines.map(line_high).collect();
                    // Two are what is left of a word that was there.
                    if high.len() > 2 || high.iter().any(|cm| *cm > LINE) {
                        empty = empty.max(high.iter().sum());
                    }
                }
                // One side for the whole cell reads better than one for
                // each paragraph in it.
                let sides: Vec<Align> = cell
                    .blocks
                    .iter()
                    .map(|b| match b {
                        Block::Aligned(side, _) => *side,
                        Block::Picture(p) => p.side,
                        _ => Align::Auto,
                    })
                    .collect();
                if let Some(side) = sides.first()
                    && *side != Align::Auto
                    && sides.iter().all(|s| s == side)
                {
                    cell.align = *side;
                    cell.blocks = cell
                        .blocks
                        .into_iter()
                        .flat_map(|b| match b {
                            Block::Aligned(_, inner) => inner,
                            Block::Picture(mut p) => {
                                p.side = Align::Auto;
                                vec![Block::Picture(p)]
                            }
                            other => vec![other],
                        })
                        .collect();
                }
                cells.push((at, cell, goes_on));
                at += span;
            }
            let high = settings
                .and_then(|s| child(s, "trHeight"))
                .and_then(|h| twips(h, "val"));
            // Room for an answer, which no words hold open.
            // A row that is high for words on their side has none.
            let turned = cells.iter().any(|(_, cell, _)| cell.turned.is_some());
            let high = high.filter(|_| !turned);
            let mut room = high.filter(|cm| *cm >= ANSWER).unwrap_or(0.0).max(empty);
            // One to fill in is as high as a line, though Typst has nothing in
            // it to hold it open.
            let blank = |(_, c, goes_on): &(usize, Cell, bool)| c.blocks.is_empty() && !goes_on;
            let exact = settings
                .and_then(|s| child(s, "trHeight"))
                .is_some_and(|h| attr(h, "hRule") == Some("exact"));
            if many && !exact && cells.iter().all(blank) {
                room = room.max(high.unwrap_or(0.0)).max(LINE);
            }
            // It holds the row open by itself.
            let mut high = high;
            if room > 0.0
                && let Some((_, cell, _)) =
                    (cells.iter_mut()).find(|(_, cell, goes_on)| cell.blocks.is_empty() && !goes_on)
            {
                let room = (room * 10.0).round() / 10.0;
                cell.blocks.push(Block::Space(Space::High(room)));
                high = None;
            }
            rows.push(Row {
                header: settings
                    .and_then(|s| child(s, "tblHeader"))
                    .is_some_and(is_on),
                cells,
                looks,
                width: at,
                high: high.map(|cm| cm / 2.54 * 72.0),
            });
        }
        self.usual = usual;
        let columns = rows.iter().map(|r| r.width).max().unwrap_or(0);
        for row in &mut rows {
            for at in row.width..columns {
                row.cells.push((at, Cell::new(Vec::new()), false));
            }
        }
        // A cell that goes on from the one above makes that one longer.
        for r in 0..rows.len() {
            for c in 0..rows[r].cells.len() {
                let (at, ref cell, goes_on) = rows[r].cells[c];
                let span = cell.columns;
                if goes_on {
                    continue;
                }
                let mut length = 1;
                while rows.get(r + length).is_some_and(|below| {
                    below
                        .cells
                        .iter()
                        .any(|(a, c, on)| *a == at && c.columns == span && *on)
                }) {
                    length += 1;
                }
                rows[r].cells[c].1.rows = length;
                for below in &mut rows[r + 1..r + length] {
                    // Taken, so the check below keeps only strays.
                    if let Some(i) = below.cells.iter().position(|(a, _, _)| *a == at) {
                        below.cells.remove(i);
                    }
                }
            }
        }
        let mut heads = rows.iter().take_while(|r| r.header).count();
        if heads == 0
            && rows.len() > 1
            && (looks_like_header(node, rows[0].cells.iter().map(|(_, c, _)| c))
                || lines::has_top(node, &self.styles.tables)
                    // A place to write in is no heading.
                    && rows[0].cells.iter().skip(1).all(|(_, c, _)| has_words(c)))
        {
            heads = 1;
        }
        // A heading row that a cell reaches out of cannot repeat, nor can a
        // table that is all heading.
        let reaches = |heads: usize| {
            rows[..heads]
                .iter()
                .enumerate()
                .any(|(i, r)| r.cells.iter().any(|(_, c, _)| i + c.rows > heads))
        };
        if heads == rows.len() || reaches(heads) {
            heads = 0;
        }
        // A heading is bold anyway.
        for (_, cell, _) in rows[..heads].iter_mut().flat_map(|r| &mut r.cells) {
            for b in &mut cell.blocks {
                if let Block::Paragraph(runs) = b {
                    *runs = without_mark(std::mem::take(runs), Mark::Strong);
                }
            }
        }
        let heights: Vec<_> = rows.iter().map(|r| r.high).collect();
        let mut table = Table {
            room: Room::of(&heights),
            ..Table::default()
        };
        let mut placed = Vec::new();
        for (i, mut row) in rows.into_iter().enumerate() {
            for (at, cell, _) in &row.cells {
                let look = row.looks.iter().position(|(a, _)| a == at);
                placed.push(Placed {
                    cell: look.map(|n| row.looks.swap_remove(n).1).unwrap_or_default(),
                    row: i,
                    column: *at,
                    rows: cell.rows,
                    columns: cell.columns,
                });
            }
            let cells = row.cells.into_iter().map(|(_, c, _)| c);
            if i < heads {
                table.header.push(cells.collect());
            } else {
                table.rows.push(cells.collect());
            }
        }
        lines::settle(&mut table, node, &self.styles.tables, &placed);
        if grid.len() == columns && grid.iter().all(|w| *w > 0.0) {
            // Pictures side by side are as wide as their cells without the
            // room that Word has at the sides of each.
            let sides = if is_row(&table) { 0.381 } else { 0.0 };
            let least = grid.iter().copied().fold(f64::MAX, f64::min);
            let sides = if least > 2.0 * sides { sides } else { 0.0 };
            let grid: Vec<f64> = grid.iter().map(|w| w - sides).collect();
            table.widths = shares(&grid);
        }
        // A column that fits its words has no width to give a line.
        if table.widths.is_empty() {
            for cell in table.header.iter_mut().chain(&mut table.rows).flatten() {
                cell.blocks.retain(|b| *b != Block::Rule);
            }
        }
        // A side every body cell of a column shares belongs to the column.
        lift_alignment(&mut table, columns);
        Block::Table(table)
    }
}

fn has_words(cell: &Cell) -> bool {
    cell.blocks.iter().any(|b| match b {
        Block::Paragraph(runs) => !plain(runs).trim().is_empty(),
        Block::Space(_) => false,
        _ => true,
    })
}

/// Whether a table's first row reads as its heading: Word says so for most
/// tables, so it also has to look like one.
pub(super) fn looks_like_header<'a>(
    table: Node,
    mut cells: impl Iterator<Item = &'a Cell>,
) -> bool {
    let look = child(table, "tblPr").and_then(|p| child(p, "tblLook"));
    let first_row = look.is_some_and(|l| match attr(l, "firstRow") {
        Some(v) => matches!(v, "1" | "true" | "on"),
        None => attr(l, "val")
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .is_some_and(|v| v & 0x20 != 0),
    });
    fn strong(run: &Inline) -> bool {
        match run {
            Inline::Marked(Mark::Strong, _) => true,
            Inline::Coloured(_, inner)
            | Inline::Marked(Mark::Size(_) | Mark::Language(_), inner) => {
                matches!(inner.as_slice(), [one] if strong(one))
            }
            Inline::Text(t) => t.trim().is_empty(),
            _ => false,
        }
    }
    let bold = |c: &Cell| {
        c.blocks.iter().all(|b| match b {
            Block::Paragraph(runs) => runs.iter().all(strong),
            _ => false,
        })
    };
    if first_row && designed(table) {
        return cells.any(|c| !c.blocks.is_empty());
    }
    let cells: Vec<&Cell> = cells.collect();
    let words = || cells.iter().filter(|c| !c.blocks.is_empty());
    // "Name:" has its answer beside it, and not under it.
    let asks = |c: &&&Cell| matches!(c.blocks.last(), Some(Block::Paragraph(runs)) if plain(runs).trim_end().ends_with(':'));
    words().next().is_some()
        && cells.iter().all(|c| bold(c))
        && words().filter(asks).count() * 2 < words().count()
}

/// Whether a table has a style with a look of its own.
pub(super) fn designed(table: Node) -> bool {
    child(table, "tblPr")
        .and_then(|p| child(p, "tblStyle"))
        .and_then(|s| attr(s, "val"))
        .is_some_and(|s| !matches!(s, "TableGrid" | "TableNormal" | "TableGridLight"))
}

/// Has a column whose cells are all at one side say so once, for all of them.
/// An empty cell has no say, such as those beside the word Total.
pub fn lift_alignment(table: &mut Table, columns: usize) {
    let [heads, places] = [&table.header, &table.rows].map(|rows| starts(rows, columns));
    let sides: Vec<Align> = (0..columns)
        .map(|i| {
            let of = |rows: &[Vec<Cell>], places: &[Vec<usize>]| -> Vec<Align> {
                let cells = rows.iter().flatten().zip(places.iter().flatten());
                let here = cells.filter(|(c, at)| **at == i && !c.blocks.is_empty());
                here.map(|(c, _)| c.align).collect()
            };
            let mut column = of(&table.rows, &places);
            if column.is_empty() {
                // One to fill in is as its heading is.
                column = of(&table.header, &heads);
            }
            let first = column.first().copied().unwrap_or(Align::Auto);
            match column.iter().all(|a| *a == first) {
                true => first,
                false => Align::Auto,
            }
        })
        .collect();
    let rows = table.rows.iter_mut().flatten();
    for (cell, at) in rows.zip(places.iter().flatten()) {
        if sides[*at] != Align::Auto {
            cell.align = Align::Auto;
        }
    }
    // Heading cells follow their column where they can.
    let rows = table.header.iter_mut().flatten();
    for (cell, at) in rows.zip(heads.iter().flatten()) {
        if sides[*at] == cell.align {
            cell.align = Align::Auto;
        }
    }
    if sides.iter().any(|s| *s != Align::Auto) {
        table.align = sides;
    }
}

/// The column that each cell starts in.
fn starts(rows: &[Vec<Cell>], columns: usize) -> Vec<Vec<usize>> {
    // How many rows more a cell from above goes down each column.
    let mut down = vec![0usize; columns];
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut at = 0;
        let mut taken = vec![0; columns];
        let place = |cell: &Cell| {
            while down.get(at).is_some_and(|n| *n > 0) {
                at += 1;
            }
            let start = at.min(columns.saturating_sub(1));
            at += cell.columns;
            for n in taken.iter_mut().take(at).skip(start) {
                *n = cell.rows;
            }
            start
        };
        out.push(row.iter().map(place).collect());
        for (left, new) in down.iter_mut().zip(taken) {
            *left = (*left).max(new).saturating_sub(1);
        }
    }
    out
}
