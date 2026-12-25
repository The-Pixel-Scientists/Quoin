// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists to tick off (issue #404) in every export.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const JOBS: &str = "- ☐ Buy milk\n- ☑ *Mince* pies\n  - ☐ Nested\n\nWords.\n\n- Dot\n";

/// The file `name` of the export of the list, or all of it when that is empty.
fn export(format: &ExportFormat, name: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    let text = quoin_source::with_ticks(JOBS.into());
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    if name.is_empty() {
        return String::from_utf8(file).unwrap();
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = String::new();
    let mut part = zip.by_name(name).unwrap();
    part.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn word_has_boxes_that_can_be_clicked() {
    let document = export(&ExportFormat::Docx, "word/document.xml");
    let ticks: Vec<&str> = document
        .split("<w14:checked w14:val=\"")
        .skip(1)
        .map(|s| &s[..1])
        .collect();
    assert_eq!(ticks, ["0", "1", "0"]);
    // Each stands in the paragraph of its words, which is no bulleted item.
    let paragraphs: Vec<&str> = document.split("</w:p>").collect();
    for (paragraph, words) in paragraphs.iter().zip(["Buy milk", "Mince", "Nested"]) {
        assert!(paragraph.contains("w14:checkbox"), "{paragraph}");
        assert!(paragraph.contains(words), "{paragraph}");
        assert!(!paragraph.contains("w:numPr"), "{paragraph}");
        assert!(paragraph.contains("w:hanging"), "{paragraph}");
    }
    assert!(!paragraphs[3].contains("w14:checkbox"));
    assert!(paragraphs[4].contains("w:numPr"));
}

#[test]
fn latex_has_boxes_for_bullets() {
    let main = export(&ExportFormat::Latex, "main.tex");
    assert!(main.contains("\\item[$\\square$] Buy milk"), "{main}");
    let ticked = "\\item[\\rlap{$\\checkmark$}$\\square$] \\textbf{Mince} pies";
    assert!(main.contains(ticked), "{main}");
    assert!(main.contains("\\item Dot"), "{main}");
    assert!(main.contains("amssymb"), "{main}");
}

#[test]
fn web_pages_hang_the_boxes_where_the_bullets_were() {
    let page = export(&ExportFormat::Html, "");
    assert_eq!(page.matches("list-style-type: none").count(), 2, "{page}");
    assert!(page.contains("☐\u{fe0e}</span>Buy milk"), "{page}");
    assert!(page.contains("☑\u{fe0e}</span><strong>Mince"), "{page}");
    assert!(!page.contains("data-ticked"), "{page}");
}
