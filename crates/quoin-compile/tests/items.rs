// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clauses that count under the number of their heading, and places that say
//! the number of an item (issue #414), on the pages and in every export.

use std::collections::HashSet;
use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};
use quoin_source::{CLAUSES, ITEMS};

/// The document with those rules, `format` of it.
fn made(body: &str, format: &ExportFormat) -> Vec<u8> {
    let (_folder, mut compiler) = agreement(body);
    compiler.export(format).unwrap().remove(0)
}

fn agreement(body: &str) -> (tempfile::TempDir, Compiler) {
    let folder = tempfile::tempdir().unwrap();
    let clauses = format!("#set enum(full: true, numbering: {CLAUSES})\n\n");
    let text = format!("#set heading(numbering: \"1.\")\n{ITEMS}\n{clauses}{body}");
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    (folder, compiler)
}

fn part(zip: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    let mut text = String::new();
    let mut file = zip.by_name(name).unwrap();
    file.read_to_string(&mut text).unwrap();
    text
}

const BODY: &str = "= Meaning
+ Services
  + first <first>
  + second
    + deep _words_ <deep>

= Payment
+ Pay as in @first, @deep[clause] and @last.

Words between.

2. Late <late>

#set enum(full: false, numbering: \"1.\")

+ One
+ Two
  + In <last>

See @late.
";

const SAID: [(&str, &str); 4] = [
    ("deep[clause]", "clause 1.1(b)(i)"),
    ("first", "1.1(a)"),
    ("last", "2.1"),
    ("late", "2.2"),
];

#[test]
fn the_pages_say_the_numbers_of_items() {
    let (_folder, mut compiler) = agreement(BODY);
    let out = compiler.compile(&HashSet::new());
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let printed = compiler.printed().references;
    let said: Vec<_> = printed
        .iter()
        .map(|(name, words)| (name.as_str(), words.as_str()))
        .collect();
    assert_eq!(said, SAID);
    let text = compiler.page_text(0).unwrap();
    for number in [
        "1.1 Services",
        "(a) first",
        "(i) deep",
        "2.2 Late",
        "1. One",
    ] {
        assert!(text.contains(number), "{number}: {text}");
    }
}

#[test]
fn a_web_page_has_the_same_numbers() {
    let html = made(BODY, &ExportFormat::Html);
    let html = String::from_utf8(html).unwrap();
    for link in [
        "<a href=\"#first\" data-item>1.1(a)</a>,",
        "clause\u{a0}<a href=\"#deep\" data-item>1.1(b)(i)</a> and",
        "<a href=\"#late\" data-item>2.2</a>.",
    ] {
        let html = html.replace("&nbsp;", "\u{a0}");
        assert!(html.contains(link), "{link}: {html}");
    }
    // The first list of each section has its number before every item.
    for before in ["data-before=\"1.\"", "data-before=\"2.\""] {
        assert!(html.contains(before), "{before}: {html}");
    }
    assert!(!html.contains('\u{e001}'), "{html}");
}

#[test]
fn word_counts_the_clauses_with_the_headings() {
    let file = made(BODY, &ExportFormat::Docx);
    let (document, numbering) = (
        part(&file, "word/document.xml"),
        part(&file, "word/numbering.xml"),
    );
    for field in ["first", "deep", "last", "late"] {
        let field = format!("REF {field} \\w \\h");
        assert!(document.contains(&field), "{field}: {document}");
    }
    // Clauses are the level below the headings, in the same list.
    for level in ["%1.%2", "(%3)", "(%4)"] {
        let text = format!("<w:lvlText w:val=\"{level}\"/>");
        assert!(numbering.contains(&text), "{level}: {numbering}");
    }
    let clause = "<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr>";
    assert_eq!(document.matches(clause).count(), 3, "{document}");

    // Beside lower headings they would count with those, so they do not.
    let deeper = format!("{BODY}\n== Lower\n");
    let file = made(&deeper, &ExportFormat::Docx);
    let document = part(&file, "word/document.xml");
    assert!(!document.contains(clause), "{document}");
    let numbering = part(&file, "word/numbering.xml");
    assert!(
        numbering.contains("<w:lvlText w:val=\"2.%1\"/>"),
        "{numbering}"
    );
}

#[test]
fn latex_counts_them_too() {
    let file = made(BODY, &ExportFormat::Latex);
    let tex = part(&file, "main.tex");
    for piece in [
        "\\renewcommand{\\p@enumii}{\\labelenumi}",
        "\\renewcommand{\\labelenumi}{\\thesection.\\arabic{enumi}}",
        "\\renewcommand{\\theenumii}{(\\alph{enumii})}",
        "\\phantomsection\\label{first}first",
        "\\ref{first}, clause~\\ref{deep} and \\ref{last}.",
    ] {
        assert!(tex.contains(piece), "{piece}: {tex}");
    }
    // LaTeX has no letter after z, so that number is written out.
    let many = format!(
        "= One\n+ In\n{}  + Last <z>\n\nSee @z.\n",
        "  + More\n".repeat(26)
    );
    let file = made(&many, &ExportFormat::Latex);
    let tex = part(&file, "main.tex");
    assert!(tex.contains("See \\hyperref[z]{1.1(aa)}."), "{tex}");
}

#[test]
fn a_file_without_the_rules_is_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), "+ One\n  + In\n").unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let tex = compiler.export(&ExportFormat::Latex).unwrap().remove(0);
    let tex = part(&tex, "main.tex");
    assert!(!tex.contains("p@enum") && !tex.contains("theenum"), "{tex}");
}
