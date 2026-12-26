// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaTeX's tables.

use super::source::{Input, split};
use super::{Align, Block, Cell, Mark, Reader, Table};
use crate::model::without_mark;

/// Tables wider than this are a mistake in the file.
const MAX_COLUMNS: usize = 200;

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
        let align = columns(&spec);
        let mut table = Table::default();
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut heads = 0;
        let mut lines = 0;
        for text in split(&inside, true) {
            let (text, rules) = without_rules(&text);
            for rule in rules {
                match rule {
                    // A long table may give its first heading and those
                    // that follow. One is enough.
                    "endfirsthead" => rows.clear(),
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
            rows.push(texts.iter().map(|t| self.cell(t)).collect());
        }
        cover(&mut rows);
        // A heading that is the whole table, or that a cell reaches out
        // of, is none.
        let reaches = rows[..heads.min(rows.len())]
            .iter()
            .enumerate()
            .any(|(i, r)| r.iter().any(|c| i + c.rows > heads));
        if heads >= rows.len() || reaches {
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
        table.header = rows;
        table.rows = body;
        if align
            .iter()
            .any(|a| matches!(a, Align::Centre | Align::Right))
        {
            table.align = align;
        }
        Some(table)
    }

    fn cell(&mut self, text: &str) -> Cell {
        let mut cell = Cell::new(Vec::new());
        // The columns say how it lines up, whatever goes for the table.
        let around = std::mem::replace(&mut self.scope().align, Align::Auto);
        let mut inside = text.trim().to_string();
        // `\multicolumn{2}{c}{\multirow{2}{*}{...}}` and the other way
        // round are both written.
        for _ in 0..2 {
            let Some((name, mut input)) = spanning(&inside) else {
                break;
            };
            input.option();
            let count = input.group();
            input.option();
            let how = input.group();
            input.option();
            let count = count.trim().trim_start_matches('-').parse().unwrap_or(1);
            if name == "multicolumn" {
                cell.columns = usize::clamp(count, 1, MAX_COLUMNS);
                cell.align = columns(&how).first().copied().unwrap_or_default();
            } else {
                cell.rows = usize::clamp(count, 1, 1000);
            }
            inside = input.group();
        }
        let blocks = self.blocks(&inside);
        self.scope().align = around;
        cell.blocks = blocks
            .into_iter()
            .flat_map(|b| match b {
                Block::Aligned(side, inner) => {
                    cell.align = side;
                    inner
                }
                // A break before the end shows as an empty line.
                Block::PageBreak | Block::Turn(_) | Block::Space(_) => Vec::new(),
                other => vec![other],
            })
            .collect();
        cell
    }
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
fn without_rules(text: &str) -> (String, Vec<&'static str>) {
    let mut found = Vec::new();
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
                input.group();
            }
            input.option();
            rest = after[after.len() - input.left()..].trim_start();
            continue 'rules;
        }
        return (rest.to_string(), found);
    }
}

/// How each column lines up, from `{l r @{} p{3cm} *{2}{c}}`.
fn columns(spec: &str) -> Vec<Align> {
    let mut out = Vec::new();
    let mut input = Input::new(spec);
    // What `>{\raggedleft}` says of the column that comes next.
    let mut said = None;
    while let Some(c) = input.next() {
        match c {
            'l' | 'X' | 'L' | 'Y' => out.push(said.take().unwrap_or_default()),
            'c' | 'C' => out.push(Align::Centre),
            'r' | 'R' | 'S' | 'd' => {
                input.option();
                out.push(Align::Right);
            }
            'p' | 'm' | 'b' | 'w' => {
                input.group();
                out.push(said.take().unwrap_or_default());
            }
            '>' => {
                let how = input.group();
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
