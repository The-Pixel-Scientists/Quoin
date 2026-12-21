//! Paragraph and character styles (#17).

use quoin_source::{BlockKind, Config, Document, EditError, Style};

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
