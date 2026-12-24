// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pages on their side in a Word document (issue #277).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// The parts of the Word file of a document in these files.
fn word(files: &[(&str, &str)], drawn: bool) -> impl Fn(&str) -> String + use<> {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).unwrap();
    }
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    assert!(!drawn || compiler.lay_out());
    let file = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    move |part| {
        let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
        let mut text = String::new();
        let mut part = zip.by_name(part).unwrap();
        part.read_to_string(&mut text).unwrap();
        text
    }
}

/// The body, a line to each paragraph: its words, and after them the size of
/// the pages where a section ends.
fn pages(xml: &str) -> Vec<String> {
    let tree = roxmltree::Document::parse(xml).unwrap();
    let body = tree.root_element().first_element_child().unwrap();
    let name = |n: &roxmltree::Node| n.tag_name().name().to_owned();
    let mut out = Vec::new();
    for n in body.children() {
        let words = n.descendants().filter(|t| name(t) == "t");
        let mut line: String = words.filter_map(|t| t.text()).collect();
        if n.descendants().any(|b| name(&b) == "pageBreakBefore") {
            line.insert_str(0, "> ");
        }
        for size in n.descendants().filter(|s| name(s) == "pgSz") {
            let get = |a| {
                let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
                size.attribute((w, a)).unwrap_or("upright").to_owned()
            };
            line += &format!(" [{} {} {}]", get("w"), get("h"), get("orient"));
        }
        out.push(line);
    }
    out
}

const UP: &str = " [11906 16838 upright]";
const SIDE: &str = " [16838 11906 landscape]";

#[test]
fn pages_are_turned_and_turned_back() {
    let text = "One.\n\n#set page(flipped: true)\n\n= Wide\n\n#table(columns: 2, [a], [b])\n\n#set page(flipped: false)\n\nThree.\n\n#set page(flipped: false)\n\nFour.\n";
    for drawn in [true, false] {
        let part = word(&[("main.typ", text)], drawn);
        assert_eq!(
            pages(&part("word/document.xml")),
            [
                &format!("One.{UP}"),
                "Wide",
                "ab",
                SIDE,
                "Three.",
                "> Four.",
                UP
            ]
        );
    }
}

#[test]
fn a_whole_document_on_its_side_has_its_own_paper() {
    let text = "#set page(paper: \"a5\", flipped: true, margin: 1cm)\n\nOne.\n\n#set page(flipped: false)\n\nTwo.\n";
    for drawn in [true, false] {
        let xml = word(&[("main.typ", text)], drawn)("word/document.xml");
        assert_eq!(
            pages(&xml),
            [
                "One. [11906 8391 landscape]",
                "Two.",
                " [8391 11906 upright]"
            ]
        );
        assert_eq!(xml.matches("w:left=\"567\"").count(), 2, "{xml}");
    }
}

#[test]
fn a_chapter_turns_only_its_own_pages() {
    let main = "One.\n\n#include \"b.typ\"\n\nAfter.\n\n#include \"c.typ\"\n\nEnd.\n";
    let side = "#set page(flipped: true)\n\nWide.\n";
    let there_and_back =
        "Up.\n\n#set page(flipped: true)\n\nAcross.\n\n#set page(flipped: false)\n\nUp again.\n";
    let files = [
        ("main.typ", main),
        ("b.typ", side),
        ("c.typ", there_and_back),
    ];
    assert_eq!(
        pages(&word(&files, true)("word/document.xml")),
        [
            &format!("One.{UP}"),
            &format!("Wide.{SIDE}"),
            "After.",
            &format!("Up.{UP}"),
            &format!("Across.{SIDE}"),
            "Up again.",
            "> End.",
            UP
        ]
    );
}

#[test]
fn a_first_page_on_its_side_is_not_the_papers_own_shape() {
    let chapter = "#set page(flipped: true)\n\nWide.\n";
    let files = [
        ("main.typ", "#include \"b.typ\"\n\nAfter.\n"),
        ("b.typ", chapter),
    ];
    for drawn in [true, false] {
        assert_eq!(
            pages(&word(&files, drawn)("word/document.xml")),
            [&format!("Wide.{SIDE}"), "After.", UP]
        );
    }
    // A template that turns them all, where a break then changes nothing.
    let files = [
        (
            "main.typ",
            "#import \"look.typ\": look\n#show: look\n\nOne.\n\n#set page(flipped: true);\n\nTwo.\n\n#set page(flipped: false)\n\nThree.\n",
        ),
        (
            "look.typ",
            "#let look(body) = {\n  set page(flipped: true)\n  body\n}\n",
        ),
    ];
    assert_eq!(
        pages(&word(&files, true)("word/document.xml")),
        ["One.", &format!("> Two.{SIDE}"), "Three.", UP]
    );
}

#[test]
fn the_header_reaches_across_pages_on_their_side() {
    let text = "#set page(header: [Report #h(1fr) #context counter(page).display()])\n\nOne.\n\n#set page(flipped: true)\n\nTwo.\n";
    let part = word(&[("main.typ", text)], true);
    let document = part("word/document.xml");
    assert!(document.contains("r:id=\"rheader\""), "{document}");
    assert!(document.contains("r:id=\"rheader2\""), "{document}");
    assert!(!part("word/header1.xml").contains("w:tabs"));
    assert!(part("word/header2.xml").contains("w:pos=\"13958\""));
    assert!(part("[Content_Types].xml").contains("/word/header2.xml"));
}
