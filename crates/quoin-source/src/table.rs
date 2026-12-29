//! Edits to the shape of a table or grid: its rows, columns, merged cells
//! and header.
//!
//! Cells are read as Typst places them: row by row, each in the first place
//! that no cell above reaches into. Rows are counted down the whole table,
//! with those of the header first and the footer's last. A table whose cells
//! say where they go, or whose column count Quoin cannot read, is refused,
//! so an edit never guesses at the layout.

mod cells;
mod lines;
mod look;
mod turn;
mod widths;
pub use cells::{Block as CellBlock, CellWords, CellsChange};
pub(crate) use lines::on_one_line;
pub(crate) use look::is_known;
pub use look::{LIGHT_WORDS, Lines, Room, Shades, is_dark, pale};

use std::collections::HashMap;
use std::ops::Range;

use serde::Deserialize;
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::order::in_order;
use crate::turned::{turned, upright};
use crate::{Document, EditError, Patch, callee_name, find_node_at};

/// Functions whose positional arguments are cells.
const GRIDS: &[&str] = &["table", "grid"];

/// Settings of a table that may have one value for each column.
const BY_COLUMN: &[&str] = &["align", "fill", "stroke", "inset"];

/// What can be done from the cell that the cursor is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableChange {
    RowAbove,
    RowBelow,
    /// Puts the same row again under it (issue #504).
    CopyRow,
    DeleteRow,
    RowUp,
    RowDown,
    ColumnBefore,
    ColumnAfter,
    DeleteColumn,
    ColumnLeft,
    ColumnRight,
    /// Makes the first row the header, or the header ordinary rows.
    Header,
    MergeRight,
    MergeDown,
    Split,
    AlignLeft,
    AlignCentre,
    AlignRight,
    /// Puts the rows under the header in the order of this column.
    SortUp,
    SortDown,
    /// Makes the table as wide as the text (issue #431).
    Wide,
    /// Makes each column as wide as what is in it.
    Fit,
    /// Shares the width of the text by what is in each column (issue #517).
    Suit,
    /// Makes all of the columns as wide as each other.
    Even,
}

/// One cell as written.
#[derive(Debug, Clone)]
struct Cell {
    range: Range<usize>,
    /// Where it is, counted in its own part of the table.
    row: usize,
    column: usize,
    columns: usize,
    rows: usize,
    /// Its settings other than what it spans, when it is a `table.cell(..)`.
    settings: Vec<(String, String)>,
    /// What is in it, with its brackets or as code.
    body: String,
    is_call: bool,
}

/// The header, the cells below it or the footer.
#[derive(Debug, Default)]
struct Part {
    /// The whole call of a header or footer.
    call: Option<Range<usize>>,
    /// Its settings, such as `repeat: false`.
    settings: Vec<String>,
    /// Written `table.header[A][B]`.
    trailing: bool,
    /// Has lines of its own. Which row they are under would have to be
    /// guessed, so it stays as it is written.
    lines: bool,
    cells: Vec<Cell>,
    rows: usize,
}

/// A setting with one value for each column.
struct ByColumn {
    range: Range<usize>,
    values: Vec<String>,
}

/// What an edit needs to know about one table.
struct Shape {
    /// `table` or `grid`.
    name: String,
    columns: usize,
    /// The value of `columns:`, and the widths when it is an array.
    count: Option<(Range<usize>, Option<Vec<String>>)>,
    by_column: Vec<ByColumn>,
    align: Option<(Range<usize>, SyntaxKind)>,
    header: Option<Part>,
    body: Part,
    footer: Option<Part>,
    close_paren: usize,
}

/// A cell as it will be written. `old` is the one it was.
#[derive(Debug, Clone, PartialEq)]
struct New {
    row: usize,
    column: usize,
    columns: usize,
    rows: usize,
    old: Option<usize>,
    /// Instead of what it was.
    text: Option<String>,
}

impl Shape {
    fn parts(&self) -> [Option<&Part>; 3] {
        [self.header.as_ref(), Some(&self.body), self.footer.as_ref()]
    }

    /// Which part a row is in, and its number there.
    fn part_of(&self, row: usize) -> Option<(usize, usize)> {
        let mut left = row;
        for (n, part) in self.parts().into_iter().enumerate() {
            let rows = part.map_or(0, |p| p.rows);
            if left < rows {
                return Some((n, left));
            }
            left -= rows;
        }
        None
    }

    fn header_rows(&self) -> usize {
        self.header.as_ref().map_or(0, |h| h.rows)
    }
}

impl Part {
    /// The cell that covers a place.
    fn at(&self, row: usize, column: usize) -> Option<usize> {
        self.cells.iter().position(|c| {
            (c.row..c.row + c.rows).contains(&row)
                && (c.column..c.column + c.columns).contains(&column)
        })
    }

    fn as_new(&self) -> Vec<New> {
        let cells = self.cells.iter().enumerate();
        cells
            .map(|(n, c)| New {
                row: c.row,
                column: c.column,
                columns: c.columns,
                rows: c.rows,
                old: Some(n),
                text: None,
            })
            .collect()
    }

    /// Gives each cell its place. Refuses cells that do not fit in a row.
    fn place(&mut self, columns: usize) -> Result<(), EditError> {
        let mut taken: Vec<bool> = Vec::new();
        let mut next = 0;
        for cell in &mut self.cells {
            while taken.get(next).copied().unwrap_or(false) {
                next += 1;
            }
            (cell.row, cell.column) = (next / columns, next % columns);
            if cell.columns == 0 || cell.rows == 0 || cell.column + cell.columns > columns {
                return Err(EditError::Locked);
            }
            for row in cell.row..cell.row + cell.rows {
                for column in cell.column..cell.column + cell.columns {
                    let at = row * columns + column;
                    if taken.len() <= at {
                        taken.resize((row + 1) * columns, false);
                    }
                    if std::mem::replace(&mut taken[at], true) {
                        return Err(EditError::Locked);
                    }
                }
            }
        }
        self.rows = taken.len() / columns;
        Ok(())
    }
}

/// A row that came or went, for what stays under the rows around it.
#[derive(Debug, Clone, Copy)]
struct MovedRows {
    part: usize,
    at: usize,
    added: bool,
}

/// A table as it will be.
#[derive(Debug)]
struct Draft {
    /// The cells of the header, the rest and the footer.
    parts: [Option<Vec<New>>; 3],
    columns: usize,
    /// Edits to the settings.
    sides: Vec<(Range<usize>, String)>,
    /// The part, the row in it and the column where the cursor goes.
    to: (usize, usize, usize),
    moved: Option<MovedRows>,
    /// The cursor goes after the words of its cell, not before them.
    after: bool,
}

impl Draft {
    fn of(shape: &Shape, to: (usize, usize, usize)) -> Self {
        Self {
            parts: shape.parts().map(|p| p.map(Part::as_new)),
            columns: shape.columns,
            sides: Vec::new(),
            to,
            moved: None,
            after: false,
        }
    }

    fn part(&mut self, n: usize) -> &mut Vec<New> {
        self.parts[n].get_or_insert_default()
    }

    fn all(&mut self) -> impl Iterator<Item = &mut New> {
        self.parts.iter_mut().flatten().flatten()
    }

    fn add_row(&mut self, shape: &Shape, n: usize, at: usize) {
        // Under the header is the first row of the rest.
        let under = n == 0 && at == shape.header_rows();
        let (n, at) = if under { (1, 0) } else { (n, at) };
        for c in self.part(n) {
            if c.row >= at {
                c.row += 1;
            } else if c.row + c.rows > at {
                c.rows += 1;
            }
        }
        let left = self.to.2;
        let cells = self.part(n);
        let free = |column: &usize| !covered(cells, at, *column);
        let column = (left..shape.columns).chain(0..left).find(free);
        self.to = (n, at, column.unwrap_or(left));
        self.moved = Some(MovedRows {
            part: n,
            at,
            added: true,
        });
    }

    /// Puts the row `row` in once more under itself. Those of a header or a
    /// footer are there once.
    fn copy_row(&mut self, shape: &Shape, n: usize, row: usize) -> Result<(), EditError> {
        if n != 1 {
            return Err(EditError::NoNeighbour);
        }
        let on = |c: &&New| c.row <= row && row < c.row + c.rows;
        let mut again: Vec<New> = self.part(n).iter().filter(on).cloned().collect();
        if again.iter().any(|c| c.rows > 1) {
            return Err(EditError::Merged);
        }
        for c in &mut again {
            c.row += 1;
            let old = c.old.map(|i| &shape.body.cells[i]);
            c.text = old.and_then(|old| {
                let body = without_labels(&old.body)?;
                Some(old.written(&shape.name, c.columns, 1, &body))
            });
        }
        let left = self.to.2;
        self.add_row(shape, n, row + 1);
        self.part(n).extend(again);
        self.to = (n, row + 1, left);
        Ok(())
    }

    fn delete_row(&mut self, shape: &Shape, n: usize, row: usize) -> Result<(), EditError> {
        let rows = shape.parts().map(|p| p.map_or(0, |p| p.rows));
        if rows.iter().sum::<usize>() < 2 {
            return Err(EditError::NoNeighbour);
        }
        let cells = self.part(n);
        cells.retain(|c| c.row != row || c.rows > 1);
        for c in cells {
            if c.row > row {
                c.row -= 1;
            } else if c.row + c.rows > row {
                c.rows -= 1;
            }
        }
        let left = self.to.2;
        self.to = match rows[n] - 1 {
            0 if n == 1 && rows[0] > 0 => (0, rows[0] - 1, left),
            0 if n == 1 => (2, 0, left),
            0 => (1, 0, left),
            rows => (n, row.min(rows - 1), left),
        };
        self.moved = Some(MovedRows {
            part: n,
            at: row,
            added: false,
        });
        Ok(())
    }

    /// Moves the rows of the cell the cursor is in past the ones above or
    /// below.
    fn move_rows(
        &mut self,
        shape: &Shape,
        n: usize,
        own: Range<usize>,
        back: bool,
    ) -> Result<(), EditError> {
        let cells = self.part(n);
        let spans: Vec<_> = cells.iter().map(|c| c.row..c.row + c.rows).collect();
        let trade = Trade::of(&spans, own, back, shape.parts()[n].map_or(0, |p| p.rows))?;
        for (c, span) in cells.iter_mut().zip(&spans) {
            c.row = trade.start_of(span);
        }
        let row = self.to.1;
        self.to.1 = trade.start_of(&(row..row + 1));
        Ok(())
    }

    /// Adds a column at `at` that is set as the one at `like`.
    fn add_column(
        &mut self,
        doc: &Document,
        shape: &Shape,
        at: usize,
        like: usize,
    ) -> Result<(), EditError> {
        for c in self.all() {
            if c.column >= at {
                c.column += 1;
            } else if c.column + c.columns > at {
                c.columns += 1;
            }
        }
        self.columns += 1;
        self.sides
            .extend(each_by_column(shape, |v| v.insert(at, v[like].clone())));
        self.sides
            .push(doc.columns_edit(shape, |w| add_width(w, at))?);
        self.to.2 = at;
        Ok(())
    }

    /// Adds this many columns at the end, set as the last one.
    fn widen(&mut self, doc: &Document, shape: &Shape, by: usize) -> Result<(), EditError> {
        self.columns += by;
        self.sides.extend(each_by_column(shape, |v| {
            let last = v.last().cloned().unwrap_or_default();
            v.resize(v.len() + by, last);
        }));
        let widths = doc.columns_edit(shape, |w| (0..by).for_each(|_| add_width(w, w.len())))?;
        self.sides.push(widths);
        Ok(())
    }

    fn delete_column(
        &mut self,
        doc: &Document,
        shape: &Shape,
        column: usize,
    ) -> Result<(), EditError> {
        if shape.columns < 2 {
            return Err(EditError::NoNeighbour);
        }
        for cells in self.parts.iter_mut().flatten() {
            cells.retain(|c| c.column != column || c.columns > 1);
        }
        for c in self.all() {
            if c.column > column {
                c.column -= 1;
            } else if c.column + c.columns > column {
                c.columns -= 1;
            }
        }
        self.columns -= 1;
        self.sides.extend(each_by_column(shape, |v| {
            v.remove(column);
        }));
        self.sides.push(doc.columns_edit(shape, |w| {
            w.remove(column);
        })?);
        self.to.2 = column.min(self.columns - 1);
        Ok(())
    }

    /// Moves the columns of the cell the cursor is in past the ones beside
    /// them.
    fn move_columns(
        &mut self,
        doc: &Document,
        shape: &Shape,
        own: Range<usize>,
        back: bool,
    ) -> Result<(), EditError> {
        let spans: Vec<_> = self.all().map(|c| c.column..c.column + c.columns).collect();
        let trade = Trade::of(&spans, own, back, shape.columns)?;
        for (c, span) in self.all().zip(&spans) {
            c.column = trade.start_of(span);
        }
        let turn = |v: &mut Vec<String>| {
            v[trade.first.start..trade.second.end].rotate_left(trade.first.len());
        };
        self.sides.extend(each_by_column(shape, turn));
        // A bare count has no widths to change places.
        if matches!(&shape.count, Some((_, Some(_)))) {
            self.sides.push(doc.columns_edit(shape, turn)?);
        }
        let column = self.to.2;
        self.to.2 = trade.start_of(&(column..column + 1));
        Ok(())
    }

    /// Merges cell `i` with the one to its right or below it.
    fn merge(&mut self, shape: &Shape, n: usize, i: usize, right: bool) -> Result<(), EditError> {
        let part = shape.parts()[n].ok_or(EditError::OutOfBounds)?;
        let one = &part.cells[i];
        let beside = match right {
            true => part.at(one.row, one.column + one.columns),
            false => part.at(one.row + one.rows, one.column),
        };
        let j = beside.ok_or(EditError::NoNeighbour)?;
        let other = &part.cells[j];
        let fits = match right {
            true => (other.row, other.rows) == (one.row, one.rows),
            false => (other.column, other.columns) == (one.column, one.columns),
        };
        if !fits {
            return Err(EditError::Merged);
        }
        let text = format!("[{}]", joined(&inside(one)?, &inside(other)?));
        let cells = self.part(n);
        match right {
            true => cells[i].columns += other.columns,
            false => cells[i].rows += other.rows,
        }
        let (columns, rows) = (cells[i].columns, cells[i].rows);
        cells[i].text = Some(one.written(&shape.name, columns, rows, &text));
        cells.remove(j);
        Ok(())
    }

    /// Has the cells of these columns that say their side say this one.
    fn align(&mut self, shape: &Shape, columns: Range<usize>, side: &str) {
        for (part, cells) in shape.parts().into_iter().zip(&mut self.parts) {
            let (Some(part), Some(cells)) = (part, cells) else {
                continue;
            };
            for (c, new) in part.cells.iter().zip(cells) {
                if (c.column..c.column + c.columns) != columns {
                    continue;
                }
                let mut c = c.clone();
                let own = c.settings.iter_mut().find(|(k, _)| k == "align");
                if let Some((_, value)) = own {
                    *value = with_side(value, side);
                    new.text = Some(c.written(&shape.name, c.columns, c.rows, &c.body));
                }
            }
        }
    }
}

impl Document {
    /// The document with the cells that stand in brackets after those in
    /// round ones, as in `table(columns: 2)[a][b]`, among the others.
    fn cells_inside(&self, call: &Range<usize>) -> Result<Option<Self>, EditError> {
        let (start, node, _) = self.table_node(call)?;
        let mut edits = Vec::new();
        let inner = arguments(node, start).into_iter();
        let parts = inner.filter(|(_, a)| {
            let name = a.children().next().and_then(callee_name);
            name.is_some_and(|n| n.ends_with(".header") || n.ends_with(".footer"))
        });
        for (at, part) in std::iter::once((start..start + node.len(), node)).chain(parts) {
            let args = arguments(part, at.start);
            let Some(n) = args
                .iter()
                .position(|(_, a)| a.kind() == SyntaxKind::RightParen)
            else {
                continue;
            };
            let s = self.source();
            let behind: Vec<&str> = args[n + 1..].iter().map(|(r, _)| &s[r.clone()]).collect();
            // `table.header()[a]` is read as it is.
            if behind.is_empty() || n == 0 {
                continue;
            }
            let close = args[n].0.start;
            let text = format!("{})", self.after_last_arg(close, &behind.join(", ")));
            edits.push((close..at.end, text));
        }
        if edits.is_empty() {
            return Ok(None);
        }
        let mut text = self.source().to_string();
        edits.sort_by_key(|(r, _)| r.start);
        for (range, new) in edits.into_iter().rev() {
            text.replace_range(range, &new);
        }
        Ok(Some(Self::open(text, self.config.clone())))
    }

    /// `made` in the document that [`Document::cells_inside`] gave, as a
    /// patch to this one.
    fn as_patch_here(
        &self,
        inside: &Self,
        made: (Patch, usize),
    ) -> Result<(Patch, usize), EditError> {
        let (patch, caret) = made;
        let mut text = inside.source().to_string();
        text.replace_range(patch.range, &patch.text);
        let range = 0..self.source().len();
        Ok((self.without_ends(Patch { range, text }), caret))
    }

    /// The call of a table, where it starts and its name.
    fn table_node(&self, call: &Range<usize>) -> Result<(usize, &SyntaxNode, String), EditError> {
        let root = self.src.root();
        let (start, node) = [call.start, call.start + 1]
            .into_iter()
            .find_map(|at| find_node_at(root, 0, at, SyntaxKind::FuncCall).map(|n| (at, n)))
            .ok_or(EditError::WrongKind)?;
        let name = node.children().next().and_then(callee_name);
        let name = name.filter(|n| GRIDS.contains(&n.as_str()));
        Ok((start, node, name.ok_or(EditError::WrongKind)?))
    }

    /// How many rows a table has, when it can be read.
    pub(crate) fn rows_of(&self, call: &Range<usize>) -> Option<usize> {
        let shape = self.table_shape(call).ok()?;
        Some(shape.parts().into_iter().flatten().map(|p| p.rows).sum())
    }

    fn table_shape(&self, call: &Range<usize>) -> Result<Shape, EditError> {
        self.owned_block_for(call)?;
        let (start, node, name) = self.table_node(call)?;
        let mut shape = Shape {
            name,
            columns: 1,
            count: None,
            by_column: Vec::new(),
            align: None,
            header: None,
            body: Part::default(),
            footer: None,
            close_paren: 0,
        };
        let mut arrays = Vec::new();
        for (r, a) in arguments(node, start) {
            match a.kind() {
                SyntaxKind::RightParen => shape.close_paren = r.start,
                SyntaxKind::Named => {
                    let Some((key, vr, value)) = named(a, r.start) else {
                        continue;
                    };
                    if key == "columns" {
                        let (n, widths) = read_columns(value, &self.source()[vr.clone()])?;
                        shape.columns = n;
                        shape.count = Some((vr, widths));
                    } else if BY_COLUMN.contains(&key.as_str()) {
                        if key == "align" {
                            shape.align = Some((vr.clone(), value.kind()));
                        }
                        if value.kind() == SyntaxKind::Array {
                            let (_, values) = read_columns(value, &self.source()[vr.clone()])?;
                            arrays.push((vr, values.unwrap_or_default()));
                        }
                    }
                }
                SyntaxKind::FuncCall => {
                    let inner = a
                        .children()
                        .next()
                        .and_then(callee_name)
                        .unwrap_or_default();
                    let inner = inner.strip_prefix(&format!("{}.", shape.name));
                    match inner {
                        Some("header" | "footer") => {
                            let mut part = self.table_part(a, &r)?;
                            part.call = Some(r);
                            let place = match inner {
                                Some("header") => &mut shape.header,
                                _ => &mut shape.footer,
                            };
                            if place.replace(part).is_some() {
                                return Err(EditError::Locked);
                            }
                        }
                        Some("hline" | "vline") => {}
                        _ => shape.body.cells.push(self.table_cell(a, r)?),
                    }
                }
                SyntaxKind::Spread => return Err(EditError::Locked),
                _ => shape.body.cells.push(self.table_cell(a, r)?),
            }
        }
        if shape.columns == 0 || shape.close_paren == 0 {
            return Err(EditError::Locked);
        }
        // Typst takes a header under other rows, which is no place for one.
        let calls = [&shape.header, &shape.footer].map(|p| p.as_ref().and_then(|p| p.call.clone()));
        let astray = |c: &Cell| {
            calls[0].as_ref().is_some_and(|h| c.range.start < h.start)
                || calls[1].as_ref().is_some_and(|f| f.start < c.range.start)
        };
        if shape.body.cells.iter().any(astray)
            || matches!(&calls, [Some(h), Some(f)] if f.start < h.start)
        {
            return Err(EditError::Locked);
        }
        let columns = shape.columns;
        for part in [
            shape.header.as_mut(),
            Some(&mut shape.body),
            shape.footer.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            part.place(columns)?;
        }
        let whole = |(range, values): (Range<usize>, Vec<String>)| {
            (values.len() == columns).then_some(ByColumn { range, values })
        };
        shape.by_column = arrays.into_iter().filter_map(whole).collect();
        Ok(shape)
    }

    /// The cells and settings of a header or footer at `range`.
    fn table_part(&self, node: &SyntaxNode, range: &Range<usize>) -> Result<Part, EditError> {
        let mut part = Part {
            trailing: true,
            ..Part::default()
        };
        for (r, a) in arguments(node, range.start) {
            match a.kind() {
                SyntaxKind::Named => part.settings.push(self.source()[r].to_string()),
                SyntaxKind::RightParen => {
                    part.trailing = part.cells.is_empty() && part.settings.is_empty();
                }
                SyntaxKind::Spread => return Err(EditError::Locked),
                SyntaxKind::FuncCall => {
                    let inner = a.children().next().and_then(callee_name);
                    if inner.is_some_and(|n| n.ends_with(".hline") || n.ends_with(".vline")) {
                        part.lines = true;
                        continue;
                    }
                    part.cells.push(self.table_cell(a, r)?);
                }
                _ => part.cells.push(self.table_cell(a, r)?),
            }
        }
        Ok(part)
    }

    fn table_cell(&self, node: &SyntaxNode, range: Range<usize>) -> Result<Cell, EditError> {
        let s = self.source();
        let mut cell = Cell {
            row: 0,
            column: 0,
            columns: 1,
            rows: 1,
            settings: Vec::new(),
            body: s[range.clone()].to_string(),
            is_call: false,
            range,
        };
        let name = node.children().next().and_then(callee_name);
        if node.kind() != SyntaxKind::FuncCall
            || !matches!(name.as_deref(), Some("table.cell" | "grid.cell"))
        {
            return Ok(cell);
        }
        cell.is_call = true;
        let mut body = None;
        for (r, a) in arguments(node, cell.range.start) {
            match a.kind() {
                SyntaxKind::Named => {
                    let (key, vr, value) = named(a, r.start).ok_or(EditError::Locked)?;
                    let spans = match key.as_str() {
                        "colspan" => Some(&mut cell.columns),
                        "rowspan" => Some(&mut cell.rows),
                        // It says where it goes itself.
                        "x" | "y" => return Err(EditError::Locked),
                        _ => None,
                    };
                    match spans {
                        Some(spans) if value.kind() == SyntaxKind::Int => {
                            let n = value.leaf_text().parse();
                            *spans = n.ok().filter(|n| *n < 1000).ok_or(EditError::Locked)?;
                        }
                        Some(_) => return Err(EditError::Locked),
                        None => cell.settings.push((key, s[vr].to_string())),
                    }
                }
                SyntaxKind::Spread => return Err(EditError::Locked),
                SyntaxKind::RightParen => {}
                _ if body.is_none() => body = Some(s[r].to_string()),
                _ => return Err(EditError::Locked),
            }
        }
        cell.body = body.ok_or(EditError::Locked)?;
        Ok(cell)
    }

    /// Patch to do `change` from the cell that covers `row` and `column`,
    /// and where the cursor goes after it.
    pub fn change_table(
        &self,
        call: Range<usize>,
        row: usize,
        column: usize,
        change: TableChange,
    ) -> Result<(Patch, usize), EditError> {
        use TableChange as C;
        if let Some(inside) = self.cells_inside(&call)? {
            // The call starts where it did. Its end is not looked at.
            let made = inside.change_table(call.start..call.start + 1, row, column, change)?;
            return self.as_patch_here(&inside, made);
        }
        let shape = self.table_shape(&call)?;
        let (n, local) = shape.part_of(row).ok_or(EditError::OutOfBounds)?;
        let part = shape.parts()[n].filter(|_| column < shape.columns);
        let part = part.ok_or(EditError::OutOfBounds)?;
        let here = part.at(local, column);
        // Where the last row stops short there is no cell, which Typst
        // shows as an empty one.
        let cell = here.map(|i| &part.cells[i]);
        let (top, left) = cell.map_or((local, column), |c| (c.row, c.column));
        let (rows, columns) = cell.map_or((1, 1), |c| (c.rows, c.columns));
        let mut draft = Draft::of(&shape, (n, top, left));
        match change {
            C::Header => return self.change_header(&shape, left),
            C::RowAbove => draft.add_row(&shape, n, top),
            C::RowBelow => draft.add_row(&shape, n, top + rows),
            C::CopyRow => draft.copy_row(&shape, n, top)?,
            C::DeleteRow => draft.delete_row(&shape, n, top)?,
            C::RowUp => draft.move_rows(&shape, n, top..top + rows, true)?,
            C::RowDown => draft.move_rows(&shape, n, top..top + rows, false)?,
            C::ColumnBefore => draft.add_column(self, &shape, left, left)?,
            C::ColumnAfter => {
                draft.add_column(self, &shape, left + columns, left + columns - 1)?;
            }
            C::DeleteColumn => draft.delete_column(self, &shape, left)?,
            C::ColumnLeft => draft.move_columns(self, &shape, left..left + columns, true)?,
            C::ColumnRight => draft.move_columns(self, &shape, left..left + columns, false)?,
            C::MergeRight | C::MergeDown => {
                let i = here.ok_or(EditError::NoNeighbour)?;
                draft.merge(&shape, n, i, change == C::MergeRight)?;
            }
            C::Split => {
                let i = here.filter(|_| rows * columns > 1);
                let i = i.ok_or(EditError::WrongKind)?;
                let cell = &mut draft.part(n)[i];
                (cell.columns, cell.rows) = (1, 1);
            }
            C::AlignLeft | C::AlignCentre | C::AlignRight => {
                let side = match change {
                    C::AlignLeft => "left",
                    C::AlignCentre => "center",
                    _ => "right",
                };
                draft.align(&shape, left..left + columns, side);
                let edit = self.align_edit(&shape, left..left + columns, side)?;
                draft.sides.push(edit);
            }
            C::SortUp | C::SortDown => self.sort(&shape, &mut draft, change == C::SortDown)?,
            C::Wide => draft.sides.push(self.widen_table(&shape)?),
            C::Fit => {
                let (range, widths) = shape.count.clone().ok_or(EditError::Locked)?;
                widths.ok_or(EditError::WrongKind)?;
                draft.sides.push((range, shape.columns.to_string()));
            }
            C::Suit => draft.sides.push(self.suit_columns(&shape)?),
            C::Even => draft.sides.push(self.even_columns(&shape)?),
        }
        let (patch, caret) = self.write_table(&shape, &draft)?;
        Ok((patch, caret.unwrap_or(call.start)))
    }

    /// The innermost table with `at` in one of its cells, and the cell's row
    /// and column.
    pub(crate) fn cell_at(&self, at: usize) -> Option<(Range<usize>, usize, usize)> {
        let mut calls = Vec::new();
        let mut from = 0;
        let mut node = Some(self.src.root());
        while let Some(n) = node.take() {
            let mut start = from;
            for c in n.children() {
                if start < at && at < start + c.len() {
                    let name = c.children().next().and_then(callee_name);
                    let is_call = c.kind() == SyntaxKind::FuncCall;
                    // A grid is a layout, with writing in its cells.
                    if is_call && name.is_some_and(|n| n == "table") {
                        calls.push(start..start + c.len());
                    }
                    (from, node) = (start, Some(c));
                    break;
                }
                start += c.len();
            }
        }
        calls.into_iter().rev().find_map(|call| {
            let shape = self.table_shape(&call).ok()?;
            let mut above = 0;
            let place = shape.parts().into_iter().flatten().find_map(|part| {
                let mut cells = part.cells.iter();
                let on = cells.find(|c| c.range.start < at && at < c.range.end);
                let place = on.map(|c| (above + c.row, c.column));
                above += part.rows;
                place
            });
            place.map(|(row, column)| (call, row, column))
        })
    }

    /// Whether `at` is in a cell of a table that can be changed.
    pub fn in_table(&self, at: usize) -> bool {
        self.cell_at(at).is_some()
    }

    /// Patch to put `cells` in the table with `at` in one of its cells, and
    /// where the cursor goes. Each has its row and column, counted from the
    /// cell at `at`, and its markup, which takes the place of what is there.
    /// The table grows to fit them.
    pub fn fill_cells(
        &self,
        at: usize,
        cells: &[(usize, usize, String)],
    ) -> Result<(Patch, usize), EditError> {
        let (call, row, column) = self.cell_at(at).ok_or(EditError::WrongKind)?;
        if let Some(inside) = self.cells_inside(&call)? {
            let made = inside.fill_from(&call, row, column, cells)?;
            return self.as_patch_here(&inside, made);
        }
        self.fill_from(&call, row, column, cells)
    }

    fn fill_from(
        &self,
        call: &Range<usize>,
        row: usize,
        column: usize,
        cells: &[(usize, usize, String)],
    ) -> Result<(Patch, usize), EditError> {
        let shape = self.table_shape(&(call.start..call.start + 1))?;
        let (start, _) = shape.part_of(row).ok_or(EditError::OutOfBounds)?;
        let mut draft = Draft::of(&shape, (1, 0, 0));
        draft.after = true;
        let widest = cells.iter().map(|(_, c, _)| column + c + 1).max();
        if let Some(by) = widest
            .and_then(|w| w.checked_sub(shape.columns))
            .filter(|by| *by > 0)
        {
            draft.widen(self, &shape, by)?;
        }
        // The cell that covers each place.
        let mut covers: HashMap<(usize, usize, usize), usize> = HashMap::new();
        for (n, part) in draft.parts.iter().enumerate() {
            for (i, c) in part.iter().flatten().enumerate() {
                for r in c.row..c.row + c.rows {
                    covers.extend((c.column..c.column + c.columns).map(|c| ((n, r, c), i)));
                }
            }
        }
        for (r, c, markup) in cells {
            let column = column + c;
            // Past the last row there are more of them, above the footer.
            let (n, r) = match shape.part_of(row + r) {
                Some((2, _)) | None if start < 2 => (1, row + r - shape.header_rows()),
                Some(place) => place,
                None => return Err(EditError::PastFooter),
            };
            let text = format!("[{markup}]");
            draft.to = (n, r, column);
            let Some(i) = covers.get(&(n, r, column)) else {
                draft.part(n).push(New {
                    row: r,
                    column,
                    columns: 1,
                    rows: 1,
                    old: None,
                    text: Some(text),
                });
                continue;
            };
            let cell = &mut draft.part(n)[*i];
            if cell.columns * cell.rows > 1 {
                return Err(EditError::Merged);
            }
            let old = cell.old.and_then(|i| shape.parts()[n]?.cells.get(i));
            cell.text = Some(old.map_or(text.clone(), |o| o.written(&shape.name, 1, 1, &text)));
        }
        let (patch, caret) = self.write_table(&shape, &draft)?;
        Ok((patch, caret.unwrap_or(call.start)))
    }

    /// Puts the rows under the header in the order of the cursor's column.
    fn sort(&self, shape: &Shape, draft: &mut Draft, down: bool) -> Result<(), EditError> {
        let body = &shape.body;
        let (n, top, left) = draft.to;
        if body.rows < 2 {
            return Err(EditError::NoNeighbour);
        }
        if body.cells.iter().any(|c| c.rows > 1) {
            return Err(EditError::Merged);
        }
        let words = |row: usize| {
            let cell = body.at(row, left).map(|i| body.cells[i].range.clone());
            cell.map_or(String::new(), |r| self.plain_text(r))
        };
        let words: Vec<String> = (0..body.rows).map(words).collect();
        let order = in_order(&words, down);
        let mut to = vec![0; order.len()];
        for (at, row) in order.into_iter().enumerate() {
            to[row] = at;
        }
        for c in draft.part(1) {
            c.row = to[c.row];
        }
        if n == 1 {
            // It stays in the cell it is in.
            draft.to.1 = to[top];
        }
        Ok(())
    }

    /// Makes the first row the header, or turns the header into rows.
    fn change_header(&self, shape: &Shape, column: usize) -> Result<(Patch, usize), EditError> {
        let s = self.source();
        let Some(header) = &shape.header else {
            let row: Vec<&Cell> = shape.body.cells.iter().filter(|c| c.row == 0).collect();
            let (Some(first), Some(last)) = (row.first(), row.last()) else {
                return Err(EditError::NoNeighbour);
            };
            if row.iter().any(|c| c.rows > 1) {
                return Err(EditError::Merged);
            }
            let cells: Vec<&str> = row.iter().map(|c| &s[c.range.clone()]).collect();
            let open = format!("{}.header(", shape.name);
            let at = row.iter().rposition(|c| c.column <= column).unwrap_or(0);
            let caret = cells[..at].iter().map(|c| c.len() + 2).sum::<usize>();
            let caret = first.range.start + open.len() + caret + row[at].inside_at();
            let range = first.range.start..last.range.end;
            let text = format!("{open}{})", cells.join(", "));
            return Ok((Patch { range, text }, caret));
        };
        let range = header.call.clone().ok_or(EditError::WrongKind)?;
        if header.lines || !header.settings.is_empty() || header.cells.is_empty() {
            return Err(EditError::Locked);
        }
        let cells: Vec<&str> = header.cells.iter().map(|c| &s[c.range.clone()]).collect();
        let at = header
            .cells
            .iter()
            .position(|c| c.row == 0 && c.column + c.columns > column);
        let at = at.unwrap_or(0);
        let caret = cells[..at].iter().map(|c| c.len() + 2).sum::<usize>();
        let caret = range.start + caret + header.cells[at].inside_at();
        let text = cells.join(", ");
        Ok((Patch { range, text }, caret))
    }

    /// The table as `draft` has it, and where the cursor goes in it.
    fn write_table(
        &self,
        shape: &Shape,
        draft: &Draft,
    ) -> Result<(Patch, Option<usize>), EditError> {
        let mut edits = draft.sides.clone();
        let mut caret = None;
        for (n, cells) in draft.parts.iter().enumerate() {
            let Some(cells) = cells else { continue };
            let part = shape.parts()[n];
            let here = (draft.to.0 == n).then_some((draft.to.1, draft.to.2));
            let cell =
                here.and_then(|(row, column)| part.and_then(|p| p.cells.get(p.at(row, column)?)));
            // One that stays as it is keeps every space it has.
            if part.is_some_and(|p| p.as_new() == *cells)
                && draft.columns == shape.columns
                && (here.is_none() || cell.is_some())
            {
                if let Some(at) = cell.map(|c| c.range.start + c.inside_at()) {
                    caret = Some((edits.len(), 0));
                    edits.push((at..at, String::new()));
                }
                continue;
            }
            if part.is_some_and(|p| p.lines) {
                return Err(EditError::Locked);
            }
            let (range, text, at) = self.write_part(shape, draft, n, cells);
            if let Some(at) = at {
                caret = Some((edits.len(), at));
            }
            edits.push((range, text));
        }
        // Counted before the edits are put in the order of the text.
        let caret = caret.map(|(n, at)| {
            let start = edits[n].0.start;
            let earlier = edits
                .iter()
                .filter(|(r, _)| r.end <= start && r.start < start);
            earlier.fold(start + at, |at, (r, text)| at + text.len() - r.len())
        });
        if edits.is_empty() {
            return Err(EditError::NoNeighbour);
        }
        Ok((self.without_ends(self.combine(edits)), caret))
    }

    /// One part of a table with `cells` in it: what it takes the place of,
    /// and where in it the cursor goes.
    fn write_part(
        &self,
        shape: &Shape,
        draft: &Draft,
        n: usize,
        cells: &[New],
    ) -> (Range<usize>, String, Option<usize>) {
        let s = self.source();
        let empty = Part::default();
        let part = shape.parts()[n].unwrap_or(&empty);
        let moved = draft.moved.filter(|m| m.part == n);
        let least = moved.filter(|m| m.added).map_or(0, |_| part.rows + 1);
        let cells = filled(cells, draft.columns, least);
        let to = (draft.to.0 == n).then_some((draft.to.1, draft.to.2));
        // A header with no cells left goes, and the comma after it.
        if let (Some(call), true) = (&part.call, cells.is_empty()) {
            return (self.with_comma(call), String::new(), None);
        }
        let (Some(first), Some(last)) = (part.cells.first(), part.cells.last()) else {
            let mut text = String::new();
            let mut caret = None;
            for c in &cells {
                if !text.is_empty() {
                    text.push_str(", ");
                }
                text.push_str(c.text.as_deref().unwrap_or("[]"));
                if to == Some((c.row, c.column)) {
                    caret = Some(text.len() - 1);
                }
            }
            let written = text.clone();
            let (range, text) = match (n, &shape.header, &shape.footer) {
                _ if cells.is_empty() => (shape.close_paren..shape.close_paren, text),
                (1, Some(Part { call: Some(r), .. }), _) => {
                    let patch = self.new_line_or_inline(r.end, &text);
                    (patch.range, patch.text)
                }
                (1, None, Some(Part { call: Some(r), .. })) => {
                    (r.start..r.start, format!("{text}, "))
                }
                _ => {
                    let at = shape.close_paren;
                    (at..at, self.after_last_arg(at, &text))
                }
            };
            let caret = caret.and_then(|at| Some(at + text.find(&written)?));
            return (range, text, caret);
        };
        if cells.is_empty() {
            return (
                self.with_comma(&(first.range.start..last.range.end)),
                String::new(),
                None,
            );
        }
        let mut range = first.range.start..last.range.end;
        let mut out = String::new();
        let mut caret = None;
        // `table.header[A][B]` keeps its brackets while that is all it has.
        let write = |c: &New| match (c.old.map(|i| &part.cells[i]), &c.text) {
            (_, Some(text)) => text.clone(),
            (None, None) => "[]".into(),
            (Some(old), None) if (old.columns, old.rows) == (c.columns, c.rows) => {
                s[old.range.clone()].to_string()
            }
            (Some(old), None) => old.written(&shape.name, c.columns, c.rows, &old.body),
        };
        let texts: Vec<String> = cells.iter().map(write).collect();
        let brackets = part.trailing && texts.iter().all(|t| t.starts_with('['));
        let mut end = "";
        if part.trailing && !brackets {
            out.push('(');
            end = ")";
        }
        let breaks = self.breaks(part, moved);
        for (i, (c, text)) in cells.iter().zip(&texts).enumerate() {
            if let Some(before) = i.checked_sub(1).map(|b| &cells[b])
                && !brackets
            {
                let ends = before.row != c.row;
                out.push_str(&breaks.between(before, ends.then_some(c.row), part));
            }
            let covers = to.is_some_and(|(row, column)| {
                (c.row..c.row + c.rows).contains(&row)
                    && (c.column..c.column + c.columns).contains(&column)
            });
            if covers {
                let open = text.find('[').map_or(0, |at| at + 1);
                let own = c.old.map(|i| &part.cells[i]);
                let same = own.filter(|o| c.text.is_none() && s[o.range.clone()] == **text);
                let open = if draft.after { text.len() - 1 } else { open };
                caret = Some(out.len() + same.map_or(open, Cell::inside_at));
            }
            out.push_str(text);
        }
        out.push_str(end);
        if part.trailing && !brackets {
            // Over the brackets, and `()` before them.
            let call = part.call.clone().unwrap_or(range.clone());
            let callee = s[call.clone()].find(['[', '(']).unwrap_or(0);
            range = call.start + callee..call.end;
        }
        (range, out, caret)
    }

    /// `range` with the comma after it and the space up to the next argument.
    fn with_comma(&self, range: &Range<usize>) -> Range<usize> {
        let s = self.source();
        let rest = &s[range.end..];
        let Some(after) = rest.trim_start().strip_prefix(',') else {
            // The last argument, so the comma before it goes.
            let before = s[..range.start].trim_end();
            let start = before.strip_suffix(',').map_or(range.start, str::len);
            return start..range.end;
        };
        let space = after.len() - after.trim_start().len();
        if after.trim_start().starts_with(')') {
            // The bracket that closes the table stays on its line.
            return s[..range.start].trim_end().len()..s.len() - after.len();
        }
        range.start..s.len() - after.len() + space
    }

    /// What stands between the cells of a part.
    fn breaks(&self, part: &Part, moved: Option<MovedRows>) -> Breaks {
        let s = self.source();
        let mut out = Breaks {
            as_written: Vec::new(),
            cell: ", ".into(),
            row: None,
            lines: vec![String::new(); part.rows],
        };
        let mut cell = None;
        for pair in part.cells.windows(2) {
            let text = &s[pair[0].range.end..pair[1].range.start];
            // Nothing stands between brackets behind a call.
            let text = if text.is_empty() { ", " } else { text };
            let plain = text.chars().all(|c| c == ',' || c.is_whitespace());
            let ends = pair[0].row != pair[1].row;
            if plain && ends {
                out.row.get_or_insert_with(|| text.to_string());
            } else if plain {
                cell.get_or_insert_with(|| text.to_string());
            } else if ends {
                // A line or a remark stays under the row it is under.
                out.lines[pair[1].row - 1] = text.to_string();
            }
            out.as_written.push(text.to_string());
        }
        out.cell = cell.unwrap_or(out.cell);
        match moved {
            Some(MovedRows {
                at, added: true, ..
            }) => out.lines.insert(at, String::new()),
            Some(MovedRows { at, .. }) if at < out.lines.len() => {
                let line = out.lines.remove(at);
                if let Some(above) = at.checked_sub(1).map(|r| &mut out.lines[r])
                    && above.is_empty()
                {
                    *above = line;
                }
            }
            _ => {}
        }
        if out.row.is_none() {
            let start = part.cells.first().map_or(0, |c| c.range.start);
            let line = s[..start].rfind('\n').map_or(0, |i| i + 1);
            let indent = &s[line..start];
            out.row = Some(match indent.chars().all(char::is_whitespace) && line > 0 {
                true => format!(",\n{indent}"),
                false => ", ".into(),
            });
        }
        out
    }

    /// The edit that has the columns in `at` stand to one side.
    fn align_edit(
        &self,
        shape: &Shape,
        at: Range<usize>,
        side: &str,
    ) -> Result<(Range<usize>, String), EditError> {
        let s = self.source();
        let mut values = match &shape.align {
            None => vec!["auto".to_string(); shape.columns],
            Some((range, SyntaxKind::Array)) => {
                let own = shape.by_column.iter().find(|b| b.range == *range);
                own.map(|b| b.values.clone()).ok_or(EditError::Locked)?
            }
            Some((range, SyntaxKind::Ident | SyntaxKind::Binary | SyntaxKind::Auto)) => {
                vec![s[range.clone()].to_string(); shape.columns]
            }
            // Worked out for each cell.
            Some(_) => return Err(EditError::Locked),
        };
        for value in &mut values[at] {
            *value = with_side(value, side);
        }
        if let Some((range, _)) = &shape.align {
            return Ok((range.clone(), array(&values)));
        }
        shape.count.as_ref().ok_or(EditError::Locked)?;
        Ok(self.after_columns(shape, &[format!("align: {}", array(&values))]))
    }

    /// The edit to the `columns:` value, applying `change` to its widths.
    fn columns_edit(
        &self,
        shape: &Shape,
        change: impl FnOnce(&mut Vec<String>),
    ) -> Result<(Range<usize>, String), EditError> {
        let (range, widths) = shape.count.clone().ok_or(EditError::Locked)?;
        let count = widths.is_none();
        let mut widths = widths.unwrap_or_else(|| vec![String::new(); shape.columns]);
        change(&mut widths);
        Ok((
            range,
            if count {
                widths.len().to_string()
            } else {
                array(&widths)
            },
        ))
    }

    /// The edit that has the columns share the whole width of the text, in
    /// the proportions they have now where those are known.
    fn widen_table(&self, shape: &Shape) -> Result<(Range<usize>, String), EditError> {
        let (range, widths) = shape.count.clone().ok_or(EditError::Locked)?;
        let widths = widths.unwrap_or_default();
        if widths
            .iter()
            .any(|w| amount(w).is_some_and(|(_, u)| u == "fr"))
        {
            return Err(EditError::WrongKind);
        }
        let shares = match alike(&widths) {
            Some((amounts, _)) => {
                let each = shape.columns as f64 / amounts.iter().sum::<f64>();
                amounts.iter().map(|n| written(n * each, "fr")).collect()
            }
            None => vec!["1fr".to_owned(); shape.columns],
        };
        Ok((range, array(&shares)))
    }

    /// One patch from several non-overlapping edits.
    pub(crate) fn combine(&self, mut edits: Vec<(Range<usize>, String)>) -> Patch {
        edits.sort_by_key(|(r, _)| r.start);
        let start = edits[0].0.start;
        let end = edits.iter().map(|(r, _)| r.end).max().unwrap_or(start);
        let s = self.source();
        let mut text = String::new();
        let mut o = start;
        for (r, t) in edits {
            text.push_str(&s[o..r.start]);
            text.push_str(&t);
            o = r.end;
        }
        text.push_str(&s[o..end]);
        Patch {
            range: start..end,
            text,
        }
    }

    /// `patch` without what it leaves as it is at its ends.
    fn without_ends(&self, patch: Patch) -> Patch {
        let old = &self.source()[patch.range.clone()];
        let new = &patch.text;
        let same = |(a, b): &(char, char)| a == b;
        let starts = old.chars().zip(new.chars()).take_while(same);
        let start: usize = starts.map(|(c, _)| c.len_utf8()).sum();
        let ends = old[start..].chars().rev().zip(new[start..].chars().rev());
        let end: usize = ends.take_while(same).map(|(c, _)| c.len_utf8()).sum();
        Patch {
            range: patch.range.start + start..patch.range.end - end,
            text: new[start..new.len() - end].to_string(),
        }
    }

    /// Insert a row of cells after what ends at `at`: on a line of its own
    /// when rows are written one per line, otherwise inline.
    fn new_line_or_inline(&self, at: usize, row: &str) -> Patch {
        let s = self.source();
        let line_start = s[..at].rfind('\n').map_or(0, |i| i + 1);
        let line = &s[line_start..];
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        let comma = s[at..].starts_with(',');
        let rest = s[at + usize::from(comma)..].split('\n').next();
        if comma && rest.is_some_and(|r| r.trim().is_empty()) {
            let at = at + 1;
            return Patch {
                range: at..at,
                text: format!("\n{indent}{row},"),
            };
        }
        Patch {
            range: at..at,
            text: format!(", {row}"),
        }
    }

    /// Text that adds `row` as the last arguments before `)`.
    fn after_last_arg(&self, close: usize, row: &str) -> String {
        let before = self.source()[..close].trim_end();
        if before.ends_with('(') || before.ends_with(',') {
            row.to_string()
        } else {
            format!(", {row}")
        }
    }
}

/// What stands between the cells of a part of a table.
struct Breaks {
    /// After each cell, by its number.
    as_written: Vec<String>,
    cell: String,
    row: Option<String>,
    /// Lines and remarks under a row, by its number.
    lines: Vec<String>,
}

impl Breaks {
    /// `next` is the row of the cell after, when that starts one.
    fn between(&self, before: &New, next: Option<usize>, part: &Part) -> String {
        if let Some(next) = next {
            let line = next.checked_sub(1).and_then(|r| self.lines.get(r));
            let line = line.filter(|l| !l.is_empty());
            return line.or(self.row.as_ref()).cloned().unwrap_or_default();
        }
        // As it was, with a remark that is in it.
        let own = before.old.filter(|i| {
            let beside = part.cells.get(i + 1);
            beside.is_some_and(|b| b.row == part.cells[*i].row)
        });
        own.map_or(&self.cell, |i| &self.as_written[i]).clone()
    }
}

impl Cell {
    /// The cell with other spans or another body.
    fn written(&self, name: &str, columns: usize, rows: usize, body: &str) -> String {
        let mut settings = Vec::new();
        if columns > 1 {
            settings.push(format!("colspan: {columns}"));
        }
        if rows > 1 {
            settings.push(format!("rowspan: {rows}"));
        }
        settings.extend(self.settings.iter().map(|(k, v)| format!("{k}: {v}")));
        if settings.is_empty() {
            return body.to_string();
        }
        match body.starts_with('[') {
            true => format!("{name}.cell({}){body}", settings.join(", ")),
            false => format!("{name}.cell({}, {body})", settings.join(", ")),
        }
    }

    /// Where its words start, counted from its own start.
    fn inside_at(&self) -> usize {
        match self.is_call {
            // Settings come before the words, or the words are in brackets
            // at the end.
            true => self.range.len().saturating_sub(self.body.len()) + 1,
            false => usize::from(self.body.starts_with('[')),
        }
    }
}

/// The arguments of a call, with the closing bracket, and where each is.
fn arguments(node: &SyntaxNode, start: usize) -> Vec<(Range<usize>, &SyntaxNode)> {
    let mut out = Vec::new();
    let mut o = start;
    for (n, args) in node.children().enumerate() {
        if n > 0 {
            let mut ao = o;
            for a in args.children() {
                let skip = matches!(a.kind(), SyntaxKind::LeftParen | SyntaxKind::Comma);
                if !skip && !a.kind().is_trivia() {
                    out.push((ao..ao + a.len(), a));
                }
                ao += a.len();
            }
        }
        o += args.len();
    }
    out
}

/// The name of a `name: value`, and the value and where it is.
fn named(node: &SyntaxNode, start: usize) -> Option<(String, Range<usize>, &SyntaxNode)> {
    let mut key = None;
    let mut o = start;
    for c in node.children() {
        let r = o..o + c.len();
        o = r.end;
        if c.kind().is_trivia() || c.kind() == SyntaxKind::Colon {
            continue;
        }
        match key.take() {
            None => key = Some(c.leaf_text().to_string()),
            Some(key) => return Some((key, r, c)),
        }
    }
    None
}

fn array(values: &[String]) -> String {
    match values {
        [one] => format!("({one},)"),
        _ => format!("({})", values.join(", ")),
    }
}

fn covered(cells: &[New], row: usize, column: usize) -> bool {
    cells.iter().any(|c| {
        (c.row..c.row + c.rows).contains(&row) && (c.column..c.column + c.columns).contains(&column)
    })
}

/// `cells` in the order they are written, with an empty one in every place
/// that has none.
fn filled(cells: &[New], columns: usize, least: usize) -> Vec<New> {
    let mut out = cells.to_vec();
    let rows = cells.iter().map(|c| c.row + c.rows).max().unwrap_or(0);
    let rows = rows.max(least);
    let mut taken = vec![false; rows * columns];
    for c in cells {
        for row in c.row..c.row + c.rows {
            let from = row * columns + c.column;
            taken[from..from + c.columns].fill(true);
        }
    }
    let free = taken.iter().enumerate().filter(|(_, taken)| !**taken);
    out.extend(free.map(|(at, _)| New {
        row: at / columns,
        column: at % columns,
        columns: 1,
        rows: 1,
        old: None,
        text: None,
    }));
    out.sort_by_key(|c| (c.row, c.column));
    out
}

/// Edits to the settings with a value for each column.
fn each_by_column(
    shape: &Shape,
    change: impl Fn(&mut Vec<String>),
) -> impl Iterator<Item = (Range<usize>, String)> {
    shape.by_column.iter().map(move |setting| {
        let mut values = setting.values.clone();
        change(&mut values);
        (setting.range.clone(), array(&values))
    })
}

/// Two runs of rows or columns that change places, one right after the
/// other.
struct Trade {
    first: Range<usize>,
    second: Range<usize>,
}

impl Trade {
    /// Moves `own` back or on, past one row or column where no merged cell
    /// is in the way. Else what is merged moves as one.
    fn of(
        spans: &[Range<usize>],
        own: Range<usize>,
        back: bool,
        end: usize,
    ) -> Result<Self, EditError> {
        let beside = |r: &Range<usize>| match back {
            true => r.start.checked_sub(1),
            false => Some(r.end).filter(|at| *at < end),
        };
        let trade = |own: Range<usize>, other: Range<usize>| match back {
            true => Self {
                first: other,
                second: own,
            },
            false => Self {
                first: own,
                second: other,
            },
        };
        let next = beside(&own).ok_or(EditError::NoNeighbour)?;
        if own.len() == 1 {
            let one = trade(own.clone(), next..next + 1);
            let free =
                |s: &Range<usize>| s.len() == 1 || s.contains(&own.start) == s.contains(&next);
            if spans.iter().all(free) {
                return Ok(one);
            }
        }
        let own = together(spans, own);
        let next = beside(&own).ok_or(EditError::NoNeighbour)?;
        let other = together(spans, next..next + 1);
        Ok(trade(own, other))
    }

    /// Where a cell over `span` starts after it.
    fn start_of(&self, span: &Range<usize>) -> usize {
        if self.first.start <= span.start && span.end <= self.first.end {
            span.start + self.second.len()
        } else if self.second.start <= span.start && span.end <= self.second.end {
            span.start - self.first.len()
        } else {
            span.start
        }
    }
}

/// `run`, made longer until no cell reaches out of it.
fn together(spans: &[Range<usize>], mut run: Range<usize>) -> Range<usize> {
    loop {
        let meets = |s: &&Range<usize>| s.start < run.end && s.end > run.start;
        let start = spans.iter().filter(meets).map(|s| s.start).min();
        let end = spans.iter().filter(meets).map(|s| s.end).max();
        let longer =
            start.map_or(run.start, |s| s.min(run.start))..end.map_or(run.end, |e| e.max(run.end));
        if longer == run {
            return run;
        }
        run = longer;
    }
}

/// The markup inside a cell.
fn inside(cell: &Cell) -> Result<String, EditError> {
    let body = cell.body.as_str();
    if let Some(inner) = body.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        return Ok(inner.to_string());
    }
    // Code such as `strong[a]`, which is the same with its sign in markup.
    let is_name = body.starts_with(|c: char| c.is_alphabetic() || c == '"');
    match is_name && !body.contains(['+', '\n']) {
        true => Ok(format!("#{body}")),
        false => Err(EditError::Locked),
    }
}

fn joined(one: &str, other: &str) -> String {
    let blank = one.trim().is_empty() || other.trim().is_empty();
    let sides = [one, other].map(|words| upright(words).filter(|_| !blank));
    if sides.iter().any(Option::is_some) {
        // Those of the first cell say how all of them stand.
        let way = sides[0].as_ref().map(|(way, _)| *way);
        let [one, other] = [(&sides[0], one), (&sides[1], other)]
            .map(|(side, was)| side.as_ref().map_or(was, |(_, words)| words));
        let words = joined(one, other);
        return turned(&words, way).unwrap_or(words);
    }
    match (one.trim().is_empty(), other.trim().is_empty()) {
        (_, true) => one.to_string(),
        (true, false) => other.to_string(),
        // A list or several paragraphs keep to lines of their own.
        _ if one.contains('\n') || other.contains('\n') => {
            format!("{}\n\n{}", one.trim_end(), other.trim_start_matches('\n'))
        }
        _ => format!("{} {}", one.trim_end(), other.trim_start()),
    }
}

/// An alignment that goes to `side`, and up or down as it did.
fn with_side(value: &str, side: &str) -> String {
    let parts = value.split('+').map(str::trim);
    let upright = parts.filter(|p| matches!(*p, "top" | "horizon" | "bottom"));
    let mut out = side.to_string();
    for p in upright {
        out.push_str(" + ");
        out.push_str(p);
    }
    out
}

/// A width with its unit, such as `1.5fr`, `20%` or `3cm`.
fn amount(width: &str) -> Option<(f64, &str)> {
    let digits = width.trim_end_matches(|c: char| c.is_ascii_lowercase() || c == '%');
    let n: f64 = digits.parse().ok().filter(|n| *n > 0.0)?;
    let unit = &width[digits.len()..];
    ["fr", "%", "cm", "mm", "in", "pt", "em"]
        .contains(&unit)
        .then_some((n, unit))
}

/// What `widths` are, when all of them have the same unit.
fn alike(widths: &[String]) -> Option<(Vec<f64>, &str)> {
    let (_, unit) = amount(widths.first()?)?;
    let one = |w: &String| amount(w).filter(|(_, u)| *u == unit).map(|(n, _)| n);
    let amounts: Option<Vec<f64>> = widths.iter().map(one).collect();
    Some((amounts?, unit))
}

fn written(n: f64, unit: &str) -> String {
    format!("{}{unit}", (n * 100.0).round() / 100.0)
}

/// `body`, the words of a cell, without the labels in it, or nothing where
/// it has none. Two things of one name could not be pointed at.
fn without_labels(body: &str) -> Option<String> {
    let whole = format!("#{body}");
    let mut left = String::new();
    let mut at = 0;
    let mut nodes = vec![typst_syntax::parse(&whole)];
    while let Some(node) = nodes.pop() {
        if node.kind() != SyntaxKind::Label && node.children().len() > 0 {
            nodes.extend(node.children().rev().cloned());
            continue;
        }
        if node.kind() != SyntaxKind::Label {
            left.push_str(&whole[at..at + node.len()]);
        }
        at += node.len();
    }
    (left.len() < whole.len()).then(|| left[1..].to_string())
}

/// Adds the width of a new column at `at`. Where all the others share the
/// room it is as wide as they are on average, and a table that takes some of
/// the width of the text goes on taking as much (issue #431).
fn add_width(widths: &mut Vec<String>, at: usize) {
    let shares = alike(widths).filter(|(_, unit)| ["fr", "%"].contains(unit));
    let Some((amounts, unit)) = shares else {
        widths.insert(at, "auto".into());
        return;
    };
    let count = amounts.len() as f64;
    let mean = amounts.iter().sum::<f64>() / count;
    if unit == "fr" {
        let width = written(mean, "fr");
        widths.insert(at, width);
        return;
    }
    let less = count / (count + 1.0);
    let mut now: Vec<_> = amounts.iter().map(|n| written(n * less, "%")).collect();
    now.insert(at, written(mean * less, "%"));
    *widths = now;
}

/// The column count, and the widths when written as an array.
fn read_columns(node: &SyntaxNode, text: &str) -> Result<(usize, Option<Vec<String>>), EditError> {
    match node.kind() {
        SyntaxKind::Int => node
            .leaf_text()
            .parse()
            .map(|n| (n, None))
            .map_err(|_| EditError::Locked),
        SyntaxKind::Array => {
            let mut widths = Vec::new();
            let mut o = 0;
            for c in node.children() {
                let piece = &text[o..o + c.len()];
                o += c.len();
                match c.kind() {
                    SyntaxKind::LeftParen | SyntaxKind::RightParen | SyntaxKind::Comma => {}
                    k if k.is_trivia() => {}
                    SyntaxKind::Spread => return Err(EditError::Locked),
                    _ => widths.push(piece.to_string()),
                }
            }
            Ok((widths.len(), Some(widths)))
        }
        _ => Err(EditError::Locked),
    }
}
