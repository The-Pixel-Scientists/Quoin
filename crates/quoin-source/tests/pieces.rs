// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Contents lists and page breaks (#199).

use quoin_source::{
    APPENDIX, BlockKind, Config, Document, EditError, Listed, NextPage, Patch, Restart,
};

fn open(source: &str) -> Document {
    Document::open(source, Config::default())
}

/// The source after a patch, with `|` where the cursor went.
fn done(source: &str, made: Result<(Patch, usize), EditError>) -> String {
    let (patch, caret) = made.unwrap();
    let mut d = open(source);
    d.apply(&patch).unwrap();
    let mut s = d.source().to_owned();
    s.insert(caret, '|');
    s
}

/// `source` with a page break where its `|` is.
fn broken(source: &str) -> String {
    let at = source.find('|').unwrap();
    let source = source.replace('|', "");
    done(
        &source,
        open(&source).insert_page_break(at, NextPage::Any, None),
    )
}

#[test]
fn a_page_break_leaves_the_cursor_on_the_next_page() {
    for (before, after) in [
        ("One |two.\n", "One\n\n#pagebreak()\n\n|two.\n"),
        ("|One.\n", "#pagebreak()\n\n|One.\n"),
        // Past the last word there is a new paragraph, whatever follows (#217).
        ("One.|\n", "One.\n\n#pagebreak()\n\n|\n"),
        ("One.|\n\nTwo.\n", "One.\n\n#pagebreak()\n\n|\n\nTwo.\n"),
        ("One.|\n\n== Two\n", "One.\n\n#pagebreak()\n\n|\n\n== Two\n"),
        ("One.|\n\n1. Two\n", "One.\n\n#pagebreak()\n\n|\n\n1. Two\n"),
        ("One.|\n== Two\n", "One.\n\n#pagebreak()\n\n|\n\n== Two\n"),
        // At its start, the heading is what goes to the next page.
        ("One.\n\n== |Two\n", "One.\n\n#pagebreak()\n\n== |Two\n"),
        ("One.\n== |Two\n", "One.\n\n#pagebreak()\n\n== |Two\n"),
        ("= |Two\n", "#pagebreak()\n\n= |Two\n"),
        ("= On|e\n\nTwo.\n", "= One\n\n#pagebreak()\n\n|\n\nTwo.\n"),
        ("- On|e\n- Two\n", "- One\n- Two\n\n#pagebreak()\n\n|\n"),
        ("", "#pagebreak()\n\n|\n"),
        // An empty paragraph in the middle is gone with it, and the next is plain.
        (
            "#align(center)[One]\n\n#align(center)[|]\n",
            "#align(center)[One]\n\n#pagebreak()\n\n|\n",
        ),
        ("#align(center)[|]\n\nTwo.\n", "#pagebreak()\n\n|\n\nTwo.\n"),
        (
            "One.|\r\n\r\nTwo.\r\n",
            "One.\n\n#pagebreak()\n\n|\r\n\r\nTwo.\r\n",
        ),
        // Beside and inside marked words, which carry on after it.
        ("*|Note* that.\n", "#pagebreak()\n\n|*Note* that.\n"),
        ("*No |te* that.\n", "*No*\n\n#pagebreak()\n\n|*te* that.\n"),
        (
            "See *Note|* that.\n",
            "See *Note*\n\n#pagebreak()\n\n|that.\n",
        ),
        (
            "See *Note*| that.\n",
            "See *Note*\n\n#pagebreak()\n\n|that.\n",
        ),
        (
            "#underline[a *b |c* d].\n",
            "#underline[a *b*]\n\n#pagebreak()\n\n|#underline[*c* d].\n",
        ),
        (
            "*a#footnote[b |c]* d.\n",
            "*a#footnote[b c]* d.\n\n#pagebreak()\n\n|\n",
        ),
        // After a table of contents that ends the file.
        ("#outline()\n|", "#outline()\n\n#pagebreak()\n\n|\n"),
        // On an empty paragraph, which it takes the place of.
        ("One.\n\n|\nTwo.\n", "One.\n\n#pagebreak()\n\n|\n\nTwo.\n"),
    ] {
        let before = if before.is_empty() { "|" } else { before };
        assert_eq!(broken(before), after, "{before:?}");
    }
    // A figure takes no words, so there is a paragraph before it.
    let figure = "#figure(rect(), caption: [A])\n";
    let made = broken(&format!("One.|\n\n{figure}"));
    assert_eq!(made, format!("One.\n\n#pagebreak()\n\n|\n\n{figure}"));
}

#[test]
fn a_page_does_not_start_in_a_slot_that_may_be_a_box() {
    let mut config = Config::default();
    let slots = "[tool.quoin]\n[[tool.quoin.slots]]\nname = \"sender\"\n[[tool.quoin.slots]]\nname = \"body\"\nmain = true\n";
    config.add_declarations(slots).unwrap();
    let source = "#slot(\"sender\")\n\nMe.\n\n#slot(\"body\")\n\nDear you.\n";
    let doc = Document::open(source, config);
    let at = |words| source.find(words).unwrap();
    for word in ["Me.", "e.", ".\n\n#"] {
        let made = doc.insert_page_break(at(word), NextPage::Any, None);
        assert_eq!(made, Err(EditError::PageBreakInSlot), "{word}");
    }
    assert!(
        doc.insert_page_break(at("you"), NextPage::Any, None)
            .is_ok()
    );
    assert!(doc.insert_contents(at("e."), None, None, None).is_ok());
}

#[test]
fn a_contents_list_has_a_title_and_a_depth() {
    let made = |title, depth| {
        let source = "One.\n";
        done(source, open(source).insert_contents(0, None, title, depth))
    };
    assert_eq!(made(None, None), "#outline()\n\n|One.\n");
    assert_eq!(
        made(Some(" What is *in*  it "), Some(2)),
        "#outline(title: [What is \\*in\\* it], depth: 2)\n\n|One.\n"
    );
    assert_eq!(made(Some(""), None), "#outline(title: none)\n\n|One.\n");
    assert!(
        open("One.\n")
            .insert_contents(0, None, None, Some(0))
            .is_err()
    );
}

#[test]
fn what_the_form_does_not_know_is_kept() {
    let set = |source: &str, patch: Result<Patch, EditError>| {
        let mut d = open(source);
        d.apply(&patch?).unwrap();
        Ok::<_, EditError>(d.source().to_owned())
    };
    let source = "#outline(\n  title: [Old],\n  indent: 1em,\n)\n\nOne.\n";
    assert_eq!(
        set(source, open(source).set_contents(0, None, None, Some(3))).unwrap(),
        "#outline(depth: 3, indent: 1em)\n\nOne.\n"
    );
    let source = "One.\n\n#pagebreak(weak: true)\n";
    let to =
        |source: &str, next| set(source, open(source).set_page_break(2, next, None, None)).unwrap();
    let odd = to(source, NextPage::Odd);
    assert_eq!(odd, "One.\n\n#pagebreak(to: \"odd\", weak: true)\n");
    assert_eq!(to(&odd, NextPage::Any), source);
    // Not a list, not alone, or with a comment in it.
    for source in [
        "One.\n",
        "Words #outline()\n",
        "#outline() words\n",
        "#outline(/* all */)\n",
    ] {
        assert!(
            open(source).set_contents(0, None, None, None).is_err(),
            "{source}"
        );
    }
}

#[test]
fn taking_one_out_leaves_the_words_as_they_were() {
    let gone = |source: &str, block| done(source, open(source).remove_piece(block));
    assert_eq!(gone("One.\n\n#pagebreak()\n\nTwo.\n", 2), "One.\n\n|Two.\n");
    assert_eq!(gone("#outline();\n= Two\n", 0), "|= Two\n");
    assert_eq!(gone("One.\n\n#pagebreak()\n", 2), "One.|\n");
    // The empty paragraph after it stays.
    assert_eq!(gone("One.\n\n#pagebreak()\n\n\n", 2), "One.\n\n|\n");
    assert_eq!(gone("#pagebreak()\n", 0), "|");
    assert_eq!(
        gone("#set text(size: 9pt)\n\n#pagebreak()\n", 2),
        "#set text(size: 9pt)\n\n|\n"
    );
    // Typst refuses a page break in a quotation.
    let across = open("One.\n\n#pagebreak()\n\nTwo.\n");
    assert!(across.set_quotation(0, 4, true).is_err());
    assert_eq!(
        gone("One.\n\n#line(length: 100%)\n\nTwo.\n", 2),
        "One.\n\n|Two.\n"
    );
    assert!(open("One.\n").remove_piece(0).is_err());
    assert!(open("#lorem(5)\n").remove_piece(0).is_err());
}

#[test]
fn a_chapter_goes_in_and_comes_out_as_a_block() {
    let put = |source: &str| {
        let at = source.find('|').unwrap();
        let source = source.replace('|', "");
        done(
            &source,
            open(&source).insert_chapter(at, "chapters/a \"b\".typ", false),
        )
    };
    let line = r#"#include "chapters/a \"b\".typ""#;
    for (before, after) in [
        ("|", format!("{line}\n\n|\n")),
        ("One.|\n", format!("One.\n\n{line}\n\n|\n")),
        ("One.|\n\nTwo.\n", format!("One.\n\n{line}\n\n|\n\nTwo.\n")),
        (
            "*No |te* that.\n",
            format!("*No*\n\n{line}\n\n|*te* that.\n"),
        ),
        (
            "#include \"a.typ\"\n\n|\n",
            format!("#include \"a.typ\"\n\n{line}\n\n|\n"),
        ),
        (
            "One.|\n\n#include \"a.typ\"\n",
            format!("One.\n\n{line}\n\n|\n\n#include \"a.typ\"\n"),
        ),
    ] {
        assert_eq!(put(before), after, "{before:?}");
    }
    let out = |source: &str, block| done(source, open(source).remove_piece(block));
    assert_eq!(
        out("One.\n\n#include \"a.typ\"\n\nTwo.\n", 2),
        "One.\n\n|Two.\n"
    );
    assert_eq!(out("#include \"a.typ\"\n", 0), "|");
    // Which file it is may be worked out, and then it is not Quoin's to take.
    let by_code = open("#include \"a\" + \".typ\"\n");
    assert_eq!(by_code.remove_piece(0), Err(EditError::WrongKind));
}

#[test]
fn a_contents_list_can_be_of_figures_or_tables() {
    let source = "One.\n";
    let put = |of, title| {
        done(
            source,
            open(source).insert_contents(0, Some(of), title, None),
        )
    };
    let figures = "#outline(title: [Figures], target: figure.where(kind: image))";
    assert_eq!(
        put(Listed::Figures, Some("Figures")),
        format!("{figures}\n\n|One.\n")
    );
    assert_eq!(put(Listed::Headings, None), "#outline()\n\n|One.\n");
    // Changed, or left as it is when it was not said.
    let set = |of| {
        let mut doc = open(&format!("{figures}\n"));
        let patch = doc.set_contents(0, of, Some("T"), None).unwrap();
        doc.apply(&patch).unwrap();
        doc.source().to_owned()
    };
    assert_eq!(
        set(Some(Listed::Tables)),
        "#outline(title: [T], target: figure.where(kind: table))\n"
    );
    assert_eq!(set(Some(Listed::Headings)), "#outline(title: [T])\n");
    assert_eq!(
        set(None),
        "#outline(title: [T], target: figure.where(kind: image))\n"
    );
}

#[test]
fn the_first_appendix_starts_the_letters_and_the_next_goes_on_with_them() {
    let source = "#include \"a.typ\"\n\nEnd.\n";
    let mut doc = open(source);
    let end = source.find("End.").unwrap() + 4;
    let (patch, caret) = doc.insert_chapter(end, "b.typ", true).unwrap();
    doc.apply(&patch).unwrap();
    let start =
        "#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)";
    let one = format!("#include \"a.typ\"\n\nEnd.\n\n{start}\n\n#include \"b.typ\"\n\n");
    assert_eq!(doc.source(), format!("{one}\n"));
    assert_eq!(caret, one.len());
    let (patch, _) = doc.insert_chapter(caret, "c.typ", true).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), format!("{one}#include \"c.typ\"\n\n\n"));
    // The numbers of the chapters are still their own.
    assert_eq!(doc.doc_settings().headings, None);
}

#[test]
fn an_appendix_put_before_the_others_is_the_first_of_them() {
    let start =
        "#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)";
    let source = format!("#include \"a.typ\"\n\nEnd.\n\n{start}\n\n#include \"c.typ\"\n");
    let mut doc = open(&source);
    let end = source.find("End.").unwrap() + 4;
    let (patch, caret) = doc.insert_chapter(end, "b.typ", true).unwrap();
    doc.apply(&patch).unwrap();
    let said = doc.source();
    assert_eq!(said.matches(start).count(), 1, "{said}");
    let order = ["End.", "update(0)", "\"b.typ\"", "\"c.typ\""];
    let places: Vec<_> = order.iter().map(|w| said.find(w).unwrap()).collect();
    assert!(places.is_sorted(), "{said}");
    assert!(said[..caret].trim_end().ends_with("\"b.typ\""), "{said}");
    // One started some other way is not Quoin's to take out.
    let other = source.replace("[Appendix]", "[Annex]");
    assert!(open(&other).insert_chapter(end, "b.typ", true).is_err());
}

#[test]
fn a_page_break_turns_the_pages_after_it() {
    let set = |source: &str, block, next, side| {
        let mut d = open(source);
        d.apply_locked(&d.set_page_break(block, next, side, None)?)?;
        Ok::<_, EditError>(d.source().to_owned())
    };
    let plain = "One.\n\n#pagebreak()\n\nTwo.\n";
    let on = "One.\n\n#set page(flipped: true)\n\nTwo.\n";
    let up = "One.\n\n#set page(flipped: false)\n\nTwo.\n";
    let any = NextPage::Any;
    assert_eq!(set(plain, 2, any, Some(true)).unwrap(), on);
    assert_eq!(set(on, 2, any, Some(false)).unwrap(), up);
    assert_eq!(set(up, 2, any, None).unwrap(), plain);
    let odd = plain.replace("()", "(to: \"odd\")");
    assert_eq!(set(on, 2, NextPage::Odd, None).unwrap(), odd);
    assert_eq!(done(on, open(on).remove_piece(2)), "One.\n\n|Two.\n");

    // Not a break: words, a setting of the whole document, and one that sets
    // more than that.
    for (source, block) in [
        ("One.\n", 0),
        ("#set page(flipped: true)\n\nOne.\n", 0),
        ("One.\n\n#set page(flipped: true, margin: 1cm)\n", 2),
        ("One.\n\n#set page(\"a5\", flipped: true)\n", 2),
        ("One.\n\n#set page(flipped: wide)\n", 2),
        ("One.\n\n#set text(size: 9pt)\n", 2),
    ] {
        assert!(set(source, block, any, Some(true)).is_err(), "{source}");
        assert!(open(source).remove_piece(block).is_err(), "{source}");
    }

    // It moves as other page breaks do, and is no setting of the document.
    let moved = open(on).move_blocks(2, 2, false);
    let moved = done(on, moved.map(|(patch, _)| (patch, 0)));
    assert_eq!(moved, "|One.\n\nTwo.\n\n#set page(flipped: true)\n");
    assert_eq!(open(on).doc_settings().flipped, None);
    let mut whole = open(on);
    let patch = whole.set_doc_setting("page", "flipped", Some("true"));
    whole.apply_locked(&patch.unwrap()).unwrap();
    assert_eq!(whole.source(), format!("#set page(flipped: true)\n\n{on}"));
    assert_eq!(whole.doc_settings().flipped.as_deref(), Some("true"));
}

/// A line across the page (#374).
#[test]
fn a_line_goes_in_as_a_page_break_does() {
    let line = |source: &str| {
        let at = source.find('|').unwrap();
        let source = source.replace('|', "");
        done(&source, open(&source).insert_line(at, false))
    };
    assert_eq!(line("One |two.\n"), "One\n\n#line(length: 100%)\n\n|two.\n");
    assert_eq!(line("One.|\n"), "One.\n\n#line(length: 100%)\n\n|\n");
    // Between two scenes of a story (#445).
    let mut doc = open("One.\n\nTwo.\n");
    let (patch, _) = doc.insert_line(4, true).unwrap();
    doc.apply(&patch).unwrap();
    assert!(
        doc.source()
            .starts_with("One.\n\n#align(center)[\\* \\* \\*]\n")
    );
}

/// Empty space (#427).
#[test]
fn space_goes_in_changes_and_comes_out() {
    let mut doc = open("One.\n\nTwo.\n");
    let (patch, caret) = doc.insert_space(4, "3em").unwrap();
    doc.apply(&patch).unwrap();
    // There is a line to write on after it, until something is.
    assert_eq!(doc.source(), "One.\n\n#v(3em)\n\n\n\nTwo.\n");
    assert_eq!(caret, 15);
    let patch = doc.set_space(2, "1fr").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "One.\n\n#v(1fr)\n\n\n\nTwo.\n");
    let (patch, _) = doc.remove_piece(2).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "One.\n\n\n\nTwo.\n");
    for high in ["", "3", "-1em", "0cm", "3em)", "1e3cm", "2 cm", "9999cm"] {
        assert!(doc.insert_space(4, high).is_err(), "{high}");
    }
    assert!(doc.set_space(0, "3em").is_err());
}

/// The pages count from the start again after a page break (#447).
#[test]
fn pages_that_count_again() {
    let one = |look: Option<&str>| Restart {
        from: 1,
        look: look.map(str::to_string),
    };
    let arabic = "#pagebreak()\n#set page(numbering: \"1\")\n#counter(page).update(1)\n#pagebreak(weak: true)";
    let mut doc = open("Preface.\n\nThe quay.\n");
    let (patch, caret) = doc
        .insert_page_break(10, NextPage::Any, Some(&one(Some("\"1\""))))
        .unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), format!("Preface.\n\n{arabic}\n\nThe quay.\n"));
    assert_eq!(&doc.source()[caret..], "The quay.\n");
    // It is one block, and no setting of the document or of what comes later.
    let kinds: Vec<_> = doc.blocks().iter().map(|b| b.kind.clone()).collect();
    use BlockKind::{Break, Locked, Paragraph};
    assert_eq!(kinds, [Paragraph, Break, Locked, Break, Paragraph]);
    assert_eq!(doc.running().numbers, None);
    assert!(!doc.running().later);

    let as_before = "#pagebreak(to: \"odd\")\n#counter(page).update(1)\n#pagebreak(weak: true)";
    let patch = doc.set_page_break(2, NextPage::Odd, None, Some(&one(None)));
    doc.apply_locked(&patch.unwrap()).unwrap();
    assert_eq!(
        doc.source(),
        format!("Preface.\n\n{as_before}\n\nThe quay.\n")
    );
    assert_eq!(doc.restarts()[0].1, NextPage::Odd);
    let patch = doc.set_page_break(2, NextPage::Odd, None, None).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(
        doc.source(),
        "Preface.\n\n#pagebreak(to: \"odd\")\n\nThe quay.\n"
    );
    // On words that go on under it, it is nothing of the kind.
    assert_eq!(open(&format!("One.\n\n{arabic}\nTwo.\n")).restarts(), []);
    for bad in ["1", "\"\"", "\"1\") #x(\"", "\"\\\""] {
        assert!(
            doc.set_page_break(2, NextPage::Any, None, Some(&one(Some(bad))))
                .is_err()
        );
    }

    let mut doc = open(&format!("One.\n\n{arabic}\n\nTwo.\n"));
    let (patch, _) = doc.remove_piece(2).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), "One.\n\nTwo.\n");
    // With nothing after it, there is an empty line to go on writing on.
    for (text, at) in [("One.\n\n\n\n", 6), ("One.\n", 4)] {
        let mut doc = open(text);
        let made = doc.insert_page_break(at, NextPage::Any, Some(&one(Some("\"1\""))));
        let (patch, caret) = made.unwrap();
        doc.apply_locked(&patch).unwrap();
        let there = format!("One.\n\n{arabic}\n\n");
        assert_eq!(&doc.source()[..caret], there);
        assert_eq!(doc.source()[caret..].trim(), "");
        doc.apply(&doc.insert_text(caret, "Two.").unwrap()).unwrap();
        assert_eq!(doc.source().trim_end(), format!("{there}Two."));
    }
    // What is cut from before it to after it takes it along.
    let mut doc = open(&format!("One.\n\n{arabic}\n\nTwo.\n"));
    let patch = doc
        .delete_range(3..doc.source().find("Two").unwrap() + 2)
        .unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), "Oneo.\n");
}

#[test]
fn a_page_break_stays_out_of_what_is_beside_it() {
    // Nothing joins it, as Typst refuses one in a heading.
    let doc = open("= One\n\n#pagebreak()\n\nTwo.\n");
    assert!(doc.join_with_next(0).is_err());
    assert!(doc.join_with_next(2).is_err());
    // Nor is it set in, where a space was left on the line: it would be in
    // the item that is made of the paragraph above it.
    for (text, at) in [("One\n\n \n\nTwo.\n", 6), ("One\n\n Two.\n", 6)] {
        let doc = open(text);
        let (patch, _) = doc.insert_page_break(at, NextPage::Any, None).unwrap();
        let mut made = doc.source().to_string();
        made.replace_range(patch.range, &patch.text);
        assert!(made.contains("\n#pagebreak()\n"), "{made:?}");
    }
}

#[test]
fn appendices_start_at_a_heading_or_with_a_new_one() {
    // Issue #491.
    let mut doc = open("= One\n\nWords here.\n\n= Tables\n\nMore.\n");
    let (patch, words) = doc.start_appendices(25, "Title").unwrap();
    doc.apply_locked(&patch).unwrap();
    let lettered = format!("= One\n\nWords here.\n\n{APPENDIX}= Tables\n\nMore.\n");
    assert_eq!(doc.source(), lettered);
    assert_eq!(doc.source()[words.start..].split('\n').next(), Some("les"));
    let again = doc.start_appendices(2, "Title");
    assert_eq!(again.unwrap_err(), EditError::LetteredAlready);
    doc.apply_locked(&doc.stop_appendices().unwrap()).unwrap();
    assert_eq!(doc.source(), "= One\n\nWords here.\n\n= Tables\n\nMore.\n");
    assert!(doc.stop_appendices().is_err());
    // From the middle of a paragraph it goes under all of that.
    for (source, at, made) in [
        (
            "= One\n\nWords here.\n",
            10,
            "= One\n\nWords here.\n\n@= Title\n",
        ),
        (
            "= One\n\nWords here.\n\n",
            20,
            "= One\n\nWords here.\n\n@= Title\n",
        ),
        ("== Two\n\nWords.\n", 4, "== Two\n\n@= Title\n\nWords.\n"),
        (
            "- a\n- b\n\nWords.\n",
            3,
            "- a\n- b\n\n@= Title\n\nWords.\n",
        ),
    ] {
        let mut doc = open(source);
        let (patch, words) = doc.start_appendices(at, "Title").unwrap();
        doc.apply_locked(&patch).unwrap();
        assert_eq!(
            doc.source().trim_end(),
            made.replace('@', APPENDIX).trim_end()
        );
        assert_eq!(&doc.source()[words], "Title");
    }
}

#[test]
fn where_the_appendices_start_is_one_block_that_goes_whole() {
    // Kept in part, it left a rule at the top with nowhere to write.
    let source = format!("One x\n\n{APPENDIX}= Tables\n\nMore words.\n");
    let mut doc = open(&source);
    let locked = doc.blocks().iter().filter(|b| b.kind == BlockKind::Locked);
    assert_eq!(locked.count(), 1);
    let to = source.find("words").unwrap();
    let patch = doc.delete_range(4..to).unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), "One words.\n");
}
