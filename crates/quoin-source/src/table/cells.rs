//! Edits to several cells of a table at once, as a selection over them asks
//! for: what they look like, their words, merging them, and their rows and
//! columns.

use std::ops::{Range, RangeInclusive};

use serde::Deserialize;

use super::{Cell, Draft, Shape, TableChange, inside, joined};
use crate::marks::between;
use crate::turned::{Way, turned, upright};
use crate::{Document, Dressing, EditError, Patch};

/// A block of cells, by its first and last row and its first and last column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Block {
    pub rows: [usize; 2],
    pub columns: [usize; 2],
}

/// What can be done to a block of cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CellsChange {
    /// Takes the words out, and leaves the cells.
    Clear,
    /// Makes one cell of them, with the words of all.
    Merge,
    /// Adds as many rows as the block has, above it or under it, and columns
    /// the same way.
    RowsAbove,
    RowsBelow,
    ColumnsBefore,
    ColumnsAfter,
    DeleteRows,
    DeleteColumns,
    AlignLeft,
    AlignCentre,
    AlignRight,
    /// Turns the words on their side (issue #542), to be read from the bottom
    /// up or from the top down.
    TurnUp,
    TurnDown,
    /// Puts words that are on their side back.
    Upright,
}

/// New words for one cell of a table, by where it begins.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CellWords {
    pub row: usize,
    pub column: usize,
    pub text: String,
}

impl Block {
    fn rows(&self) -> RangeInclusive<usize> {
        self.rows[0]..=self.rows[1]
    }

    fn columns(&self) -> RangeInclusive<usize> {
        self.columns[0]..=self.columns[1]
    }

    /// Whether a cell in row `row` is in the block. `None` when only some of
    /// the places it covers are.
    fn holds(&self, row: usize, cell: &Cell) -> Option<bool> {
        let covered = (row..row + cell.rows).flat_map(|r| {
            let columns = cell.column..cell.column + cell.columns;
            columns.map(move |c| (r, c))
        });
        let within = covered.filter(|(r, c)| self.rows().contains(r) && self.columns().contains(c));
        match within.count() {
            0 => Some(false),
            n => (n == cell.rows * cell.columns).then_some(true),
        }
    }
}

impl Shape {
    /// The part, the number and the row in the whole table of each cell in
    /// `block`.
    pub(super) fn cells_of(&self, block: &Block) -> Result<Vec<(usize, usize, usize)>, EditError> {
        let mut out = Vec::new();
        let mut above = 0;
        for (n, part) in self.parts().into_iter().enumerate() {
            let Some(part) = part else { continue };
            for (i, cell) in part.cells.iter().enumerate() {
                let row = above + cell.row;
                if block.holds(row, cell).ok_or(EditError::Merged)? {
                    out.push((n, i, row));
                }
            }
            above += part.rows;
        }
        Ok(out)
    }

    pub(super) fn cell(&self, part: usize, cell: usize) -> Option<&Cell> {
        self.parts()[part]?.cells.get(cell)
    }
}

impl Document {
    /// Patch to do `change` to the cells in `block` of the table at `call`,
    /// and where the cursor goes when they are no longer all there.
    pub fn change_cells(
        &self,
        call: Range<usize>,
        block: Block,
        change: CellsChange,
    ) -> Result<(Patch, Option<usize>), EditError> {
        use CellsChange as C;
        if let Some(inside) = self.cells_inside(&call)? {
            let call = call.start..call.start + 1;
            let (patch, caret) = inside.change_cells(call, block, change)?;
            let (patch, _) = self.as_patch_here(&inside, (patch, 0))?;
            return Ok((patch, caret));
        }
        let [top, bottom] = block.rows;
        let [left, right] = block.columns;
        let shape = self.table_shape(&call)?;
        if top > bottom || left > right || right >= shape.columns {
            return Err(EditError::OutOfBounds);
        }
        let (deep, wide) = (bottom - top + 1, right - left + 1);
        let every = |times: usize, row: usize, column: usize, change: TableChange| {
            let (patch, caret) =
                self.each_in_turn(&call, (0..times).map(|_| (row, column, change)))?;
            Ok((patch, Some(caret)))
        };
        match change {
            C::Clear | C::Merge | C::TurnUp | C::TurnDown | C::Upright => {}
            C::RowsAbove => return every(deep, top, left, TableChange::RowAbove),
            C::RowsBelow => return every(deep, bottom, left, TableChange::RowBelow),
            C::ColumnsBefore => return every(wide, top, left, TableChange::ColumnBefore),
            C::ColumnsAfter => return every(wide, top, right, TableChange::ColumnAfter),
            C::DeleteRows => return every(deep, top, left, TableChange::DeleteRow),
            C::DeleteColumns => return every(wide, top, left, TableChange::DeleteColumn),
            C::AlignLeft | C::AlignCentre | C::AlignRight => {
                let side = match change {
                    C::AlignLeft => TableChange::AlignLeft,
                    C::AlignCentre => TableChange::AlignCentre,
                    _ => TableChange::AlignRight,
                };
                let each = block.columns().map(|column| (top, column, side));
                return Ok((self.each_in_turn(&call, each)?.0, None));
            }
        }
        let cells = shape.cells_of(&block)?;
        let &(n, first, row) = cells.first().ok_or(EditError::OutOfBounds)?;
        let one = shape.cell(n, first).ok_or(EditError::OutOfBounds)?;
        let mut draft = Draft::of(&shape, (n, one.row, one.column));
        if change == C::Clear {
            for &(n, i, _) in &cells {
                let cell = shape.cell(n, i).ok_or(EditError::OutOfBounds)?;
                inside(cell)?;
                draft.part(n)[i].text =
                    Some(cell.written(&shape.name, cell.columns, cell.rows, "[]"));
            }
            return Ok((self.write_table(&shape, &draft)?.0, None));
        }
        if change != C::Merge {
            let way = match change {
                C::TurnUp => Some(Way::Up),
                C::TurnDown => Some(Way::Down),
                _ => None,
            };
            let mut some = false;
            // Where the words end, counted from the start of the cell.
            let mut end = 0;
            for &(n, i, _) in &cells {
                let cell = shape.cell(n, i).ok_or(EditError::OutOfBounds)?;
                let words = inside(cell)?;
                some |= !words.trim().is_empty();
                let words = turned(&words, way)?;
                end = words.len() - usize::from(way.is_some() && !words.is_empty());
                let body = format!("[{words}]");
                draft.part(n)[i].text =
                    Some(cell.written(&shape.name, cell.columns, cell.rows, &body));
            }
            if !some {
                return Err(EditError::NothingToMove);
            }
            let (patch, start) = self.write_table(&shape, &draft)?;
            // The cursor goes on after the words of one that is alone.
            let caret = start.filter(|_| cells.len() == 1);
            return Ok((patch, caret.map(|at| at + end)));
        }
        // The header cannot reach into the rows under it.
        if cells.len() < 2 || (row, one.column) != (top, left) {
            return Err(EditError::NoNeighbour);
        }
        let last = shape.part_of(bottom).ok_or(EditError::OutOfBounds)?;
        if last.0 != n {
            return Err(EditError::AcrossHeader);
        }
        let mut words = String::new();
        for &(n, i, _) in &cells {
            let cell = shape.cell(n, i).ok_or(EditError::OutOfBounds)?;
            words = joined(&words, &inside(cell)?);
        }
        let (rows, columns) = (deep, wide);
        let part = draft.part(n);
        part[first].rows = rows;
        part[first].columns = columns;
        part[first].text = Some(one.written(&shape.name, columns, rows, &format!("[{words}]")));
        let mut at = 0;
        part.retain(|_| {
            at += 1;
            at == first + 1 || !cells.iter().any(|(_, i, _)| i + 1 == at)
        });
        draft.after = true;
        let (patch, caret) = self.write_table(&shape, &draft)?;
        Ok((patch, Some(caret.unwrap_or(call.start))))
    }

    /// Patch to have cells of the table at `call` say something else, all in
    /// one go.
    pub fn write_cells(&self, call: Range<usize>, all: &[CellWords]) -> Result<Patch, EditError> {
        if let Some(inside) = self.cells_inside(&call)? {
            let call = call.start..call.start + 1;
            let patch = inside.write_cells(call, all)?;
            return Ok(self.as_patch_here(&inside, (patch, 0))?.0);
        }
        let shape = self.table_shape(&call)?;
        let mut draft = Draft::of(&shape, (1, 0, 0));
        for CellWords { row, column, text } in all {
            let block = Block {
                rows: [*row; 2],
                columns: [*column; 2],
            };
            let cells = shape.cells_of(&block)?;
            let &(n, i, _) = cells.first().ok_or(EditError::OutOfBounds)?;
            let cell = shape.cell(n, i).ok_or(EditError::OutOfBounds)?;
            // Only words: a cell that is code of its own stays as it is.
            inside(cell)?;
            let body = format!("[{}]", crate::escape_markup(text));
            draft.part(n)[i].text = Some(cell.written(&shape.name, cell.columns, cell.rows, &body));
        }
        Ok(self.write_table(&shape, &draft)?.0)
    }

    /// Patch to put `mark` on all the words in `block`, or to take it off
    /// where all of them have it. Without a `mark` it takes every one off.
    pub fn mark_cells(
        &self,
        call: Range<usize>,
        block: Block,
        mark: Option<Dressing>,
    ) -> Result<Patch, EditError> {
        if let Some(inside) = self.cells_inside(&call)? {
            let call = call.start..call.start + 1;
            let patch = inside.mark_cells(call, block, mark)?;
            return Ok(self.as_patch_here(&inside, (patch, 0))?.0);
        }
        let shape = self.table_shape(&call)?;
        let cells = shape.cells_of(&block)?;
        let ranges = cells.iter().filter_map(|&(n, i, _)| shape.cell(n, i));
        // Between its brackets, or all of one that is code.
        let ranges = ranges.map(|cell| {
            let written = &self.source()[cell.range.clone()];
            let at = cell.range.start + written.rfind(&cell.body).unwrap_or(0);
            let all = match cell.body.starts_with('[') {
                true => at + 1..at + cell.body.len() - 1,
                false => at..at + cell.body.len(),
            };
            // Inside what turns them, or it would no longer turn them all.
            match upright(&self.source()[all.clone()]) {
                Some((_, words)) => {
                    let start = self.source()[..all.end].rfind(&words);
                    let start = start.unwrap_or(all.start);
                    start..start + words.len()
                }
                None => all,
            }
        });
        let ranges: Vec<_> = ranges.filter(|r| !self.text_in(r).is_empty()).collect();
        let has = |r: &Range<usize>| mark.is_some_and(|mark| self.all_marked(r, mark));
        let off = ranges.iter().all(has);
        let mut doc = self.clone();
        // From the last, so that the ones before stay where they are.
        for range in ranges.into_iter().rev() {
            let patch = match mark {
                None => match doc.make_plain(range)? {
                    Some((patch, _)) => patch,
                    None => continue,
                },
                Some(mark) if off || !has(&range) => doc.make_marked(range, mark)?.0,
                Some(_) => continue,
            };
            doc.apply(&patch)?;
        }
        Ok(between(self.source(), doc.source()))
    }

    /// Several changes to one table, each to what the one before made.
    fn each_in_turn(
        &self,
        call: &Range<usize>,
        changes: impl Iterator<Item = (usize, usize, TableChange)>,
    ) -> Result<(Patch, usize), EditError> {
        let mut doc = self.clone();
        let mut caret = call.start;
        for (row, column, change) in changes {
            // The call starts where it did. Its end is not looked at.
            let call = call.start..call.start + 1;
            let (patch, at) = doc.change_table(call, row, column, change)?;
            doc.apply(&patch)?;
            caret = at;
        }
        Ok((between(self.source(), doc.source()), caret))
    }
}
