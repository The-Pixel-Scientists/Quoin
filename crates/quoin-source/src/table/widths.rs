// SPDX-License-Identifier: AGPL-3.0-or-later
//! Widths for a table's columns that suit what is in them (issue #517), so
//! that one with sentences has more of the text's width than one of numbers.

use std::ops::Range;

use super::{Shape, amount, array, written};
use crate::{Document, EditError};

/// About as many letters as there are across a page, and rather too few, as a
/// word that is broken looks worse than some room to spare.
const ACROSS: f64 = 66.0;
/// The room at the sides of a cell, in letters.
const SIDES: f64 = 2.5;

/// What the words of one column need, in letters.
#[derive(Debug, Clone, Copy, Default)]
struct Needs {
    /// The longest word, which is not to be broken.
    least: f64,
    /// The longest cell, on one line.
    most: f64,
    /// All of its cells squared, as a long one makes for a high row.
    much: f64,
}

/// Shares of `room` letters for those columns. A column as wide as the cube
/// root of its squares keeps the sum of all the cells' heights, squared too,
/// as low as it can be.
fn shared(all: &[Needs], room: f64) -> Vec<f64> {
    let mut widths: Vec<Option<f64>> = vec![None; all.len()];
    let wish = |c: &Needs| c.much.cbrt().max(1.0);
    loop {
        let taken: f64 = widths.iter().flatten().sum();
        let open = || all.iter().zip(&widths).filter(|(_, w)| w.is_none());
        let wishes: f64 = open().map(|(c, _)| wish(c)).sum();
        if wishes == 0.0 {
            break;
        }
        let each = (room - taken).max(0.0) / wishes;
        // Those that need more come first, and what others can spare is
        // given out again after them.
        let short = |c: &Needs| wish(c) * each < c.least;
        let spare = |c: &Needs| wish(c) * each > c.most;
        let any_short = open().any(|(c, _)| short(c));
        let any_spare = open().any(|(c, _)| spare(c));
        for (c, width) in all.iter().zip(&mut widths) {
            if width.is_some() {
                continue;
            }
            *width = match (any_short, any_spare) {
                (true, _) => short(c).then_some(c.least),
                (_, true) => spare(c).then_some(c.most),
                _ => Some(wish(c) * each),
            };
        }
    }
    widths.into_iter().flatten().collect()
}

impl Document {
    /// The edit that has the table's columns share the width of the text by
    /// what is in them.
    pub(super) fn suit_columns(&self, shape: &Shape) -> Result<(Range<usize>, String), EditError> {
        let (range, _) = shape.count.clone().ok_or(EditError::Locked)?;
        let mut all = vec![Needs::default(); shape.columns];
        for part in shape.parts().into_iter().flatten() {
            // One over several columns has room enough in them.
            for cell in part.cells.iter().filter(|c| c.columns == 1) {
                let words = self.plain_text(cell.range.clone());
                let long = |s: &str| s.chars().count() as f64;
                let lines = words.lines().map(|l| long(l.trim()));
                let needs = &mut all[cell.column];
                let word = words.split_whitespace().map(long).fold(0.0, f64::max);
                needs.least = needs.least.max(word.min(ACROSS / 4.0));
                needs.most = needs.most.max(lines.fold(0.0, f64::max));
                needs.much += long(words.trim()).powi(2);
            }
        }
        let room = ACROSS - SIDES * shape.columns as f64;
        let widths: Vec<f64> = shared(&all, room).iter().map(|w| w + SIDES).collect();
        let each = shape.columns as f64 / widths.iter().sum::<f64>();
        let shares: Vec<_> = widths.iter().map(|w| written(w * each, "fr")).collect();
        Ok((range, array(&shares)))
    }

    /// The edit that gives all of the columns the same width, and leaves the
    /// table as wide as it is where that is known.
    pub(super) fn even_columns(&self, shape: &Shape) -> Result<(Range<usize>, String), EditError> {
        let (range, widths) = shape.count.clone().ok_or(EditError::Locked)?;
        let amounts: Option<Vec<_>> = widths.iter().flatten().map(|w| amount(w)).collect();
        let amounts = amounts.unwrap_or_default();
        let each = match amounts.first() {
            Some((_, unit)) if *unit != "fr" && amounts.iter().all(|(_, u)| u == unit) => {
                let sum: f64 = amounts.iter().map(|(n, _)| n).sum();
                written(sum / shape.columns as f64, unit)
            }
            _ => "1fr".to_owned(),
        };
        Ok((range, array(&vec![each; shape.columns])))
    }
}

#[cfg(test)]
mod tests {
    use super::super::TableChange;
    use super::ACROSS;
    use crate::Document;

    fn columns(source: &str, change: TableChange) -> String {
        let doc = Document::open(source, Default::default());
        let call = 1..source.trim_end().len();
        let (patch, _) = doc.change_table(call, 0, 0, change).unwrap();
        let mut now = source.to_string();
        now.replace_range(patch.range, &patch.text);
        let rest = now.split_once("columns: ").unwrap().1;
        rest.split_once(", [").unwrap().0.to_string()
    }

    /// Each share, of as many as there are columns.
    fn suited(source: &str) -> Vec<f64> {
        let widths = columns(source, TableChange::Suit);
        let widths = widths.trim_matches(|c| "()".contains(c)).split(", ");
        let widths = widths.map(|w| w.strip_suffix("fr").unwrap().parse().unwrap());
        widths.collect()
    }

    #[test]
    fn columns_with_more_in_them_are_wider() {
        let long = "Rope off the lower steps and have a steward at the top all day";
        let table = format!("#table(columns: 3, [Boats], [{long}], [12], [Nets], [{long}], [9])\n");
        let widths = suited(&table);
        assert!((widths.iter().sum::<f64>() - 3.0).abs() < 0.02);
        assert!(widths[1] > 2.0, "{widths:?}");
        assert!(widths[0] > widths[2], "{widths:?}");
        // No word is broken, however little else there is in its column.
        let words = format!(
            "#table(columns: 2, [Responsibility], [{}])\n",
            long.repeat(20)
        );
        assert!(suited(&words)[0] / 2.0 * ACROSS > 15.0);
        // Nothing to go by.
        assert_eq!(suited("#table(columns: 2, [], [])\n"), [1.0, 1.0]);
        let merged = format!("#table(columns: 2, [a], [b], table.cell(colspan: 2)[{long}])\n");
        assert_eq!(suited(&merged), [1.0, 1.0]);
    }

    #[test]
    fn columns_can_all_be_the_same() {
        for (widths, same) in [
            ("3", "(1fr, 1fr, 1fr)"),
            ("(2fr, 1fr, auto)", "(1fr, 1fr, 1fr)"),
            ("(20%, 10%, 30%)", "(20%, 20%, 20%)"),
            ("(2cm, 1cm, 3cm)", "(2cm, 2cm, 2cm)"),
        ] {
            let table = format!("#table(columns: {widths}, [a], [b], [c])\n");
            assert_eq!(columns(&table, TableChange::Even), same);
        }
    }
}
