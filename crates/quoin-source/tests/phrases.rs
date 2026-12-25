//! Edits asked for in words: find a phrase as a reader sees it, change only
//! what differs, and leave every other block alone.

use quoin_source::{BlockKind, BlockKindView, Config, Document, EditError, PhraseError};

fn open(s: &str) -> Document {
    Document::open(s, Config::default())
}

fn replaced(s: &str, find: &str, with: &str) -> Result<String, PhraseError> {
    let mut d = open(s);
    let p = d.replace_phrase(None, find, with)?;
    d.apply(&p)?;
    Ok(d.source().to_string())
}

fn inserted(s: &str, after: Option<&str>, kind: BlockKind, text: &str) -> String {
    let mut d = open(s);
    let after = after.map(|a| block_reading(&d, a));
    let p = d.insert_words(after, kind, text).unwrap();
    d.apply(&p).unwrap();
    d.source().to_string()
}

fn removed(s: &str, block: &str) -> Result<String, PhraseError> {
    let mut d = open(s);
    let p = d.remove_block(block_reading(&d, block))?;
    d.apply(&p)?;
    Ok(d.source().to_string())
}

fn block_reading(d: &Document, reading: &str) -> usize {
    d.view()
        .iter()
        .find(|b| b.reading().trim() == reading)
        .unwrap_or_else(|| panic!("no block reads {reading:?}"))
        .index
}

#[test]
fn a_heading_and_a_paragraph_change_and_nothing_else_does() {
    let s = "#set page(paper: \"a4\")\n\n= The plan <plan>\n\nWe start  in May.\n";
    assert_eq!(
        replaced(s, "The plan", "The new plan").unwrap(),
        s.replace("The plan", "The new plan")
    );
    assert_eq!(
        replaced(s, "in May", "in June").unwrap(),
        s.replace("May", "June")
    );
}

#[test]
fn a_phrase_is_found_over_line_breaks_escapes_and_emphasis() {
    let s = "It costs \\$5 and\nthe *whole* team agreed.\n";
    assert_eq!(
        replaced(
            s,
            "$5 and the whole team agreed",
            "$5 and the whole team refused"
        )
        .unwrap(),
        s.replace("agreed", "refused")
    );
    // Inside the emphasis it stays emphasised.
    assert_eq!(
        replaced(s, "the whole team", "the entire team").unwrap(),
        s.replace("whole", "entire")
    );
    // Beside it, new words are plain.
    assert_eq!(
        replaced(s, "whole team", "whole finance team").unwrap(),
        s.replace("* team", "* finance team")
    );
}

#[test]
fn new_words_are_text_and_never_typst() {
    let s = replaced("Say hello.\n", "hello", "#panic(1) *hi* $x$ @a").unwrap();
    let d = open(&s);
    assert_eq!(d.view()[0].reading(), "Say #panic(1) *hi* $x$ @a.");
    assert_eq!(d.locked_texts().len(), 0);
    // Even at the start of a line, where markers count.
    let s = replaced("Hello there.\n", "Hello", "- 1. = Hello").unwrap();
    let d = open(&s);
    assert_eq!(d.view()[0].kind, BlockKindView::Paragraph);
    assert_eq!(d.view()[0].reading(), "- 1. = Hello there.");
}

#[test]
fn a_change_across_markup_is_refused() {
    let s = "The *whole* team, see @plan.\n\n= Plan <plan>\n";
    for (find, with) in [
        ("The whole team", "Every team"),
        ("see @plan", "see the plan"),
    ] {
        assert_eq!(
            replaced(s, find, with),
            Err(PhraseError::CrossesMarkup),
            "{find}"
        );
    }
    // Taking the emphasised word out takes its stars with it.
    assert_eq!(
        replaced(s, "The whole team", "The  team").unwrap(),
        s.replace("*whole*", "")
    );
}

#[test]
fn a_phrase_must_be_there_once() {
    let s = "One day.\n\nOne day more.\n";
    assert_eq!(replaced(s, "Two days", "x"), Err(PhraseError::NotFound));
    let Err(PhraseError::Several(blocks)) = replaced(s, "One day", "x") else {
        panic!("should be several");
    };
    let d = open(s);
    let p = d
        .replace_phrase(Some(blocks[1]), "One day", "Two days")
        .unwrap();
    assert_eq!(p.range.start, s.rfind("One").unwrap());
    assert_eq!(replaced(s, "One day.", ""), Err(PhraseError::Empties));
}

#[test]
fn a_change_that_reads_alike_is_still_made_and_no_change_is_refused() {
    assert_eq!(
        replaced("It is 10 km away.\n", "10 km", "10\u{a0}km").unwrap(),
        "It is 10\u{a0}km away.\n"
    );
    assert_eq!(
        replaced("Say \"yes\" now.\n", "\"yes\"", "“yes”").unwrap(),
        "Say “yes” now.\n"
    );
    assert_eq!(
        replaced("It is 10 km away.\n", "10 km", "10 km"),
        Err(PhraseError::Same)
    );
}

#[test]
fn words_inside_a_footnote_change_and_locked_source_does_not() {
    let s = "Text#footnote[See the *old* report.] and #my-thing(1) end.\n";
    let d = open(s);
    assert_eq!(
        d.view()[0].reading(),
        "Text[footnote: See the old report.] and [locked: my-thing] end."
    );
    assert_eq!(
        replaced(s, "old report", "new report").unwrap(),
        s.replace("old", "new")
    );
    assert_eq!(
        replaced(s, "my-thing", "your-thing"),
        Err(PhraseError::CrossesMarkup)
    );
}

#[test]
fn blocks_are_added_between_others() {
    let s = "= Plan\nFirst.\n\nLast.\n";
    assert_eq!(
        inserted(s, Some("Plan"), BlockKind::Paragraph, "New"),
        "= Plan\n\nNew\n\nFirst.\n\nLast.\n"
    );
    assert_eq!(
        inserted(s, Some("First."), BlockKind::Heading(2), "Next"),
        "= Plan\nFirst.\n\n== Next\n\nLast.\n"
    );
    assert_eq!(
        inserted(s, None, BlockKind::ListItem, "- item"),
        "= Plan\nFirst.\n\nLast.\n\n- \\- item\n"
    );
    assert_eq!(inserted("", None, BlockKind::Paragraph, "Hi"), "Hi\n");
    assert_eq!(
        inserted("#set text(size: 9pt)", None, BlockKind::Paragraph, "Hi"),
        "#set text(size: 9pt)\n\nHi"
    );
}

#[test]
fn a_list_item_joins_the_list_after_what_is_nested() {
    let s = "- a\n  - b\n- c\n\nEnd.\n";
    assert_eq!(
        inserted(s, Some("a"), BlockKind::ListItem, "new"),
        "- a\n  - b\n- new\n- c\n\nEnd.\n"
    );
    assert_eq!(
        inserted(s, Some("b"), BlockKind::ListItem, "new"),
        "- a\n  - b\n  - new\n- c\n\nEnd.\n"
    );
}

#[test]
fn blocks_are_taken_out_without_joining_their_neighbours() {
    assert_eq!(removed("A\n\nB\n\nC\n", "B").unwrap(), "A\n\nC\n");
    assert_eq!(removed("A\n\nB\n\nC\n", "A").unwrap(), "B\n\nC\n");
    assert_eq!(removed("A\n\nB\n\nC\n", "C").unwrap(), "A\n\nB\n");
    assert_eq!(removed("A\n= B\nC\n", "B").unwrap(), "A\n\nC\n");
    assert_eq!(removed("- a\n  - b\n- c\n", "a").unwrap(), "- c\n");
    assert_eq!(
        removed(
            "One #my-thing(1) two\n\nEnd\n",
            "One [locked: my-thing] two"
        ),
        Err(PhraseError::Edit(EditError::Locked))
    );
}

/// Over the corpus: a changed heading or paragraph differs from the file
/// only in that phrase, and undoing it gives the file back byte for byte.
#[test]
fn corpus_edits_round_trip() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files = vec![root];
    let mut edits = 0;
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        if path.extension().is_none_or(|e| e != "typ") {
            continue;
        }
        let Ok(s) = std::fs::read_to_string(&path) else {
            continue;
        };
        let d = open(&s);
        let blocks: Vec<_> = d
            .view()
            .into_iter()
            .filter(|b| {
                matches!(
                    b.kind,
                    BlockKindView::Paragraph | BlockKindView::Heading { .. }
                )
            })
            .collect();
        // A few from each file keep the test quick on the long ones.
        for b in blocks.iter().step_by(blocks.len() / 4 + 1) {
            let reading = b.reading();
            let Some(word) = reading
                .split_whitespace()
                .find(|w| w.len() > 3 && w.chars().all(char::is_alphanumeric))
            else {
                continue;
            };
            let Ok(patch) = d.replace_phrase(Some(b.index), word, "Changed") else {
                // Twice in the block, or part of a link or a name.
                continue;
            };
            let mut copy = d.clone();
            let back = copy.apply(&patch).unwrap();
            assert_ne!(copy.source(), s);
            assert_eq!(copy.locked_texts(), d.locked_texts(), "{path:?}");
            copy.apply(&back).unwrap();
            assert_eq!(copy.source(), s, "{path:?}");
            edits += 1;
        }
    }
    assert!(edits > 50, "only {edits} edits tried");
}

#[test]
fn words_written_over_a_prompt_are_the_documents_own() {
    let mut config = Config::default();
    config
        .add_declarations("[tool.quoin]\nprompts = [\"prompt\"]\n")
        .unwrap();
    let mut d = Document::open("#prompt[Dear name,]\n\nYours,\n", config);
    let p = d.replace_phrase(None, "Dear name,", "Dear Maria,").unwrap();
    d.apply(&p).unwrap();
    assert_eq!(d.source(), "Dear Maria,\n\nYours,\n");
    assert!(!d.view().iter().any(|b| b.prompt));
}
