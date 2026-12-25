//! What an edit does to a template's prompt, such as "Say why you are
//! writing." (#363). What goes in takes the prompt's place, taking out any
//! of it takes all of it, and what dresses it makes it the document's own.

use std::ops::Range;

use quoin_source::{BlockKind, Document, Patch};

use crate::editor::{Edit, Kind};

/// What has to happen before an edit on a prompt.
pub(crate) struct Ready {
    /// Changes to the prompts, in the order to make them.
    pub patches: Vec<Patch>,
    /// The edit for the document as it then is, or `None` where the changes
    /// are all there is to it.
    pub edit: Option<Edit>,
    /// Where the cursor goes in that case.
    pub caret: usize,
}

/// What becomes of a prompt.
#[derive(Clone, Copy, PartialEq)]
enum Becomes {
    /// An empty line.
    Nothing,
    /// Words of the document's own.
    Words,
}

/// Where in the source the edit has something to do, for one that may be on
/// a prompt, and what it makes of that prompt.
fn places(edit: &mut Edit) -> Option<(Becomes, Vec<&mut usize>)> {
    Some(match edit {
        Edit::InsertText { at, .. }
        | Edit::InsertMarked { at, .. }
        | Edit::PasteText { at, .. }
        | Edit::PasteRich { at, .. }
        | Edit::PasteHeld { at, .. }
        | Edit::SplitBlock { at }
        | Edit::BreakLine { at }
        | Edit::StartBlock { at, .. }
        | Edit::StartQuotation { at }
        | Edit::StartSide { at, .. }
        | Edit::InsertMath { at, .. }
        | Edit::InsertLink { at, .. }
        | Edit::InsertFootnote { at, .. }
        | Edit::InsertReference { at, .. }
        | Edit::InsertPicture { at, .. }
        | Edit::InsertTable { at, .. }
        | Edit::InsertContents { at, .. }
        | Edit::InsertEntry { at, .. }
        | Edit::InsertPageBreak { at }
        | Edit::InsertData { at, .. }
        | Edit::AddChapter { at, .. }
        | Edit::IncludeFile { at, .. } => (Becomes::Nothing, vec![at]),
        Edit::DeleteRange { from, to, .. } => (Becomes::Nothing, vec![from, to]),
        Edit::ReplaceText { from, to, .. }
        | Edit::MakeMarked { from, to, .. }
        | Edit::Colour { from, to, .. }
        | Edit::MakeStrong { from, to }
        | Edit::MakeEmph { from, to }
        | Edit::MakeLink { from, to, .. }
        | Edit::SetCharacterStyle { from, to, .. } => (Becomes::Words, vec![from, to]),
        Edit::SetQuotation { at, .. } | Edit::SetSide { at, .. } => (Becomes::Words, vec![at]),
        Edit::SetBlockKind { .. } | Edit::JoinWithNext { .. } => (Becomes::Words, Vec::new()),
        _ => return None,
    })
}

/// The prompts `edit` is on, by block.
fn touched(doc: &Document, edit: &Edit, at: &[usize]) -> Vec<usize> {
    let mut on = match *edit {
        // It is a paragraph already.
        Edit::SetBlockKind {
            kind: Kind::Paragraph,
            ..
        } => Vec::new(),
        Edit::SetBlockKind { block, .. } => vec![block],
        Edit::SetQuotation { first, last, .. } | Edit::SetSide { first, last, .. } => {
            (first..=last.min(doc.blocks().len())).collect()
        }
        // The one that Backspace or Delete is at the edge of.
        Edit::JoinWithNext { block } => {
            let next =
                (block + 1..doc.blocks().len()).find(|b| doc.blocks()[*b].kind != BlockKind::Break);
            [Some(block), next]
                .into_iter()
                .flatten()
                .filter(|b| doc.is_prompt(*b))
                .take(1)
                .collect()
        }
        _ => match *at {
            [at] => doc.prompt_at(at).into_iter().collect(),
            [from, to] => (0..doc.blocks().len())
                .filter(|b| {
                    let r = &doc.blocks()[*b].range;
                    r.start < to && from < r.end
                })
                .collect(),
            _ => Vec::new(),
        },
    };
    on.retain(|b| doc.is_prompt(*b));
    on
}

/// Where `at` is once the prompt `call` with `words` in it has become `to`.
fn moved(at: usize, call: &Range<usize>, words: &Range<usize>, to: Becomes) -> usize {
    let left = match to {
        Becomes::Nothing => 0,
        Becomes::Words => words.len(),
    };
    if at < call.start {
        at
    } else if at >= call.end {
        at - call.len() + left
    } else {
        call.start + (at.clamp(words.start, words.end) - words.start).min(left)
    }
}

/// What `edit` needs first, if it is on a prompt.
pub(crate) fn ready(doc: &Document, edit: &Edit) -> Option<Ready> {
    let mut edit = edit.clone();
    let (mut to, places) = places(&mut edit)?;
    let at: Vec<usize> = places.iter().map(|p| **p).collect();
    drop(places);
    let on = touched(doc, &edit, &at);
    if on.is_empty() {
        return None;
    }
    if matches!(edit, Edit::JoinWithNext { .. }) {
        to = Becomes::Nothing;
    }
    let mut patches = Vec::new();
    let mut caret = 0;
    // From the last, so that the ones before stay where they are.
    for block in on.into_iter().rev() {
        let (call, words) = doc.prompt(block)?;
        patches.push(match to {
            Becomes::Nothing => doc.clear_prompt(block)?,
            Becomes::Words => doc.keep_prompt(block)?,
        });
        for place in self::places(&mut edit)?.1 {
            *place = moved(*place, &call, &words, to);
        }
        caret = call.start;
    }
    let done = match edit {
        Edit::DeleteRange { from, to, .. } => from >= to,
        Edit::SplitBlock { .. } | Edit::BreakLine { .. } | Edit::JoinWithNext { .. } => true,
        _ => false,
    };
    Some(Ready {
        patches,
        edit: (!done).then_some(edit),
        caret,
    })
}

#[cfg(test)]
mod tests {
    use quoin_source::Config;
    use serde_json::json;

    use super::*;
    use crate::editor::EditorDoc;

    const LETTER: &str =
        "#slot(\"body\")\n\n#prompt[Dear name,]\n\n#prompt[Say why.]\n\nYours,\n\n#prompt[Name]\n";

    fn letter() -> EditorDoc {
        let mut config = Config::default();
        config
            .add_declarations("[tool.quoin]\nfunctions = [\"slot\"]\nprompts = [\"prompt\"]\n")
            .unwrap();
        EditorDoc::with(LETTER, config)
    }

    /// The document after each of `edits`, and where the cursor is, as `|`.
    fn after(doc: &mut EditorDoc, edits: &[serde_json::Value]) -> String {
        let mut shown = String::new();
        for edit in edits {
            let edit: Edit = serde_json::from_value(edit.clone()).unwrap();
            let view = doc.edit(&edit).unwrap();
            shown = view.source;
            if let Some(at) = view.caret {
                shown.insert(at, '|');
            }
        }
        shown
    }

    fn at(words: &str) -> usize {
        LETTER.find(words).unwrap()
    }

    #[test]
    fn a_prompt_is_not_a_style_and_its_words_do_not_count() {
        let view = letter().view(None);
        let prompts: Vec<bool> = view.blocks.iter().map(|b| b.prompt).collect();
        assert_eq!(prompts.iter().filter(|p| **p).count(), 3);
        assert!(view.blocks.iter().all(|b| b.style.is_none()));
        assert!(view.styles.paragraph.is_empty());
        assert_eq!(view.counts.words, 1);
    }

    #[test]
    fn what_is_typed_takes_the_place_of_the_prompt() {
        let mut doc = letter();
        let (from, to) = (at("Dear"), at("Dear name,") + 10);
        let typed = after(
            &mut doc,
            &[
                json!({"op": "deleteRange", "from": from, "to": to, "then": true}),
                json!({"op": "insertText", "at": at("#prompt[Dear"), "text": "D"}),
            ],
        );
        let done = LETTER.replacen("#prompt[Dear name,]", "D|", 1);
        assert_eq!(typed, done);
        // One Undo brings the prompt back.
        assert_eq!(
            after(&mut doc, &[json!({"op": "undo"})]).replace('|', ""),
            LETTER
        );
        // So does typing with the cursor in it, wherever that is.
        for place in [at("#prompt[Dear"), from + 3, to, to + 1] {
            let mut doc = letter();
            let typed = after(
                &mut doc,
                &[json!({"op": "insertText", "at": place, "text": "D"})],
            );
            assert_eq!(typed, done, "{place}");
            assert_eq!(
                after(&mut doc, &[json!({"op": "undo"})]).replace('|', ""),
                LETTER
            );
        }
    }

    #[test]
    fn taking_out_some_of_a_prompt_takes_out_all_of_it() {
        let gone = LETTER.replacen("#prompt[Say why.]", "|", 1);
        let from = at("Say");
        for edit in [
            json!({"op": "deleteRange", "from": from, "to": from + 1}),
            json!({"op": "deleteRange", "from": from, "to": from + 8}),
            json!({"op": "splitBlock", "at": from + 2}),
        ] {
            assert_eq!(after(&mut letter(), &[edit]), gone);
        }
        // From the middle of one to the middle of the other, and the line
        // between them.
        let both = json!({"op": "deleteRange", "from": at("name,"), "to": from + 3});
        let left = after(&mut letter(), &[both]).replace('|', "");
        assert!(!left.contains("Dear") && !left.contains("Say"), "{left}");
        assert!(left.contains("Yours,\n\n#prompt[Name]\n"), "{left}");
    }

    #[test]
    fn what_dresses_a_prompt_keeps_its_words() {
        let block = letter()
            .view(None)
            .blocks
            .iter()
            .find(|b| b.prompt)
            .unwrap()
            .index;
        let heading =
            json!({"op": "setBlockKind", "block": block, "kind": {"type": "heading", "level": 1}});
        let made = after(&mut letter(), &[heading]).replace('|', "");
        assert!(made.contains("= Dear name,\n"), "{made}");
        let bold = json!({"op": "makeStrong", "from": at("Say"), "to": at("Say") + 3});
        let made = after(&mut letter(), &[bold]).replace('|', "");
        assert!(made.contains("\n*Say* why.\n"), "{made}");
    }
}
