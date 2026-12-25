// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines over and under maths, and both halves of a slanted fraction, reach
//! every export that starts from HTML.

use quoin_compile::{Compiler, ExportFormat, Location};

#[test]
fn a_mean_keeps_its_bar_and_a_fraction_both_halves() {
    let folder = tempfile::tempdir().unwrap();
    let text = "$overline(x)$, $underline(y)$, $frac(p, q, style: \"skewed\")$ and $r\\/s$\n\n#set math.frac(style: \"skewed\")\n$t/u$\n\n$(a + b)/(c + d)$\n";
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let page = compiler.export(&ExportFormat::Html).unwrap().remove(0);
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("\u{305}</mo></mover>"), "{page}");
    assert!(page.contains("\u{332}</mo></munder>"), "{page}");
    // Mathematical italic q and u.
    assert!(
        page.contains('\u{1d45e}') && page.contains('\u{1d462}'),
        "{page}"
    );
    // On one line, more than one thing goes in brackets.
    assert_eq!(page.matches("<mo>(</mo>").count(), 2, "{page}");
    assert_eq!(page.matches("<mo>)</mo>").count(), 2, "{page}");
}
