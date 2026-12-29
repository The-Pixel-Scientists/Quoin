// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tabs between words (issue #437).

use quoin_source::{Config, Document, Inline, TAB, with_tabs};

/// `source` with a tab put in at the `|`, and a `|` where the writing goes
/// on. A tab is `→` here.
fn put(source: &str) -> String {
    let at = source.find('|').unwrap();
    let mut doc = Document::open(source.replacen('|', "", 1), Config::default());
    let (patch, caret) = doc.insert_tab(at).unwrap();
    doc.apply(&patch).unwrap();
    let mut out = doc.source().to_string();
    out.insert(caret, '|');
    out.replace(TAB, "→")
}

#[test]
fn what_follows_a_tab_starts_right_after_it() {
    assert_eq!(put("10:00|\n"), "10:00→|\n");
    assert_eq!(put("10:00| Gates open\n"), "10:00→|Gates open\n");
    assert_eq!(put("10:00 |Gates open\n"), "10:00→|Gates open\n");
    assert_eq!(put("*10:00*| Gates open\n"), "*10:00*→|Gates open\n");
    assert_eq!(put("One \\ |Two\n"), "One \\ →|Two\n");
    assert_eq!(put("- Tea |\n"), "- Tea→|\n");
    assert_eq!(put("#table([|], [])\n"), "#table([→|], [])\n");
    assert_eq!(put("One.\n\n|\n\nTwo.\n"), "One.\n\n→|\n\nTwo.\n");
}

#[test]
fn a_tab_reads_as_one_and_a_space_does_not() {
    let words = |source: &str| {
        let doc = Document::open(source, Config::default());
        let view = doc.view();
        let each = view.iter().flat_map(|b| &b.inlines);
        each.map(|i| match i {
            Inline::Text { text, .. } => text.clone(),
            _ => String::new(),
        })
        .collect::<String>()
    };
    assert_eq!(words("10:00\\u{9}Gates open"), "10:00\tGates open");
    assert_eq!(words("10:00\tGates open"), "10:00 Gates open");
}

#[test]
fn words_with_a_tab_in_them_keep_it() {
    let doc = Document::open("One.\n", Config::default());
    let patch = doc.insert_text(4, "a\tb").unwrap();
    assert_eq!(patch.text, "a\\u{9}b");
}

#[test]
fn the_rule_that_lines_them_up_goes_in_once() {
    let text = "10:00\\u{9}Gates open\n";
    let ready = with_tabs(text.into());
    assert!(ready.starts_with("#show \"\\t\": h(1.27cm)\n#show par:"));
    assert!(ready.ends_with(text));
    assert_eq!(with_tabs(ready.clone()), ready);
    assert_eq!(with_tabs("One.\n".into()), "One.\n");
}

/// Issue #553.
#[test]
fn an_older_rule_gives_way_to_this_one() {
    let ready = with_tabs("A\\u{9}b\n".into());
    let was = ready.replace("let hang = it.hanging-indent.to-absolute(); ", "");
    assert_ne!(was, ready);
    assert_eq!(with_tabs(was), ready);
}
