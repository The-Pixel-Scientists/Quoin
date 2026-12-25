// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers the pages print, for the writing to say the same (#325).

use std::collections::BTreeMap;

use quoin_compile::{Compiler, Location, Numbered, Printed};

fn read(text: &str) -> Printed {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("main.typ"), text).unwrap();
    let bib = "@book{ada, title = {Notes}, author = {Ada Lovelace}, year = {1843}}";
    std::fs::write(folder.path().join("refs.bib"), bib).unwrap();
    let mut compiler = Compiler::open(&Location::find(folder.path()).unwrap()).unwrap();
    let out = compiler.compile(&Default::default());
    assert!(out.pages.is_some(), "{:?}", out.diagnostics);
    compiler.printed()
}

fn printed(text: &str) -> BTreeMap<String, String> {
    read(text).references
}

/// What stands beside each heading, caption and equation, with how its line begins.
fn before(text: &str) -> Vec<(String, &str)> {
    let mut found = read(text).beside;
    found.sort_by_key(|b| b.at);
    found
        .into_iter()
        .map(|b| {
            assert_eq!(b.file, "main.typ");
            let line = text[b.at..].lines().next().unwrap();
            let kind = match line.as_bytes()[0] {
                b'=' => Numbered::Heading,
                b'f' => Numbered::Figure,
                _ => Numbered::Equation,
            };
            assert_eq!(b.kind, kind, "{line}");
            (b.words, line)
        })
        .collect()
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

#[test]
fn headings_and_captions_have_their_numbers() {
    let text = "#set heading(numbering: \"1.1.\")\n#outline()\n= One <one>\n== *Two* of @one\n\
        #figure(table[1], caption: [Table of 3 things])\n#figure(rect[Figure], caption: [@one])\n\
        #figure(rect(), caption: [Plain], numbering: none)\n#figure(rect())\n\
        #heading(numbering: none)[Three]\n= Four\n";
    let found = before(text);
    let found: Vec<_> = found.iter().map(|(w, l)| (w.as_str(), *l)).collect();
    assert_eq!(
        found,
        [
            ("1.", "= One <one>"),
            ("1.1.", "== *Two* of @one"),
            ("Table 1:", "figure(table[1], caption: [Table of 3 things])"),
            ("Figure 1:", "figure(rect[Figure], caption: [@one])"),
            ("2.", "= Four"),
        ]
    );
}

#[test]
fn a_caption_that_floats_has_its_number_too() {
    let text = "#set page(columns: 2)\n= One\n#figure(rect(), placement: auto, scope: \"parent\", caption: [Wide])\n\
        #figure(table[1], placement: bottom, caption: [Low])\nWords.\n#figure(rect(), caption: [Here])\n";
    let mut found: Vec<_> = before(text).into_iter().map(|(words, _)| words).collect();
    found.sort();
    assert_eq!(found, ["Figure 1:", "Figure 2:", "Table 1:"]);
}

#[test]
fn they_are_as_the_template_draws_them() {
    let text = "#set text(lang: \"fr\")\n#set heading(numbering: \"1\")\n\
        #show heading: it => [Chapter #counter(heading).display() #linebreak() #it.body]\n\
        #show figure.caption: it => [*#it.supplement #it.counter.display()* #emph(it.body)]\n\
        = Start\n#figure(table[a], caption: [Jours], supplement: [Tab.])\n";
    let found = before(text);
    let found: Vec<_> = found.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(found, ["Chapter 1", "Tab. 1"]);
}

#[test]
fn equations_have_theirs_and_nothing_of_their_own_words() {
    let text = "#set math.equation(numbering: \"(1)\")\n$ a = sqrt((b + 1) / 2) $ <a>\nInline $x$ and\n\
        #math.equation(block: true, alt: \"c\", $ c $)\n#math.equation(block: true, numbering: none, $d$)\n\
        #figure(table[$ e $], caption: [Of $f$])\n#math.equation(block: true, numbering: \"[I]\", $g$)\n";
    let found = before(text);
    let found: Vec<_> = found.iter().map(|(w, l)| (w.as_str(), &l[..5])).collect();
    assert_eq!(
        found,
        [
            ("(1)", "$ a ="),
            ("(2)", "math."),
            ("Table 1:", "figur"),
            ("(3)", "$ e $"),
            ("[IV]", "math."),
        ]
    );
}

#[test]
fn numbers_before_words_that_run_from_the_right_are_numbers_alone() {
    let text = "#set text(lang: \"he\")\n#set heading(numbering: \"1.1\")\n= מבוא\n#figure(rect(), caption: [גאות ושפל]) <a>\n\n@a\n";
    let said = before(text);
    let words: Vec<&str> = said.iter().map(|(words, _)| &words[..]).collect();
    assert_eq!(words, ["1", "איור 1:"]);
    assert_eq!(printed(text), list(&[("a", "איור 1")]));
}
