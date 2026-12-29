// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables of a web page, and those that only lay it out.

use super::blocks::{MOST_NESTED, Page, State};
use super::dom::Id;
use super::look::Look;
use super::tidy::closed;
use crate::model::{Align, Block, Cell, Mark, Table, known_shades, without_mark};

/// No table that somebody reads has more columns or rows in one cell.
const MOST_ACROSS: usize = 200;
const MOST_DOWN: usize = 2_000;

impl Page<'_> {
    pub(super) fn table(&mut self, id: Id, s: State, out: &mut Vec<Block>) {
        let dom = self.dom;
        let mut heads = 0;
        let mut rows: Vec<Id> = Vec::new();
        let mut caption = None;
        for &part in dom.kids(id) {
            match dom.name(part) {
                "caption" => caption = Some(part),
                "thead" | "tbody" | "tfoot" => {
                    let of_part = dom.kids(part).iter().filter(|r| dom.is(**r, "tr"));
                    rows.extend(of_part);
                    if dom.is(part, "thead") {
                        heads = rows.len();
                    }
                }
                _ => {}
            }
        }
        let cells = |row: &Id| -> Vec<Id> {
            let cell = |c: &&Id| matches!(dom.name(**c), "td" | "th");
            dom.kids(*row).iter().filter(cell).copied().collect()
        };
        // What a row says goes for each of its cells.
        let of_rows: Vec<Look> = rows.iter().map(|r| self.rules.of(dom, *r)).collect();
        let rows: Vec<Vec<Id>> = rows.iter().map(cells).collect();
        let lays_out = matches!(dom.attr(id, "role"), Some("presentation" | "none"))
            || rows.iter().flatten().nth(1).is_none()
            || dom.within(id).skip(1).any(|n| dom.is(n, "table"))
            || s.nested >= MOST_NESTED;
        if lays_out {
            for cell in rows.into_iter().flatten() {
                out.extend(self.blocks(cell, s));
            }
            return;
        }
        if heads == 0 {
            // Headings at the side do not make a row of them.
            let all_heads = |r: &&Vec<Id>| r.len() > 1 && r.iter().all(|c| dom.is(*c, "th"));
            heads = rows.iter().take_while(all_heads).count();
        }

        let mut made: Vec<Vec<Cell>> = Vec::new();
        // How many more rows the cells from above fill in each column.
        let mut taken: Vec<usize> = Vec::new();
        let mut sides: Vec<Vec<Align>> = Vec::new();
        let count = rows.len();
        let mut gone = 0;
        for (n, row) in rows.into_iter().enumerate() {
            // One with no cells at all does not show.
            if row.is_empty() && taken.iter().all(|t| *t == 0) {
                gone += usize::from(n < heads);
                continue;
            }
            let mut cells = Vec::new();
            let mut at = 0;
            for id in row {
                while taken.get(at).is_some_and(|t| *t > 0) {
                    at += 1;
                }
                let number = |key: &str| dom.attr(id, key).and_then(|v| v.trim().parse().ok());
                let columns = number("colspan").unwrap_or(1).clamp(1, MOST_ACROSS);
                let down = match number("rowspan") {
                    Some(0) => count - n,
                    said => said.unwrap_or(1).clamp(1, MOST_DOWN).min(count - n),
                };
                let look = self.rules.of(dom, id);
                let within = s.with("tr", &of_rows[n]).with(dom.name(id), &look);
                let align = within.align;
                let head = dom.is(id, "th") && n >= heads;
                let mut cell = Cell::new(self.blocks(id, within.inner()));
                if head {
                    bold(&mut cell.blocks);
                }
                (cell.columns, cell.rows) = (columns, down);
                cell.fill = look.behind.or(of_rows[n].behind);
                cell.align = align;
                if taken.len() < at + columns {
                    taken.resize(at + columns, 0);
                    sides.resize(at + columns, Vec::new());
                }
                if columns == 1 && n >= heads {
                    sides[at].push(align);
                }
                taken[at..at + columns].fill(down);
                at += columns;
                cells.push(cell);
            }
            // A row that ends early is filled out.
            made.push(cells);
            for t in &mut taken {
                *t = t.saturating_sub(1);
            }
        }
        heads -= gone;
        let across = taken.len();
        fill_out(&mut made, across);
        // One that a cell reaches out of is no heading, nor is all there is.
        let reaches = |(n, r): (usize, &Vec<Cell>)| r.iter().any(|c| n + c.rows > heads);
        if heads >= made.len() || made.iter().take(heads).enumerate().any(reaches) {
            heads = 0;
        }

        let mut table = Table::default();
        let fills = made.iter().enumerate();
        let fills = fills.flat_map(|(n, r)| r.iter().map(move |c| (n, c.fill)));
        let shades = known_shades(&fills.collect::<Vec<_>>());
        if let Some((shades, colour)) = shades {
            (table.shades, table.colour) = (shades, colour);
            made.iter_mut().flatten().for_each(|c| c.fill = None);
        }
        // What a whole column does, its cells need not say.
        let whole = |all: &Vec<Align>| {
            let first = all.first().copied().unwrap_or_default();
            let same = all.iter().all(|a| *a == first);
            if same { first } else { Align::Auto }
        };
        let align: Vec<Align> = sides.iter().map(whole).collect();
        if align.iter().any(|a| *a != Align::Auto) {
            table.align = align;
        }
        settle_sides(&mut made, &table.align, heads);
        for cell in made.iter_mut().take(heads).flatten() {
            for block in &mut cell.blocks {
                if let Block::Paragraph(runs) = block {
                    *runs = without_mark(std::mem::take(runs), Mark::Strong);
                }
            }
        }
        table.rows = made.split_off(heads);
        table.header = made;

        let mut runs = Vec::new();
        let mut words = Vec::new();
        if let Some(caption) = caption {
            self.inside(caption, State::default(), &mut runs);
            closed(&mut runs, Align::Auto, &mut words);
        }
        let table = Block::Table(table);
        match words.pop() {
            Some(Block::Paragraph(words)) => {
                let (_, words) = crate::docx::split_caption(&words, None);
                out.push(Block::Figure {
                    content: Box::new(table),
                    caption: Some(words),
                    label: None,
                    kind: None,
                    across: false,
                });
            }
            _ => out.push(table),
        }
    }
}

/// Gives the rows that end early the cells that they lack.
fn fill_out(rows: &mut [Vec<Cell>], across: usize) {
    // How far down the cells from above reach, by how many columns.
    let mut from_above = vec![0; rows.len()];
    for n in 0..rows.len() {
        for c in &rows[n] {
            for below in from_above.iter_mut().skip(n + 1).take(c.rows - 1) {
                *below += c.columns;
            }
        }
        let has: usize = rows[n].iter().map(|c| c.columns).sum::<usize>() + from_above[n];
        for _ in has..across {
            rows[n].push(Cell::new(Vec::new()));
        }
    }
}

/// Leaves cells to say how they line up only where their column does not.
fn settle_sides(rows: &mut [Vec<Cell>], columns: &[Align], heads: usize) {
    let mut taken = vec![0_usize; columns.len()];
    for (n, row) in rows.iter_mut().enumerate() {
        let mut at = 0;
        for cell in row {
            while taken.get(at).is_some_and(|t| *t > 0) {
                at += 1;
            }
            let of_column = columns.get(at).copied().unwrap_or_default();
            // The middle is where most browsers have a heading anyway.
            if cell.align == of_column || n < heads && cell.align == Align::Centre {
                cell.align = Align::Auto;
            }
            let end = (at + cell.columns).min(taken.len());
            if at < end {
                taken[at..end].fill(cell.rows);
            }
            at += cell.columns;
        }
        for t in &mut taken {
            *t = t.saturating_sub(1);
        }
    }
}

/// A heading at the side of a table stands out as it does on the page.
fn bold(blocks: &mut [Block]) {
    for block in blocks {
        if let Block::Paragraph(runs) = block {
            let runs = std::mem::take(runs);
            *block = Block::Paragraph(vec![crate::model::Inline::Marked(Mark::Strong, runs)]);
        }
    }
}
