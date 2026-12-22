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
    /// How many columns each cell spans, in the order of `cells`.
    spans: Vec<usize>,
    /// The `table.header(...)` call and its cells, when there is one.
    header: Option<Header>,
}

/// A table's header row.
struct Header {
    range: Range<usize>,
    cells: Vec<Range<usize>>,
    /// False when the header has arguments other than cells, such as
    /// `repeat: false`, so it cannot be unwrapped without losing them.
    plain: bool,
}

impl Shape {
    fn rows(&self) -> usize {
        self.spans.iter().sum::<usize>() / self.columns
    }

    /// Row and column edits count one cell per slot, so they refuse a table
    /// with merged cells rather than guess.
    fn unmerged(&self) -> Result<(), EditError> {
        if self.spans.iter().any(|&s| s > 1) {
            return Err(EditError::Locked);
        }
        Ok(())
    }

    /// The cell that starts at body row `row`, column `col`.
    fn cell_at(&self, row: usize, col: usize) -> Option<usize> {
        let want = row * self.columns + col;
        let mut slot = 0;
        for (i, span) in self.spans.iter().enumerate() {
            if slot == want {
                return Some(i);
            }
            slot += span;
            if slot > want {
                return None;
            }
        }
        None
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
        let mut spans = Vec::new();
        let mut header = None;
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
                            Some("table.header" | "grid.header") => {
                                if header.is_some() {
                                    return Err(EditError::Locked);
                                }
                                header = Some(read_header(a, r.start));
                            }
                            Some(n) if NOT_CELLS.contains(&n) => {}
                            Some("table.cell" | "grid.cell") => {
                                spans.push(colspan(a)?);
                                cells.push(r);
                            }
                            _ => {
                                spans.push(1);
                                cells.push(r);
                            }
                        }
                    }
                    SyntaxKind::RightParen => close_paren = Some(ao),
                    SyntaxKind::LeftParen | SyntaxKind::Comma => {}
                    k if k.is_trivia() => {}
                    SyntaxKind::Spread => return Err(EditError::Locked),
                    _ => {
                        spans.push(1);
                        cells.push(r);
                    }
                }
                ao += a.len();
            }
            o += args.len();
        }
        let columns = columns.unwrap_or(1);
        let slots: usize = spans.iter().sum();
        if columns == 0
            || !slots.is_multiple_of(columns)
            || spans.iter().any(|&s| s == 0 || s > columns)
        {
            return Err(EditError::Locked);
        }
        Ok(Shape {
            columns_value,
            widths,
            columns,
            cells,
            close_paren: close_paren.ok_or(EditError::WrongKind)?,
            spans,
            header,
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
        shape.unmerged()?;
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
        shape.unmerged()?;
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
        shape.unmerged()?;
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
        shape.unmerged()?;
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

    /// Patch to make the first body row the table's header row, or, with
    /// `on` false, to turn the header row back into an ordinary first row.
    pub fn table_set_header(&self, call: Range<usize>, on: bool) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        let s = self.source();
        if on {
            if shape.header.is_some() {
                return Err(EditError::WrongKind);
            }
            if shape.rows() == 0 {
                return Err(EditError::NoNeighbour);
            }
            let first_row = shape
                .cell_at(1, 0)
                .unwrap_or(shape.cells.len())
                .min(shape.cells.len());
            if first_row == 0 || shape.spans[..first_row].iter().sum::<usize>() != shape.columns {
                return Err(EditError::Locked);
            }
            let cells: Vec<&str> = shape.cells[..first_row]
                .iter()
                .map(|r| &s[r.clone()])
                .collect();
            let range = shape.cells[0].start..shape.cells[first_row - 1].end;
            let name = if self.callee_at(&call).as_deref() == Some("grid") {
                "grid.header"
            } else {
                "table.header"
            };
            return Ok(Patch {
                range,
                text: format!("{name}({})", cells.join(", ")),
            });
        }
        let header = shape.header.ok_or(EditError::WrongKind)?;
        if !header.plain || header.cells.is_empty() {
            return Err(EditError::Locked);
        }
        let cells: Vec<&str> = header.cells.iter().map(|r| &s[r.clone()]).collect();
        Ok(Patch {
            range: header.range,
            text: cells.join(", "),
        })
    }

    /// Patch to merge the cell starting at body row `row`, column `col`
    /// with the cell to its right, joining their text with a space.
    pub fn table_merge_right(
        &self,
        call: Range<usize>,
        row: usize,
        col: usize,
    ) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        let i = shape.cell_at(row, col).ok_or(EditError::OutOfBounds)?;
        let next = i + 1;
        if next >= shape.cells.len() || col + shape.spans[i] >= shape.columns {
            return Err(EditError::NoNeighbour);
        }
        let left = self.cell_text(&shape.cells[i])?;
        let right = self.cell_text(&shape.cells[next])?;
        let text = match (left.trim().is_empty(), right.trim().is_empty()) {
            (_, true) => left.to_string(),
            (true, false) => right.to_string(),
            (false, false) => format!("{} {}", left.trim_end(), right.trim_start()),
        };
        let span = shape.spans[i] + shape.spans[next];
        let name = if self.callee_at(&call).as_deref() == Some("grid") {
            "grid.cell"
        } else {
            "table.cell"
        };
        Ok(Patch {
            range: shape.cells[i].start..shape.cells[next].end,
            text: format!("{name}(colspan: {span})[{text}]"),
        })
    }

    /// Patch to split a merged cell starting at body row `row`, column
    /// `col` back into single cells; its text stays in the first.
    pub fn table_split_cell(
        &self,
        call: Range<usize>,
        row: usize,
        col: usize,
    ) -> Result<Patch, EditError> {
        let shape = self.table_shape(&call)?;
        let i = shape.cell_at(row, col).ok_or(EditError::OutOfBounds)?;
        let span = shape.spans[i];
        if span < 2 {
            return Err(EditError::WrongKind);
        }
        let text = self.cell_text(&shape.cells[i])?;
        let mut out = format!("[{text}]");
        for _ in 1..span {
            out.push_str(", []");
        }
        Ok(Patch {
            range: shape.cells[i].clone(),
            text: out,
        })
    }

    /// The markup inside a cell: `x` from `[x]` or `table.cell(...)[x]`.
    /// A cell written any other way is refused.
    fn cell_text(&self, cell: &Range<usize>) -> Result<&str, EditError> {
        let s = &self.source()[cell.clone()];
        if let Some(inner) = s.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            return Ok(inner);
        }
        let node = find_node_at(self.src.root(), 0, cell.start, SyntaxKind::FuncCall)
            .ok_or(EditError::Locked)?;
        let mut o = cell.start;
        let mut kids = node.children();
        o += kids.next().map_or(0, |c| c.len());
        let mut found = None;
        for args in kids {
            let mut ao = o;
            for a in args.children() {
                match a.kind() {
                    SyntaxKind::ContentBlock => found = Some(ao + 1..ao + a.len() - 1),
                    SyntaxKind::Named
                    | SyntaxKind::LeftParen
                    | SyntaxKind::RightParen
                    | SyntaxKind::Comma => {}
                    k if k.is_trivia() => {}
                    _ => return Err(EditError::Locked),
                }
                ao += a.len();
            }
            o += args.len();
        }
        found.map(|r| &self.source()[r]).ok_or(EditError::Locked)
    }

    /// The name of the call at `call`, such as `table`.
    fn callee_at(&self, call: &Range<usize>) -> Option<String> {
        let root = self.src.root();
        let node = [call.start, call.start + 1]
            .into_iter()
            .find_map(|at| find_node_at(root, 0, at, SyntaxKind::FuncCall))?;
        node.children().next().and_then(callee_name)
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

/// The columns a `table.cell(...)` spans. Rows spans are refused: the
/// editor draws one row at a time.
fn colspan(cell: &SyntaxNode) -> Result<usize, EditError> {
    let mut span = 1;
    for args in cell.children().skip(1) {
        for a in args.children() {
            if a.kind() != SyntaxKind::Named {
                continue;
            }
            let mut parts = a.children().filter(|c| !c.kind().is_trivia());
            let key = parts.next().map(|k| k.leaf_text().to_string());
            let value = parts.find(|c| c.kind() != SyntaxKind::Colon);
            match (key.as_deref(), value) {
                (Some("colspan"), Some(v)) if v.kind() == SyntaxKind::Int => {
                    span = v.leaf_text().parse().map_err(|_| EditError::Locked)?;
                }
                (Some("colspan" | "rowspan"), _) => return Err(EditError::Locked),
                _ => {}
            }
        }
    }
    Ok(span)
}

/// A header call's cells, read from `table.header[a][b]` or
/// `table.header([a], [b])`.
fn read_header(node: &SyntaxNode, start: usize) -> Header {
    let mut cells = Vec::new();
    let mut plain = true;
    let mut o = start;
    let mut kids = node.children();
    if let Some(callee) = kids.next() {
        o += callee.len();
    }
    for args in kids {
        let mut ao = o;
        for a in args.children() {
            match a.kind() {
                SyntaxKind::ContentBlock => cells.push(ao..ao + a.len()),
                SyntaxKind::FuncCall => {
                    // A spanning cell in the header cannot be counted simply.
                    plain = false;
                    cells.push(ao..ao + a.len());
                }
                SyntaxKind::LeftParen | SyntaxKind::RightParen | SyntaxKind::Comma => {}
                k if k.is_trivia() => {}
                _ => plain = false,
            }
            ao += a.len();
        }
        o += args.len();
    }
    Header {
        range: start..o,
        cells,
        plain,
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
