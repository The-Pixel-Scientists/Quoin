// SPDX-License-Identifier: AGPL-3.0-or-later
//! The index and the glossary, in the pages and in every export (#307).

use std::io::{Cursor, Read};
use std::path::Path;

use quoin_compile::{Compiler, ExportFormat, Location};

const TEXT: &str = r#"#import "/quoin-index.typ": index-mark, glossary-mark, index-list, glossary-list
#set page(height: 9cm, width: 10cm, numbering: "1 of 1")
#outline()
= Harbour#index-mark("harbour") walls
A quay#index-mark("quay"), the north wall#index-mark("north wall", under: "harbour") and WRP#glossary-mark("WRP", [World _Risk_ Poll]).
Élan#index-mark("Élan"), eel#index-mark("eel"), zoo#index-mark("zoo: a \"b\"!").
#pagebreak()
More harbour#index-mark("harbour"). An AIS#glossary-mark("AIS", [What a ship says.]) too.
#pagebreak()
= Storms
Quay#index-mark("quay"), harbour#index-mark("harbour").
#pagebreak()
#glossary-list(title: [Glossary])
#index-list(title: [Index], columns: 2)
"#;

fn open(folder: &Path, text: &str) -> Compiler {
    std::fs::write(folder.join("main.typ"), text).unwrap();
    std::fs::write(folder.join("quoin-index.typ"), quoin_source::INDEX_TYPST).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder).unwrap()).unwrap();
    // Word's page numbers come from the pages.
    compiler.compile(&Default::default());
    compiler
}

fn made(format: &ExportFormat, part: Option<&str>) -> String {
    made_of(TEXT, format, part)
}

fn made_of(text: &str, format: &ExportFormat, part: Option<&str>) -> String {
    let folder = tempfile::tempdir().unwrap();
    let file = open(folder.path(), text).export(format).unwrap().remove(0);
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

/// The words of `html`, with one space between those of two elements.
fn words(html: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    for c in html.chars() {
        match c {
            '<' => (inside, out) = (true, out + " "),
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn word_has_an_index_that_it_can_bring_up_to_date() {
    let body = made(&ExportFormat::Docx, Some("word/document.xml"));
    for one in [
        " XE \"harbour\" ",
        " XE \"harbour:north wall\" ",
        "<w:pStyle w:val=\"Index1\"/>",
        "<w:pStyle w:val=\"Index2\"/>",
    ] {
        assert!(
            body.contains(&one.replace('"', "&quot;")) || body.contains(one),
            "{one}\n{body}"
        );
    }
    assert!(body.contains(" INDEX "), "{body}");
    // As the pages have it until then, sorted without regard to accents.
    let said = words(&body);
    let list = &said[said.rfind("INDEX").unwrap()..];
    let places: Vec<usize> = ["eel", "Élan", "harbour", "north wall", "quay", "zoo"]
        .iter()
        .map(|w| list.find(w).unwrap_or_else(|| panic!("{w}: {list}")))
        .collect();
    assert!(places.is_sorted(), "{list}");
    let styles = made(&ExportFormat::Docx, Some("word/styles.xml"));
    assert!(styles.contains("w:styleId=\"Index1\""), "{styles}");
}

#[test]
fn a_web_page_gives_the_headings() {
    let page = made(&ExportFormat::Html, None);
    let list = &page[page.find("role=\"doc-index\"").expect("an index")..];
    let said = words(list);
    assert!(said.contains("Harbour walls"), "{said}");
    assert!(said.contains("Storms"), "{said}");
    let glossary = words(&page);
    assert!(glossary.contains("WRP World Risk Poll"), "{glossary}");
    assert!(glossary.find("What a ship says") < glossary.find("World Risk Poll"));
}

#[test]
fn latex_makes_its_own_index() {
    let text = made(&ExportFormat::Latex, Some("main.tex"));
    for one in [
        "\\index{harbour}",
        "\\index{harbour!north wall}",
        // What makeindex reads as its own is quoted.
        "\\index{zoo: a \"\"b\"\"\"!}",
        "\\makeindex",
        "\\printindex",
        "\\item[{WRP}] World \\emph{Risk} Poll",
    ] {
        assert!(text.contains(one), "{one}\n{text}");
    }
}

#[test]
fn a_heading_said_again_in_a_header_is_not_another_place() {
    for margin in ["auto", "2cm", "(top: 20%, rest: 1cm)", "(y: 5em)"] {
        let text = format!(
            r#"#import "/quoin-index.typ": index-mark, index-list
#let again = context emph(query(selector(heading).before(here())).at(-1, default: (body: none)).body)
#set page(height: 9cm, width: 10cm, margin: {margin}, header: again, footer: again)
= Harbour#index-mark("harbour") walls
Words.
#pagebreak()
More.
#pagebreak()
More harbour#index-mark("harbour").
#index-list(title: none)
"#
        );
        let body = made_of(&text, &ExportFormat::Docx, Some("word/document.xml"));
        assert!(
            body.contains(">harbour, 1, 3<"),
            "{margin}: {}",
            words(&body)
        );
    }
}

#[test]
fn a_mark_changes_nothing_on_the_page() {
    // No more than a mark of Typst's own with nothing to show does.
    let pages = |text: &str| {
        let folder = tempfile::tempdir().unwrap();
        let mut compiler = open(folder.path(), text);
        String::from_utf8(compiler.export(&ExportFormat::Svg).unwrap().remove(0)).unwrap()
    };
    let import = "#import \"/quoin-index.typ\": index-mark, glossary-mark\n";
    let with =
        format!("{import}The quay#index-mark(\"quay\"), a WRP#glossary-mark(\"WRP\", [Poll]).\n");
    assert_eq!(
        pages(&with),
        pages(&format!(
            "{import}The quay#metadata(none), a WRP#metadata(none).\n"
        ))
    );
}

#[test]
fn an_empty_document_has_empty_lists() {
    let folder = tempfile::tempdir().unwrap();
    let mut compiler = open(
        folder.path(),
        "#import \"/quoin-index.typ\": index-list, glossary-list\nWords.\n#glossary-list(title: [G])\n#index-list(title: [I])\n",
    );
    for format in [
        ExportFormat::Docx,
        ExportFormat::Html,
        ExportFormat::Latex,
        ExportFormat::Epub,
    ] {
        assert!(compiler.export(&format).is_ok(), "{format:?}");
    }
}

#[test]
fn page_numbers_are_the_first_number_of_their_pattern() {
    for (pattern, pages) in [
        ("\"\u{2014} 1 \u{2014}\"", "1, 3"),
        ("\"(1)\"", "1, 3"),
        ("\"1 / 1\"", "1, 3"),
        ("\"i\"", "i, iii"),
        (
            "(n, ..all) => [p. #n of #all.at(0, default: 0)]",
            "p. 1 of 3, p. 3 of 3",
        ),
        ("none", "1, 3"),
    ] {
        let text = format!(
            "#import \"/quoin-index.typ\": index-mark, index-list\n#set page(numbering: {pattern})\n\
             A#index-mark(\"quay\")\n#pagebreak()\nB\n#pagebreak()\nC#index-mark(\"quay\")\n#index-list()\n"
        );
        let folder = tempfile::tempdir().unwrap();
        let mut compiler = open(folder.path(), &text);
        let last = compiler.page_text(2).unwrap_or_else(|| {
            panic!(
                "{pattern} does not compile: {:?}",
                compiler.compile(&Default::default()).diagnostics
            )
        });
        let last: String = last.split_whitespace().collect();
        assert!(
            last.contains(&format!("quay,{pages}").replace(' ', "")),
            "{pattern}: {last}"
        );
        assert!(compiler.export(&ExportFormat::Docx).is_ok(), "{pattern}");
    }
}

#[test]
fn headings_that_read_alike_are_places_of_their_own() {
    let part = "= The captain's _Log_ #footnote[1]\nThe quay#index-mark(\"quay\"), again#index-mark(\"quay\").\n";
    let text = format!(
        "#import \"/quoin-index.typ\": index-mark, index-list\n{part}{part}= _Index_\n#index-list(title: none)\n"
    );
    let page = made_of(&text, &ExportFormat::Html, None);
    let list = words(&page[page.find("role=\"doc-index\"").unwrap()..]);
    assert_eq!(
        list.matches("The captain\u{2019}s Log").count(),
        2,
        "{list}"
    );
    let tex = made_of(&text, &ExportFormat::Latex, Some("main.tex"));
    assert!(
        tex.contains("\\renewcommand{\\indexname}{\\emph{Index}}\n"),
        "{tex}"
    );
}
