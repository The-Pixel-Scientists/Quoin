// SPDX-License-Identifier: AGPL-3.0-or-later
//! Empty space down the page (issue #427) in the exports, which Typst's HTML
//! leaves out.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// `text` on a page 400 points high, 300 of them for words, exported, and
/// from a zip the part `part`.
fn export(text: &str, format: &ExportFormat, part: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let page = "#set page(width: 400pt, height: 400pt, margin: 50pt)\n#set text(size: 10pt)\n";
    std::fs::write(dir.path().join("main.typ"), format!("{page}{text}")).unwrap();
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

/// How high each line is in Word that is exactly so high, in points.
fn in_word(text: &str) -> Vec<f64> {
    let word = export(text, &ExportFormat::Docx, "word/document.xml");
    let lines = word.split("w:line=\"").skip(1);
    lines
        .filter(|l| l.contains("\"exact\"/></w:pPr></w:p>"))
        .map(|l| l.split('"').next().unwrap().parse::<f64>().unwrap() / 20.0)
        .collect()
}

#[test]
fn word_has_a_line_as_high() {
    assert_eq!(
        in_word("One.\n\n#v(3em)\n\nTwo.\n\n#v(50pt)\n\nThree."),
        [30.0, 50.0]
    );
    // A little is a matter of looks, and some gives way to the space of others.
    assert!(in_word("One.\n\n#v(4pt)\n\nTwo.\n\n#v(3em, weak: true)\n\nThree.").is_empty());
}

#[test]
fn word_has_what_the_page_had_left() {
    let high = in_word("One.\n\n#v(1fr)\n\nTwo.\n\n#v(2fr)\n\nThree.");
    let [one, two] = high[..] else {
        panic!("{high:?}")
    };
    assert!((two / one - 2.0).abs() < 0.01, "{high:?}");
    // The page has 300, less three lines and a little to be sure.
    assert!((200.0..270.0).contains(&(one + two)), "{high:?}");
}

#[test]
fn a_new_page_that_starts_with_space_still_starts() {
    let text = "One.\n\n#pagebreak()\n\n#v(3em)\n\nTwo.";
    let word = export(text, &ExportFormat::Docx, "word/document.xml");
    assert_eq!(word.matches("<w:pageBreakBefore/>").count(), 1);
    assert!(
        word.contains("<w:pPr><w:pageBreakBefore/><w:spacing"),
        "{word}"
    );
}

#[test]
fn latex_has_space_that_holds_at_the_top_of_a_page() {
    let text = "#v(1fr)\n\nOne.\n\n#v(3em)\n\nTwo.\n\n#v(2.5fr)\n\nThree.";
    let latex = export(text, &ExportFormat::Latex, "main.tex");
    for space in [
        "\\vspace*{\\stretch{1}}",
        "\\vspace*{30pt}",
        "\\vspace*{\\stretch{2.5}}",
    ] {
        assert_eq!(latex.matches(space).count(), 1, "{space}\n{latex}");
    }
}

#[test]
fn a_web_page_has_space_with_no_foot_to_get_to() {
    let page = export(
        "One.\n\n#v(3em)\n\nTwo.\n\n#v(2fr)\n\nThree.",
        &ExportFormat::Html,
        "",
    );
    assert!(page.contains("height: 30pt"), "{page}");
    assert!(page.contains("height: 96pt"), "{page}");
    assert!(!page.contains("data-space") && !page.contains("data-share"));
}
