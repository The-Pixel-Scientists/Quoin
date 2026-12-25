// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where figures stand on the pages of a Word document: on one page with
//! their captions, and across all the columns when they are so in Typst.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// The paragraphs of the Word file: the words of each, whether it stays with
/// the next one, and the columns of the section it ends, if it ends one.
fn paragraphs(text: &str) -> Vec<(String, bool, Option<usize>)> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut document = String::new();
    let mut part = zip.by_name("word/document.xml").unwrap();
    part.read_to_string(&mut document).unwrap();
    let tree = roxmltree::Document::parse(&document).unwrap();
    let is = |n: &roxmltree::Node, name: &str| n.tag_name().name() == name;
    let columns = |section: roxmltree::Node| {
        let cols = section.children().find(|n| is(n, "cols"));
        let num = cols.and_then(|c| c.attributes().find(|a| a.name() == "num"));
        num.map_or(1, |n| n.value().parse().unwrap())
    };
    let all = tree.descendants().filter(|n| is(n, "p"));
    let mut out: Vec<_> = all
        .map(|p| {
            let words = p.descendants().filter(|n| is(n, "t"));
            let section = p.descendants().find(|n| is(n, "sectPr"));
            (
                words.filter_map(|t| t.text()).collect::<String>(),
                p.descendants().any(|n| is(&n, "keepNext")),
                section.map(columns),
            )
        })
        .collect();
    let body = tree.descendants().find(|n| is(n, "body")).unwrap();
    let last = body.last_element_child().filter(|n| is(n, "sectPr"));
    out.push(("the end".into(), false, last.map(columns)));
    out
}

const PAGE: &str = "#set page(paper: \"a4\", columns: 2)\n\n";
const TABLE: &str = "table(columns: 2, [Port], [Height], [Hull], [4.2])";

fn ends(text: &str) -> Vec<(String, usize)> {
    let all = paragraphs(text).into_iter();
    all.filter_map(|(words, _, columns)| Some((words, columns?)))
        .collect()
}

#[test]
fn a_figure_across_the_columns_has_a_section_of_its_own() {
    let across = "placement: auto, scope: \"parent\"";
    let text = format!(
        "{PAGE}Before.\n\n#figure({TABLE}, {across}, caption: [Tides])\n\nBetween.\n\n#figure({TABLE}, caption: [Ships])\n\n#figure({TABLE}, {across}, caption: [Last])\n"
    );
    let caption = |words: &str| words.replace(' ', "\u{a0}");
    let ends = ends(&text);
    let columns: Vec<usize> = ends.iter().map(|(_, n)| *n).collect();
    assert_eq!(columns, [2, 1, 2, 1, 2], "{ends:?}");
    assert_eq!(ends[0].0, "Before.");
    for (at, number, name) in [
        (1, "Table 1", "Tides"),
        (2, "Table 2", "Ships"),
        (3, "Table 3", "Last"),
    ] {
        let words = &ends[at].0;
        assert!(
            words.contains(&caption(number)) && words.ends_with(name),
            "{words}"
        );
    }
}

#[test]
fn a_figure_starts_the_document_and_turns_with_its_pages() {
    let figure =
        format!("#figure({TABLE}, placement: auto, scope: \"parent\", caption: [Tides])\n\n");
    let first: Vec<usize> = ends(&format!("{PAGE}{figure}After.\n"))
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    assert_eq!(first, [1, 2]);
    let turned = format!(
        "{PAGE}Before.\n\n#set page(flipped: true)\n\n{figure}After.\n\n#set page(flipped: false)\n\nEnd.\n"
    );
    let turned: Vec<usize> = ends(&turned).into_iter().map(|(_, n)| n).collect();
    assert_eq!(turned, [2, 1, 2, 2]);
}

#[test]
fn a_table_stays_on_a_page_with_its_caption() {
    let stay = |text: &str| -> Vec<(String, bool)> {
        let all = paragraphs(text).into_iter();
        all.map(|(words, keep, _)| (words, keep))
            .filter(|(words, _)| {
                ["Port", "Hull", "4.2"].contains(&words.as_str()) || words.contains("Tides")
            })
            .collect()
    };
    let keeps = |all: &[(String, bool)]| all.iter().map(|(_, k)| *k).collect::<Vec<_>>();
    let below = stay(&format!("#figure({TABLE}, caption: [Tides])\n\nAfter.\n"));
    assert_eq!(keeps(&below), [true, true, true, false], "{below:?}");
    let above = stay(&format!(
        "#figure({TABLE}, caption: figure.caption(position: top)[Tides])\n\nAfter.\n"
    ));
    assert_eq!(keeps(&above), [true, true, false, false], "{above:?}");
    // One that is no figure breaks where it likes, and so does a long one.
    let plain = stay(&format!("#{TABLE}\n\nAfter.\n"));
    assert_eq!(keeps(&plain), [false; 3]);
    let long =
        stay("#figure(table(columns: 1, [Port], ..range(40).map(n => [#n])), caption: [Tides])\n");
    assert!(!long[0].1, "{long:?}");
}
