// SPDX-License-Identifier: AGPL-3.0-or-later
//! Labels and cards, several on a sheet (#450).

use std::fs;

use quoin_compile::data::{DATA_FILE, DATA_LIBRARY};
use quoin_compile::{Compiler, ExportFormat, Location};

fn open(text: &str) -> (tempfile::TempDir, Compiler) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("main.typ"), text).unwrap();
    fs::write(folder.path().join(DATA_FILE), DATA_LIBRARY).unwrap();
    let rows: String = (1..=30).map(|n| format!("Person {n}\n")).collect();
    fs::write(folder.path().join("people.csv"), format!("name\n{rows}")).unwrap();
    let compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    (folder, compiler)
}

/// The size of each page of a PDF, in millimetres.
fn sheets(file: &[u8]) -> Vec<(i32, i32)> {
    let read = String::from_utf8_lossy(file);
    let boxes = read.split("/MediaBox[").skip(1);
    boxes
        .map(|rest| {
            let mut sides = rest[..rest.find(']').unwrap()]
                .split_whitespace()
                .skip(2)
                .map(|n| (n.parse::<f64>().unwrap() / 72.0 * 25.4).round() as i32);
            (sides.next().unwrap(), sides.next().unwrap())
        })
        .collect()
}

#[test]
fn labels_go_on_the_paper_they_are_sold_on() {
    let made = |text: &str, first: usize| {
        let (_folder, mut compiler) = open(text);
        let file = compiler.export(&ExportFormat::Labels { first }).unwrap();
        sheets(&file[0])
    };
    let label = "#set page(width: 63.5mm, height: 38.1mm)\n";
    let pages = |n: usize| format!("{label}{}", vec!["Words\n"; n].join("#pagebreak()\n"));
    assert_eq!(made(&pages(1), 1), [(210, 297)]);
    // Two and on go one each, from the label that is asked for.
    let many = |n: usize| {
        let words: Vec<String> = (0..n).map(|n| format!("Label {n}\n")).collect();
        format!("{label}{}", words.join("#pagebreak()\n"))
    };
    assert_eq!(made(&many(21), 1).len(), 1);
    assert_eq!(made(&many(21), 2).len(), 2);
    assert_eq!(made(&many(22), 1).len(), 2);
    // Further than the sheet goes is its last label.
    assert_eq!(made(&many(2), 500).len(), 2);
    let american = made("#set page(width: 4in, height: 2in)\nWords\n", 1);
    assert_eq!(american, [(216, 279)]);
    // Four cards to fold fill a sheet on its side or upright.
    assert_eq!(made("#set page(\"a6\")\nWords\n", 1), [(210, 297)]);
    assert_eq!(made("#set page(\"a5\")\nWords\n", 1), [(297, 210)]);
}

#[test]
fn a_page_as_large_as_the_sheet_says_what_to_do() {
    let (_folder, mut compiler) = open("Words\n");
    let why = compiler
        .export(&ExportFormat::Labels { first: 1 })
        .unwrap_err();
    assert!(why[0].message.contains("too large"), "{why:?}");
    assert!(why[0].hints[0].contains("Paper"), "{why:?}");
}

#[test]
fn there_is_one_for_each_row_of_a_file() {
    let (_folder, compiler) = open(
        "#import \"/quoin-data.typ\": data-value, data-each\n\
         #set page(width: 63.5mm, height: 38.1mm)\n\
         #link(\"https://example.org\")[#data-each(\"/people.csv\", \"name\")]\n",
    );
    let count = |rows, first| sheets(&compiler.copies_pdf(rows, Some(first)).unwrap()).len();
    assert_eq!(count(21, 1), 1);
    assert_eq!(count(30, 1), 2);
    assert_eq!(count(30, 14), 3);
    // One row is one label, not a sheet of them.
    let links = |file: &[u8]| String::from_utf8_lossy(file).matches("/URI(").count();
    assert_eq!(links(&compiler.copies_pdf(1, Some(1)).unwrap()), 1);
    assert_eq!(links(&compiler.copies_pdf(5, Some(1)).unwrap()), 5);
}
