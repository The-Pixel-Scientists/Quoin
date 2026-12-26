// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a table and the colours behind its cells are in every export
//! (issue #416).

use std::io::{Cursor, Read};

use quoin_compile::check::Problem;
use quoin_compile::{Compiler, ExportFormat, Location};

const TABLE: &str = "#table(\n  columns: (1fr, 2fr),\n  stroke: (x: none, y: 0.5pt),\n  fill: (_, y) => if y > 0 and calc.even(y) { luma(242) },\n  table.header[Boat][Trips],\n  [Ada], [4],\n  [Bea], table.cell(fill: rgb(\"#fff2b8\"))[7],\n)\n";
const PLAIN: &str = "#table(columns: 2, table.header[Boat][Trips], [Ada], [4])\n";
const SIGN: &str = "#table(\n  columns: (auto, 1fr),\n  rows: 2.2em,\n  align: bottom,\n  stroke: (x, _) => if calc.odd(x) { (bottom: 0.5pt) },\n  [Signed], [],\n  [Name], [],\n)\n";

/// `text` exported, and from a zip the part whose name ends in `part`.
fn export(text: &str, format: &ExportFormat, part: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    if part.is_empty() {
        return String::from_utf8(file).unwrap();
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = String::new();
    for n in 0..zip.len() {
        let mut file = zip.by_index(n).unwrap();
        if file.name().unwrap().ends_with(part) {
            file.read_to_string(&mut out).unwrap();
        }
    }
    out
}

#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part} in {text}");
    }
}

#[test]
fn word_has_the_lines_and_colours() {
    let word = export(TABLE, &ExportFormat::Docx, "word/document.xml");
    has(
        &word,
        &[
            "<w:insideH w:val=\"single\"",
            "<w:insideV w:val=\"nil\"/>",
            "w:fill=\"F2F2F2\"",
            "w:fill=\"FFF2B8\"",
        ],
    );
    let sign = export(SIGN, &ExportFormat::Docx, "word/document.xml");
    has(
        &sign,
        &[
            "<w:tcBorders>",
            "<w:vAlign w:val=\"bottom\"/>",
            "<w:trHeight",
        ],
    );
    let plain = export(PLAIN, &ExportFormat::Docx, "word/document.xml");
    assert!(
        !plain.contains("<w:tcBorders>") && !plain.contains("w:fill="),
        "{plain}"
    );
}

#[test]
fn latex_has_the_lines_and_colours() {
    let latex = export(TABLE, &ExportFormat::Latex, "main.tex");
    has(
        &latex,
        &[
            "\\hline",
            "\\cellcolor[HTML]{F2F2F2}",
            "\\cellcolor[HTML]{FFF2B8}",
            "colortbl",
        ],
    );
    let sign = export(SIGN, &ExportFormat::Latex, "main.tex");
    has(&sign, &["\\cline{2-2}"]);
    let plain = export(PLAIN, &ExportFormat::Latex, "main.tex");
    assert!(!plain.contains("colortbl"), "{plain}");
}

#[test]
fn web_pages_books_and_slides_have_the_lines_and_colours() {
    for (format, part) in [(ExportFormat::Html, ""), (ExportFormat::Epub, ".xhtml")] {
        let page = export(TABLE, &format, part);
        has(
            &page,
            &[
                "background: #f2f2f2",
                "background: #fff2b8",
                "border-bottom",
            ],
        );
        // What says so on the way there is gone.
        for left in ["data-lines", "data-fill", "data-columns", "data-cells"] {
            assert!(!page.contains(left), "{left} in {page}");
        }
    }
    let slides = export(
        &format!("= Boats\n\n{TABLE}"),
        &ExportFormat::Pptx,
        "slides/slide1.xml",
    );
    has(&slides, &["FFF2B8", "F2F2F2", "<a:lnB"]);
}

#[test]
fn places_to_sign_need_no_header_row() {
    let found = |text: &str| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.typ"), text).unwrap();
        let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
        compiler.compile(&Default::default());
        compiler
            .findings()
            .iter()
            .any(|f| f.problem == Problem::TableHeader)
    };
    assert!(!found(SIGN));
    let people = ["Ada", "Bea"].map(String::from);
    let words = ["Signed", "Date"].map(String::from);
    let two = quoin_source::signing_markup(&people, &words).unwrap();
    assert!(!found(&two), "{two}");
    assert!(found("#table(columns: 2, [Ada], [4], [Bea], [7])\n"));
}
