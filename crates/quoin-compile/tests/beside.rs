// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures side by side (issue #370) stay so in every export.

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const PICTURE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200"><rect width="300" height="200"/></svg>"#;

const ROW: &str = "#grid(
  columns: (1fr, 1fr),
  gutter: 1em,
  [#figure(image(\"a.svg\", alt: \"Low\"), caption: [Low water]) <low>],
  [#figure(image(\"a.svg\", alt: \"High\"), caption: [High water]) <high>],
)

See @high.
";

/// The file `name` of the export of `text`, or all of it when that is empty.
fn export(text: &str, format: &ExportFormat, name: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    std::fs::write(folder.path().join("a.svg"), PICTURE).unwrap();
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
fn word_has_them_in_a_table_without_lines() {
    let document = export(ROW, &ExportFormat::Docx, "word/document.xml");
    assert_eq!(document.matches("<w:tbl>").count(), 1);
    assert_eq!(document.matches("<w:tr>").count(), 1);
    assert_eq!(document.matches("<w:tc>").count(), 2);
    assert!(!document.contains("TableGrid"), "{document}");
    // Each is no wider than its cell, less the room at the sides of that.
    let number = |from: &str| -> Vec<u64> {
        let parts = document.split(from).skip(1);
        parts
            .map(|s| s.split_once('"').unwrap().0.parse().unwrap())
            .collect()
    };
    let cell = number("<w:gridCol w:w=\"")[0];
    let wide = number("<wp:extent cx=\"");
    assert_eq!(wide.len(), 2);
    assert!(wide.iter().all(|w| *w <= (cell - 216) * 635), "{wide:?}");
    assert!(wide.iter().all(|w| *w > (cell - 432) * 635), "{wide:?}");
    // The caption is in the cell with its picture.
    let first = document.split("</w:tc>").next().unwrap();
    assert!(first.contains("Low water") && !first.contains("High water"));
}

#[test]
fn latex_has_them_in_one_float_with_a_number_each() {
    let tex = export(ROW, &ExportFormat::Latex, "main.tex");
    assert_eq!(tex.matches("\\begin{figure}").count(), 1, "{tex}");
    assert_eq!(
        tex.matches("\\begin{minipage}[t]{0.490\\linewidth}")
            .count(),
        2,
        "{tex}"
    );
    assert!(tex.contains("\\end{minipage}\\hfill"), "{tex}");
    assert!(tex.contains("\\captionof{figure}{Low water}"), "{tex}");
    assert!(tex.contains("\\label{high}"), "{tex}");
    // The page may be narrower there, and the two must not touch.
    assert!(tex.contains("<\\linewidth"), "{tex}");
}

#[test]
fn a_web_page_and_a_book_have_them_in_a_row() {
    let page = export(ROW, &ExportFormat::Html, "");
    let row = page.split_once("class=\"beside-2\"").unwrap().1;
    assert!(row.contains("grid-template-columns"), "{row}");
    assert!(row.contains("Low water") && row.contains("High water"));
}

#[test]
fn a_figure_of_several_pictures_has_them_in_a_row_too() {
    let text = "#figure(\n  grid(columns: 2, image(\"a.svg\", alt: \"A\"), image(\"a.svg\", alt: \"B\"), image(\"a.svg\", alt: \"C\")),\n  caption: [Three views],\n)\n";
    let document = export(text, &ExportFormat::Docx, "word/document.xml");
    assert_eq!(document.matches("<w:tr>").count(), 2, "{document}");
    assert_eq!(document.matches("<w:tc>").count(), 4, "{document}");
    let tex = export(text, &ExportFormat::Latex, "main.tex");
    assert_eq!(tex.matches("\\begin{figure}").count(), 1, "{tex}");
    assert_eq!(tex.matches("\\begin{minipage}").count(), 3, "{tex}");
    assert!(tex.contains("\\caption{Three views}"), "{tex}");
}

#[test]
fn a_grid_of_words_is_no_row_of_pictures() {
    let text = "#grid(columns: 2, [One], image(\"a.svg\", alt: \"A\"))\n";
    let page = export(text, &ExportFormat::Html, "");
    assert!(!page.contains("beside-"), "{page}");
}

#[test]
fn slides_have_them_on_one_slide() {
    let slide = export(ROW, &ExportFormat::Pptx, "ppt/slides/slide1.xml");
    assert_eq!(slide.matches("<p:pic>").count(), 2, "{slide}");
    assert!(slide.contains("Low water") && slide.contains("High water"));
    let across: Vec<u64> = slide
        .split("<p:pic>")
        .skip(1)
        .map(|p| p.split_once("<a:off x=\"").unwrap().1)
        .map(|p| p.split_once('"').unwrap().0.parse().unwrap())
        .collect();
    assert!(across[0] < across[1], "{across:?}");
}
