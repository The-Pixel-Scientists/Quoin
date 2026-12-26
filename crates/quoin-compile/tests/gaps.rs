// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space at the end or the start of marked words, in every export that
//! starts from Typst's HTML (#296).

use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// `text` as `format`, or `part` of one that is a zip.
fn made(text: &str, format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let location = Location::find(folder.path()).unwrap();
    let mut compiler = Compiler::open(&location).unwrap();
    let file = compiler.export(format).unwrap().remove(0);
    let mut text = String::new();
    match part {
        Some(part) => zip::ZipArchive::new(Cursor::new(&file[..]))
            .unwrap()
            .by_name(part)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap(),
        None => return String::from_utf8(file).unwrap(),
    };
    text
}

/// What is left of `xml` without its tags.
fn words(xml: &str) -> String {
    let mut inside = false;
    xml.chars()
        .filter(|c| {
            match c {
                '<' => inside = true,
                '>' => {
                    inside = false;
                    return false;
                }
                _ => {}
            }
            !inside
        })
        .collect()
}

#[test]
fn a_space_inside_marks_is_kept() {
    for (written, read) in [
        ("The #strong[council ]met", "The council met"),
        ("The *council *met", "The council met"),
        ("The#emph[ council ]met", "The council met"),
        ("#underline[Under ]it", "Under it"),
        ("#strike[Agree ]the budget", "Agree the budget"),
        (
            "#highlight[#strike[Fewer than ]half] of",
            "Fewer than half of",
        ),
        ("#highlight[than #strike[half] ]of", "than half of"),
        ("H#sub[two ]O and #super[up ]it", "Htwo O and up it"),
        ("#link(\"https://a.org\")[a link ]here", "a link here"),
        ("#strong[one ]#emph[two ]three", "one two three"),
        ("#text(fill: red)[#strong[late ]]news", "late news"),
        // A mark of the document's own.
        ("#let key(body) = strong(body)\n#key[made ]up", "made up"),
        // Nothing is added where nothing was written, or twice.
        ("un#strong[believ]able", "unbelievable"),
        ("one #strong[ two ] three", "one two three"),
        ("a#strong[b]#emph[c]", "abc"),
    ] {
        let text = format!("#set document(title: \"T\")\n{written} END");
        let read = format!("{read} END");
        let word = made(&text, &ExportFormat::Docx, Some("word/document.xml"));
        assert!(words(&word).contains(&read), "{written}: {}", words(&word));
        let slide = made(&text, &ExportFormat::Pptx, Some("ppt/slides/slide2.xml"));
        assert!(
            words(&slide).contains(&read),
            "{written}: {}",
            words(&slide)
        );
        let page = made(&text, &ExportFormat::Html, None);
        assert!(words(&page).contains(&read), "{written}: {}", words(&page));
    }
    let latex = made(
        "The #strong[council ]met.",
        &ExportFormat::Latex,
        Some("main.tex"),
    );
    assert!(latex.contains("\\textbf{council }met."), "{latex}");
}

#[test]
fn a_space_before_an_equation_is_kept() {
    let page = made(
        "Take #strong[this ]$x$#emph[ and that].",
        &ExportFormat::Html,
        None,
    );
    assert!(page.contains("<strong>this </strong><math>"), "{page}");
    assert!(page.contains("</math><em> and that</em>"), "{page}");
}

#[test]
fn no_space_is_left_at_the_end_of_a_paragraph_or_a_cell() {
    let page = made(
        "One #strong[end ]\n\nTwo\n\n- #strong[item ]\n- b\n\n#table(columns: 2, [#strong[a ]], [b])",
        &ExportFormat::Html,
        None,
    );
    for whole in [
        "<strong>end</strong>",
        "<strong>item</strong>",
        "<strong>a</strong>",
    ] {
        assert!(page.contains(whole), "{whole} in {page}");
    }
}

/// Words that a rule prints are not written where they stand (#414).
#[test]
fn words_from_a_rule_bring_no_space_of_their_own() {
    let rule = "#show ref: it => { link(it.target, \"there\") }\n";
    let text = format!("{rule}= One <one>\n+ Go to @one, then on.\n");
    let html = made(&text, &ExportFormat::Html, None);
    assert!(html.contains("there</a>, then on."), "{html}");
}

#[test]
fn a_space_that_holds_two_words_together_stays() {
    let text = "Ten~km and 5#sym.space.thin;%.\n";
    let word = made(text, &ExportFormat::Docx, Some("word/document.xml"));
    assert!(
        words(&word).contains("Ten\u{a0}km and 5\u{2009}%."),
        "{word}"
    );
    let tex = made(text, &ExportFormat::Latex, Some("main.tex"));
    assert!(tex.contains("Ten~km and 5\\,\\%."), "{tex}");
}
