// SPDX-License-Identifier: AGPL-3.0-or-later
//! What cannot be read on the pages is said (issue #359).

use quoin_compile::{Compiler, Diagnostic, Fix, Location};

fn said(text: &str) -> Vec<Diagnostic> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let mut doc = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let drawn = doc.compile(&Default::default());
    assert!(drawn.pages.is_some(), "{:?}", drawn.diagnostics);
    drawn.diagnostics
}

fn table(rows: usize) -> String {
    let cells: String = (0..rows).map(|n| format!("[{n}], [Hull], ")).collect();
    format!("table(columns: 2, table.header([No], [Port]), {cells})")
}

const GO_ON: &str = "#show figure.where(kind: table): it => context { set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2); it }\n";

#[test]
fn rows_on_top_of_each_other_are_said() {
    let long = table(100);
    let all = said(&format!("Words.\n\n#figure({long}, caption: [Ports])\n"));
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].message.starts_with("The last "), "{all:?}");
    assert_eq!(all[0].fix, Some(Fix::LongTables));
    assert_eq!(all[0].file.as_deref(), Some("main.typ"));
    // With no figure round it, it goes on, and so it does with the rule.
    assert_eq!(said(&format!("#{long}\n")), []);
    assert_eq!(said(&format!("{GO_ON}#figure({long})\n")), []);
    // One that floats, or is in a box, has to be made shorter.
    for held in [
        format!("{GO_ON}#figure(placement: auto, {long})\n"),
        format!("#box({long})\n"),
        format!("{GO_ON}#block(breakable: false, figure({long}))\n"),
    ] {
        let all = said(&held);
        assert_eq!(all.len(), 1, "{held}: {all:?}");
        assert!(all[0].fix.is_none() && all[0].hints.len() == 1, "{all:?}");
    }
}

#[test]
fn words_past_the_paper_are_said() {
    let wide = "#table(columns: (3cm,) * 12, ..range(12).map(n => [Ports]))\n";
    let all = said(&format!("Words.\n\n{wide}"));
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(
        all[0].message,
        "Words run off the right-hand side of page 1."
    );
    let tall = "#block(breakable: false, lorem(3000))\n";
    let all = said(tall);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].message.contains("foot of page"), "{all:?}");
}

#[test]
fn what_is_meant_is_not_said() {
    for text in [
        // Cells over several rows, and an empty row.
        "#table(columns: 3, table.cell(rowspan: 3, align: bottom)[A], [b], [c], [d], [], [], [], [e], [f])\n",
        // A mark across the page, larger than it is.
        "#set page(background: rotate(45deg, text(300pt)[DRAFT]))\nWords.\n",
        // A table in a cell of another.
        "#table(columns: 2, table(columns: 1, [a], [b]), table(columns: 1, [c], [d]), [e], [f])\n",
        "#table(columns: 2, rows: 1cm, [a], [b], [c], [d])\n#lorem(900)\n",
        // What a box cuts off is meant to be.
        "#box(clip: true, width: 2cm, height: 1cm, box(width: 40cm, lorem(60)))\n",
    ] {
        assert_eq!(said(text), [], "{text}");
    }
}
