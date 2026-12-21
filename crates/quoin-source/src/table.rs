//! Edits to the shape of a table or grid: add or delete rows and columns.
//!
//! Cells are the call's positional arguments, read row by row as Typst
//! reads them. Headers, footers and lines (`table.header` and friends) are
//! left alone. Tables with merged cells or a column count Quoin cannot read
//! are refused, so an edit never guesses at the layout.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::{Document, EditError, Patch, callee_name, find_node_at};

/// Functions whose positional arguments are cells.
const GRIDS: &[&str] = &["table", "grid"];
/// Positional arguments that are not cells.
const NOT_CELLS: &[&str] = &[
    "table.header",
    "table.footer",
    "table.hline",
    "table.vline",
    "grid.header",
    "grid.footer",
    "grid.hline",
    "grid.vline",
];

/// What an edit needs to know about one table.
struct Shape {
    /// Range of the `columns:` value, if present.
    columns_value: Option<Range<usize>>,
    /// Column widths as written, when `columns` is an array.
    widths: Option<Vec<String>>,
    columns: usize,
    /// Each cell's range, in source order.
    cells: Vec<Range<usize>>,
    /// Where a new first cell would go when there are none.
    close_paren: usize,
}

impl Shape {
    fn rows(&self) -> usize {
        self.cells.len() / self.columns
    }
}

impl Document {
    fn table_shape(&self, call: &Range<usize>) -> Result<Shape, EditError> {
        self.owned_block_for(call)?;
        let root = self.src.root();
        let (start, node) = [call.start, call.start + 1]
            .into_iter()
            .find_map(|at| find_node_at(root, 0, at, SyntaxKind::FuncCall).map(|n| (at, n)))
            .ok_or(EditError::WrongKind)?;
        let mut kids = node.children();
        let callee = kids.next().ok_or(EditError::WrongKind)?;
        let name = callee_name(callee).ok_or(EditError::WrongKind)?;
        if !GRIDS.contains(&name.as_str()) {
            return Err(EditError::WrongKind);
        }
        let mut o = start + callee.len();
        let mut columns_value = None;
        let mut widths = None;
        let mut columns = None;
        let mut cells = Vec::new();
        let mut close_paren = None;
        for args in kids {
            let mut ao = o;
            for a in args.children() {
                let r = ao..ao + a.len();
                match a.kind() {
                    SyntaxKind::Named => {
                        let mut parts = a.children();
                        let key = parts.next().map(|k| k.leaf_text().to_string());
                        if key.as_deref() == Some("columns") {
                            let mut vo = ao;
                            let mut seen_colon = false;
                            for c in a.children() {
                                if seen_colon && !c.kind().is_trivia() {
                                    columns_value = Some(vo..vo + c.len());
                                    let (n, w) = read_columns(c, &self.source()[vo..vo + c.len()])?;
                                    columns = Some(n);
                                    widths = w;
                                    break;
                                }
                                seen_colon |= c.kind() == SyntaxKind::Colon;
                                vo += c.len();
                            }
                        }
                    }
                    SyntaxKind::FuncCall => {
                        let inner = a.children().next().and_then(callee_name);
                        match inner.as_deref() {
                            Some(n) if NOT_CELLS.contains(&n) => {}
                            Some("table.cell" | "grid.cell") => {
                                if self.source()[r.clone()].contains("span") {
                                    return Err(EditError::Locked);
                                }
                                cells.push(r);
                            }
                            _ => cells.push(r),
                        }
                    }
                    SyntaxKind::RightParen => close_paren = Some(ao),
                    SyntaxKind::LeftParen | SyntaxKind::Comma => {}
                    k if k.is_trivia() => {}
                    SyntaxKind::Spread => return Err(EditError::Locked),
                    _ => cells.push(r),
                }
                ao += a.len();
            }
            o += args.len();
        }
        let columns = columns.unwrap_or(1);
        if columns == 0 || cells.len() % columns != 0 {
            return Err(EditError::Locked);
        }
        Ok(Shape {
            columns_value,
            widths,
            columns,
            cells,
            close_paren: close_paren.ok_or(EditError::WrongKind)?,
        })
    }

    /// Patch to add an empty row after row `after` (counting body rows from
    /// 0), or before the first row when `after` is `None`.
    pub fn table_add_row(
        &self,
        call: Range<usize>,
        after: Option<usize>,
    ) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        let empty = vec!["[]"; shape.columns].join(", ");
        let Some(after) = after else {
            return Ok(match shape.cells.first() {
                Some(first) => self.new_line_or_inline(first.start, &empty, true),
                None => Patch {
                    range: shape.close_paren..shape.close_paren,
                    text: self.after_last_arg(shape.close_paren, &empty),
                },
            });
        };
        if after >= shape.rows() {
            return Err(EditError::OutOfBounds);
        }
        let last = &shape.cells[(after + 1) * shape.columns - 1];
        Ok(self.new_line_or_inline(last.end, &empty, false))
    }

    /// Patch to delete body row `row`.
    pub fn table_delete_row(&self, call: Range<usize>, row: usize) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        if row >= shape.rows() {
            return Err(EditError::OutOfBounds);
        }
        let first = shape.cells[row * shape.columns].start;
        let last = shape.cells[(row + 1) * shape.columns - 1].end;
        let range = if let Some(next) = shape.cells.get((row + 1) * shape.columns) {
            first..next.start
        } else if row > 0 {
            shape.cells[row * shape.columns - 1].end..last
        } else {
            // The only row: remove its cells and the comma after them.
            let s = self.source();
            let mut end = last;
            if s[end..].starts_with(',') {
                end += 1;
            }
            first..end
        };
        Ok(Patch {
            range,
            text: String::new(),
        })
    }

    /// Patch to add an empty column after column `after`, or before the
    /// first when `after` is `None`. An array of widths gains `auto`.
    pub fn table_add_column(
        &self,
        call: Range<usize>,
        after: Option<usize>,
    ) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        if after.is_some_and(|a| a >= shape.columns) {
            return Err(EditError::OutOfBounds);
        }
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        edits.push(self.columns_edit(&shape, |w| {
            let at = after.map_or(0, |a| a + 1);
            w.insert(at, "auto".to_string());
        })?);
        for row in 0..shape.rows() {
            let base = row * shape.columns;
            match after {
                Some(a) => {
                    let end = shape.cells[base + a].end;
                    edits.push((end..end, ", []".to_string()));
                }
                None => {
                    let start = shape.cells[base].start;
                    edits.push((start..start, "[], ".to_string()));
                }
            }
        }
        Ok(self.combine(edits))
    }

    /// Patch to delete column `col`. A table keeps at least one column.
    pub fn table_delete_column(&self, call: Range<usize>, col: usize) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        if col >= shape.columns {
            return Err(EditError::OutOfBounds);
        }
        if shape.columns == 1 {
            return Err(EditError::NoNeighbour);
        }
        let mut edits = vec![self.columns_edit(&shape, |w| {
            w.remove(col);
        })?];
        for row in 0..shape.rows() {
            let base = row * shape.columns;
            let range = if col + 1 < shape.columns {
                shape.cells[base + col].start..shape.cells[base + col + 1].start
            } else {
                shape.cells[base + col - 1].end..shape.cells[base + col].end
            };
            edits.push((range, String::new()));
        }
        Ok(self.combine(edits))
    }

    /// The edit to the `columns:` value, applying `change` to its widths.
    fn columns_edit(
        &self,
        shape: &Shape,
        change: impl FnOnce(&mut Vec<String>),
    ) -> Result<(Range<usize>, String), EditError> {
        let range = shape.columns_value.clone().ok_or(EditError::Locked)?;
        Ok(match &shape.widths {
            Some(w) => {
                let mut w = w.clone();
                change(&mut w);
                let text = if w.len() == 1 {
                    format!("({},)", w[0])
                } else {
                    format!("({})", w.join(", "))
                };
                (range, text)
            }
            None => {
                let mut w = vec![String::new(); shape.columns];
                change(&mut w);
                (range, w.len().to_string())
            }
        })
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

    /// Insert a row of cells at `at`: on a line of its own when rows are
    /// written one per line, otherwise inline.
    fn new_line_or_inline(&self, at: usize, row: &str, before: bool) -> Patch {
        let s = self.source();
        let line_start = s[..at].rfind('\n').map_or(0, |i| i + 1);
        if before {
            let indent = &s[line_start..at];
            if indent.chars().all(|c| c == ' ' || c == '\t') {
                return Patch {
                    range: at..at,
                    text: format!("{row},\n{indent}"),
                };
            }
            return Patch {
                range: at..at,
                text: format!("{row}, "),
            };
        }
        let first_on_line = s[line_start..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count();
        let indent = &s[line_start..line_start + first_on_line];
        let comma = s[at..].starts_with(',');
        let rest_of_line = s[at + usize::from(comma)..]
            .split('\n')
            .next()
            .unwrap_or("");
        if comma && rest_of_line.trim().is_empty() {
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
