// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of a PDF in a document (issue #531).

use std::io::Read;

use quoin_compile::pdf_pages::{pages_of, picture_of_page};
use quoin_compile::{Compiler, ExportFormat, Location, PdfKind};
use quoin_source::{Papers, papers_markup};

/// What `format` makes of a document with `text` in it, and `file` beside it.
fn export(text: &str, file: Option<&[u8]>, format: &ExportFormat) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, what: &[u8]| std::fs::write(dir.path().join(name), what).unwrap();
    write("main.typ", text.as_bytes());
    if let Some(file) = file {
        write("paper.pdf", file);
    }
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    compiler.export(format).unwrap().remove(0)
}

const PLAIN: ExportFormat = ExportFormat::Pdf { standard: None };

/// Two pages upright, and one on its side.
fn paper() -> Vec<u8> {
    let text = "#set page(width: 200pt, height: 300pt)\nOne\n#pagebreak()\nTwo\n#page(flipped: true)[Three]\n";
    export(text, None, &PLAIN)
}

fn minutes(own: bool) -> String {
    let papers = papers_markup(&Papers {
        path: "paper.pdf".into(),
        pages: vec![1, 2, 3],
        wide: vec![3],
        said: "Budget, page ".into(),
        own,
        name: None,
    });
    format!(
        "#set document(title: \"Minutes\")\n#set page(width: 220pt, height: 330pt, numbering: \"1\", columns: 2)\nBefore.\n\n{}\n\nAfter.\n",
        papers.unwrap()
    )
}

fn part(zip: Vec<u8>, name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut text = String::new();
    let mut part = zip.by_name(name).unwrap();
    part.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn pages_are_counted_and_drawn() {
    let paper = paper();
    let sizes = pages_of(paper.clone()).unwrap();
    assert_eq!(sizes, [(200.0, 300.0), (200.0, 300.0), (300.0, 200.0)]);
    let picture = picture_of_page(paper.clone(), 3, 90).unwrap();
    let picture = image::load_from_memory(&picture).unwrap();
    assert_eq!((picture.width(), picture.height()), (90, 60));
    let none = picture_of_page(paper, 4, 90).unwrap_err();
    assert!(none.contains('3') || none.contains('4'), "{none}");
    assert!(pages_of(b"%PDF-1.7 but no more".to_vec()).is_err());
}

#[test]
fn each_fills_a_page_of_its_own() {
    let made = export(&minutes(true), Some(&paper()), &PLAIN);
    let (up, wide) = ((220.0, 330.0), (330.0, 220.0));
    assert_eq!(pages_of(made).unwrap(), [up, up, up, wide, up]);
}

/// As outlines, a page full of words would be some megabytes for the screen.
#[test]
fn on_the_screen_they_are_pictures() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.typ"), minutes(true)).unwrap();
    std::fs::write(dir.path().join("paper.pdf"), paper()).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let pages = compiler.compile(&Default::default()).pages.unwrap();
    let drawn = pages.iter().map(|p| {
        let svg = p.svg.as_ref().unwrap();
        svg.contains("data:image/png") && !svg.contains("data:image/svg")
    });
    let drawn: Vec<bool> = drawn.collect();
    assert_eq!(drawn, [false, true, true, true, false]);
}

/// Issue #533.
#[test]
fn a_table_of_contents_and_a_reference_say_where_they_start() {
    let papers = papers_markup(&Papers {
        path: "paper.pdf".into(),
        pages: vec![2, 1],
        said: "Budget, page ".into(),
        own: true,
        name: Some("budget".into()),
        ..Papers::default()
    });
    let text = format!(
        "#set document(title: \"Pack\")\n#set text(lang: \"en\")\n#set page(numbering: \"1\")\n#outline(title: none)\n\n= Agenda\n\nSee #ref(<budget>, form: \"page\").\n\n{}\n",
        papers.unwrap()
    );
    let paper = paper();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.typ"), &text).unwrap();
    std::fs::write(dir.path().join("paper.pdf"), &paper).unwrap();
    let mut compiler = Compiler::open(&Location::find(dir.path()).unwrap()).unwrap();
    let made = compiler.compile(&Default::default());
    assert!(made.diagnostics.is_empty(), "{:?}", made.diagnostics);
    let words = compiler.page_text(0).unwrap();
    assert!(words.contains("page\u{a0}2"), "{words}");
    let printed = compiler.printed();
    let lines = printed.contents.iter().flat_map(|c| &c.lines);
    let lines: Vec<_> = lines.map(|l| (&l.words[..], &l.page[..])).collect();
    assert_eq!(lines, [("Agenda", "1"), ("Budget", "2")]);
    // No heading shows on it.
    assert_eq!(compiler.page_text(1).unwrap().trim(), "");
    let standard = Some(PdfKind::Ua1);
    let made = export(&text, Some(&paper), &ExportFormat::Pdf { standard });
    assert_eq!(pages_of(made).unwrap().len(), 3);
    let word = export(&text, Some(&paper), &ExportFormat::Docx);
    let word = part(word, "word/document.xml");
    let entry = word.split("PAGEREF budget").nth(1).unwrap();
    let entry = &entry[..entry.find("</w:p>").unwrap()];
    assert!(entry.contains("<w:t>2</w:t>"), "{entry}");
}

#[test]
fn a_file_to_keep_takes_them_too() {
    let paper = paper();
    for own in [true, false] {
        for standard in [PdfKind::A2b, PdfKind::Ua1] {
            let format = ExportFormat::Pdf {
                standard: Some(standard),
            };
            let made = export(&minutes(own), Some(&paper), &format);
            assert!(!pages_of(made).unwrap().is_empty());
        }
    }
}

#[test]
fn word_and_latex_have_them_with_what_they_say() {
    let paper = paper();
    for own in [true, false] {
        let word = part(
            export(&minutes(own), Some(&paper), &ExportFormat::Docx),
            "word/document.xml",
        );
        let latex = part(
            export(&minutes(own), Some(&paper), &ExportFormat::Latex),
            "main.tex",
        );
        for n in 1..=3 {
            let said = format!("Budget, page {n}");
            assert!(word.contains(&said) && latex.contains(&said), "{latex}");
        }
        // Each is on lines of its own.
        let mut pictures = latex.split("\\includegraphics").skip(1).peekable();
        while let Some(after) = pictures.next() {
            assert!(
                pictures.peek().is_none() || after.contains("\n\n"),
                "{latex}"
            );
        }
    }
}
