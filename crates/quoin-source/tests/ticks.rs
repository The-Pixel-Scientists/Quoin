//! Lists to tick off (issue #404).

use quoin_source::{BlockKind, BlockKindView, Config, Document, Inline};

fn open(source: &str) -> Document {
    Document::open(source.to_string(), Config::default())
}

/// The kinds and the words of the blocks that are items.
fn items(doc: &Document) -> Vec<(BlockKindView, String)> {
    let words = |inlines: &[Inline]| {
        let each = inlines.iter().filter_map(|i| match i {
            Inline::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        each.collect::<String>()
    };
    let view = doc.view();
    let items = view.iter().filter(|b| {
        !matches!(
            b.kind,
            BlockKindView::Break | BlockKindView::Paragraph | BlockKindView::Locked
        )
    });
    items.map(|b| (b.kind.clone(), words(&b.inlines))).collect()
}

fn tick(done: bool) -> BlockKindView {
    BlockKindView::TickItem { done }
}

/// `source`, whose `|` is the cursor, once a space is typed there.
fn space(source: &str) -> Option<String> {
    let at = source.find('|').unwrap();
    let mut doc = open(&source.replace('|', ""));
    let patch = doc.signs(at, " ")?;
    doc.apply(&patch).unwrap();
    Some(doc.source().to_string())
}

#[test]
fn an_item_that_starts_with_a_box_is_one_to_tick_off() {
    let doc = open("- ☐ Tea\n- ☑ *Bold* one\n  - ☐\n- ☐ \n- ☐no\n- a ☐\n+ ☐ b\n");
    let bullet = BlockKindView::ListItem;
    assert_eq!(
        items(&doc),
        [
            (tick(false), "Tea".to_string()),
            (tick(true), "Bold one".into()),
            (tick(false), String::new()),
            (tick(false), String::new()),
            (bullet.clone(), "☐no".into()),
            (bullet, "a ☐".into()),
            (BlockKindView::EnumItem, "☐ b".into()),
        ]
    );
}

#[test]
fn brackets_typed_at_the_start_make_a_box() {
    for typed in ["\\[\\]|", "\\[ \\]|", "[ ]|"] {
        assert_eq!(space(&format!("{typed}Tea\n")).unwrap(), "- ☐ Tea\n");
        assert_eq!(space(&format!("- {typed}Tea\n")).unwrap(), "- ☐ Tea\n");
        // An answer under a question, which starts as a number (#423).
        let asked = space(&format!("+ Why?\n  + {typed}Tea\n")).unwrap();
        assert_eq!(asked, "+ Why?\n  - ☐ Tea\n");
        assert_eq!(space(&format!("- ☐ {typed}Tea\n")).unwrap(), "- ☐ Tea\n");
    }
    assert_eq!(space("\\[x\\]|\n").unwrap(), "- ☑ \n");
    assert_eq!(space("Tea \\[\\]|\n"), None);
}

#[test]
fn a_tick_goes_on_and_comes_off() {
    let mut doc = open("- ☐ Tea\n- Milk\n");
    let patch = doc.set_tick(0, true).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☑ Tea\n- Milk\n");
    let patch = doc.set_tick(0, false).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☐ Tea\n- Milk\n");
    assert!(doc.set_tick(2, true).is_err());
}

#[test]
fn return_goes_on_with_a_box_and_ends_the_list_at_an_empty_one() {
    let mut doc = open("- ☑ Tea\n");
    let patch = doc.split_block("- ☑ Tea".len()).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☑ Tea\n- ☐ \n");
    let patch = doc.split_block("- ☑ Tea\n- ☐ ".len()).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☑ Tea\n\n\n");
}

#[test]
fn it_turns_into_other_kinds_and_back() {
    let source = "Tea\n\nMilk\n";
    let mut doc = open(source);
    let kind = |doc: &mut Document, kind: BlockKind| {
        let last = doc.blocks().len() - 1;
        let all = 0..doc.source().trim_end().len();
        let (patch, _) = doc.set_block_kinds(0, last, &kind, all).unwrap();
        doc.apply(&patch).unwrap();
        doc.source().to_string()
    };
    assert_eq!(
        kind(&mut doc, BlockKind::TickItem(false)),
        "- ☐ Tea\n- ☐ Milk\n"
    );
    let patch = doc.set_tick(0, true).unwrap();
    doc.apply(&patch).unwrap();
    // One that is ticked stays so.
    assert_eq!(
        kind(&mut doc, BlockKind::TickItem(false)),
        "- ☑ Tea\n- ☐ Milk\n"
    );
    assert_eq!(kind(&mut doc, BlockKind::EnumItem), "+ Tea\n+ Milk\n");
    kind(&mut doc, BlockKind::TickItem(false));
    assert_eq!(kind(&mut doc, BlockKind::ListItem), "- Tea\n- Milk\n");
    kind(&mut doc, BlockKind::TickItem(false));
    assert_eq!(kind(&mut doc, BlockKind::Paragraph), source);
}

#[test]
fn joined_to_what_is_above_it_loses_its_box() {
    let mut doc = open("- ☐ Tea\n- ☑ Milk\n");
    let patch = doc.join_with_next(0).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☐ Tea Milk\n");
    let mut doc = open("- ☐ Tea\n- ☑ Milk\n");
    // From the middle of one to the middle of the next.
    let patch = doc.delete_range(7.."- ☐ Tea\n- ☑ Mi".len()).unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☐ Tlk\n");
}

#[test]
fn words_after_a_bare_box_have_a_space() {
    // The space at the end of the line is gone, as many editors leave it.
    let mut doc = open("- ☐\n");
    let patch = doc.insert_text("- ☐".len(), "Tea").unwrap();
    doc.apply(&patch).unwrap();
    assert_eq!(doc.source(), "- ☐ Tea\n");
}

#[test]
fn lists_with_boxes_paste_from_plain_text() {
    for text in [
        "- [ ] Tea\n- [x] Milk",
        "☐ Tea\n☑ Milk",
        "* [ ] Tea\n* [X]  Milk",
    ] {
        let mut doc = open("");
        let patch = doc.paste_text(0, text).unwrap();
        doc.apply(&patch).unwrap();
        assert_eq!(doc.source().trim(), "- ☐ Tea\n- ☑ Milk", "{text}");
    }
}

#[test]
fn an_older_rule_makes_way_for_the_one_that_knows_empty_items() {
    // The first stopped the pages at `- ` with nothing after it (#433).
    let rule = open("").ready_ticks().unwrap().text;
    let older = rule.replace("first(default: [])", "first()");
    assert_ne!(rule, older);
    let mut doc = open(&format!("{older}\n- ☐ Tea\n"));
    let patch = doc.ready_ticks().unwrap();
    doc.apply_locked(&patch).unwrap();
    assert_eq!(doc.source(), format!("{rule}\n- ☐ Tea\n"));
    assert!(doc.ready_ticks().is_none());
}
