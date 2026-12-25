// SPDX-License-Identifier: AGPL-3.0-or-later
//! Capitals and small letters, across everything the words are dressed in.

use quoin_source::{Case, Config, Document};

/// `source` with the words between `|` and `|` changed, the same way marked.
fn after(source: &str, case: Case) -> String {
    let from = source.find('|').unwrap();
    let to = source.rfind('|').unwrap() - 1;
    let mut doc = Document::open(source.replace('|', ""), Config::default());
    match doc.change_case(from..to, case).unwrap() {
        None => source.to_string(),
        Some((patch, now)) => {
            doc.apply(&patch).unwrap();
            let s = doc.source();
            format!("{}|{}|{}", &s[..now.start], &s[now.clone()], &s[now.end..])
        }
    }
}

#[test]
fn letters_change_and_nothing_else_does() {
    for (source, case, want) in [
        (
            "|The *quick* fox| ran.\n",
            Case::Upper,
            "|THE *QUICK* FOX| ran.\n",
        ),
        (
            "= |THE #underline[TIDE] @a|\n",
            Case::Lower,
            "= |the #underline[tide] @a|\n",
        ),
        (
            "|the crew's café in œuvre|\n",
            Case::Words,
            "|The Crew's Café In Œuvre|\n",
        ),
        (
            "|WHERE NOW? THE QUAY, SAYS SAM. \"SO.\" AND I GO|\n",
            Case::Sentences,
            "|Where now? The quay, says sam. \"So.\" And I go|\n",
        ),
        // The words go on after the first of them, which is not chosen.
        (
            "It rains. |AND it POURS|\n",
            Case::Sentences,
            "It rains. |And it pours|\n",
        ),
        ("It |RAINS|\n", Case::Sentences, "It |rains|\n"),
        ("|Straße|\n", Case::Upper, "|STRAßE|\n"),
        ("|ΟΔΟΣ ΣΟΦΙΑΣ|\n", Case::Lower, "|οδος σοφιας|\n"),
        ("|12 + 4|\n", Case::Upper, "|12 + 4|\n"),
        (
            "|`code` and $x$ too|\n",
            Case::Upper,
            "|`code` AND $x$ TOO|\n",
        ),
        (
            "#set text(lang: \"tr\")\n\n|iki ılık|\n",
            Case::Upper,
            "#set text(lang: \"tr\")\n\n|İKİ ILIK|\n",
        ),
    ] {
        assert_eq!(after(source, case), want, "{source}");
    }
}

#[test]
fn each_way_comes_after_the_last() {
    let mut words = "|the *quick* fox|\n".to_string();
    for want in [
        "|The *Quick* Fox|\n",
        "|THE *QUICK* FOX|\n",
        "|the *quick* fox|\n",
    ] {
        words = after(&words, Case::Next);
        assert_eq!(words, want);
    }
    assert_eq!(
        after("|it rains. it pours.|\n", Case::Next),
        "|It rains. It pours.|\n"
    );
}

#[test]
fn a_table_s_words_and_a_note_s_change_too() {
    let table = "#table(\n  columns: 2,\n  [|one], [two|],\n)\n";
    assert_eq!(
        after(table, Case::Upper),
        "#table(\n  columns: 2,\n  [|ONE], [TWO|],\n)\n"
    );
    let note = "|Words#footnote[see *here*]|.\n";
    assert_eq!(after(note, Case::Upper), "|WORDS#footnote[SEE *HERE*]|.\n");
}
