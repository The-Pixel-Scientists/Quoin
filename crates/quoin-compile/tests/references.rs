// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each cross-reference prints, for the writing to say the same (#325).

use std::collections::BTreeMap;

use quoin_compile::{Compiler, Location};

fn printed(text: &str) -> BTreeMap<String, String> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let bib = "@book{ada, title = {Notes}, author = {Ada Lovelace}, year = {1843}}";
    std::fs::write(folder.path().join("refs.bib"), bib).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let out = compiler.compile(&Default::default());
    assert!(out.pages.is_some(), "{:?}", out.diagnostics);
    compiler.references()
}

fn list(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, words)| ((*name).to_owned(), (*words).to_owned()))
        .collect()
}

const THINGS: &str = "#set heading(numbering: \"1.1\")\n#set math.equation(numbering: \"(1)\")\n\
    = Start <start>\n== Within <within>\n#figure(table[a], caption: [Days]) <days>\n\
    #figure(rect(), caption: [A box]) <box>\n$ x = 1 $ <sum>\n";

#[test]
fn a_reference_says_what_the_page_says() {
    let text = format!("{THINGS}\nSee @days, @box, @sum, @start, @within and @days again.\n");
    assert_eq!(
        printed(&text),
        list(&[
            ("box", "Figure 1"),
            ("days", "Table 1"),
            ("start", "Section 1"),
            ("sum", "Equation 1"),
            ("within", "Section 1.1"),
        ])
    );
}

#[test]
fn it_follows_the_language_the_template_and_what_comes_before() {
    let text = format!(
        "#set text(lang: \"de\")\n#show ref: it => strong(it)\n\
         #figure(table[b], caption: [Hours])\n{THINGS}\n@days and @start\n"
    );
    assert_eq!(
        printed(&text),
        list(&[("days", "Tabelle 2"), ("start", "Abschnitt 1")])
    );
}

#[test]
fn one_with_its_own_word_is_kept_apart_from_the_usual_one() {
    let text = format!("{THINGS}\nTables @days[], @days and @days[Tab.] with @start[*Part*]\n");
    assert_eq!(
        printed(&text),
        list(&[
            ("days", "Table 1"),
            ("days[Tab.]", "Tab. 1"),
            ("days[]", "1"),
            ("start[Part]", "Part 1"),
        ])
    );
}

#[test]
fn one_to_a_page_says_the_page_and_citations_are_left_out() {
    let text = format!(
        "{THINGS}\n#ref(<box>, form: \"page\") and @ada.\n\
         #set page(numbering: \"1\")\n#bibliography(\"refs.bib\")\n"
    );
    let text = format!("#set page(numbering: \"1\")\n{text}");
    assert_eq!(printed(&text), list(&[("box(page)", "page 1")]));
}

/// The contents repeat a heading, and what it points at, before it.
#[test]
fn a_reference_in_a_heading_or_over_two_lines_is_whole() {
    let text = format!(
        "#set page(width: 60pt, margin: 5pt)\n#outline()\n{THINGS}\n= After @days\nSee the first @within\n"
    );
    assert_eq!(
        printed(&text),
        list(&[("days", "Table 1"), ("within", "Section 1.1")])
    );
}
