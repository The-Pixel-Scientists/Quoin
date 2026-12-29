// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines with tabs between their words into a table, and a table back into
//! lines (issue #440).

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use super::{Part, inside};
use crate::turned::upright;
use crate::{BlockKind, Document, EditError, Patch, TAB, count_errors, mark_at_start};

/// Where one line or cell ends and the next starts.
struct Cut {
    range: Range<usize>,
    /// A new line, not a tab.
    line: bool,
}

impl Document {
    /// Patch that makes a table of the paragraphs from block `first` to
    /// block `last`, a row for each line and a cell for what is between its
    /// tabs, and where its first cell is. One paragraph stands for those next
    /// to it that have tabs too. [`EditError::NoNeighbour`] is for lines
    /// without any.
    pub fn lines_to_table(&self, first: usize, last: usize) -> Result<(Patch, usize), EditError> {
        if first > last || last >= self.blocks().len() {
            return Err(EditError::OutOfBounds);
        }
        let run = match first == last {
            true => self.lines_beside(first),
            false => first..last + 1,
        };
        let mut rows: Vec<Vec<String>> = Vec::new();
        for i in run.clone() {
            if self.blocks()[i].kind != BlockKind::Break {
                let words = self.words_in_line(i).ok_or(EditError::WrongKind)?;
                self.cut_line(words, &mut rows);
            }
        }
        rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns < 2 {
            return Err(EditError::NoNeighbour);
        }
        let mut text = format!("#table(\n  columns: {columns},\n");
        let at = text.len() + "  [".len();
        for row in &rows {
            let cell = |i: usize| format!("[{}]", row.get(i).map_or("", String::as_str));
            let cells: Vec<String> = (0..columns).map(cell).collect();
            text.push_str(&format!("  {},\n", cells.join(", ")));
        }
        text.push(')');
        if count_errors(&typst_syntax::parse(&text)) > 0 {
            return Err(EditError::BreaksSyntax);
        }
        let range = self.words(&self.trimmed(run));
        let caret = range.start + at;
        Ok((Patch { range, text }, caret))
    }

    /// The paragraphs with tabs around block `at`.
    fn lines_beside(&self, at: usize) -> Range<usize> {
        let tabbed = |i: usize| {
            let its = |w: Range<usize>| self.source()[w].contains(TAB);
            self.words_in_line(i).is_some_and(its)
        };
        let blank = |i: usize| self.blocks()[i].kind == BlockKind::Break;
        let (mut start, mut end) = (at, at + 1);
        if !tabbed(at) {
            return start..end;
        }
        while let Some(i) = (0..start).rev().find(|i| !blank(*i)).filter(|i| tabbed(*i)) {
            start = i;
        }
        let all = self.blocks().len();
        while let Some(i) = (end..all).find(|i| !blank(*i)).filter(|i| tabbed(*i)) {
            end = i + 1;
        }
        start..end
    }

    /// Where the words of paragraph `i` are, also in the middle or in a style.
    fn words_in_line(&self, i: usize) -> Option<Range<usize>> {
        let block = &self.blocks()[i];
        if block.kind != BlockKind::Paragraph {
            return None;
        }
        if let Some((words, only)) = self.words_held(i) {
            return only.then_some(words);
        }
        let plain = self.only_call(i).is_none();
        plain.then(|| self.words(&(i..i + 1)))
    }

    /// Adds the cells of each line in `words` to `rows`.
    fn cut_line(&self, words: Range<usize>, rows: &mut Vec<Vec<String>>) {
        let mut cuts = Vec::new();
        self.cuts_in(&LinkedNode::new(self.syntax()), &words, &mut cuts);
        rows.push(Vec::new());
        let (mut at, mut opens) = (words.start, String::new());
        for cut in cuts {
            // Bold that goes on past a tab ends in one cell and starts again
            // in the next.
            let (end, closes, _) = self.split_markup(cut.range.start, None);
            self.add_cell(at..end, &opens, &closes, rows);
            if cut.line {
                rows.push(Vec::new());
            }
            (at, _, opens) = self.split_markup(cut.range.end, None);
        }
        self.add_cell(at..words.end, &opens, "", rows);
    }

    /// The tabs and new lines of a paragraph, also of its bold and other
    /// dressed words. Those of a table or a footnote in it are not its own.
    fn cuts_in(&self, node: &LinkedNode, words: &Range<usize>, out: &mut Vec<Cut>) {
        let range = node.range();
        if range.end <= words.start || range.start >= words.end {
            return;
        }
        let line = node.kind() == SyntaxKind::Linebreak;
        if line || node.kind() == SyntaxKind::Escape && node.leaf_text() == TAB {
            out.push(Cut { range, line });
            return;
        }
        let around = range.start <= words.start && words.end <= range.end;
        if node.kind() == SyntaxKind::FuncCall && !around && !self.call_dresses(node) {
            return;
        }
        for child in node.children() {
            self.cuts_in(&child, words, out);
        }
    }

    fn add_cell(&self, at: Range<usize>, opens: &str, closes: &str, rows: &mut [Vec<String>]) {
        let words = self.source().get(at).unwrap_or_default().trim();
        let mut cell = match words.is_empty() {
            true => String::new(),
            false => format!("{opens}{words}{closes}"),
        };
        // A hyphen that now comes first would make a list.
        if let Some(at) = mark_at_start(&cell) {
            cell.insert(at, '\\');
        }
        if has_comment(&typst_syntax::parse(&cell)) {
            cell.push('\n');
        }
        if let Some(row) = rows.last_mut() {
            row.push(cell);
        }
    }

    /// Patch that makes lines of the table whose call is at `call`: a
    /// paragraph for each row, with a tab between its cells. Apply it with
    /// [`Document::apply_locked`]. A table with a caption is refused with
    /// [`EditError::NameTaken`], and cells that hold more than a line of
    /// words with [`EditError::MultiLine`].
    pub fn table_to_lines(&self, call: &Range<usize>) -> Result<(Patch, usize), EditError> {
        let shape = self.table_shape(call)?;
        let alone = |i: &usize| {
            let r = &self.blocks()[*i].range;
            r.start <= call.start && call.end <= r.end
        };
        let block = (0..self.blocks().len()).find(alone);
        let block = block.ok_or(EditError::WrongKind)?;
        let whole = self.only_call(block).ok_or(EditError::WrongKind)?;
        // It may be in a figure, which has the caption.
        let within = whole.range();
        let named = whole.children().find(|n| n.kind() == SyntaxKind::Args);
        let mut said = named.iter().flat_map(|a| a.children());
        let captioned = said.any(|n| {
            n.kind() == SyntaxKind::Named && self.source()[n.range()].starts_with("caption")
        });
        if within != *call && captioned {
            return Err(EditError::NameTaken);
        }
        if ![call.start, call.start + 1].contains(&within.start)
            && whole
                .children()
                .next()
                .is_none_or(|n| n.leaf_text() != "figure")
        {
            return Err(EditError::WrongKind);
        }
        let mut lines = Vec::new();
        for part in shape.parts().into_iter().flatten() {
            self.lines_of(part, &mut lines)?;
        }
        let text = lines.join("\n\n");
        if text.is_empty() {
            return Err(EditError::NothingToMove);
        }
        let range = self.words(&(block..block + 1));
        let caret = range.start;
        Ok((Patch { range, text }, caret))
    }

    /// Adds the rows of `part` to `lines`.
    fn lines_of(&self, part: &Part, lines: &mut Vec<String>) -> Result<(), EditError> {
        for row in 0..part.rows {
            let mut cells = Vec::new();
            for cell in part.cells.iter().filter(|c| c.row == row) {
                if cell.rows > 1 {
                    return Err(EditError::Merged);
                }
                let words = inside(cell)?;
                cells.push(on_one_line(
                    &upright(&words).map_or(words, |(_, words)| words),
                )?);
            }
            while cells.last().is_some_and(String::is_empty) {
                cells.pop();
            }
            if !cells.is_empty() {
                lines.push(cells.join(TAB));
            }
        }
        Ok(())
    }
}

/// The words of a cell as they are in a line, without line ends.
pub(crate) fn on_one_line(words: &str) -> Result<String, EditError> {
    let mut out = String::new();
    let (words, mut at) = (words.trim(), 0);
    for node in typst_syntax::parse(words).children() {
        let text = &words[at..at + node.len()];
        at += node.len();
        match node.kind() {
            SyntaxKind::Space | SyntaxKind::Linebreak => {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            SyntaxKind::Parbreak
            | SyntaxKind::Heading
            | SyntaxKind::ListItem
            | SyntaxKind::EnumItem
            | SyntaxKind::TermItem
            | SyntaxKind::LineComment
            | SyntaxKind::Raw
                if node.kind() != SyntaxKind::Raw || text.contains('\n') =>
            {
                return Err(EditError::MultiLine);
            }
            _ => {
                // A picture or a table has a line of its own.
                let block = ["image(", "figure(", "table(", "grid("];
                let call = node.kind() == SyntaxKind::FuncCall;
                if call && block.iter().any(|b| text.starts_with(b)) {
                    return Err(EditError::MultiLine);
                }
                out.push_str(text);
            }
        }
    }
    Ok(out.trim().to_string())
}

fn has_comment(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::LineComment || node.children().any(has_comment)
}
