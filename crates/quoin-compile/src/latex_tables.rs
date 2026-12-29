// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines, colours and widths of a table (issue #416), in LaTeX's words.

use std::fmt::Write as _;
use std::ops::Range;

use typst_html::{HtmlElement, HtmlNode};

use crate::dom::{Placed, contains, tag, text_of, words_of};
use crate::sizes;
use crate::table_look::{self, Edges, Line, Width};

/// About the width of the text, for the columns with a length of their own.
const ROOM: f64 = 450.0;
/// Words this short stay on one line in a column that fits them.
const SHORT: usize = 28;
/// So does a picture of up to this many points.
const PICTURE: f64 = 150.0;
/// The letters across a table that surely fits on the page as it is.
const ACROSS: usize = 60;

pub(crate) struct Table {
    /// Whether there is a line over each place, from the top one to the one
    /// under the last row. Nothing where the table has the usual lines.
    level: Option<Vec<Vec<bool>>>,
    /// Whether there is one before each column, and after the last.
    upright: Vec<bool>,
    columns: Vec<Column>,
    /// How much of the width of the text it takes, up to 1.
    pub(crate) taken: f64,
    heights: Vec<Option<f64>>,
    /// Those of rows that a cell with its words on their side goes over.
    deep: Vec<Option<f64>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    /// As wide as its words.
    Fits,
    /// This much of the width of the others, which is 1 when all are alike.
    Shares(f64),
}

impl Table {
    pub(crate) fn of(table: &HtmlElement, rows: &[Vec<Placed>], columns: usize) -> Self {
        let own = rows.iter().flatten();
        let mut own: Vec<_> = own.filter_map(|c| table_look::lines(c.cell)).collect();
        // One to write or draw in needs a line round each place for that.
        if own.is_empty() && to_fill_in(rows) {
            let line = Some(Line {
                points: 0.5,
                kind: "solid",
                colour: "000000".into(),
            });
            let each = [line.clone(), line.clone(), line.clone(), line];
            own = vec![each; rows.iter().map(Vec::len).sum()];
        }
        let (level, upright) = match own.is_empty() {
            true => (None, vec![false; columns + 1]),
            false => {
                let (level, upright) = lines(rows, &own, columns);
                (Some(level), upright)
            }
        };
        let mut deep = vec![None; rows.len()];
        for (n, row) in rows.iter().enumerate() {
            let turned = |c: &&Placed| c.down > 1 && table_look::turned(c.cell).is_some();
            for c in row.iter().filter(turned) {
                let letters = words_of(c.cell).chars().count();
                table_look::grow(&mut deep, n, c.down, letters);
            }
        }
        Self {
            level,
            upright,
            columns: sizes(table, rows, columns),
            taken: table_look::shares(table, ROOM)
                .filter(|shares| shares.len() == columns)
                .map_or(1.0, |shares| shares.iter().sum::<f64>().clamp(0.05, 1.0)),
            heights: table_look::heights(table),
            deep,
        }
    }

    /// The columns as `tabularx` wants them, each with how its words stand.
    pub(crate) fn columns(&self, standing: &[&str]) -> String {
        let mut out = String::new();
        for (n, (column, standing)) in self.columns.iter().zip(standing).enumerate() {
            if self.upright[n] {
                out.push('|');
            }
            match column {
                Column::Shares(n) if (n - 1.0).abs() < 0.005 => {
                    let _ = write!(out, "{standing}X");
                }
                Column::Shares(n) => {
                    let _ = write!(
                        out,
                        ">{{\\hsize={n:.3}\\hsize\\linewidth=\\hsize}}{standing}X"
                    );
                }
                Column::Fits if standing.contains("raggedleft") => out.push('r'),
                Column::Fits if standing.contains("centering") => out.push('c'),
                Column::Fits => out.push('l'),
            }
        }
        if self.upright.last() == Some(&true) {
            out.push('|');
        }
        out
    }

    /// Whether all of them are only as wide as their words.
    pub(crate) fn is_narrow(&self) -> bool {
        self.columns.iter().all(|c| *c == Column::Fits)
    }

    /// Whether a column is only as wide as its words.
    pub(crate) fn fits(&self, at: usize) -> bool {
        self.columns.get(at) == Some(&Column::Fits)
    }

    /// How wide a cell over some columns is, for `\linewidth*`. Next to one that fits its words nobody knows, and they
    /// are taken to be all as wide as each other.
    pub(crate) fn share(&self, at: &Range<usize>) -> String {
        let all = self.columns.len();
        let each = self.columns[at.clone()].iter().map(|c| match c {
            Column::Shares(n) => Some(*n),
            Column::Fits => None,
        });
        let over = at.len() as f64;
        match each.sum::<Option<f64>>() {
            Some(n) if (n * self.taken - over).abs() > 0.005 => {
                // What the columns share is what the room at the sides of all
                // of them leaves, and what is between these is in the cell.
                let sides = 2.0 * (n - over + 1.0);
                let share = n * self.taken / all as f64 * 1000.0;
                let sign = if sides < 0.0 { '+' } else { '-' };
                format!("{share:.0}/1000{sign}{:.2}\\tabcolsep", sides.abs())
            }
            _ => format!("{}/{all}-2\\tabcolsep", at.len()),
        }
    }

    /// The bars at the two sides of a cell over several columns.
    pub(crate) fn bars(&self, at: &Range<usize>) -> [&'static str; 2] {
        let bar = |on: bool| if on { "|" } else { "" };
        // The one before it belongs to the cell there.
        let first = at.start == 0 && self.upright[0];
        [bar(first), bar(self.upright.get(at.end) == Some(&true))]
    }

    /// The lines over row `n`, or under the last. `usual` is what stands
    /// there in a table that says nothing of its lines.
    pub(crate) fn over(&self, n: usize, usual: bool) -> String {
        let Some(level) = &self.level else {
            return if usual { "\\hline\n" } else { "" }.into();
        };
        let Some(places) = level.get(n) else {
            return String::new();
        };
        if places.iter().all(|p| *p) {
            return "\\hline\n".into();
        }
        let mut out = String::new();
        let mut from = None;
        for (at, on) in places.iter().copied().chain([false]).enumerate() {
            match (on, from) {
                (true, None) => from = Some(at),
                (false, Some(start)) => {
                    let _ = write!(out, "\\cline{{{}-{at}}}", start + 1);
                    from = None;
                }
                _ => {}
            }
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }

    /// What makes row `n` as high as it says.
    pub(crate) fn height(&self, n: usize) -> Option<String> {
        let points = self.heights.get(n).copied().flatten()?;
        Some(format!("\\rule{{0pt}}{{{points:.0}pt}}"))
    }

    /// What makes room under the words of row `n` for those of a cell on
    /// their side that go down past it.
    pub(crate) fn depth(&self, n: usize) -> Option<String> {
        let points = self.deep.get(n).copied().flatten()? - 10.0;
        Some(format!("\\rule[-{points:.0}pt]{{0pt}}{{{points:.0}pt}}"))
    }
}

/// Whether a quarter of the cells or more have nothing in them.
fn to_fill_in(rows: &[Vec<Placed>]) -> bool {
    let cells = || rows.iter().flatten();
    let empty = |c: &&Placed| {
        let drawn = ["img", "svg"].iter().any(|name| contains(c.cell, name));
        !drawn && text_of(c.cell).trim().is_empty()
    };
    cells().filter(empty).count() * 4 >= cells().count()
}

/// The colour behind `cell`. One over several rows has its words in the
/// first of them only, so it goes without.
pub(crate) fn behind(cell: &Placed) -> Option<String> {
    let fill = table_look::fill(cell.cell).filter(|_| cell.down == 1)?;
    Some(format!("\\cellcolor[HTML]{{{fill}}}"))
}

fn lines(rows: &[Vec<Placed>], own: &[Edges], columns: usize) -> (Vec<Vec<bool>>, Vec<bool>) {
    let mut level = vec![vec![false; columns]; rows.len() + 1];
    // In how many of its places each upright line is, and how many it has.
    let mut upright = vec![[0usize; 2]; columns + 1];
    let cells = rows
        .iter()
        .enumerate()
        .flat_map(|(n, row)| row.iter().map(move |c| (n, c)));
    for ((n, cell), [top, right, bottom, left]) in cells.zip(own) {
        let end = (n + cell.down).min(rows.len());
        let across = cell.at..(cell.at + cell.across).min(columns);
        for (row, line) in [(n, top), (end, bottom)] {
            for on in &mut level[row][across.clone()] {
                *on |= line.is_some();
            }
        }
        for (at, line) in [(cell.at, left), (cell.at + cell.across, right)] {
            if let Some([on, all]) = upright.get_mut(at) {
                *on += usize::from(line.is_some());
                *all += 1;
            }
        }
    }
    // LaTeX draws one along the whole table or not at all.
    let upright = upright.iter().map(|[on, all]| on * 2 > *all).collect();
    (level, upright)
}

/// Whether nothing in `el` starts a line of its own, which LaTeX has no way to
/// do in a column that is as wide as its words.
fn on_one_line(el: &HtmlElement) -> bool {
    el.children.iter().all(|c| match c {
        HtmlNode::Element(e) => {
            !["br", "p", "ul", "ol", "dl", "pre", "table", "blockquote"].contains(&&*tag(e))
                && on_one_line(e)
        }
        _ => true,
    })
}

/// Whether every column can be as wide as its words, so that the table is no
/// wider than on the pages (issue #431).
fn narrow(rows: &[Vec<Placed>], columns: usize) -> bool {
    let mut most = vec![0; columns];
    for cell in rows.iter().flatten() {
        if cell.across == 1 && table_look::turned(cell.cell).is_some() {
            continue;
        }
        let letters = text_of(cell.cell).trim().chars().count();
        if cell.across > 1
            || letters > SHORT
            || !on_one_line(cell.cell)
            || sizes::widest(cell.cell).is_some()
        {
            return false;
        }
        most[cell.at] = letters.max(most[cell.at]);
    }
    // The room between two columns is about that of two letters.
    most.iter().map(|n| n + 2).sum::<usize>() <= ACROSS
}

/// How wide each column is. One that fits its words keeps them on one line,
/// so where they are long it shares the room like the others.
fn sizes(table: &HtmlElement, rows: &[Vec<Placed>], columns: usize) -> Vec<Column> {
    let alike = vec![Column::Shares(1.0); columns];
    let Some(widths) = table_look::widths(table).filter(|w| w.len() == columns) else {
        return match narrow(rows, columns) {
            true => vec![Column::Fits; columns],
            false => alike,
        };
    };
    let shares = table_look::shares(table, ROOM);
    if let Some(shares) = shares {
        let all: f64 = shares.iter().sum();
        let of = |s: &f64| Column::Shares(s / all * columns as f64);
        return shares.iter().map(of).collect();
    }
    let short = |at: usize| {
        let cells = rows
            .iter()
            .flatten()
            .filter(|c| c.at == at && c.across == 1);
        // A column as wide as its words is as wide as its pictures too.
        let mut cells = cells.map(|c| {
            let picture = sizes::widest(c.cell).unwrap_or(0.0);
            let letters = text_of(c.cell).trim().chars().count();
            let turned = table_look::turned(c.cell).is_some();
            turned || letters <= SHORT && picture <= PICTURE && on_one_line(c.cell)
        });
        cells.all(|fits| fits)
    };
    let fits: Vec<bool> = widths
        .iter()
        .enumerate()
        .map(|(at, w)| *w == Width::Auto && short(at))
        .collect();
    let part = |w: &Width| match w {
        Width::Part(n) => *n,
        _ => 1.0,
    };
    let sharing = || widths.iter().zip(&fits).filter(|(_, fits)| !**fits);
    let all: f64 = sharing().map(|(w, _)| part(w)).sum();
    let many = sharing().count() as f64;
    if many == 0.0 {
        return alike;
    }
    let of = |(w, fits): (&Width, &bool)| match fits {
        true => Column::Fits,
        false => Column::Shares(part(w) / all * many),
    };
    widths.iter().zip(&fits).map(of).collect()
}
