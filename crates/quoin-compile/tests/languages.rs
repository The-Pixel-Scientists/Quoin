// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arabic, Hebrew and other languages in the exports that start from HTML
//! (issue #379).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

const HEBREW: &str = "#set text(lang: \"he\")\n\n= שלום\n\nמילה *PDF 1.7* כאן.\n\n#align(right)[ימין]\n\n#table(columns: 2, [א], [ב])\n\n#quote(block: true, attribution: [רות])[מים.]\n\n```\ncode\n```\n";

/// `text` as `format`, or `part` of one that is a zip.
fn made(text: &str, format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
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

/// Each of `parts` is in `text`.
#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is not in\n{text}");
    }
}

#[test]
fn a_web_page_and_slides_start_at_the_right() {
    let html = made(HEBREW, &ExportFormat::Html, None);
    // Whoever is quoted is at the end of the line, which is the left.
    has(
        &html,
        &["<html lang=\"he\" dir=\"rtl\">", "text-align: left"],
    );
    let slide = made(HEBREW, &ExportFormat::Pptx, Some("ppt/slides/slide1.xml"));
    has(&slide, &["algn=\"r\" rtl=\"1\"", "<a:tblPr rtl=\"1\""]);
    let english = made("Hello.", &ExportFormat::Html, None);
    assert!(!english.contains("dir="), "{english}");
}

#[test]
fn word_is_told_so_everywhere() {
    let docx = |part| made(HEBREW, &ExportFormat::Docx, Some(part));
    let body = docx("word/document.xml");
    has(
        &body,
        &[
            "<w:pStyle w:val=\"Heading1\"/><w:bidi/><w:rPr><w:rtl/></w:rPr></w:pPr>",
            "<w:rPr><w:rtl/></w:rPr><w:t xml:space=\"preserve\">מילה </w:t>",
            "<w:rPr><w:b/><w:bCs/></w:rPr><w:t xml:space=\"preserve\">PDF 1.7</w:t>",
            // The right is where the lines start, which Word calls left.
            "<w:bidi/><w:jc w:val=\"left\"/>",
            "<w:bidi/><w:jc w:val=\"right\"/>",
            "<w:bidiVisual/><w:tblW ",
            "<w:pStyle w:val=\"CodeBlock\"/><w:bidi w:val=\"0\"/>",
            "<w:bidi/></w:sectPr>",
        ],
    );
    let styles = docx("word/styles.xml");
    has(
        &styles,
        &[
            "<w:lang w:bidi=\"he-IL\"/>",
            "<w:pPrDefault><w:pPr><w:bidi/>",
            "<w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/>",
        ],
    );
}

#[test]
fn a_word_of_it_in_another_language_is_marked_alone() {
    let body = made(
        "The word שלום is short.",
        &ExportFormat::Docx,
        Some("word/document.xml"),
    );
    has(
        &body,
        &[
            "<w:t xml:space=\"preserve\">The word </w:t>",
            "<w:rPr><w:rtl/></w:rPr><w:t xml:space=\"preserve\">שלום</w:t>",
        ],
    );
    assert!(!body.contains("<w:bidi/>"), "{body}");
    let plain = made(
        "Short *words*.",
        &ExportFormat::Docx,
        Some("word/document.xml"),
    );
    assert!(!plain.contains("bCs"), "{plain}");
}

#[test]
fn latex_sets_it_with_babel() {
    let tex = made(HEBREW, &ExportFormat::Latex, Some("main.tex"));
    has(
        &tex,
        &[
            "It has letters that need LuaLaTeX",
            "\\usepackage[bidi=basic,layout=",
            "\\babelprovide[import=he,main,onchar=ids fonts]{hebrew}",
            // To the right, which is its left.
            "\\begin{flushleft}\nימין",
        ],
    );
}
