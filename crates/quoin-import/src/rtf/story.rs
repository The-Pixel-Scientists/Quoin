// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paragraphs and tables as they are read, and as Word has them. A table of
//! a rich text file is only paragraphs that say they are in one, with signs
//! where a cell and a row end.

use std::fmt::Write as _;

use super::look::{Known, Line, Para, Run, SIDES, lines_written};

/// The most tables one inside another. Others are read as if in the last.
const DEEPEST: usize = 12;

/// A piece of a paragraph.
#[derive(Debug, Clone)]
pub(super) enum Bit {
    Words(Run, String),
    /// What a run has besides words, such as a tab.
    In(Run, String),
    /// What stands beside the runs.
    Beside(String),
    Box(Run, Boxed),
}

/// Text in a box.
#[derive(Debug, Clone)]
pub(super) struct Boxed {
    /// The colour behind it.
    pub(super) fill: Option<[u32; 3]>,
    pub(super) lined: bool,
    pub(super) text: Vec<Piece>,
}

impl Boxed {
    fn written(&self, known: &Known) -> String {
        let mut text = String::new();
        written(&self.text, known, &mut text);
        let fill = match self.fill {
            Some([r, g, b]) => format!(" fillcolor=\"#{r:02X}{g:02X}{b:02X}\""),
            None => " filled=\"f\"".to_owned(),
        };
        let lined = if self.lined { "t" } else { "f" };
        format!(
            "<w:pict><v:shape{fill} stroked=\"{lined}\"><v:textbox><w:txbxContent>{text}</w:txbxContent></v:textbox></v:shape></w:pict>"
        )
    }
}

#[derive(Debug, Clone)]
pub(super) enum Piece {
    Paragraph {
        look: Box<Para>,
        bits: Vec<Bit>,
        /// The pages up to here, where a section ends with it.
        section: String,
    },
    Table(Vec<Row>),
}

#[derive(Debug, Clone, Default)]
pub(super) struct Row {
    cells: Vec<Vec<Piece>>,
    look: RowLook,
}

#[derive(Debug, Clone, Default)]
pub(super) struct RowLook {
    pub(super) left: i32,
    /// How far words are from the sides of their cells.
    pub(super) gap: i32,
    pub(super) high: i32,
    pub(super) header: bool,
    pub(super) side: &'static str,
    /// Lines round the table and between its cells, as those of a cell and
    /// then across and down.
    pub(super) lines: [Line; 6],
    pub(super) cells: Vec<CellLook>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CellLook {
    /// Where it ends, from the left.
    pub(super) end: i32,
    pub(super) lines: [Line; 4],
    pub(super) behind: i32,
    /// It goes on in the next one, or is the rest of the last one.
    pub(super) across: Joined,
    pub(super) down: Joined,
    pub(super) stands: &'static str,
    pub(super) turned: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Joined {
    #[default]
    No,
    First,
    Rest,
}

/// A table in the making, or the text round them all.
#[derive(Debug, Default)]
struct Level {
    pieces: Vec<Piece>,
    cells: Vec<Vec<Piece>>,
    rows: Vec<Row>,
}

/// A text of its own, such as that of the document or of a footnote.
#[derive(Debug)]
pub(super) struct Story {
    levels: Vec<Level>,
    pub(super) bits: Vec<Bit>,
}

impl Default for Story {
    fn default() -> Self {
        Self {
            levels: vec![Level::default()],
            bits: Vec::new(),
        }
    }
}

fn depth_of(look: &Para) -> usize {
    match look.in_table {
        true => usize::try_from(look.depth).unwrap_or(0).clamp(1, DEEPEST),
        false => 0,
    }
}

impl Story {
    pub(super) fn words(&mut self, look: &Run, words: &str) {
        match self.bits.last_mut() {
            Some(Bit::Words(l, before)) if l == look => before.push_str(words),
            _ => self.bits.push(Bit::Words(look.clone(), words.to_owned())),
        }
    }

    /// Goes to the table that is `depth` tables in, and ends deeper ones.
    fn reach(&mut self, depth: usize) {
        while self.levels.len() > depth + 1 {
            let Some(mut table) = self.levels.pop() else {
                return;
            };
            // Text after the last sign of a cell is a cell too.
            if !table.pieces.is_empty() {
                table.cells.push(std::mem::take(&mut table.pieces));
            }
            if !table.cells.is_empty() {
                // Its row was never said to end, so it is like the last one.
                let look = (table.rows.last().map(|r| &r.look))
                    .filter(|l| l.cells.len() == table.cells.len());
                let look = look.cloned().unwrap_or_default();
                table.rows.push(Row {
                    cells: table.cells,
                    look,
                });
            }
            if let Some(under) = self.levels.last_mut()
                && !table.rows.is_empty()
            {
                under.pieces.push(Piece::Table(table.rows));
            }
        }
        while self.levels.len() < depth + 1 {
            self.levels.push(Level::default());
        }
    }

    pub(super) fn end_paragraph(&mut self, look: &Para) {
        self.reach(depth_of(look));
        let bits = std::mem::take(&mut self.bits);
        if let Some(level) = self.levels.last_mut() {
            level.pieces.push(Piece::Paragraph {
                look: Box::new(look.clone()),
                bits,
                section: String::new(),
            });
        }
    }

    /// Ends a cell of the table that is `depth` in.
    pub(super) fn end_cell(&mut self, look: &Para, depth: i32) {
        let look = Para {
            in_table: true,
            depth,
            ..look.clone()
        };
        self.end_paragraph(&look);
        if let Some(table) = self.levels.last_mut() {
            table.cells.push(std::mem::take(&mut table.pieces));
        }
    }

    pub(super) fn end_row(&mut self, look: &RowLook, depth: i32) {
        let depth = usize::try_from(depth).unwrap_or(1).clamp(1, DEEPEST);
        if self.levels.len() < depth + 1 {
            return;
        }
        self.reach(depth);
        if let Some(table) = self.levels.last_mut()
            && !table.cells.is_empty()
        {
            table.rows.push(Row {
                cells: std::mem::take(&mut table.cells),
                look: look.clone(),
            });
        }
    }

    /// Ends a section here, with the pages `written`.
    pub(super) fn end_section(&mut self, look: &Para, written: String) {
        if !self.bits.is_empty() {
            self.end_paragraph(look);
        }
        self.reach(0);
        let pieces = &mut self.levels[0].pieces;
        match pieces.last_mut() {
            Some(Piece::Paragraph { section, .. }) if section.is_empty() => *section = written,
            _ => pieces.push(Piece::Paragraph {
                look: Box::default(),
                bits: Vec::new(),
                section: written,
            }),
        }
    }

    /// All of it, with what stands after the end of its last paragraph.
    pub(super) fn done(mut self, look: &Para) -> Vec<Piece> {
        if !self.bits.is_empty() {
            self.end_paragraph(look);
        }
        self.reach(0);
        std::mem::take(&mut self.levels[0].pieces)
    }
}

/// `pieces` as Word has them.
pub(super) fn written(pieces: &[Piece], known: &Known, out: &mut String) {
    for piece in pieces {
        match piece {
            Piece::Paragraph {
                look,
                bits,
                section,
            } => paragraph(look, bits, section, known, out),
            Piece::Table(rows) => table(rows, known, out),
        }
    }
}

fn paragraph(look: &Para, bits: &[Bit], section: &str, known: &Known, out: &mut String) {
    let style = known.styles.get(&look.style).map(|s| &s.para);
    let usual = Para::default();
    let _ = write!(
        out,
        "<w:p><w:pPr><w:pStyle w:val=\"s{}\"/>{}{section}</w:pPr>",
        look.style,
        look.written(style.unwrap_or(&usual), known)
    );
    for bit in bits {
        let (run, inside) = match bit {
            Bit::Beside(xml) => {
                out.push_str(xml);
                continue;
            }
            Bit::In(run, xml) => (run, xml.clone()),
            Bit::Box(run, boxed) => (run, boxed.written(known)),
            Bit::Words(run, words) => (run, crate::odt::write::text(words)),
        };
        if run.deleted {
            continue;
        }
        let under = known.under(look.style, run.style);
        let _ = write!(
            out,
            "<w:r><w:rPr>{}</w:rPr>{inside}</w:r>",
            run.written(&under, known)
        );
    }
    out.push_str("</w:p>");
}

/// Two ends of cells that are nearer than this are one.
const SAME: i32 = 40;

fn table(rows: &[Row], known: &Known, out: &mut String) {
    let ends: Vec<Vec<i32>> = rows.iter().map(ends_of).collect();
    let mut all: Vec<i32> = ends.iter().flatten().copied().collect();
    all.sort_unstable();
    all.dedup_by(|b, a| b.saturating_sub(*a) < SAME);
    let column = |end: i32| {
        let at = all.partition_point(|e| *e < end.saturating_sub(SAME - 1));
        at.min(all.len().saturating_sub(1))
    };
    let first = rows.first().map(|r| &r.look);
    let left = first.map_or(0, |l| l.left);
    out.push_str("<w:tbl><w:tblPr>");
    if let Some(look) = first {
        // The words line up with those above, and not the lines.
        let set_in = look.left.saturating_add(look.gap);
        if set_in > SAME {
            let _ = write!(out, "<w:tblInd w:w=\"{set_in}\" w:type=\"dxa\"/>");
        }
        if !look.side.is_empty() {
            let _ = write!(out, "<w:jc w:val=\"{}\"/>", look.side);
        }
        if look.lines.iter().any(|l| l.said) {
            let names = ["top", "left", "bottom", "right", "insideH", "insideV"];
            let lines = lines_written(&look.lines, &names, known);
            let _ = write!(out, "<w:tblBorders>{lines}</w:tblBorders>");
        }
    }
    out.push_str("</w:tblPr><w:tblGrid>");
    let mut before = left;
    for end in &all {
        let _ = write!(
            out,
            "<w:gridCol w:w=\"{}\"/>",
            end.saturating_sub(before).max(1)
        );
        before = *end;
    }
    out.push_str("</w:tblGrid>");
    for (row, ends) in rows.iter().zip(&ends) {
        out.push_str("<w:tr><w:trPr>");
        if row.look.header {
            out.push_str("<w:tblHeader/>");
        }
        // Less than none is exactly that much.
        if row.look.high != 0 {
            let high = row.look.high.unsigned_abs();
            let _ = write!(out, "<w:trHeight w:val=\"{high}\"/>");
        }
        out.push_str("</w:trPr>");
        let mut from = 0;
        let mut n = 0;
        while n < row.cells.len() {
            let look = row.look.cells.get(n).cloned().unwrap_or_default();
            let mut last = n;
            let rest = |n: usize| row.look.cells.get(n).map(|c| c.across) == Some(Joined::Rest);
            while look.across == Joined::First && last + 1 < row.cells.len() && rest(last + 1) {
                last += 1;
            }
            let to = column(ends[last]).max(from);
            let span = to + 1 - from;
            from = to + 1;
            let _ = write!(out, "<w:tc><w:tcPr><w:gridSpan w:val=\"{span}\"/>");
            match look.down {
                Joined::No => {}
                Joined::First => out.push_str("<w:vMerge w:val=\"restart\"/>"),
                Joined::Rest => out.push_str("<w:vMerge/>"),
            }
            if look.lines.iter().any(|l| l.said) {
                let lines = lines_written(&look.lines, &SIDES, known);
                let _ = write!(out, "<w:tcBorders>{lines}</w:tcBorders>");
            }
            if let Some(fill) = known.colour(look.behind) {
                let _ = write!(out, "<w:shd w:val=\"clear\" w:fill=\"{fill}\"/>");
            }
            if !look.turned.is_empty() {
                let _ = write!(out, "<w:textDirection w:val=\"{}\"/>", look.turned);
            }
            if !look.stands.is_empty() {
                let _ = write!(out, "<w:vAlign w:val=\"{}\"/>", look.stands);
            }
            out.push_str("</w:tcPr>");
            for cell in &row.cells[n..=last] {
                let empty =
                    |p: &Piece| matches!(p, Piece::Paragraph { bits, .. } if bits.is_empty());
                // Those it goes on in have only an empty paragraph.
                if last == n || !cell.iter().all(empty) {
                    written(cell, known, out);
                }
            }
            out.push_str("</w:tc>");
            n = last + 1;
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
}

/// Where the cells of `row` end. Those that it says nothing of are as wide as
/// two centimetres or so.
fn ends_of(row: &Row) -> Vec<i32> {
    let mut before = row.look.left;
    (0..row.cells.len())
        .map(|n| {
            let said = row.look.cells.get(n).map(|c| c.end);
            before = said
                .filter(|end| *end > before)
                .unwrap_or(before.saturating_add(1200));
            before
        })
        .collect()
}
