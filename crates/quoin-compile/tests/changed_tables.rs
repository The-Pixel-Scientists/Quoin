// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables changed at random still make pages, and keep every letter that was
//! not deleted.

use std::collections::HashSet;

use quoin_compile::{Compiler, Location};
use quoin_source::TableChange as C;
use quoin_source::{Config, Document};

const TABLES: &[&str] = &[
    "#table(\n  columns: 2,\n  table.header[Name][Age],\n  [Ann], [32],\n  [Bo], [41],\n)",
    "#table(columns: (auto, 1fr, 2cm), align: (left, right, center), [a], [b], [c], [d], [e], [f], [g])",
    "#table(\n  columns: 3,\n  align: (left, right, right),\n  table.header(\n    table.cell(rowspan: 2)[Area], table.cell(colspan: 2)[Score],\n    [First], [Second],\n  ),\n  table.cell(rowspan: 2)[North], [1], [2],\n  // A remark.\n  [3], table.cell(align: left + horizon)[4],\n  table.hline(),\n  [South], [5], [6],\n  table.footer([All], table.cell(colspan: 2)[21]),\n)",
    "#table(\n  columns: 4,\n  table.cell(colspan: 2, rowspan: 2)[big], [x], [y],\n  [z], table.cell(rowspan: 3)[tall],\n  [p], [q], [r],\n  [s], [t], [u],\n)",
    "#table(columns: 2, align: left)[a][b][c][d]",
    "#table(\n  columns: 2,\n  table.header(repeat: false)[Name][Age],\n  table.cell(rowspan: 2)[a], table.cell(rowspan: 2)[b],\n  table.hline(),\n  [c], [d],\n)",
    "#table(columns: 2, table.header([A], [B], table.hline()), [1], [2], [3], [4])",
    "#grid(columns: 3, gutter: 4pt, [one], [two], [three], [four], [five], [six])",
];

const CHANGES: &[C] = &[
    C::RowAbove,
    C::RowBelow,
    C::DeleteRow,
    C::RowUp,
    C::RowDown,
    C::ColumnBefore,
    C::ColumnAfter,
    C::DeleteColumn,
    C::ColumnLeft,
    C::ColumnRight,
    C::Header,
    C::MergeRight,
    C::MergeDown,
    C::Split,
    C::AlignLeft,
    C::AlignCentre,
    C::AlignRight,
    C::SortUp,
    C::SortDown,
];

/// The letters in the cells, whatever their order.
fn letters(source: &str) -> Vec<char> {
    let doc = Document::open(source, Config::default());
    let text = doc.plain_text(0..source.len());
    let mut all: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
    all.sort();
    all
}

#[test]
fn any_changes_to_a_table_leave_one_that_works() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut upto = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), "").unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let (mut changed, mut pasted) = (0, 0);
    for turn in 0..60 * TABLES.len() {
        let mut doc = Document::open(TABLES[turn % TABLES.len()], Config::default());
        let mut done = Vec::new();
        for _ in 0..40 {
            if upto(8) == 0 {
                // Some cells pasted in, from any of them.
                let before = doc.source().to_owned();
                let opens: Vec<usize> = before.match_indices('[').map(|(at, _)| at + 1).collect();
                let at = opens[upto(opens.len())];
                let (rows, columns) = (1 + upto(3), 1 + upto(3));
                let cell = |n| (n / columns, n % columns, "new".to_owned());
                let cells: Vec<_> = (0..rows * columns).map(cell).collect();
                let Ok((patch, caret)) = doc.fill_cells(at, &cells) else {
                    continue;
                };
                doc.apply(&patch).unwrap();
                done.push(format!("{rows} by {columns} cells at {at} of {before}"));
                let now = doc.source();
                assert_eq!(doc.error_count(), 0, "{now}\n{done:#?}");
                assert!(now[..caret].ends_with("new"), "{now}\n{done:#?}");
                pasted += 1;
                continue;
            }
            let change = CHANGES[upto(CHANGES.len())];
            let (row, column) = (upto(7), upto(5));
            let before = doc.source().to_owned();
            let Ok((patch, caret)) = doc.change_table(0..before.len(), row, column, change) else {
                continue;
            };
            doc.apply(&patch).unwrap();
            done.push(format!("{change:?} at {row}, {column} of {before}"));
            let now = doc.source();
            assert_eq!(doc.error_count(), 0, "{now}\n{done:#?}");
            assert!(now.is_char_boundary(caret), "{now}\n{done:#?}");
            if !matches!(change, C::DeleteRow | C::DeleteColumn) {
                assert_eq!(letters(now), letters(&before), "{now}\n{done:#?}");
            }
            changed += 1;
        }
        compiler.set_source("main.typ", doc.source()).unwrap();
        let out = compiler.compile(&HashSet::new());
        let wrong = &out.diagnostics;
        assert!(
            out.pages.is_some(),
            "{wrong:?}\n{}\n{done:#?}",
            doc.source()
        );
    }
    assert!(
        changed > 2000 && pasted > 200,
        "only {changed} changes were made and {pasted} pasted"
    );
}
