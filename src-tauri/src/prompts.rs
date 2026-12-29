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
    /// An empty line, or an empty heading where the prompt is for one.
    Start,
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
        | Edit::InsertMath { at, .. }
        | Edit::InsertLink { at, .. }
        | Edit::InsertFootnote { at, .. }
        | Edit::InsertReference { at, .. } => (Becomes::Start, vec![at]),
        Edit::PasteRich { at, .. }
        | Edit::PasteHeld { at, .. }
        | Edit::SplitBlock { at }
        | Edit::BreakLine { at }
        | Edit::StartBlock { at, .. }
        | Edit::StartQuotation { at }
        | Edit::StartSide { at, .. }
        | Edit::InsertPicture { at, .. }
        | Edit::InsertTable { at, .. }
        | Edit::InsertSigning { at, .. }
        | Edit::InsertPictures { at, .. }
        | Edit::InsertMonth { at, .. }
        | Edit::InsertContents { at, .. }
        | Edit::InsertPapers { at, .. }
        | Edit::InsertEntry { at, .. }
        | Edit::InsertPageBreak { at, .. }
        | Edit::InsertColumnBreak { at }
        | Edit::InsertCode { at, .. }
        | Edit::InsertLine { at, .. }
        | Edit::InsertSpace { at, .. }
        | Edit::InsertBlanks { at, .. }
        | Edit::InsertEmptyBox { at, .. }
        | Edit::InsertToRight { at }
        | Edit::Dots { from: at, .. }
        | Edit::InsertTab { at }
        | Edit::PageMiddle { at }
        | Edit::StartAppendices { at, .. }
        | Edit::InsertData { at, .. }
        | Edit::AddChapter { at, .. }
        | Edit::IncludeFile { at, .. } => (Becomes::Nothing, vec![at]),
        // What was typed over it comes next.
        Edit::DeleteRange {
            from,
            to,
            then: true,
            ..
        } => (Becomes::Start, vec![from, to]),
        Edit::DeleteRange { from, to, .. } => (Becomes::Nothing, vec![from, to]),
        Edit::ReplaceText { from, to, .. }
        | Edit::MakeMarked { from, to, .. }
        | Edit::ChangeCase { from, to, .. }
        | Edit::SetBlockKinds { from, to, .. }
        | Edit::MakePlain { from, to, .. }
        | Edit::MakeAlike { from, to, .. }
        | Edit::Colour { from, to, .. }
        | Edit::Resize { from, to, .. }
        | Edit::SayLanguage { from, to, .. }
        | Edit::MakeStrong { from, to }
        | Edit::MakeEmph { from, to }
        | Edit::MakeLink { from, to, .. }
        | Edit::SetCharacterStyle { from, to, .. } => (Becomes::Words, vec![from, to]),
        Edit::SetQuotation { at, selected, .. } | Edit::SetSide { at, selected, .. } => {
            let selected = selected.iter_mut().flatten();
            (Becomes::Words, selected.chain([at]).collect())
        }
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
            block,
            ..
        } if doc.prompt_level(block).is_none() => Vec::new(),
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

/// Where `at` is once the prompt `call` with `words` in it has become what is
/// `signs` long before and after what takes its place, with the words between
/// if they are kept.
fn moved(
    at: usize,
    call: &Range<usize>,
    words: &Range<usize>,
    signs: (usize, usize),
    kept: bool,
) -> usize {
    let (sign, close) = signs;
    let left = if kept { words.len() } else { 0 };
    if at < call.start {
        at
    } else if at > call.end {
        at - call.len() + sign + left + close
    } else {
        call.start + sign + (at.clamp(words.start, words.end) - words.start).min(left)
    }
}

/// What `edit` needs first where a prompt has other words beside it. It says
/// what to write no more once somebody writes in it, and what they write is not
/// to go with it later.
fn beside_words(doc: &Document, mut edit: Edit, at: &[usize]) -> Option<Ready> {
    let mut on: Vec<_> = at.iter().filter_map(|at| doc.prompt_in_line(*at)).collect();
    on.sort_by_key(|(call, _)| call.start);
    on.dedup();
    if on.is_empty() {
        return None;
    }
    let mut patches = Vec::new();
    for (call, words) in on.into_iter().rev() {
        for place in places(&mut edit)?.1 {
            *place = moved(*place, &call, &words, (0, 0), true);
        }
        patches.push(Patch {
            // From its `#`.
            range: call.clone(),
            text: doc.source()[words].into(),
        });
    }
    // The bracket alone is nothing to delete.
    let caret = match edit {
        Edit::DeleteRange { from, to, .. } if from >= to => Some(from),
        _ => None,
    };
    Some(Ready {
        patches,
        edit: caret.is_none().then_some(edit),
        caret: caret.unwrap_or_default(),
    })
}

/// What `edit` needs first, if it is on a prompt.
pub(crate) fn ready(doc: &Document, edit: &Edit) -> Option<Ready> {
    let mut edit = edit.clone();
    let (mut to, places) = places(&mut edit)?;
    let at: Vec<usize> = places.iter().map(|p| **p).collect();
    drop(places);
    let on = touched(doc, &edit, &at);
    if on.is_empty() {
        return beside_words(doc, edit, &at);
    }
    if matches!(edit, Edit::JoinWithNext { .. }) {
        to = Becomes::Nothing;
    }
    let mut patches = Vec::new();
    let mut caret = 0;
    // From the last, so that the ones before stay where they are.
    for block in on.into_iter().rev() {
        let (call, words) = doc.prompt(block)?;
        let (open, close) = doc.prompt_signs(block);
        let signs = (open.len(), close.len());
        let (patch, signs) = match to {
            Becomes::Nothing => (doc.clear_prompt(block)?, (0, 0)),
            Becomes::Start => (doc.start_prompt(block)?, signs),
            Becomes::Words => (doc.keep_prompt(block)?, signs),
        };
        patches.push(patch);
        for place in self::places(&mut edit)?.1 {
            *place = moved(*place, &call, &words, signs, to == Becomes::Words);
        }
        caret = call.start + signs.0;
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
    fn a_prompt_for_an_item_becomes_one() {
        let mut config = Config::default();
        config
            .add_declarations("[tool.quoin]\nprompts = [\"prompt\"]\n")
            .unwrap();
        let source = "+ One\n\n#prompt(item: true)[What to do.]\n";
        let mut doc = EditorDoc::with(source, config);
        assert!(doc.view(None).blocks.iter().any(|b| b.prompt));
        let typed = json!({ "op": "insertText", "at": source.find("What").unwrap(), "text": "T" });
        assert_eq!(after(&mut doc, &[typed]), "+ One\n\n+ T|\n");
        let more = json!({ "op": "splitBlock", "at": 10 });
        let shown = after(&mut doc, &[more]);
        assert!(shown.starts_with("+ One\n\n+ T\n+ |"), "{shown}");
    }

    #[test]
    fn an_edit_that_changes_nothing_leaves_the_prompt() {
        let (from, to) = (at("Dear"), at("Dear name,") + 10);
        for edit in [
            json!({"op": "makePlain", "from": from, "to": to}),
            json!({"op": "changeCase", "case": "sentences", "from": from, "to": to}),
        ] {
            let mut doc = letter();
            assert_eq!(after(&mut doc, &[edit]), LETTER);
        }
    }

    #[test]
    fn a_prompt_with_words_beside_it_is_words_once_it_is_written_in() {
        let mut config = Config::default();
        config
            .add_declarations("[tool.quoin]\nprompts = [\"prompt\"]\n")
            .unwrap();
        let source = "- One\n\n#prompt[Your name]\nand yours.\n";
        let at = source.find(" name").unwrap();
        let mut doc = EditorDoc::with(source, config);
        let typed = json!({"op": "insertText", "at": at, "text": " full"});
        assert_eq!(
            after(&mut doc, &[typed]),
            "- One\n\nYour full| name\nand yours.\n"
        );
        assert_eq!(
            after(&mut doc, &[json!({"op": "undo"})]).replace('|', ""),
            source
        );
        // Beside it, it stays a prompt.
        let end = source.find("yours").unwrap();
        let typed = json!({"op": "insertText", "at": end, "text": "x"});
        assert!(after(&mut doc, &[typed]).contains("#prompt[Your name]"));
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

    /// A newsletter's "First story" is a heading to write, not one to print
    /// (#365).
    #[test]
    fn a_prompt_for_a_heading_becomes_one() {
        const NEWS: &str = "One.\n\n#prompt(level: 2)[First story]\n\n#prompt[Say who.]\n";
        let open = || {
            let mut config = Config::default();
            config
                .add_declarations("[tool.quoin]\nprompts = [\"prompt\"]\n")
                .unwrap();
            EditorDoc::with(NEWS, config)
        };
        let view = open().view(None);
        let block = view.blocks.iter().find(|b| b.prompt).unwrap();
        assert_eq!(block.prompt_level, Some(2));
        assert_eq!(view.counts.words, 1);
        let (index, at) = (block.index, NEWS.find("First").unwrap());
        for (edit, made) in [
            (
                json!({"op": "insertText", "at": at + 3, "text": "W"}),
                "== W|",
            ),
            (json!({"op": "deleteRange", "from": at, "to": at + 1}), "|"),
            (
                json!({"op": "deleteRange", "from": at, "to": at + 11, "then": true}),
                "== |",
            ),
            (json!({"op": "splitBlock", "at": at}), "|"),
        ] {
            let mut doc = open();
            let shown = after(&mut doc, &[edit]);
            assert_eq!(
                shown,
                NEWS.replacen("#prompt(level: 2)[First story]", made, 1)
            );
            let undone = after(&mut doc, &[json!({"op": "undo"})]);
            assert_eq!(undone.replace('|', ""), NEWS);
        }
        for (kind, made) in [
            (json!({"type": "heading", "level": 1}), "= First story"),
            (json!({"type": "heading", "level": 2}), "== First story"),
            (json!({"type": "paragraph"}), "First story"),
        ] {
            let edit = json!({"op": "setBlockKind", "block": index, "kind": kind});
            let shown = after(&mut open(), &[edit]).replace('|', "");
            assert_eq!(
                shown,
                NEWS.replacen("#prompt(level: 2)[First story]", made, 1)
            );
        }
        let bold = json!({"op": "makeStrong", "from": at, "to": at + 5});
        let shown = after(&mut open(), &[bold]).replace('|', "");
        assert!(shown.contains("\n== *First* story\n"), "{shown}");
    }

    /// In a play what is typed for a name is one, and Return goes on with what
    /// is said (#520).
    #[test]
    fn a_prompt_for_a_style_becomes_a_paragraph_in_it() {
        const PLAY: &str = "One.\n\n#prompt(style: who)[Name]\n\nEnd.\n";
        let open = |styles: &str| {
            let mut config = Config::default();
            let toml = format!("[tool.quoin]\nprompts = [\"prompt\"]\n{styles}");
            config.add_declarations(&toml).unwrap();
            EditorDoc::with(PLAY, config)
        };
        let known =
            "paragraph-styles = [\"who\", \"speech\"]\nnext-styles = { who = \"speech\" }\n";
        let made = |words: &str| PLAY.replacen("#prompt(style: who)[Name]", words, 1);
        let at = PLAY.find("Name").unwrap();
        let end = at + "Name]".len();
        for place in [at, at + 2, end] {
            let typed = json!({"op": "insertText", "at": place, "text": "R"});
            let mut doc = open(known);
            assert_eq!(
                after(&mut doc, std::slice::from_ref(&typed)),
                made("#who[R|]")
            );
            let undone = after(&mut doc, &[json!({"op": "undo"})]);
            assert_eq!(undone.replace('|', ""), PLAY);
            // A style that is not there is none.
            assert_eq!(after(&mut open(""), &[typed]), made("R|"));
        }
        let view = open(known).view(None);
        let block = view.blocks.iter().find(|b| b.prompt).unwrap();
        assert!(block.style.is_none());
        let typed = json!({"op": "insertText", "at": at, "text": "R"});
        let split = json!({"op": "splitBlock", "at": made("#who[R").find("#who[R").unwrap() + 6});
        assert_eq!(
            after(&mut open(known), &[typed, split]),
            made("#who[R]\n\n#speech[|]")
        );
        let bold = json!({"op": "makeStrong", "from": at, "to": at + 4});
        let shown = after(&mut open(known), &[bold]).replace('|', "");
        assert_eq!(shown, made("#who[*Name*]"));
        // What comes after it moves with it.
        let both = json!({"op": "makeMarked", "mark": "strong", "on": true, "from": at, "to": PLAY.find("End").unwrap() + 3});
        let shown = after(&mut open(known), &[both]).replace('|', "");
        assert_eq!(shown, made("#who[*Name*]").replace("End", "*End*"));
        let gone = json!({"op": "deleteRange", "from": at, "to": at + 1});
        assert_eq!(after(&mut open(known), &[gone]), made("|"));
    }

    #[test]
    fn a_slot_opens_at_its_first_prompt() {
        const NEWS: &str = "#slot(\"body\")\n\n= Why\n\n#prompt[Say.]\n\n#prompt[More.]\n";
        let mut config = Config::default();
        config
            .add_declarations("[tool.quoin]\nfunctions = [\"slot\"]\nprompts = [\"prompt\"]\n")
            .unwrap();
        config
            .add_declarations("[[tool.quoin.slots]]\nname = \"body\"\nmain = true\n")
            .unwrap();
        let mut doc = EditorDoc::with(NEWS, config);
        let opened = after(&mut doc, &[json!({"op": "openSlot", "name": "body"})]);
        assert_eq!(opened, NEWS.replacen("#prompt[S", "|#prompt[S", 1));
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
