// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swapping the rows and columns of a table (issue #468).

use quoin_source::{Config, Document, EditError};

/// `text` with its only table turned and a bar where the cursor is, from
/// the cell that covers `row` and `column`.
fn turned(text: &str, row: usize, column: usize) -> Result<String, EditError> {
    let mut doc = Document::open(text, Config::default());
    let at = text.find("table(").unwrap();
    let (patch, caret) = doc.turn_table(at..at + 1, row, column)?;
    doc.apply_locked(&patch)?;
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    Ok(out)
}

const PLAIN: &str = "A\n\n#table(\n  columns: 3,\n  table.header([Day], [*Mon*], [Tue]),\n  [Rope], [3], [],\n  [Paint], [2], [#calc.max(1, 2)],\n)\n\nB\n";

#[test]
fn rows_become_columns_and_the_first_column_the_header() {
    let made = turned(PLAIN, 1, 1).unwrap();
    assert_eq!(
        made,
        "A\n\n#table(\n  columns: 3,\n  table.header([Day], [Rope], [Paint]),\n  [*Mon*], [|3], [2],\n  [Tue], [], [#calc.max(1, 2)],\n)\n\nB\n"
    );
    // Twice is what it was.
    let again = turned(&made.replace('|', ""), 0, 0).unwrap();
    assert_eq!(again.replace('|', ""), PLAIN);
}

#[test]
fn a_table_in_a_figure_keeps_its_place_and_its_own_settings() {
    let text = "#figure(\n  table(\n    columns: (1fr, 1fr),\n    align: (left, right),\n    column-gutter: 2pt,\n    stroke: (x, y) => none,\n    [a], table.cell(fill: red)[b],\n    [c],\n    [e], [f],\n  ),\n  caption: [Words],\n)\n";
    assert_eq!(
        turned(text, 0, 1).unwrap(),
        "#figure(\n  table(\n    columns: (1fr, 1fr, 1fr),\n    row-gutter: 2pt,\n    stroke: (x, y) => none,\n    [a], [c], [f],\n    table.cell(fill: red)[|b], [e], [],\n  ),\n  caption: [Words],\n)\n"
    );
}

#[test]
fn merged_cells_are_merged_the_other_way() {
    let text = "#table(\n  columns: 3,\n  table.header([a], table.cell(colspan: 2)[b]),\n  table.cell(rowspan: 2, align: center)[c], [d], [e],\n  [f], [g],\n  table.footer([h], [i], [j]),\n)\n";
    assert_eq!(
        turned(text, 2, 0).unwrap(),
        "#table(\n  columns: 4,\n  table.header([a], table.cell(colspan: 2, align: center)[|c], [h]),\n  table.cell(rowspan: 2)[b], [d], [f], [i],\n  [e], [g], [j],\n)\n"
    );
    // A heading over the first two columns cannot be half in the header.
    let text =
        "#table(\n  columns: 2,\n  table.header(table.cell(colspan: 2)[a]),\n  [b], [c],\n)\n";
    assert_eq!(
        turned(text, 0, 1).unwrap(),
        "#table(\n  columns: 2,\n  table.cell(rowspan: 2)[|a], [b],\n  [c],\n)\n"
    );
}

#[test]
fn what_it_cannot_turn_it_leaves() {
    let line = "#table(\n  columns: 1,\n  [a],\n  table.hline(),\n  [b],\n)\n";
    assert_eq!(turned(line, 0, 0), Err(EditError::Locked));
    let note = "#table(\n  columns: 1,\n  [a], // the first\n  [b],\n)\n";
    assert_eq!(turned(note, 0, 0), Err(EditError::Locked));
    let long = format!("#table(\n  columns: 1,\n{})\n", "  [a],\n".repeat(41));
    assert_eq!(turned(&long, 0, 0), Err(EditError::TooLong));
    assert_eq!(turned(PLAIN, 3, 0), Err(EditError::OutOfBounds));
}
