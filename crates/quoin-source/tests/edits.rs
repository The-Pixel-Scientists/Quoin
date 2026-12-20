//! Edits become minimal patches that parse back as intended.

use quoin_source::{BlockKind, Config, Document, EditError};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

#[test]
fn inserted_text_reads_back_exactly() {
    let nasty = [
        "plain words",
        "*bold?* _no_",
        "#let x = 1",
        "$x^2$",
        "a [b] c",
        "<label> @ref",
        "// not a comment",
        "/* nor this */",
        "https://example.com",
        "= not a heading",
        "- not a list",
        "+ not a list",
        "1. not numbered",
        "/ term: no",
        "-- and --- and -?",
        "wait...",
        "~ tilde",
        "back\\slash",
        "`code`",
        "it's \"quoted\"",
        "£5 and 10%",
        "über café ✓",
    ];
    for s in nasty {
        let mut doc = open("AB");
        let patch = doc.insert_text(1, s).unwrap();
        doc.apply(&patch).unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        assert_eq!(doc.error_count(), 0, "{s:?} left an error");
        let len = doc.source().len();
        assert_eq!(
            doc.plain_text(0..len),
            format!("A{s}B"),
            "{s:?} did not read back"
        );
        assert_eq!(doc.blocks().len(), 1, "{s:?} made new blocks");
        assert_eq!(
            doc.blocks()[0].kind,
            BlockKind::Paragraph,
            "{s:?} changed the block kind"
        );
    }
}

#[test]
fn inserting_at_line_start_stays_text() {
    for s in ["= x", "- x", "+ x", "1. x", "/ t: d"] {
        let mut doc = open("first\n\nsecond");
        let at = "first\n\n".len();
        let patch = doc.insert_text(at, s).unwrap();
        doc.apply(&patch).unwrap();
        assert!(
            doc.blocks()
                .iter()
                .all(|b| matches!(b.kind, BlockKind::Paragraph | BlockKind::Break)),
            "{s:?}"
        );
    }
}

#[test]
fn line_breaks_are_refused() {
    assert_eq!(open("AB").insert_text(1, "a\nb"), Err(EditError::LineBreak));
}

#[test]
fn locked_source_is_refused() {
    let src = "#set text(size: 12pt)\n\nHello #unknown(1) world";
    let doc = open(src);
    assert_eq!(doc.insert_text(3, "x"), Err(EditError::Locked));
    let chip = src.find("#unknown").unwrap();
    assert_eq!(doc.insert_text(chip + 2, "x"), Err(EditError::Locked));
    // Next to the chip is fine.
    assert!(doc.insert_text(chip, "x").is_ok());
}

#[test]
fn heading_level_changes_only_the_marker() {
    let mut doc = open("== Title *here*\n\nText");
    let idx = doc
        .blocks()
        .iter()
        .position(|b| b.kind == BlockKind::Heading(2))
        .unwrap();
    let patch = doc.set_heading_level(idx, 4).unwrap();
    assert_eq!(patch.range, 0..2);
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "==== Title *here*\n\nText");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Heading(4));
}

#[test]
fn make_strong_picks_safe_syntax() {
    let mut doc = open("one two three");
    let p = doc.make_strong(4..7).unwrap();
    assert_eq!(p.text, "*two*");
    doc.apply(&p).unwrap();
    assert_eq!(doc.source(), "one *two* three");

    let mut doc = open("unbreakable");
    let p = doc.make_strong(2..5).unwrap();
    assert_eq!(p.text, "#strong[bre]");
    doc.apply(&p).unwrap();
    assert_eq!(doc.error_count(), 0);
    assert_eq!(doc.plain_text(0..doc.source().len()), "unbreakable");
}

#[test]
fn deleting_half_a_delimiter_is_refused() {
    let mut doc = open("one *two* three");
    let p = doc.delete_range(4..5).unwrap();
    assert_eq!(doc.apply(&p), Err(EditError::BreaksSyntax));
    assert_eq!(doc.source(), "one *two* three");
}

#[test]
fn house_calls_are_owned_and_others_are_chips() {
    let doc = open("See #footnote[a note] and #cite(<k>) but #mystery(x).");
    assert_eq!(doc.blocks().len(), 1);
    let b = &doc.blocks()[0];
    assert_eq!(b.kind, BlockKind::Paragraph);
    assert_eq!(b.locked.len(), 1);
    assert_eq!(&doc.source()[b.locked[0].clone()], "#mystery(x)");
}

#[test]
fn template_functions_can_be_owned() {
    let cfg = Config {
        template_functions: vec!["slot".into()],
    };
    let doc = Document::open("#slot(\"abstract\")[Text here]", cfg);
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    assert!(doc.blocks()[0].locked.is_empty());
    let doc = open("#slot(\"abstract\")[Text here]");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Locked);
}

#[test]
fn code_lines_are_locked_blocks() {
    let doc = open("#import \"x.typ\": *\n#set page(margin: 1cm)\n\nBody");
    let kinds: Vec<_> = doc.blocks().iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds.first(), Some(&BlockKind::Locked));
    assert_eq!(kinds.last(), Some(&BlockKind::Paragraph));
}
