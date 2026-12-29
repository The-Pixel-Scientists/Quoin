// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bullets typed by hand in a cell, a text box or a note. Those in the text
//! itself are left for Tidy up the document, which asks first but sees no
//! further than the text.

use crate::model::{Block, Form, Inline, plain};

/// Signs that nothing but an item of a list starts with. Boxes to tick are
/// not among them, as they are there to be ticked.
const BULLETS: &str = "•·▪●◦○‣⁃∙➢➤";
/// Signs that start other lines too, so one line on its own is no list.
const DASHES: &str = "-–";

/// Makes lists of the paragraphs in `blocks` that start with a typed bullet.
pub(super) fn lists(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    // The sign and the items of the list being read, and what they were.
    let mut open: Option<(char, Vec<Vec<Block>>, Vec<Block>)> = None;
    for block in blocks {
        let found = match &block {
            Block::Paragraph(runs) => items(runs),
            _ => None,
        };
        if let Some((sign, _)) = &found
            && let Some((before, ..)) = &open
            && before != sign
        {
            close(open.take(), &mut out);
        }
        match found {
            Some((sign, items)) => {
                let (_, all, was) = open.get_or_insert_with(|| (sign, Vec::new(), Vec::new()));
                all.extend(items);
                was.push(block);
            }
            None => {
                close(open.take(), &mut out);
                out.push(block);
            }
        }
    }
    close(open, &mut out);
    out
}

fn close(open: Option<(char, Vec<Vec<Block>>, Vec<Block>)>, out: &mut Vec<Block>) {
    match open {
        Some((sign, items, was)) if items.len() < 2 && DASHES.contains(sign) => out.extend(was),
        Some((_, items, _)) => out.push(Block::List {
            start: None,
            form: Form::default(),
            loose: false,
            items,
        }),
        None => {}
    }
}

/// The items in a paragraph where each line starts with the same sign.
fn items(runs: &[Inline]) -> Option<(char, Vec<Vec<Block>>)> {
    let mut sign = None;
    let mut out = Vec::new();
    for line in runs.split(|r| *r == Inline::LineBreak) {
        if plain(line).trim().is_empty() {
            continue;
        }
        let (own, words) = item(line)?;
        if *sign.get_or_insert(own) != own {
            return None;
        }
        out.push(vec![Block::Paragraph(words)]);
    }
    Some((sign?, out))
}

/// The sign that `line` starts with and what comes after it.
fn item(line: &[Inline]) -> Option<(char, Vec<Inline>)> {
    let Some((Inline::Text(first), rest)) = line.split_first() else {
        return None;
    };
    let first = first.trim_start();
    let sign = first.chars().next()?;
    let words = first[sign.len_utf8()..].trim_start();
    let apart = words.len() < first.len() - sign.len_utf8()
        || (words.is_empty()
            && matches!(rest.first(), Some(Inline::Text(t)) if t.starts_with([' ', '\t'])));
    let known = BULLETS.contains(sign) || (DASHES.contains(sign) && apart);
    if !known {
        return None;
    }
    let mut item: Vec<Inline> = Vec::new();
    if !words.is_empty() {
        item.push(Inline::Text(words.into()));
    }
    item.extend(rest.iter().cloned());
    if words.is_empty()
        && let Some(Inline::Text(t)) = item.first_mut()
    {
        *t = t.trim_start().into();
    }
    (!plain(&item).trim().is_empty()).then_some((sign, item))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(words: &str) -> Block {
        Block::Paragraph(vec![Inline::Text(words.into())])
    }

    fn shown(blocks: Vec<Block>) -> Vec<String> {
        let one = |b: &Block| match b {
            Block::Paragraph(runs) => plain(runs),
            Block::List { items, .. } => {
                let words = items.iter().map(|i| match &i[..] {
                    [Block::Paragraph(runs)] => plain(runs),
                    other => panic!("{other:?}"),
                });
                format!("[{}]", words.collect::<Vec<_>>().join("|"))
            }
            other => panic!("{other:?}"),
        };
        lists(blocks).iter().map(one).collect()
    }

    #[test]
    fn typed_bullets_are_lists() {
        let all = ["Before", "• One", "•Two", "After", "· Three"].map(text);
        assert_eq!(
            shown(all.into()),
            ["Before", "[One|Two]", "After", "[Three]"]
        );
        let lines = vec![
            Inline::Text("▪".into()),
            Inline::Text(" ".into()),
            Inline::Text("One".into()),
            Inline::LineBreak,
            Inline::Text("▪ Two".into()),
        ];
        assert_eq!(shown(vec![Block::Paragraph(lines)]), ["[One|Two]"]);
    }

    #[test]
    fn a_dash_alone_is_none() {
        let kept = ["-", "- 5", "Five", "-4", "-3", "□ Yes", "□ No", "•"];
        assert_eq!(shown(kept.map(text).into()), kept);
        let two = ["- One", "- Two"].map(text);
        assert_eq!(shown(two.into()), ["[One|Two]"]);
        let mixed = ["• One", "- Two"].map(text);
        assert_eq!(shown(mixed.into()), ["[One]", "- Two"]);
    }
}
