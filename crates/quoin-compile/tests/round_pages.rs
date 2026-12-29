// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a document's settings do to every page, in the exports: a line round
//! it (issue #428). And where the title stands (#430).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};
use quoin_source::{Config, Document, Frame};

/// A page with the line `frame` round it, exported, and from a zip the part
/// `part`.
fn export(frame: Option<Frame>, format: &ExportFormat, part: &str) -> String {
    let mut document = Document::open("Awarded to Sam Lowe.\n", Config::default());
    let mut running = document.running();
    running.frame = frame;
    let patch = document.set_running(&running).unwrap();
    document.apply_locked(&patch).unwrap();
    export_of(document.source(), format, part)
}

fn export_of(text: &str, format: &ExportFormat, part: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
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
fn word_has_it_as_a_page_border() {
    let word = |frame| export(frame, &ExportFormat::Docx, "word/document.xml");
    for (frame, says) in [
        (Frame::Thin, "w:val=\"single\" w:sz=\"6\""),
        (Frame::Thick, "w:val=\"single\" w:sz=\"24\""),
        (Frame::Double, "w:val=\"double\" w:sz=\"6\""),
    ] {
        let word = word(Some(frame));
        let (_, after) = word.split_once("<w:pgMar ").unwrap();
        let (_, borders) = after.split_once("/>").unwrap();
        // Word reads the settings of a section in one order only.
        assert!(borders.starts_with("<w:pgBorders "), "{borders}");
        assert_eq!(borders.matches(says).count(), 4, "{borders}");
    }
    assert!(!word(None).contains("pgBorders"));
}

#[test]
fn latex_and_the_web_draw_it() {
    let latex = export(Some(Frame::Thick), &ExportFormat::Latex, "main.tex");
    assert!(latex.contains("\\AddToHook{shipout/background}"), "{latex}");
    assert!(latex.contains("\\fboxrule=3pt"), "{latex}");
    let page = export(Some(Frame::Double), &ExportFormat::Html, "");
    assert!(page.contains("border: 5px double"), "{page}");
    let page = export(None, &ExportFormat::Html, "");
    assert!(!page.contains("5px double"));
    // In a colour of its own.
    let mut document = Document::open("Words.\n", Config::default());
    let mut running = document.running();
    running.frame = Some(Frame::Thin);
    running.frame_colour = Some("#1f3a5f".into());
    let patch = document.set_running(&running).unwrap();
    document.apply_locked(&patch).unwrap();
    let page = export_of(document.source(), &ExportFormat::Html, "");
    assert!(page.contains("border: 1px solid #1f3a5f;"), "{page}");
    let latex = export_of(document.source(), &ExportFormat::Latex, "main.tex");
    assert!(latex.contains("{\\color[HTML]{1F3A5F}\\fboxsep"), "{latex}");
}

/// The title in the middle, which a rule of the document says (#430).
#[test]
fn the_title_stands_where_it_does_on_the_pages() {
    let text = "#show title: set align(center)\n\n#title[Menu]\n\n= To start\n\nSoup.\n";
    let word = export_of(text, &ExportFormat::Docx, "word/styles.xml");
    let title = word.lines().find(|l| l.contains("w:styleId=\"Title\""));
    let title = title.unwrap();
    // What Word reads has the paragraph's settings before the letters'.
    assert!(
        title.contains("<w:pPr><w:jc w:val=\"center\"/></w:pPr><w:rPr>"),
        "{title}"
    );
    let page = export_of(text, &ExportFormat::Html, "");
    let line = |name: &str| page.lines().find(|l| l.trim().starts_with(name)).unwrap();
    assert!(line("h1 { font").contains("text-align: center"), "{page}");
    assert!(!line("h2 { font").contains("text-align"));
}

/// The same for the headings of a level (#438).
#[test]
fn headings_stand_where_they_do_on_the_pages() {
    let text = "#show heading.where(level: 1): set align(center)\n#set par(justify: true)\n\n#title[Menu]\n\n= To start\n\nSoup.\n\n== Hot\n";
    let word = export_of(text, &ExportFormat::Docx, "word/styles.xml");
    let style = |id: &str| {
        let line = word
            .lines()
            .find(|l| l.contains(&format!("w:styleId=\"{id}\"")));
        line.unwrap().to_string()
    };
    let first = style("Heading1");
    assert!(
        first.contains("<w:jc w:val=\"center\"/></w:pPr>"),
        "{first}"
    );
    assert_eq!(first.matches("<w:jc ").count(), 1, "{first}");
    assert!(!style("Heading2").contains("center"));
    let page = export_of(text, &ExportFormat::Html, "");
    let line = |name: &str| page.lines().find(|l| l.trim().starts_with(name)).unwrap();
    assert!(line("h2 { font").contains("text-align: center"), "{page}");
    assert!(!line("h1 { font").contains("text-align"));
    assert!(!line("h3 { font").contains("text-align"));
    let tex = export_of(text, &ExportFormat::Latex, "main.tex");
    assert!(
        tex.contains("\\usepackage{sectsty}\n\\sectionfont{\\centering}"),
        "{tex}"
    );
}

/// A long header would push the number onto a line of its own.
#[test]
fn a_header_with_nothing_in_the_middle_has_no_stop_there() {
    let header = |side| {
        let mut document = Document::open("Words.\n", Config::default());
        let mut running = document.running();
        running.numbers = Some("\"1\"".into());
        running.header = "Moving the boats".into();
        (running.top, running.side) = (true, side);
        let patch = document.set_running(&running).unwrap();
        document.apply_locked(&patch).unwrap();
        export_of(document.source(), &ExportFormat::Docx, "word/header1.xml")
    };
    let right = header(quoin_source::Side::Right);
    assert_eq!(right.matches("<w:tab/>").count(), 1, "{right}");
    assert!(!right.contains("w:val=\"center\""), "{right}");
    let middle = header(quoin_source::Side::Center);
    // The style has one.
    assert!(!middle.contains("<w:tabs>"), "{middle}");
}
