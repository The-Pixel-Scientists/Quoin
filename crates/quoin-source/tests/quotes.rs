//! Quotations set apart from the text (#198).

use quoin_source::{BlockKind, Config, Document, EditError, Patch};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn with(doc: &Document, patch: &Patch) -> String {
    let mut doc = doc.clone();
    doc.apply(patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    doc.source().to_string()
}

#[test]
fn a_paragraph_becomes_a_quotation_and_goes_back() {
    let source = "One.\n\nWe shall *fight*\non.\n\nTwo.\n";
    let doc = open(source);
    let at = doc
        .blocks()
        .iter()
        .position(|b| b.range.start == source.find("We").unwrap())
        .unwrap();
    let (patch, moved) = doc.set_quotation(at, at, true).unwrap();
    let quoted = with(&doc, &patch);
    assert_eq!(
        quoted,
        "One.\n\n#quote(block: true)[We shall *fight*\non.]\n\nTwo.\n"
    );
    let words = source.find("We").unwrap() as isize + moved;
    assert!(quoted[words as usize..].starts_with("We shall"));

    let doc = open(&quoted);
    assert!(doc.set_quotation(at, at, true).is_err());
    let (patch, back) = doc.set_quotation(at, at, false).unwrap();
    assert_eq!((with(&doc, &patch).as_str(), back), (source, -moved));
}

#[test]
fn several_paragraphs_are_one_quotation() {
    let doc = open("One.\n\nTwo.\n\n- item\n");
    let last = doc
        .blocks()
        .iter()
        .rposition(|b| b.kind != BlockKind::Break)
        .unwrap();
    let (patch, _) = doc.set_quotation(0, 2, true).unwrap();
    assert_eq!(
        with(&doc, &patch),
        "#quote(block: true)[One.\n\nTwo.]\n\n- item\n"
    );
    assert_eq!(doc.blocks()[last].kind, BlockKind::ListItem);
    assert_eq!(
        doc.set_quotation(0, last, true).unwrap_err(),
        EditError::WrongKind
    );
}

#[test]
fn a_quotation_says_who_it_is_from() {
    let doc = open("#quote(block: true)[We shall.]\n");
    let said = with(
        &doc,
        &doc.set_quotation_source(0, "W. S. *Churchill*, 1940")
            .unwrap(),
    );
    assert_eq!(
        said,
        "#quote(block: true, attribution: [W. S. \\*Churchill\\*, 1940])[We shall.]\n"
    );
    let doc = open(&said);
    let other = with(&doc, &doc.set_quotation_source(0, "Hansard").unwrap());
    assert!(other.contains("attribution: [Hansard]"), "{other}");
    assert_eq!(
        with(&doc, &doc.set_quotation_source(0, "").unwrap()),
        "#quote(block: true)[We shall.]\n"
    );
    let first = open("#quote(attribution: [A], block: true)[We shall.]\n");
    assert_eq!(
        with(&first, &first.set_quotation_source(0, "").unwrap()),
        "#quote(block: true)[We shall.]\n"
    );
    // The name is words of the document, so it stays when the quotation goes.
    let (patch, _) = open(&other).set_quotation(0, 0, false).unwrap();
    assert_eq!(with(&open(&other), &patch), "We shall.\n\nHansard\n");
}

#[test]
fn a_quotation_starts_on_an_empty_line() {
    let doc = open("One.\n\n\n\nTwo.\n");
    let (patch, caret) = doc.start_quotation(6).unwrap();
    let made = with(&doc, &patch);
    assert!(
        made.starts_with("One.\n\n#quote(block: true)[]\n\n"),
        "{made}"
    );
    assert!(made[caret..].starts_with(']'));
    // One in the middle of a line is not set apart, so it is not one here.
    assert!(
        open("He said #quote[so] twice.\n")
            .set_quotation(0, 0, false)
            .is_err()
    );
}
