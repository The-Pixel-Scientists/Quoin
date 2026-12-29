// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaTeX's tables.

use super::source::{Input, split};
use super::{Align, Block, Cell, Mark, Reader, Table, centimetres, parts};
use crate::model::{Space, known_shades, shares, without_mark};
use quoin_source::{Lines, Room, Way};

/// Tables wider than this are a mistake in the file.
const MAX_COLUMNS: usize = 200;

/// About how wide the text of a page is, in centimetres.
const TEXT: f64 = 16.0;

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Width {
    /// As wide as what is in it.
    Fits,
    /// This much of the text's width.
    Part(f64),
    /// A share of what the others leave, 1 for most.
    Rest(f64),
}

/// Lines and spaces between rows, and how many groups each takes along.
const RULES: &[(&str, usize)] = &[
    ("hline", 0),
    ("toprule", 0),
    ("midrule", 0),
    ("bottomrule", 0),
    ("endhead", 0),
    ("endfirsthead", 0),
    ("endfoot", 0),
    ("endlastfoot", 0),
    ("cline", 1),
    ("cmidrule", 1),
    ("addlinespace", 0),
    ("specialrule", 3),
    ("noalign", 1),
    ("rowcolor", 1),
    ("morecmidrules", 0),
];

const ACROSS: [&str; 4] = ["hline", "toprule", "midrule", "bottomrule"];

impl Reader<'_> {
    /// Reads the table environment that has just begun.
    pub(super) fn table(&mut self, name: &str, whole: &str) -> Option<Table> {
        self.input.option();
        if matches!(whole, "tabularx" | "tabulary") || name == "tabular*" {
            self.input.group();
            self.input.option();
        }
        let spec = self.input.group();
        let inside = self.input.environment(name);
        if !self.body {
            return None;
        }
        let bars = spec.contains('|');
        let spec = columns(&spec);
        let align: Vec<Align> = spec.iter().map(|(align, _)| *align).collect();
        let mut table = Table::default();
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut heads = 0;
        let mut lines = 0;
        let mut heights = Vec::new();
        // The columns that have a line of their own, and whether the table
        // has only such lines.
        let mut under = Vec::new();
        let mut only = true;
        // Before which rows a line goes all the way across.
        let mut across = Vec::new();
        let stripes = self.stripes.clone();
        for text in split(&inside, true) {
            let (text, rules, some, behind) = without_rules(&text);
            only &= rules.iter().all(|r| matches!(*r, "cline" | "cmidrule"));
            under.extend(some);
            if rules.iter().any(|r| ACROSS.contains(r)) {
                across.push(rows.len());
            }
            for rule in rules {
                match rule {
                    // A long table may give its first heading and those
                    // that follow. One is enough.
                    "endfirsthead" => {
                        rows.clear();
                        heights.clear();
                        across.clear();
                    }
                    "endhead" => heads = rows.len(),
                    "midrule" if heads == 0 => heads = rows.len(),
                    "hline" if !rows.is_empty() => {
                        lines += 1;
                        if lines == 1 && heads == 0 {
                            heads = rows.len();
                        }
                    }
                    _ => {}
                }
            }
            let texts = split(&text, false);
            // A row of empty cells is there to be filled in.
            if texts.len() == 1 && texts[0].trim().is_empty() {
                continue;
            }
            heights.push(height(&text));
            // The colour of a row is behind each of its cells.
            let n = rows.len() + 1;
            let behind = match (&behind, &stripes) {
                (Some(said), _) => self.colour_in(said),
                (None, Some((first, each))) if n >= *first => each[(n + 1) % 2].clone(),
                _ => None,
            };
            rows.push(texts.iter().map(|t| self.cell(t, &behind)).collect());
        }
        cover(&mut rows);
        // A heading that is the whole table, or that a cell reaches out
        // of, is none.
        let reaches = rows[..heads.min(rows.len())]
            .iter()
            .enumerate()
            .any(|(i, r)| r.iter().any(|c| i + c.rows > heads));
        // A place to write in is no heading. The one in the corner has none.
        let mut places = rows.iter().take(heads).flat_map(|r| r.iter().skip(1));
        let to_fill_in = places.any(|c| {
            let empty = |b: &Block| matches!(b, Block::Space(_));
            c.blocks.iter().all(empty)
        });
        if heads >= rows.len() || reaches || to_fill_in {
            heads = 0;
        }
        if rows.is_empty() {
            return None;
        }
        let body = rows.split_off(heads);
        // A heading is bold anyway.
        for block in rows.iter_mut().flatten().flat_map(|c| &mut c.blocks) {
            if let Block::Paragraph(runs) = block {
                *runs = without_mark(std::mem::take(runs), Mark::Strong);
            }
        }
        let fills = rows.iter().chain(&body).enumerate();
        let fills = fills.flat_map(|(n, row)| row.iter().map(move |c| (n, c.fill)));
        let shades = known_shades(&fills.collect::<Vec<_>>());
        if let Some((shades, colour)) = shades {
            (table.shades, table.colour) = (shades, colour);
        }
        table.room = Room::of(&heights);
        // Lines to write on, each after what goes there.
        if only && !under.is_empty() && under.iter().all(|n| n.is_some_and(|n| n % 2 == 0)) {
            table.lines = Lines::Signing;
        } else if !bars && under.is_empty() {
            across.dedup();
            let count = rows.len() + body.len();
            table.lines = match &across[..] {
                [] => Lines::None,
                [1] if count > 1 => Lines::Top,
                all if count > 2 && all.len() == count + 1 => Lines::Across,
                // Three, as in most papers, go by the look of the document.
                _ => Lines::Document,
            };
        }
        table.header = rows;
        table.rows = body;
        if shades.is_some() {
            let cells = table.header.iter_mut().chain(&mut table.rows).flatten();
            cells.for_each(|c| c.fill = None);
        }
        if align
            .iter()
            .any(|a| matches!(a, Align::Centre | Align::Right))
        {
            table.align = align;
        }
        let across = (table.header.iter().chain(&table.rows))
            .map(|r| r.iter().map(|c| c.columns).sum::<usize>())
            .max();
        // Elsewhere a capital letter is a column of the file's own, such as maths.
        let fills = matches!(whole, "tabularx" | "tabulary");
        let own = !fills && spec.iter().any(|c| matches!(c.1, Width::Rest(_)));
        if !own && across.is_some_and(|n| n <= spec.len()) {
            table.widths = widths(&spec);
        }
        Some(table)
    }

    /// The colour that `said`, such as `[HTML]{FFC000}`, names.
    fn colour_in(&mut self, said: &str) -> Option<String> {
        let inner = self.input.within(said);
        let around = std::mem::replace(&mut self.input, inner);
        let colour = self.colour();
        self.input = around;
        colour
    }

    /// One cell, with the colour `behind` it that its row has.
    fn cell(&mut self, text: &str, behind: &Option<String>) -> Cell {
        let mut cell = Cell::new(Vec::new());
        // The columns say how it lines up, whatever goes for the table, and
        // one set smaller all over is only a table.
        let around = self.scope().clone();
        self.scope().align = Align::Auto;
        self.scope().size = None;
        let mut inside = text.trim().to_string();
        // `\multicolumn{2}{c}{\multirow{2}{*}{...}}` and the other way
        // round are both written.
        let mut behind = behind.clone();
        for turn in 0..3 {
            // What only holds the row open.
            while let Some(rest) = after_strut(&inside) {
                inside = rest;
            }
            if let Some(said) = inside.strip_prefix("\\cellcolor") {
                let mut input = self.input.within(said);
                input.option();
                input.group();
                while input.option().is_some() {}
                let words = said.len() - input.left();
                behind = self.colour_in(&said[..words]);
                inside = said[words..].trim_start().to_string();
            }
            let Some((name, mut input)) = spanning(&inside).filter(|_| turn < 2) else {
                break;
            };
            // `\multirow` may say first where it starts from.
            input.option();
            let count = input.group();
            input.option();
            let how = input.group();
            input.option();
            let count = count.trim().trim_start_matches('-').parse().unwrap_or(1);
            if name == "multicolumn" {
                cell.columns = usize::clamp(count, 1, MAX_COLUMNS);
                cell.align = columns(&how).first().map(|c| c.0).unwrap_or_default();
            } else {
                cell.rows = usize::clamp(count, 1, 1000);
            }
            inside = input.group();
        }
        self.behind = behind;
        if let Some(high) = room(&inside) {
            cell.fill = self.behind.take().and_then(|c| parts_of(&c));
            *self.scope() = around;
            cell.blocks.push(Block::Space(Space::High(high)));
            return cell;
        }
        cell.turned = turned(&inside);
        let blocks = self.blocks(&inside);
        *self.scope() = around;
        cell.fill = self.behind.take().and_then(|c| parts_of(&c));
        cell.blocks = blocks
            .into_iter()
            .flat_map(|b| match b {
                Block::Aligned(side, inner) => {
                    cell.align = side;
                    inner
                }
                // A break before the end shows as an empty line.
                Block::PageBreak
                | Block::ColumnBreak
                | Block::NewPage(..)
                | Block::Turn(_)
                | Block::Space(_) => Vec::new(),
                other => vec![other],
            })
            .collect();
        cell
    }
}

/// The red, green and blue of six digits, for behind words.
fn parts_of(colour: &str) -> Option<[u8; 3]> {
    let [_, parts @ ..] = u32::from_str_radix(colour, 16).ok()?.to_be_bytes();
    // White is the paper.
    (parts != [255; 3]).then_some(parts)
}

/// What comes after a rule with no width at the start of `text`.
fn after_strut(text: &str) -> Option<String> {
    let mut input = Input::new(text.strip_prefix("\\rule")?);
    input.option();
    let none = centimetres(&input.group()).is_some_and(|wide| wide == 0.0);
    input.group();
    let rest = text[text.len() - input.left()..].trim_start();
    (none && !rest.is_empty()).then(|| rest.to_owned())
}

/// Which way the words of a cell read, where the whole of it is on its side.
fn turned(text: &str) -> Option<Way> {
    if text.contains("\\begin{sideways}") {
        return Some(Way::Up);
    }
    let (before, rest) = text.split_once("\\rotatebox")?;
    let bare = before.is_empty()
        || [
            "\\raisebox",
            "\\cellcolor",
            "\\textbf{",
            "\\centering",
            "\\rule",
            "{",
        ]
        .iter()
        .any(|name| before.starts_with(name));
    let mut input = Input::new(rest);
    while input.option().is_some() {}
    let angle: f64 = input.group().trim().parse().ok()?;
    input.group();
    let alone = input.up_to("\0").trim_matches([' ', '}', '\n']).is_empty();
    let turns = (angle.round() as i64).rem_euclid(360);
    match (bare && alone, turns) {
        // LaTeX counts the other way round.
        (true, 90) => Some(Way::Up),
        (true, 270) => Some(Way::Down),
        _ => None,
    }
}

/// How high the empty space is that `text` is, in centimetres, held open by a
/// rule with no width that goes down from the line.
fn room(text: &str) -> Option<f64> {
    let (down, high) = (text.trim().strip_prefix("\\rule[-")?)
        .strip_suffix("pt}")?
        .split_once("pt]{0pt}{")?;
    let high: f64 = high.parse().ok().filter(|_| down == high)?;
    Some((high / 72.0 * 2.54 * 10.0).round() / 10.0)
}

/// How high a row is made by a rule with no width, in points.
fn height(row: &str) -> Option<f64> {
    let (_, rest) = row.split_once("\\rule{0pt}{")?;
    let (high, _) = rest.split_once('}')?;
    high.trim().strip_suffix("pt")?.trim().parse().ok()
}

/// Takes out the cells under one that spans rows, which LaTeX has empty,
/// and holds spans to the rows there are.
fn cover(rows: &mut [Vec<Cell>]) {
    let count = rows.len();
    // By column, how many more rows are taken from above.
    let mut taken: Vec<usize> = Vec::new();
    for (at, row) in rows.iter_mut().enumerate() {
        let mut column = 0;
        let mut kept = Vec::new();
        for mut cell in row.drain(..) {
            let width = cell.columns;
            if taken.len() < column + width {
                taken.resize(column + width, 0);
            }
            let covered = taken[column..column + width].iter().any(|t| *t > 0);
            cell.rows = cell.rows.min(count - at);
            for t in &mut taken[column..column + width] {
                *t = if covered {
                    t.saturating_sub(1)
                } else {
                    cell.rows - 1
                };
            }
            column += width;
            if !covered {
                kept.push(cell);
            }
        }
        for t in taken.iter_mut().skip(column) {
            *t = t.saturating_sub(1);
        }
        *row = kept;
    }
    // Rows LaTeX leaves short get their last cells.
    let mut covered: Vec<usize> = Vec::new();
    let widest = rows
        .iter()
        .map(|r| r.iter().map(|c| c.columns).sum::<usize>())
        .max()
        .unwrap_or(0);
    for row in rows {
        covered.retain(|n| *n > 0);
        let own: usize = row.iter().map(|c| c.columns).sum();
        for _ in own + covered.len()..widest {
            row.push(Cell::new(Vec::new()));
        }
        covered.iter_mut().for_each(|n| *n -= 1);
        for cell in row.iter().filter(|c| c.rows > 1) {
            covered.extend(std::iter::repeat_n(cell.rows - 1, cell.columns));
        }
    }
}

fn spanning(text: &str) -> Option<(&'static str, Input)> {
    ["multicolumn", "multirow"].into_iter().find_map(|name| {
        let rest = text.strip_prefix('\\')?.strip_prefix(name)?;
        (!rest.starts_with(|c: char| c.is_ascii_alphabetic()))
            .then(|| (name, Input::new(rest.trim_start_matches('*'))))
    })
}

/// A row without the lines and spaces at its start, and what they were.
/// Then, for each line under only some of the columns, which one that is
/// where it is one.
/// Last, what is said of the colour of the row.
fn without_rules(
    text: &str,
) -> (
    String,
    Vec<&'static str>,
    Vec<Option<usize>>,
    Option<String>,
) {
    let mut behind = None;
    let mut found = Vec::new();
    let mut under = Vec::new();
    let mut rest = text.trim();
    'rules: loop {
        for (name, takes) in RULES {
            let Some(after) = rest.strip_prefix('\\').and_then(|r| r.strip_prefix(name)) else {
                continue;
            };
            if after.starts_with(|c: char| c.is_ascii_alphabetic()) {
                continue;
            }
            found.push(*name);
            let mut input = Input::new(after);
            input.option();
            if input.take('(') {
                input.up_to(")");
            }
            for _ in 0..*takes {
                let said = input.group();
                if matches!(*name, "cline" | "cmidrule") {
                    let one = said.split_once('-').filter(|(a, b)| a.trim() == b.trim());
                    under.push(one.and_then(|(a, _)| a.trim().parse().ok()));
                }
            }
            if *name == "rowcolor" {
                behind = Some(after[..after.len() - input.left()].to_owned());
            }
            input.option();
            rest = after[after.len() - input.left()..].trim_start();
            continue 'rules;
        }
        return (rest.to_string(), found, under, behind);
    }
}

/// The shares of columns that together take the width of the text, or most of
/// it. Columns as wide as their words say nothing, and nor do narrow ones.
fn widths(columns: &[(Align, Width)]) -> Vec<f64> {
    let parts = |c: &(Align, Width)| match c.1 {
        Width::Part(w) => w,
        _ => 0.0,
    };
    let rests = |c: &(Align, Width)| match c.1 {
        Width::Rest(n) => n,
        _ => 0.0,
    };
    let (taken, rest): (f64, f64) = (
        columns.iter().map(parts).sum(),
        columns.iter().map(rests).sum(),
    );
    let left = (1.0 - taken).max(0.1 * rest);
    let all: Vec<f64> = columns
        .iter()
        .map(|c| {
            parts(c)
                + if rest > 0.0 {
                    rests(c) / rest * left
                } else {
                    0.0
                }
        })
        .collect();
    let known = all.iter().all(|w| *w > 0.0);
    match known && (rest > 0.0 || taken > 0.7) {
        true => shares(&all),
        false => Vec::new(),
    }
}

/// How each column lines up and how wide it is, from
/// `{l r @{} p{3cm} *{2}{c}}`.
fn columns(spec: &str) -> Vec<(Align, Width)> {
    let mut out = Vec::new();
    let mut input = Input::new(spec);
    // What `>{\raggedleft}` says of the column that comes next.
    let mut said = None;
    let mut rest = 1.0;
    while let Some(c) = input.next() {
        match c {
            'X' | 'L' | 'Y' => {
                let width = Width::Rest(std::mem::replace(&mut rest, 1.0));
                out.push((said.take().unwrap_or_default(), width));
            }
            'l' => out.push((said.take().unwrap_or_default(), Width::Fits)),
            'C' => out.push((Align::Centre, Width::Rest(1.0))),
            'c' => out.push((Align::Centre, Width::Fits)),
            'r' | 'R' | 'S' | 'd' => {
                input.option();
                let width = if c == 'R' {
                    Width::Rest(1.0)
                } else {
                    Width::Fits
                };
                out.push((Align::Right, width));
            }
            'p' | 'm' | 'b' | 'w' => {
                input.option();
                let width = input.group();
                let part = parts::share(&width);
                let part = part.or_else(|| centimetres(&width).map(|cm| cm / TEXT));
                let width = part.filter(|w| *w > 0.0).map_or(Width::Fits, Width::Part);
                out.push((said.take().unwrap_or_default(), width));
            }
            '>' => {
                let how = input.group();
                rest = how
                    .split_once("\\hsize=")
                    .and_then(|(_, n)| n.split_once("\\hsize")?.0.trim().parse().ok())
                    .filter(|n| (0.05..=20.0).contains(n))
                    .unwrap_or(1.0);
                said = match () {
                    () if how.contains("\\raggedleft") => Some(Align::Right),
                    () if how.contains("\\centering") => Some(Align::Centre),
                    () => None,
                };
            }
            // Lines, and text between columns.
            '@' | '!' | '<' => {
                input.group();
            }
            '*' => {
                let count = input.group().trim().parse().unwrap_or(1);
                let inner = columns(&input.group());
                for _ in 0..usize::min(count, MAX_COLUMNS) {
                    out.extend(&inner);
                    if out.len() > MAX_COLUMNS {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out.truncate(MAX_COLUMNS);
    out
}

/// AASTeX's `deluxetable` as an ordinary table.
pub(super) fn plain_table(spec: &str, inside: &str) -> String {
    let find = |name: &str| -> Option<String> {
        let at = inside.find(name)?;
        let mut input = Input::new(&inside[at + name.len()..]);
        Some(input.group())
    };
    let caption = find("\\tablecaption").unwrap_or_default();
    let head = find("\\tablehead")
        .unwrap_or_default()
        .replace("\\colhead", "");
    let data = inside
        .split_once("\\startdata")
        .map(|(_, d)| d.split("\\enddata").next().unwrap_or(d))
        .unwrap_or_default();
    let notes = find("\\tablecomments").unwrap_or_default();
    format!(
        "\\begin{{table}}\\caption{{{caption}}}\\begin{{tabular}}{{{spec}}}{head}\\\\\\midrule {data}\\end{{tabular}}\n\n{notes}\\end{{table}}"
    )
}
