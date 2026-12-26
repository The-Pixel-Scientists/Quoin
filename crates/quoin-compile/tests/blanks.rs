// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines to write an answer on (issue #423) in the exports: each goes on to
//! the side of the page there too.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const BLANK: &str = "#box(width: 1fr, height: 2em, stroke: (bottom: 0.5pt))";

/// `text` with a blank for each `_`, exported, and from a zip the part `part`.
fn export(text: &str, format: &ExportFormat, part: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("#set text(size: 10pt)\n{}", text.replace('_', BLANK));
    std::fs::write(dir.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    if part.is_empty() {
        return String::from_utf8(file).unwrap();
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = String::new();
    let mut held = zip.by_name(part).unwrap();
    held.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn word_has_a_tab_with_a_line_before_it() {
    let text = "Name: _ Date: _\n\n+ Why? \\ _ \\ _\n\nThe end.";
    let word = export(text, &ExportFormat::Docx, "word/document.xml");
    let paragraph = |words: &str| word.split("<w:p>").find(|p| p.contains(words)).unwrap();
    let stops = |words: &str| paragraph(words).matches("w:leader=\"underscore\"").count();
    let tabs = |words: &str| paragraph(words).matches("<w:tab/>").count();
    // Two that share a line stop at the middle and at the side.
    assert_eq!((stops("Name:"), tabs("Name:")), (2, 2));
    // Two under each other both go on to the side.
    assert_eq!((stops("Why?"), tabs("Why?")), (1, 2));
    assert_eq!((stops("The end"), tabs("The end")), (0, 0));
    // As high as they are on the pages.
    assert!(paragraph("Name:").contains("<w:sz w:val=\"40\"/></w:rPr><w:tab/>"));
}

#[test]
fn latex_fills_the_line() {
    let latex = export("+ Why? \\ _ \\ _", &ExportFormat::Latex, "main.tex");
    let line = "\\rule{0pt}{26.0pt}\\hrulefill{}";
    let item = format!("\\item Why?\\newline {line}\\newline {line}");
    assert!(latex.contains(&item), "{latex}");
}

#[test]
fn a_web_page_draws_it_to_the_side_unless_words_follow() {
    let page = export("Name: _ Date: _\n\nThe end.", &ExportFormat::Html, "");
    let page = page.split("<p").collect::<Vec<_>>();
    let line = page.iter().find(|p| p.contains("Name:")).unwrap();
    assert_eq!(
        line.matches("width: 12em; height: 20pt").count(),
        1,
        "{line}"
    );
    assert_eq!(
        line.matches("margin-inline-end: -100%").count(),
        1,
        "{line}"
    );
    assert!(
        line.contains("clip-path") && !line.contains("___"),
        "{line}"
    );
    assert!(!page.last().unwrap().contains("clip-path"));
}

#[test]
fn slides_have_underscores() {
    let slide = export(
        "= One\n\nName: _",
        &ExportFormat::Pptx,
        "ppt/slides/slide1.xml",
    );
    assert!(slide.contains("______"), "{slide}");
}
