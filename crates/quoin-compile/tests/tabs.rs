// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tabs between words (issue #437), on the pages and in every export that
//! starts from Typst's HTML.

use std::collections::HashSet;
use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const TEXT: &str = "*10:00*\\u{9}Gates open\n\nMidday\\u{9}Lunch\\u{9}Quay \\ 9:30\\u{9}Tea\n\n\
    #align(center)[Mid\\u{9}dle]\n\n- An item\\u{9}more\n\n= A heading\\u{9}here\n\n\
    #table([a\\u{9}b])\n";

/// The folder goes when the first of the two does.
fn compiler() -> (tempfile::TempDir, Compiler) {
    let folder = tempfile::tempdir().unwrap();
    let text = quoin_source::with_tabs(TEXT.into());
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    (folder, compiler)
}

fn made(format: &ExportFormat, part: Option<&str>) -> String {
    let (_folder, mut compiler) = compiler();
    let file = compiler.export(format).unwrap().remove(0);
    let Some(part) = part else {
        return String::from_utf8(file).unwrap();
    };
    let mut text = String::new();
    zip::ZipArchive::new(Cursor::new(&file[..]))
        .unwrap()
        .by_name(part)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn the_pages_have_nothing_to_warn_of() {
    let (_folder, mut compiler) = compiler();
    let made = compiler.compile(&HashSet::new());
    assert!(made.diagnostics.is_empty(), "{:?}", made.diagnostics);
    assert_eq!(made.pages.unwrap().len(), 1);
}

#[test]
fn word_has_tabs_of_its_own() {
    let body = made(&ExportFormat::Docx, Some("word/document.xml"));
    let tab = "<w:r><w:tab/></w:r><w:r><w:t xml:space=\"preserve\">";
    for after in ["Gates open", "Lunch", "Quay", "Tea", "dle", "more", "b"] {
        assert!(body.contains(&format!("{tab}{after}")), "{after}: {body}");
    }
}

#[test]
fn latex_lines_them_up_with_a_package() {
    let tex = made(&ExportFormat::Latex, Some("main.tex"));
    assert!(tex.contains("\\usepackage{tabto}\n\\TabPositions{1.27cm,2.54cm,"));
    assert!(tex.contains("\\textbf{10:00}\\tab{}Gates open"), "{tex}");
    assert!(tex.contains("Midday\\tab{}Lunch\\tab{}Quay"), "{tex}");
    // Where that cannot be, some space stands for one.
    assert!(tex.contains("{A heading\\quad{}here}"), "{tex}");
    assert!(tex.contains("a\\quad{}b"), "{tex}");
    assert!(tex.contains("Mid\\quad{}dle"), "{tex}");
}

#[test]
fn a_web_page_has_stops_as_far_apart() {
    let page = made(&ExportFormat::Html, None);
    let tab = "<span style=\"white-space: pre-wrap; tab-size: 1.27cm\">";
    assert!(page.contains(&format!("</strong>{tab}")), "{page}");
    assert!(page.contains(&format!("Midday{tab}")), "{page}");
    assert!(!page.contains("data-tab"), "{page}");
}
