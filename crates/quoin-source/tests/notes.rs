//! Changing notes, links and references that are already there (#186).

use std::ops::Range;

use quoin_source::{Config, Document, EditError, Inline, PhraseError};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn at(doc: &Document, needle: &str) -> Range<usize> {
    let start = doc.source().find(needle).unwrap();
    start..start + needle.len()
}

#[test]
fn a_note_changes_only_where_its_words_do() {
    for (note, words, new) in [
        ("A note.", "A longer note.", "A longer note."),
        ("Se _Emma_, p. 4", "See Emma, p. 45", "See _Emma_, p. 45"),
        ("Two *bold* words", "Three bold wards", "Three *bold* wards"),
        ("Ask @smith now", "Ask @smith today", "Ask @smith today"),
        ("Cost", "Cost #5 [a]", "Cost \\#5 \\[a\\]"),
        ("", "New", "New"),
    ] {
        let mut doc = open(&format!("One#footnote[{note}] two.\n"));
        let call = doc.notes()[0].range.clone();
        let patch = doc.set_note(call, words).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("One#footnote[{new}] two.\n"));
        assert_eq!(doc.notes()[0].words, words);
    }
}

#[test]
fn a_note_refuses_what_it_cannot_do_cleanly() {
    let doc = open("One#footnote[Ask @smith now] two.\n");
    let call = doc.notes()[0].range.clone();
    let set = |w: &str| doc.set_note(call.clone(), w);
    assert_eq!(set("Ask @smyth now"), Err(PhraseError::CrossesMarkup));
    assert_eq!(set("Ask @smith now"), Err(PhraseError::Same));
    assert_eq!(set("  "), Err(PhraseError::Empties));
    assert!(doc.set_note(0..3, "x").is_err());
}

#[test]
fn notes_are_found_in_captions_and_cells_but_not_repeats() {
    let doc = open(
        "#figure(image(\"a.png\"), caption: [A#footnote[In a caption.] b])\n\n\
         #table(columns: 1, [x#footnote[In a cell.]])\n\n\
         Again#footnote(<n>).\n",
    );
    let words: Vec<_> = doc.notes().into_iter().map(|n| n.words).collect();
    assert_eq!(words, ["In a caption.", "In a cell."]);
}

#[test]
fn a_link_goes_somewhere_else_and_keeps_its_words() {
    let mut doc = open("See #link(\"https://a.org\")[the *old* site] now.\n");
    let link = at(&doc, "#link(\"https://a.org\")[the *old* site]");
    let patch = doc.set_link(link, "https://b.org/x").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "See #link(\"https://b.org/x\")[the *old* site] now.\n"
    );
    let link = at(&doc, "#link(\"https://b.org/x\")[the *old* site]");
    assert_eq!(
        doc.set_link(link.clone(), "javascript:x"),
        Err(EditError::WrongKind)
    );
    let patch = doc.remove_link(link).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "See the *old* site now.\n");
}

#[test]
fn a_bare_address_can_change_too() {
    let mut doc = open("See https://a.org now.\n");
    let patch = doc
        .set_link(at(&doc, "https://a.org"), "https://b.org")
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "See #link(\"https://b.org\") now.\n");
    let link = at(&doc, "#link(\"https://b.org\")");
    assert!(doc.remove_link(link).is_err());
}

#[test]
fn references_point_elsewhere_and_keep_their_page_number() {
    for (was, now) in [
        ("@old", "@new"),
        ("@old[p. 5]", "@new[p. 5]"),
        ("#ref(<old>)", "#ref(<new>)"),
        (
            "#cite(<old>, supplement: [p. 5])",
            "#cite(<new>, supplement: [p. 5])",
        ),
    ] {
        let mut doc = open(&format!("As {was} says.\n"));
        let patch = doc.point_reference(at(&doc, was), "new", None).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("As {now} says.\n"));
    }
    let doc = open("As @old says.\n");
    assert!(doc.point_reference(at(&doc, "@old"), "a b", None).is_err());
    assert!(doc.point_reference(at(&doc, "says"), "new", None).is_err());
}

#[test]
fn a_reference_says_the_page_or_what_is_there() {
    for (was, page, now) in [
        ("@old says", true, "#ref(<new>, form: \"page\") says"),
        ("@old; so", true, "#ref(<new>, form: \"page\");; so"),
        ("#ref(<old>);[a]", true, "#ref(<new>, form: \"page\");[a]"),
        ("#ref(<old>, form: \"page\") says", false, "@new says"),
        ("#ref(<old>, form: \"page\");; so", false, "@new; so"),
        ("#ref(<old>, form: \"page\");[a]", false, "#ref(<new>);[a]"),
    ] {
        let mut doc = open(&format!("As {was}.\n"));
        let end = was.find(')').map_or(4, |i| i + 1);
        let patch = doc.turn_reference(3..3 + end, "new", page).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("As {now}.\n"));
    }
    let mut doc = open("As on.\n");
    let patch = doc.insert_page_reference(5, "new").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "As on #ref(<new>, form: \"page\").\n");
    let patch = doc.ready_references("page").unwrap();
    doc.apply_locked(&patch).unwrap();
    assert!(
        doc.source().contains("numbering: \"1\""),
        "{}",
        doc.source()
    );
    assert!(doc.ready_references("page").is_none());
}

#[test]
fn a_citation_takes_a_page_changes_it_and_loses_it() {
    for (was, words, now) in [
        ("@old", "p. 14", "@new[p. 14]"),
        ("@old[p. 5]", " pp. 14\n[a] ", "@new[pp. 14 \\[a\\]]"),
        ("@old[p. 5]", "", "@new"),
        ("#cite(<old>)", "p. 14", "#cite(<new>, supplement: [p. 14])"),
        ("#ref(<old>);", "p. 14", "#ref(<new>, supplement: [p. 14]);"),
        (
            "#cite(<old>, supplement: \"p. 5\", form: \"prose\")",
            "p. 14",
            "#cite(<new>, supplement: [p. 14], form: \"prose\")",
        ),
        (
            "#cite(<old>, supplement: [p. 5], form: \"prose\")",
            "",
            "#cite(<new>, form: \"prose\")",
        ),
        ("#cite(supplement: [p. 5] , <old>)", "", "#cite(<new>)"),
        ("#cite(<old> , supplement: [p. 5])", "", "#cite(<new> )"),
    ] {
        let mut doc = open(&format!("As {was} says.\n"));
        let patch = doc
            .point_reference(at(&doc, was), "new", Some(words))
            .unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("As {now} says.\n"));
    }
    // Without its page it still ends where it did.
    let mut doc = open("As @old[p. 5]ish.\n");
    let patch = doc
        .point_reference(at(&doc, "@old[p. 5]"), "old", Some(""))
        .unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "As #ref(<old>)ish.\n");
}

#[test]
fn a_page_keeps_what_the_box_cannot_show() {
    let change = |src: &str, words: &str| {
        let doc = open(src);
        let from = src.find(['@', '#']).unwrap();
        let to = src.rfind([']', ')']).unwrap() + 1;
        doc.point_reference(from..to, "key", Some(words))
            .map(|p| p.text)
    };
    for more in [
        "@key[#sym.section 5]\n",
        "@key[$x$ 5]\n",
        "#cite(<key>, supplement: [#sym.section 5])\n",
        "#cite(<key>, supplement: page(5))\n",
    ] {
        assert_eq!(change(more, "6"), Err(EditError::WordsByHand), "{more}");
        assert!(change(more, "").is_ok(), "{more}");
    }
    // A number and a full stop first are no list, and a space that does not
    // break stays one.
    assert_eq!(
        change("@key[*p.*~4]\n", "2. Kapitel").unwrap(),
        "@key[2\\. Kapitel]"
    );
    assert_eq!(
        change("@key[p.~4]\n", "p.\u{a0}5").unwrap(),
        "@key[p.\u{a0}5]"
    );
}

#[test]
fn a_citation_goes_in_with_its_page_wherever_the_cursor_is() {
    for (source, before, words, now) in [
        ("As says.\n", " says", "p. 14", "As @key[p. 14] says.\n"),
        ("(As )\n", ")", "p. 14", "(As @key[p. 14])\n"),
        // At the start of a word, as End puts it on a line that carries on.
        ("As shown.\n", "shown", "", "As @key shown.\n"),
        ("As shown.\n", "shown", "p. 1", "As @key[p. 1] shown.\n"),
        ("As *shown*.\n", "*shown", "", "As @key *shown*.\n"),
        ("As [so] said.\n", "[so", "", "As #ref(<key>);[so] said.\n"),
        (
            "As [so] said.\n",
            "[so",
            "p. 1",
            "As @key[p. 1][so] said.\n",
        ),
    ] {
        let mut doc = open(source);
        let at = source.find(before).unwrap();
        let patch = doc.insert_reference(at, "key", words).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), now);
    }
}

#[test]
fn the_page_of_a_citation_is_in_the_view() {
    let doc = open("As @old[p. *5* -- 6] and @old say.\n");
    let words: Vec<_> = doc.view()[0]
        .inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Ref { words, .. } => Some(words.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(words, [Some("p. 5 – 6".to_string()), None]);
}

#[test]
fn deleting_all_of_a_link_takes_the_link_too() {
    for (source, words, left) in [
        ("A #link(\"https://a.org\")[x] b.\n", "x", "A  b.\n"),
        ("A #strong[big]s b.\n", "big", "A s b.\n"),
        (
            "A #link(\"https://a.org\")[#strong[x]] b.\n",
            "x",
            "A  b.\n",
        ),
        ("A#footnote[x] b.\n", "x", "A#footnote[] b.\n"),
        (
            "A #link(\"https://a.org\")[xy] b.\n",
            "x",
            "A #link(\"https://a.org\")[y] b.\n",
        ),
    ] {
        let mut doc = open(source);
        let start = source.find(&format!("[{words}")).unwrap() + 1;
        let patch = doc.delete_range(start..start + words.len()).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), left);
    }
}

#[test]
fn typing_after_a_link_never_joins_its_code() {
    for (before, typed, after) in [
        ("#link(\"https://a.org\")[x]", "(a)", ";(a)"),
        ("#link(\"https://a.org\")[x].", "T", ";.T"),
        ("#link(\"https://a.org\")[x]", ".", "."),
        ("#link(\"https://a.org\")[x]", " y", " y"),
        ("Plain]", "(a)", "(a)"),
        ("(a).", "T", "T"),
    ] {
        let mut doc = open(&format!("{before}\n"));
        let patch = doc.insert_text(before.len(), typed).unwrap();
        doc.apply(&patch).unwrap();
        let stem = if after.starts_with(";.") {
            before.trim_end_matches('.')
        } else {
            before
        };
        assert_eq!(doc.source(), format!("{stem}{after}\n"), "{before}{typed}");
    }
}

#[test]
fn return_beside_and_inside_dressed_words_starts_a_paragraph() {
    for (source, at, now) in [
        ("A #underline[word]\n", "]", "A #underline[word]\n\n\n"),
        (
            "A #strike[word] b\n",
            "rd]",
            "A #strike[wo]\n\n#strike[rd] b\n",
        ),
        (
            "- #link(\"https://a.org\")[one two]\n",
            " two",
            "- #link(\"https://a.org\")[one]\n- #link(\"https://a.org\")[two]\n",
        ),
        ("A #sub[*big*] b\n", "ig*", "A #sub[*b*]\n\n#sub[*ig*] b\n"),
        ("A #super[2]; b\n", "2", "A\n\n#super[2]; b\n"),
    ] {
        let mut doc = open(source);
        let patch = doc.split_block(source.find(at).unwrap()).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), now);
    }
}

#[test]
fn a_selection_that_ends_in_a_link_can_be_changed() {
    let link = "#link(\"https://a.org\")[the report]";
    let source = format!("See {link} now.\n");
    let range = |from: &str, to: &str| {
        let start = source.find(from).unwrap();
        start..source.find(to).unwrap()
    };
    for (from, to, left) in [
        ("See", "] now", " now.\n".to_string()),
        ("the", ".\n", "See .\n".to_string()),
        (
            "See",
            "report",
            "#link(\"https://a.org\")[report] now.\n".into(),
        ),
        (
            " report",
            ".\n",
            "See #link(\"https://a.org\")[the].\n".into(),
        ),
        (
            "the",
            " report",
            "See #link(\"https://a.org\")[ report] now.\n".into(),
        ),
    ] {
        let mut doc = open(&source);
        let patch = doc.delete_range(range(from, to)).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), left, "{from} to {to}");
    }
    let mut doc = open(&source);
    let patch = doc.make_strong(range("See", "] now")).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), format!("*See {link}* now.\n"));
}

#[test]
fn a_semicolon_after_a_link_is_still_read() {
    let mut doc = open("See https://a.org; then\n");
    let link = at(&doc, "https://a.org");
    let patch = doc.keep_semicolon(doc.set_link(link, "https://b.org").unwrap());
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "See #link(\"https://b.org\");; then\n");
    let link = at(&doc, "#link(\"https://b.org\")");
    let patch = doc.keep_semicolon(doc.set_link(link, "https://c.org").unwrap());
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "See #link(\"https://c.org\");; then\n");
    for (source, now) in [
        (
            "#link(\"https://a.org\")[x]",
            "#link(\"https://a.org\")[x];;",
        ),
        ("(plain)", "(plain);"),
    ] {
        let mut doc = open(&format!("{source}\n"));
        let patch = doc.insert_text(source.len(), ";").unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source(), format!("{now}\n"));
    }
}

#[test]
fn a_word_bold_only_in_part_can_be_corrected() {
    for (source, word, now) in [
        (
            "un#strong[braek]able",
            "unbreakable",
            Some("un#strong[break]able"),
        ),
        (
            "un#strong[break]abel",
            "unbreakable",
            Some("un#strong[break]able"),
        ),
        ("un#strong[a]ble", "unble", Some("unble")),
        (
            "un#strong[braek]abel",
            "unbreakable",
            Some("un#strong[breakable]"),
        ),
    ] {
        let mut doc = open(&format!("An {source} thing.\n"));
        match (doc.replace_text(3..3 + source.len(), word), now) {
            (Ok(patch), Some(now)) => {
                doc.apply(&patch).unwrap();
                assert_eq!(doc.source(), format!("An {now} thing.\n"));
            }
            (Err(EditError::PartlyFormatted), None) => {}
            (got, _) => panic!("{source}: {got:?}"),
        }
    }
    let doc = open("A un#footnote[b]d.\n");
    assert!(doc.replace_text(2..17, "und").is_err());
}

/// `s` without the first `gone` in it, and what keeping its footnotes then
/// makes of it.
fn kept_without(s: &str, gone: &str) -> String {
    let mut doc = open(s);
    let before = doc.notes_again();
    let range = at(&doc, gone);
    let text = String::new();
    doc.apply(&quoin_source::Patch { range, text }).unwrap();
    for patch in doc.keep_notes(&before) {
        doc.apply_locked(&patch).unwrap();
    }
    assert!(doc.keep_notes(&before).is_empty());
    doc.source().to_string()
}

#[test]
fn the_words_of_a_note_go_to_its_next_mark_when_the_first_is_gone() {
    let s = "One#footnote[The _words_.]<n> two.\n\nThree#footnote(<n>);(x), four#footnote(<n>).\n";
    let kept = "\n\nThree#footnote[The _words_.]<n>(x), four#footnote(<n>).\n";
    for (gone, left) in [
        ("#footnote[The _words_.]", "One two."),
        ("#footnote[The _words_.]<n>", "One two."),
        ("One#footnote[The _words_.]<n>", " two."),
    ] {
        assert_eq!(kept_without(s, gone), format!("{left}{kept}"));
    }
    // Only its name goes: the note stays, and so do the others' words.
    assert_eq!(
        kept_without(s, "<n>"),
        format!("One#footnote[The _words_.] two.{kept}")
    );
    // Another mark, or a note that is marked once.
    let left = s.replacen("#footnote(<n>);", "", 1);
    assert_eq!(kept_without(s, "#footnote(<n>);"), left);
    let once = "One#footnote[A]<a> two, @a.\n";
    assert_eq!(kept_without(once, "[A]"), "One#footnote<a> two, @a.\n");
}
