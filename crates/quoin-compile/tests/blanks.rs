// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines to write an answer on (issue #423) in the exports: each goes on to
//! the side of the page there too. So do words at the right of a line whose
//! first words are at the left (#424).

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
fn an_empty_box_is_there_in_each_of_them() {
    // #483.
    let text = "Draw it: \\ #box(width: 1fr, height: 4cm, stroke: 0.5pt)";
    let word = export(text, &ExportFormat::Docx, "word/document.xml");
    assert!(word.contains("cy=\"1440053\"/><wp:docPr"), "{word}");
    assert!(word.contains("Requires=\"wps\"") && word.contains("<w:txbxContent><w:p/>"));
    let latex = export(text, &ExportFormat::Latex, "main.tex");
    let frame = "Draw it:\\newline \\framebox[\\linewidth]{\\rule{0pt}{106.6bp}}";
    assert!(latex.contains(frame), "{latex}");
    let page = export(text, &ExportFormat::Html, "");
    assert!(
        page.contains("width: 100%; height: 113.39pt; border: 0.5pt solid"),
        "{page}"
    );
    assert!(!page.contains("data-draw"), "{page}");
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

const SIDES: &str = "Master #h(1fr) 2019\n\nLeft #h(1fr) Middle #h(1fr) Right \\ One #h(1fr) two\n\n#h(1fr) Alone\n\nWide #h(2em) apart";

#[test]
fn word_has_a_tab_that_stops_at_the_right() {
    let word = export(SIDES, &ExportFormat::Docx, "word/document.xml");
    let paragraph = |words: &str| word.split("<w:p>").find(|p| p.contains(words)).unwrap();
    let count = |words: &str, what: &str| paragraph(words).matches(what).count();
    let stop = "<w:tab w:val=\"right\" w:pos=";
    assert_eq!((count("2019", stop), count("2019", "<w:tab/>")), (1, 1));
    // The second line has two tabs, as its words go past the middle.
    assert_eq!(count("Middle", "<w:tab w:val=\"center\" w:pos="), 1);
    assert_eq!((count("Middle", stop), count("Middle", "<w:tab/>")), (1, 4));
    assert_eq!(count("apart", "<w:tab"), 0);
}

#[test]
fn latex_has_words_at_both_sides() {
    let latex = export(SIDES, &ExportFormat::Latex, "main.tex");
    assert!(latex.contains("Master \\hfill{} 2019"), "{latex}");
    // LaTeX would leave out a plain one here.
    assert!(latex.contains("\\hspace*{\\fill} Alone"), "{latex}");
}

const PRICES: &str = "Soup #box(width: 1fr, repeat(gap: 0.2em)[.]) £5\n\nFish #box(width: 1fr, repeat[.]) £9 \\ with chips #h(1fr) £11";

#[test]
fn dots_go_up_to_the_price_in_each_of_them() {
    // #485.
    let word = export(PRICES, &ExportFormat::Docx, "word/document.xml");
    let stop = "<w:tab w:val=\"right\" w:leader=\"dot\" w:pos=";
    assert_eq!(word.matches(stop).count(), 2, "{word}");
    assert_eq!(word.matches("<w:tab/>").count(), 3, "{word}");
    let latex = export(PRICES, &ExportFormat::Latex, "main.tex");
    assert!(latex.contains("Soup \\dotfill{} £5"), "{latex}");
    assert!(latex.contains("Fish \\dotfill{} £9"), "{latex}");
    let page = export(PRICES, &ExportFormat::Html, "");
    assert_eq!(page.matches("border-bottom: 0.1em dotted").count(), 2);
    assert!(!page.contains("data-gap"), "{page}");
    let deck = format!("= Menu\n\n{PRICES}");
    let slide = export(&deck, &ExportFormat::Pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("....."), "{slide}");
}

#[test]
fn a_web_page_has_words_at_both_sides() {
    let page = export(SIDES, &ExportFormat::Html, "");
    let line = |words: &str| page.split("<p").find(|p| p.contains(words)).unwrap();
    assert!(line("2019").contains("float: right"), "{page}");
    let middle = line("Middle");
    assert!(
        middle.contains("display: flex") && middle.contains("float: right"),
        "{page}"
    );
    // What is a block of its own needs no new line after it.
    assert!(!middle.contains("<br"), "{page}");
    assert!(line("Alone").contains("text-align: end"), "{page}");
    assert!(!page.contains("data-gap"), "{page}");
}
