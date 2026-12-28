// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows into columns (issue #468).

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};

use super::{BY_COLUMN, Cell, Part, Shape, arguments, array, named};
use crate::{Document, EditError, Patch, callee_name};

/// The most columns it makes. More could not be read on any page.
const MOST: usize = 40;

/// A cell in its new place.
struct Turned<'a> {
    row: usize,
    column: usize,
    cell: &'a Cell,
}

impl Document {
    /// Patch that makes the rows of the table whose call is at `call` its
    /// columns, and where the cursor goes, which stays in the cell that
    /// covers `row` and `column`.
    ///
    /// The first column becomes the header if there was one. What each
    /// column had for itself, its side and its width, belongs to none of the
    /// new ones and goes; what a cell has of its own stays. A table of more
    /// than 40 rows is refused with [`EditError::TooLong`].
    pub fn turn_table(
        &self,
        call: Range<usize>,
        row: usize,
        column: usize,
    ) -> Result<(Patch, usize), EditError> {
        if let Some(inside) = self.cells_inside(&call)? {
            let made = inside.turn_table(call.start..call.start + 1, row, column)?;
            return self.as_patch_here(&inside, made);
        }
        let shape = self.table_shape(&call)?;
        let (start, node, name) = self.table_node(&call)?;
        let parts: Vec<&Part> = shape.parts().into_iter().flatten().collect();
        let columns = parts.iter().map(|p| p.rows).sum::<usize>();
        // Lines that are drawn by hand stand between rows or columns, and a
        // comment beside a cell says something of its row.
        if parts.iter().any(|p| p.lines) || has_loose_parts(node) {
            return Err(EditError::Locked);
        }
        if columns == 0 {
            return Err(EditError::NoNeighbour);
        }
        if columns > MOST {
            return Err(EditError::TooLong);
        }

        let mut cells = Vec::new();
        let mut above = 0;
        for part in &parts {
            cells.extend(part.cells.iter().map(|cell| Turned {
                row: cell.column,
                column: above + cell.row,
                cell,
            }));
            above += part.rows;
        }
        cells.sort_by_key(|c| (c.row, c.column));

        let line = self.source()[..start].rfind('\n').map_or(0, |i| i + 1);
        let margin = &self.source()[line..start];
        let margin = &margin[..margin.len() - margin.trim_start_matches([' ', '\t']).len()];
        let mut out = String::from("\n");
        for setting in self.turned_settings(node, start, &shape, columns) {
            out.push_str(&format!("{margin}  {setting},\n"));
        }
        // A cell over the first two columns would reach out of the header.
        let header = shape.header_rows() > 0
            && shape.columns > 1
            && cells.iter().all(|c| c.row > 0 || c.cell.columns == 1);
        let mut caret = None;
        for r in 0..shape.columns {
            let above = out.len();
            out.push_str(&format!("{margin}  "));
            let of_header = header && r == 0;
            if of_header {
                out.push_str(&format!("{name}.header("));
            }
            let mut c = 0;
            let mut first = true;
            while c < columns {
                let over = cells.iter().find(|t| {
                    (t.row..t.row + t.cell.columns).contains(&r)
                        && (t.column..t.column + t.cell.rows).contains(&c)
                });
                let wide = over.map_or(1, |t| t.cell.rows);
                // One that began in a row above has no words here.
                if over.is_none_or(|t| t.row == r) {
                    if !std::mem::take(&mut first) {
                        out.push_str(", ");
                    }
                    let (text, words) = match over {
                        Some(t) => turned_cell(t.cell, &name),
                        None => ("[]".to_string(), 1),
                    };
                    let high = over.map_or(1, |t| t.cell.columns);
                    if (r..r + high).contains(&column) && (c..c + wide).contains(&row) {
                        caret = Some(out.len() + words);
                    }
                    out.push_str(&text);
                }
                c += wide;
            }
            // Cells from above may fill the whole row.
            match first {
                true => out.truncate(above),
                false => out.push_str(if of_header { "),\n" } else { ",\n" }),
            }
        }
        out.push_str(margin);
        let caret = caret.ok_or(EditError::OutOfBounds)?;
        let from = start + name.len() + 1;
        let patch = Patch {
            range: from..shape.close_paren,
            text: out,
        };
        Ok((patch, from + caret))
    }

    /// The settings of the table as they are with its rows for columns.
    fn turned_settings(
        &self,
        node: &SyntaxNode,
        start: usize,
        shape: &Shape,
        columns: usize,
    ) -> Vec<String> {
        // One as wide as the page stays so.
        let widths = shape.count.as_ref().and_then(|(_, widths)| widths.as_ref());
        let wide = widths.is_some_and(|w| w.iter().any(|w| w.ends_with("fr")));
        let mut out = vec![match wide {
            true => format!("columns: {}", array(&vec!["1fr".to_string(); columns])),
            false => format!("columns: {columns}"),
        }];
        for (range, a) in arguments(node, start) {
            let setting = Some(a).filter(|a| a.kind() == SyntaxKind::Named);
            let Some((key, value, kind)) = setting.and_then(|a| named(a, range.start)) else {
                continue;
            };
            let each = kind.kind() == SyntaxKind::Array && BY_COLUMN.contains(&key.as_str());
            let value = &self.source()[value];
            match key.as_str() {
                "columns" | "rows" => {}
                _ if each => {}
                "column-gutter" => out.push(format!("row-gutter: {value}")),
                "row-gutter" => out.push(format!("column-gutter: {value}")),
                _ => out.push(format!("{key}: {value}")),
            }
        }
        out
    }
}

/// `cell` with its rows for columns, and where its words start in that.
fn turned_cell(cell: &Cell, name: &str) -> (String, usize) {
    let text = cell.written(name, cell.rows, cell.columns, &cell.body);
    let after = usize::from(text.len() > cell.body.len() && !cell.body.starts_with('['));
    let words = text.len() - after - cell.body.len() + usize::from(cell.body.starts_with('['));
    (text, words)
}

/// Whether there is a comment between the cells of a table, or a line drawn
/// by hand.
fn has_loose_parts(call: &SyntaxNode) -> bool {
    call.children().skip(1).any(|args| {
        args.children().any(|a| {
            let kind = a.kind();
            let name = a.children().next().and_then(callee_name);
            let ends = |end: &str| name.as_deref().is_some_and(|n| n.ends_with(end));
            let part = ends(".header") || ends(".footer");
            matches!(kind, SyntaxKind::LineComment | SyntaxKind::BlockComment)
                || kind == SyntaxKind::FuncCall
                    && (ends(".hline") || ends(".vline") || part && has_loose_parts(a))
        })
    })
}
