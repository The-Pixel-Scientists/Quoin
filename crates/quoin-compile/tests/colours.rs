// SPDX-License-Identifier: AGPL-3.0-or-later
//! Highlighted, struck through and coloured words in every export (#281).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const TEXT: &str = "= Late #text(fill: red)[news]\n\nA #highlight[marked] and #strike[gone] word, #text(fill: rgb(\"#b00020\"))[red, *bold* and #link(\"https://example.org\")[linked]], then #text(fill: luma(90), size: 9pt)[grey].\n\n#let accent = rgb(\"#123456\")\n#show heading.where(level: 2): set text(fill: accent)\n\n== By the template\n\n#text(fill: accent)[Worked out.] #text(fill: red)[Outer #text(fill: accent)[inner].]\n";

/// The file as `format`, or `part` of one that is a zip.
fn made(format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), TEXT).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    let Some(part) = part else {
        return String::from_utf8(file).unwrap();
    };
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut text = String::new();
    zip.by_name(part)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn a_web_page_shows_them() {
    let html = made(&ExportFormat::Html, None);
    for words in [
        "<mark>marked</mark>",
        "<s>gone</s>",
        "Late <span style=\"color: #ff4136\">news</span>",
        "<span style=\"color: #b00020\">red, </span><strong><span style=\"color: #b00020\">bold</span></strong>",
        "<span style=\"color: #5a5a5a\">grey</span>",
        // One that cannot be read here is not the colour of the words round it.
        "<span style=\"color: #ff4136\">Outer </span>inner<span style=\"color: #ff4136\">.</span>",
    ] {
        assert!(html.contains(words), "{words} in {html}");
    }
    // What a template says of its headings is not the writer's.
    assert!(!html.contains("#123456"), "{html}");
}

#[test]
fn a_word_file_shows_them() {
    let xml = made(&ExportFormat::Docx, Some("word/document.xml"));
    for words in [
        "<w:highlight w:val=\"yellow\"/></w:rPr><w:t xml:space=\"preserve\">marked",
        "<w:strike/></w:rPr><w:t xml:space=\"preserve\">gone",
        "<w:color w:val=\"B00020\"/></w:rPr><w:t xml:space=\"preserve\">red, ",
        "<w:b/><w:color w:val=\"B00020\"/></w:rPr><w:t xml:space=\"preserve\">bold",
        "<w:color w:val=\"5A5A5A\"/></w:rPr><w:t xml:space=\"preserve\">grey",
    ] {
        assert!(xml.contains(words), "{words} in {xml}");
    }
    assert!(!xml.contains("123456"));
}

#[test]
fn slides_show_them() {
    let all: String = (1..=2)
        .map(|n| {
            made(
                &ExportFormat::Pptx,
                Some(&format!("ppt/slides/slide{n}.xml")),
            )
        })
        .collect();
    for words in [
        "<a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight>",
        "<a:solidFill><a:srgbClr val=\"B00020\"/></a:solidFill>",
        "strike=\"sngStrike\"",
    ] {
        assert!(all.contains(words), "{words} in {all}");
    }
}

#[test]
fn latex_shows_them() {
    let tex = made(&ExportFormat::Latex, Some("main.tex"));
    for words in [
        "\\newcommand{\\hl}",
        "\\hl{marked}",
        "\\sout{gone}",
        "\\textcolor[HTML]{B00020}{red, }\\textbf{\\textcolor[HTML]{B00020}{bold}}",
    ] {
        assert!(tex.contains(words), "{words} in {tex}");
    }
}
