//! Paragraph and character styles (#17).

use quoin_source::{BlockKind, Config, Document, Dressing, EditError, Patch, Style};

fn config() -> Config {
    let mut cfg = Config::default();
    cfg.add_declarations(
        "[tool.quoin]\nparagraph-styles = [\"note\", \"key-point\"]\ncharacter-styles = [\"term\"]\n",
    )
    .unwrap();
    cfg
}

fn open(src: &str) -> Document {
    Document::open(src, config())
}

/// Applies the patch and returns the new source.
fn after(
    doc: &mut Document,
    edit: impl FnOnce(&Document) -> Result<quoin_source::Patch, EditError>,
) -> String {
    let patch = edit(doc).unwrap();
    doc.apply(&patch).unwrap();
    doc.source().to_string()
}

fn para(doc: &Document, n: usize) -> usize {
    doc.blocks()
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == BlockKind::Paragraph)
        .nth(n)
        .unwrap()
        .0
}

#[test]
fn the_template_lists_its_styles_with_readable_names() {
    let styles = open("Hi").styles();
    let names = |v: &[Style]| {
        v.iter()
            .map(|s| (s.name.clone(), s.label.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&styles.paragraph),
        [
            ("note".into(), "Note".into()),
            ("key-point".into(), "Key point".into())
        ]
    );
    assert_eq!(names(&styles.character), [("term".into(), "Term".into())]);
    // Styles are owned calls like any declared function.
    let doc = open("#note[Some *text*.]");
    assert!(doc.blocks()[0].locked.is_empty());
}

#[test]
fn a_style_changes_one_call_and_nothing_else() {
    let mut doc = open("= Title\n\nFirst *bold* line.\n\nSecond.\n");
    let p = para(&doc, 0);
    assert_eq!(doc.paragraph_style(p), None);

    let src = after(&mut doc, |d| d.set_paragraph_style(p, Some("note")));
    assert_eq!(src, "= Title\n\n#note[First *bold* line.]\n\nSecond.\n");
    assert_eq!(doc.paragraph_style(p).as_deref(), Some("note"));
    assert_eq!(doc.view()[p].style.as_deref(), Some("note"));

    let src = after(&mut doc, |d| d.set_paragraph_style(p, Some("key-point")));
    assert_eq!(
        src,
        "= Title\n\n#key-point[First *bold* line.]\n\nSecond.\n"
    );

    let src = after(&mut doc, |d| d.set_paragraph_style(p, None));
    assert_eq!(src, "= Title\n\nFirst *bold* line.\n\nSecond.\n");
    assert_eq!(doc.view()[p].style, None);
}

#[test]
fn several_paragraphs_take_a_style_at_once() {
    let start = "One.\n\n= Title\n\n#key-point[Two.]\n\n#pagebreak()\n\nThree.\n";
    let mut doc = open(start);
    let last = doc.blocks().len() - 1;
    let src = after(&mut doc, |d| d.set_paragraph_styles(0, last, Some("note")));
    let all = "#note[One.]\n\n= Title\n\n#note[Two.]\n\n#pagebreak()\n\n#note[Three.]\n";
    assert_eq!(src, all);
    let src = after(&mut doc, |d| d.set_paragraph_styles(0, last, None));
    assert_eq!(src, start.replace("#key-point[Two.]", "Two."));
    let heading = doc
        .blocks()
        .iter()
        .position(|b| matches!(b.kind, BlockKind::Heading(_)));
    let only = heading.unwrap();
    assert_eq!(
        doc.set_paragraph_styles(only, only + 1, Some("note")),
        Err(EditError::WrongKind)
    );
}

#[test]
fn only_a_whole_one_paragraph_call_counts_as_styled() {
    for src in [
        "#note[Two\n\nparagraphs]",
        "Before #note[inside]",
        "#note(\"x\")[inside]",
        "#term[a term]",
    ] {
        let doc = open(src);
        assert_eq!(doc.paragraph_style(0), None, "{src}");
    }
    // Wrapping such a paragraph again is still one call.
    let mut doc = open("Before #note[inside]");
    assert_eq!(
        after(&mut doc, |d| d.set_paragraph_style(0, Some("note"))),
        "#note[Before #note[inside]]"
    );
}

#[test]
fn styles_the_template_lacks_and_blocks_that_are_not_paragraphs_are_refused() {
    let doc = open("= Heading\n\nText");
    assert_eq!(
        doc.set_paragraph_style(0, Some("note")),
        Err(EditError::WrongKind)
    );
    let p = para(&doc, 0);
    assert_eq!(
        doc.set_paragraph_style(p, Some("aside")),
        Err(EditError::UnknownStyle)
    );
    assert_eq!(
        doc.set_character_style(p..p + 2, "note"),
        Err(EditError::UnknownStyle)
    );
}

#[test]
fn character_styles_wrap_and_unwrap_a_run() {
    let mut doc = open("A term here.\n\nB");
    let src = after(&mut doc, |d| d.set_character_style(2..6, "term"));
    assert_eq!(src, "A #term[term] here.\n\nB");
    assert_eq!(doc.character_style_at(10), Some(("term".into(), 2..13)));
    assert_eq!(doc.character_style_at(1), None);
    let src = after(&mut doc, |d| d.clear_character_style(10));
    assert_eq!(src, "A term here.\n\nB");

    // A bracket straight after would join the call, so the call is ended.
    let mut doc = open("word[1]");
    let src = after(&mut doc, |d| d.set_character_style(0..4, "term"));
    assert_eq!(src, "#term[word];[1]");
    assert_eq!(doc.plain_text(0..src.len()).trim(), "word[1]");
}

#[test]
fn a_character_style_inside_a_styled_paragraph_is_found_first() {
    let doc = open("#note[A #term[word] here]");
    let at = doc.source().find("word").unwrap();
    assert_eq!(
        doc.character_style_at(at).map(|s| s.0).as_deref(),
        Some("term")
    );
    assert_eq!(doc.paragraph_style(0).as_deref(), Some("note"));
}

/// `source` after an edit, with `|` where the cursor goes.
fn with_caret(source: &str, (patch, caret): (Patch, usize)) -> String {
    let mut doc = open(source);
    doc.apply(&patch).unwrap();
    let mut made = doc.source().to_owned();
    made.insert(caret, '|');
    made
}

#[test]
fn return_goes_on_in_the_same_style() {
    // #435. The new paragraph was put inside the call, half in it.
    for (before, after) in [
        ("#note[One.|]\n", "#note[One.]\n\n#note[|]\n"),
        (
            "#note[One.|]\n\nTwo.\n",
            "#note[One.]\n\n#note[|]\n\nTwo.\n",
        ),
        ("#note[One |two.]\n", "#note[One]\n\n#note[|two.]\n"),
        ("#note[*One |two.*]\n", "#note[*One*]\n\n#note[*|two.*]\n"),
        ("#note[|One.]\n", "\n\n#note[|One.]\n"),
        // Again on the empty one ends the style, as it does a list.
        ("One.\n\n#note[|]\n\nTwo.\n", "One.\n\n|\n\nTwo.\n"),
        ("One.\n\n#note[|]\n", "One.\n\n|\n"),
        ("One.\n\n#note[|]", "One.\n\n|\n"),
    ] {
        let at = before.find('|').unwrap();
        let source = before.replace('|', "");
        let made = open(&source).split_styled(at).unwrap().unwrap();
        assert_eq!(with_caret(&source, made), after, "{before}");
    }
    assert!(open("One.\n").split_styled(2).is_none());
}

#[test]
fn a_template_says_which_style_comes_after() {
    // #520.
    let mut cfg = Config::default();
    let toml = "[tool.quoin]\nparagraph-styles = [\"who\", \"speech\"]\n\
        next-styles = { who = \"speech\", speech = \"gone\" }\n";
    cfg.add_declarations(toml).unwrap();
    let doc = Document::open("#who[ROSA]\n", cfg.clone());
    let next: Vec<_> = (doc.styles().paragraph.into_iter())
        .map(|s| s.next)
        .collect();
    assert_eq!(next, [Some("speech".to_string()), None]);
    let made = doc.split_styled(9).unwrap().unwrap();
    assert_eq!(
        with_caret("#who[ROSA]\n", made),
        "#who[ROSA]\n\n#speech[|]\n"
    );
    for wrong in ["[\"who\"]", "{ who = 3 }"] {
        let toml = format!("[tool.quoin]\nnext-styles = {wrong}\n");
        assert!(cfg.add_declarations(&toml).is_err(), "{wrong}");
    }
}

#[test]
fn paragraphs_with_a_style_join_and_part_like_any_other() {
    // #435. Each joins the one before, and takes its style.
    for (before, then) in [
        ("#note[One.]\n\n#note[Two.]\n", "#note[One. Two.]\n"),
        ("One.\n\n#note[Two.]\n", "One. Two.\n"),
        ("#note[One.]\n\nTwo.\n", "#note[One. Two.]\n"),
        ("= One\n\n#note[Two.]\n", "= One Two.\n"),
        ("#note[One.]\n\n#note[]\n", "#note[One.]\n"),
        ("#note[]\n\nTwo.\n", "Two.\n"),
        ("One.\n\n#note[]\n", "One.\n"),
    ] {
        let mut doc = open(before);
        assert_eq!(after(&mut doc, |d| d.join_with_next(0)), then, "{before}");
    }
    // What a selection leaves of two is one paragraph.
    for (before, then) in [
        (
            "#note[One <two.]\n\n#note[Three> four.]\n",
            "#note[One  four.]\n",
        ),
        ("#note[One <two.]\n\nThree> four.\n", "#note[One  four.]\n"),
        (
            "One <two.\n\nMore.\n\n#note[Three> four.]\n",
            "One  four.\n",
        ),
        (
            "#note[<One.]\n\n#key-point[Two> three.]\n",
            "#key-point[ three.]\n",
        ),
        ("#note[One.<]\n\n#note[>Two.]\n", "#note[One.Two.]\n"),
        ("#note[<One.]\n\n#note[Two.>]\n", "#note[]\n"),
        // What follows a call within is no more of that.
        (
            "#note[*One*#strong[o].<]\n\nFour >five.\n",
            "#note[*One*#strong[o];.five.]\n",
        ),
        (
            "#note[*One*#strong[o]<.]\n\nFour >(five).\n",
            "#note[*One*#strong[o];(five).]\n",
        ),
    ] {
        let source = before.replace(['<', '>'], "");
        let from = before.find('<').unwrap();
        let to = before.find('>').unwrap() - 1;
        let mut doc = open(&source);
        assert_eq!(
            after(&mut doc, |d| d.delete_range(from..to)),
            then,
            "{before}"
        );
    }
}

#[test]
fn what_is_pasted_in_a_paragraph_with_a_style_keeps_it() {
    let source = "#note[One.]\n\nLast.\n";
    let mut doc = open(source);
    let at = source.find(']').unwrap();
    assert_eq!(
        after(&mut doc, |d| d.paste_text(at, " Two.\n\nThree.")),
        "#note[One. Two.]\n\n#note[Three.]\n\nLast.\n"
    );
    // Lists have the page to themselves.
    let mut doc = open(source);
    assert_eq!(
        after(&mut doc, |d| d.paste_text(at, "- a\n- b")),
        "#note[One.]\n\n- a\n- b\n\n\n\nLast.\n"
    );
    let mut doc = open(source);
    assert_eq!(
        after(&mut doc, |d| d.paste_text(at - 2, "- a\n- b")),
        "#note[On]\n\n- a\n- b\n\n#note[e.]\n\nLast.\n"
    );
}
#[test]
fn several_paragraphs_with_styles_take_a_mark_at_once() {
    for (before, then) in [
        ("#note[<One.]\n\nTwo.>\n", "#note[*One.*]\n\n*Two.*\n"),
        (
            "On<e.\n\n#note[T>wo.]\n",
            "On#strong[e.]\n\n#note[#strong[T]wo.]\n",
        ),
        (
            "#note[<One.]\n\n#key-point[Two.>]\n",
            "#note[*One.*]\n\n#key-point[*Two.*]\n",
        ),
        ("#note[<*One.*]\n\n*Two.*>\n", "#note[One.]\n\nTwo.\n"),
        ("#note[O<n>e.]\n", "#note[O#strong[n]e.]\n"),
    ] {
        let (from, to) = (before.find('<').unwrap(), before.find('>').unwrap() - 1);
        let source = before.replace(['<', '>'], "");
        let (patch, now) = open(&source)
            .make_marked(from..to, Dressing::Strong)
            .unwrap();
        let mut made = source;
        made.replace_range(patch.range, &patch.text);
        assert_eq!(made, then, "{before}");
        assert!(made.get(now).is_some());
    }
}
