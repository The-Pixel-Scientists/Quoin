//! Several blocks made a list, headings or paragraphs at once.

use quoin_source::{BlockKind, Config, Document, EditError};

/// `source` once the blocks that `from` and `to` are in and those between
/// are `kind`, with the words from one to the other still selected.
fn made(source: &str, from: &str, to: &str, kind: BlockKind) -> Option<String> {
    let mut doc = Document::open(source, Config::default());
    let start = source.find(from).unwrap();
    let end = source.find(to).unwrap() + to.len();
    let holds = |at: usize| {
        let blocks = doc.blocks();
        blocks.iter().rposition(|b| b.range.start <= at).unwrap()
    };
    let (first, last) = (holds(start), holds(end - 1));
    let (patch, now) = doc.set_block_kinds(first, last, &kind, start..end).ok()?;
    doc.apply(&patch).unwrap();
    assert_eq!(doc.error_count(), 0, "{}", doc.source());
    let words = &doc.source()[now];
    assert!(
        words.starts_with(from) && words.ends_with(to),
        "{words:?} of {:?}",
        doc.source()
    );
    Some(doc.source().to_string())
}

#[test]
fn paragraphs_become_one_list_and_go_back() {
    use BlockKind::*;
    let source = "Before.\n\nOne *thing*.\n\nTwo.\n\nThree.\n\nAfter.\n";
    let list = "Before.\n\n- One *thing*.\n- Two.\n- Three.\n\nAfter.\n";
    assert_eq!(made(source, "One", "ree.", ListItem).as_deref(), Some(list));
    assert_eq!(
        made(list, "One", "ree.", Paragraph).as_deref(),
        Some(source)
    );
    assert_eq!(
        made(list, "Two", "ree.", EnumItem).as_deref(),
        Some("Before.\n\n- One *thing*.\n+ Two.\n+ Three.\n\nAfter.\n")
    );
    assert_eq!(
        made(source, "One", "Two.", Heading(2)).as_deref(),
        Some("Before.\n\n== One *thing*.\n\n== Two.\n\nThree.\n\nAfter.\n")
    );
    // One of them is an item already.
    assert_eq!(
        made("- One\n\nTwo\n\n- Three\n", "One", "Three", ListItem).as_deref(),
        Some("- One\n- Two\n- Three\n")
    );
    // Paragraphs over more than one line.
    assert_eq!(
        made("One\nand more\n\nTwo\n", "One", "Two", ListItem).as_deref(),
        Some("- One and more\n- Two\n")
    );
}

#[test]
fn what_has_no_words_of_its_own_stays() {
    let source = "One\n\n#image(\"a.png\")\n\nTwo\n";
    assert_eq!(
        made(source, "One", "Two", BlockKind::ListItem).as_deref(),
        Some("- One\n\n#image(\"a.png\")\n\n- Two\n")
    );
    let picture = "#image(\"a.png\")\n";
    assert_eq!(made(picture, "#image", ")", BlockKind::ListItem), None);
}

/// `source` once the items with the words from `from` to `to` have gone a
/// level in or out, with those words still selected.
fn shifted(source: &str, from: &str, to: &str, inwards: bool) -> Result<String, EditError> {
    let mut doc = Document::open(source, Config::default());
    let start = source.find(from).unwrap();
    let end = source.find(to).unwrap() + to.len();
    let holds = |at: usize| {
        let blocks = doc.blocks();
        blocks.iter().rposition(|b| b.range.start <= at).unwrap()
    };
    let (first, last) = (holds(start), holds(end - 1));
    let (patch, now) = doc.shift_items(first, last, inwards, start..end)?;
    doc.apply(&patch)?;
    let words = &doc.source()[now];
    assert!(words.starts_with(from) && words.ends_with(to), "{words:?}");
    Ok(doc.source().to_string())
}

#[test]
fn several_items_go_in_and_out_together() {
    let flat = "- One\n- Two\n- Three\n- Four\n";
    let under = "- One\n  - Two\n  - Three\n- Four\n";
    assert_eq!(shifted(flat, "Two", "Three", true).unwrap(), under);
    assert_eq!(shifted(under, "Two", "Three", false).unwrap(), flat);
    // The first of the list has nothing to go under.
    assert_eq!(shifted(flat, "One", "Three", true).unwrap(), under);
    assert_eq!(shifted(under, "One", "Three", false).unwrap(), flat);
    // Once is as far as they go together.
    let no = Err(EditError::NoNeighbour);
    assert_eq!(shifted(under, "One", "Three", true), no);
    assert_eq!(shifted(under, "Two", "Three", true), no);
    // Those under one go with it, and only once.
    let deep = "- One\n- Two\n  - Three\n- Four\n";
    let made = "- One\n  - Two\n    - Three\n  - Four\n";
    assert_eq!(shifted(deep, "Two", "Four", true).unwrap(), made);
    assert_eq!(shifted(made, "Two", "Four", false).unwrap(), deep);
    assert!(shifted(flat, "One", "Two", false).is_err());
    assert!(shifted("One.\n\nTwo.\n", "One", "Two", true).is_err());
}
