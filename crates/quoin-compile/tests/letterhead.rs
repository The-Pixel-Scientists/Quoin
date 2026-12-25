// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a template draws along its pages is in the Word file (issue #357).

use std::collections::HashMap;
use std::io::{Cursor, Read};

use quoin_compile::{Compiler, ExportFormat, Location};

/// The parts of the Word file that are text, by name, and the names of all.
fn word(text: &str) -> (HashMap<String, String>, Vec<String>) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let file = compiler.export(&ExportFormat::Docx).unwrap().remove(0);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut out = HashMap::new();
    let mut names = Vec::new();
    for n in 0..zip.len() {
        let mut part = zip.by_index(n).unwrap();
        let name = part.name().unwrap().into_owned();
        let mut text = String::new();
        if part.read_to_string(&mut text).is_ok() {
            roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            out.insert(name.clone(), text);
        }
        names.push(name);
    }
    (out, names)
}

/// The words of a header or footer, a paragraph to a line, with tabs as `|`
/// and fields as `{..}`.
fn words(part: &str) -> Vec<String> {
    let tree = roxmltree::Document::parse(part).unwrap();
    let paragraphs = tree.descendants().filter(|n| n.tag_name().name() == "p");
    let all = paragraphs.map(|p| {
        let mut out = String::new();
        for n in p.descendants() {
            let field = |n: roxmltree::Node| n.tag_name().name() == "fldSimple";
            match n.tag_name().name() {
                "t" if !n.ancestors().any(field) => out.push_str(n.text().unwrap_or_default()),
                "tab" if n.parent().is_some_and(|p| p.tag_name().name() == "r") => out.push('|'),
                "fldSimple" => {
                    let name = n.attributes().find(|a| a.name() == "instr").unwrap();
                    let name = name.value().split_whitespace().next().unwrap();
                    out.push_str(&format!("{{{name}}}"));
                }
                _ => {}
            }
        }
        out
    });
    all.filter(|p| !p.is_empty()).collect()
}

const LETTER: &str = r##"#set page(paper: "a4", margin: (top: 4cm, bottom: 3cm, x: 2.5cm), header: context {
  if here().page() == 1 {
    place(top + left, dx: -2.5cm, rect(width: 21cm, height: 2cm, fill: rgb("#0b3c49")))
    place(top + left, dy: 0.7cm, text(fill: white, size: 18pt, weight: "bold")[Harbour Trust])
    place(top + right, dy: 2.3cm, align(left)[#set text(9pt); 1 Quay Street \ Eastmouth EM1 1AB])
  } else [
    #emph[Harbour Trust] #h(1fr) 14 March 2026
  ]
}, footer: context [
  Charity 123456 #h(1fr) Page #counter(page).display() of #counter(page).final().first()
])

Dear Pat,
"##;

#[test]
fn a_letterhead_is_on_the_first_page_and_the_rest_have_their_own() {
    let (parts, names) = word(LETTER);
    let first = &parts["word/header-first.xml"];
    let mut there = words(first);
    there.sort();
    assert_eq!(
        there,
        ["1 Quay Street", "Eastmouth EM1 1AB", "Harbour Trust"]
    );
    // White, on the dark ground behind it.
    assert!(first.contains("<w:color w:val=\"FFFFFF\"/>"), "{first}");
    assert!(first.contains("behindDoc=\"1\""), "{first}");
    assert!(
        names.contains(&"word/media/edge1.png".to_owned()),
        "{names:?}"
    );
    assert_eq!(
        words(&parts["word/header-default.xml"]),
        ["Harbour Trust|14 March 2026"]
    );
    let document = &parts["word/document.xml"];
    assert!(document.contains("<w:titlePg/>"), "{document}");
    assert!(!parts["word/settings.xml"].contains("evenAndOddHeaders"));
}

#[test]
fn numbers_count_and_a_house_number_does_not() {
    let (parts, _) = word(LETTER);
    let footer = ["Charity 123456|Page {PAGE} of {NUMPAGES}"];
    assert_eq!(words(&parts["word/footer-default.xml"]), footer);
    assert_eq!(words(&parts["word/footer-first.xml"]), footer);
}

#[test]
fn even_pages_can_have_their_own() {
    let text = "#set page(header: context if calc.even(here().page()) [Left #h(1fr) #here().page()] else [#here().page() #h(1fr) Right])\n\nOne.\n";
    let (parts, _) = word(text);
    assert_eq!(words(&parts["word/header-even.xml"]), ["Left|{PAGE}"]);
    let other = words(&parts["word/header-default.xml"]);
    assert_eq!(other.len(), 1);
    assert!(
        other[0].starts_with("{PAGE}") && other[0].ends_with("Right"),
        "{other:?}"
    );
    assert!(parts["word/settings.xml"].contains("<w:evenAndOddHeaders/>"));
    assert!(!parts.contains_key("word/header-first.xml"));
}

#[test]
fn a_header_in_the_settings_is_as_it_was() {
    let text = "#set page(header: [The Trust], numbering: \"1\")\n\nWords.\n";
    let (parts, _) = word(text);
    assert!(parts.contains_key("word/header1.xml"));
    assert!(!parts.contains_key("word/header-default.xml"));
}
