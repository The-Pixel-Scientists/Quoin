// SPDX-License-Identifier: AGPL-3.0-or-later
//! Web pages, slides and books look like the document (issue #360).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

fn export(files: &[(&str, &str)], format: ExportFormat) -> Vec<u8> {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let at = folder.path().join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let mut doc = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    doc.export(&format).unwrap().remove(0)
}

fn page(text: &str) -> String {
    String::from_utf8(export(&[("main.typ", text)], ExportFormat::Html)).unwrap()
}

fn part(file: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

const LIB: &str = "#import \"kit.typ\": *\n#let look = toml(\"look.toml\")\n#let report(body) = { show: dress.with(look); body }\n";
const LOOK: &str = include_str!("../../../src-tauri/starters/report/template/look.toml");
const KIT: &str = include_str!("../../../src-tauri/starters/kit.typ");
const MAIN: &str = "#import \"template/lib.typ\": *\n#show: report\n\n#title[Tides]\n\n= One\n\nWords and #link(\"https://example.org\")[a link].\n\n#table(columns: 2, table.header([A], [B]), [1], [2])\n";

fn templated() -> [(&'static str, &'static str); 4] {
    [
        ("main.typ", MAIN),
        ("template/lib.typ", LIB),
        ("template/look.toml", LOOK),
        ("template/kit.typ", KIT),
    ]
}

#[test]
fn a_web_page_has_the_fonts_and_colours_of_its_template() {
    let html = String::from_utf8(export(&templated(), ExportFormat::Html)).unwrap();
    for says in [
        "\"Source Serif 4\", Georgia, serif",
        "font-family: \"Source Sans 3\", system-ui, sans-serif",
        "color: #12263a;",
        "a { color: #9a3412; }",
        "border-bottom: 1px solid #b8c2cc",
        "<div class=\"wide\">",
    ] {
        assert!(html.contains(says), "{says}: {html}");
    }
}

#[test]
fn a_plain_page_is_good_to_read_too() {
    let html = page("#set text(font: \"DejaVu Sans Mono\", size: 16pt)\n\n= One\n\nWords.\n");
    for says in [
        "max-width: 42rem",
        "font: 1.545rem/1.6 \"DejaVu Sans Mono\", ui-monospace",
        // With no title, the first heading is the largest.
        "h1 { font-size: 2em; }",
        "@media print",
    ] {
        assert!(html.contains(says), "{says}: {html}");
    }
    assert!(!html.contains("<div class=\"wide\">"));
}

#[test]
fn a_page_with_a_style_of_its_own_keeps_it() {
    let own = "#html.elem(\"style\", \"p { color: red }\")\n\nWords.\n\n#table([a])\n";
    let html = page(own);
    assert!(html.contains("color: red"), "{html}");
    assert!(!html.contains("max-width: 42rem") && !html.contains("class=\"wide\""));
}

#[test]
fn slides_take_the_look_into_their_theme() {
    let slides = export(&templated(), ExportFormat::Pptx);
    let theme = part(&slides, "ppt/theme/theme1.xml");
    roxmltree::Document::parse(&theme).unwrap();
    for says in [
        "<a:majorFont><a:latin typeface=\"Calibri\"/>",
        "<a:minorFont><a:latin typeface=\"Cambria\"/>",
        "<a:dk2><a:srgbClr val=\"12263A\"/></a:dk2>",
        "<a:accent1><a:srgbClr val=\"9A3412\"/></a:accent1>",
    ] {
        assert!(theme.contains(says), "{says}: {theme}");
    }
    let main = "#set text(font: \"DejaVu Sans Mono\")\n\n= One\n\nWords.\n";
    let slides = export(&[("main.typ", main)], ExportFormat::Pptx);
    let theme = part(&slides, "ppt/theme/theme1.xml");
    assert!(theme.contains("typeface=\"Consolas\""), "{theme}");
    assert!(
        part(&slides, "ppt/slideMasters/slideMaster1.xml").contains("<a:schemeClr val=\"tx1\"/>")
    );
}

#[test]
fn a_book_takes_the_colours_where_the_page_is_light() {
    let book = export(&templated(), ExportFormat::Epub);
    let style = part(&book, "book/book.css");
    let (always, light) = style
        .split_once("@media (prefers-color-scheme: light)")
        .unwrap();
    assert!(light.contains("h2 { color: #12263a; }"), "{style}");
    assert!(
        !always.contains("#12263a; }\nh") && !style.contains("font-family"),
        "{style}"
    );
}
