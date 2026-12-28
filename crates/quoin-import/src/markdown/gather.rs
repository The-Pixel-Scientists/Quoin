// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts together what Markdown reads as blocks beside each other: what is
//! between a pair of `:::`, and a table with its caption.

use super::attributes::Attributes;
use super::lines::Sign;
use super::marks::is_numbered;
use crate::boxes;
use crate::model::{Block, Inline, Mark, plain};
use crate::works::{FILE, Works};

/// `blocks` with those together. `top` is for those that are in nothing
/// else, where the page can change.
pub(super) fn gather(
    blocks: Vec<Block>,
    divs: &[Attributes],
    top: bool,
    works: &mut Works,
) -> Vec<Block> {
    let mut open: Vec<(Attributes, Vec<Block>)> = Vec::new();
    let mut out = Vec::new();
    let close = |open: &mut Vec<_>, out: &mut Vec<Block>, works: &mut Works| {
        let Some((said, inner)) = open.pop() else {
            return;
        };
        let top = top && open.is_empty();
        let into = last_of(open, out);
        into.extend(together(&said, inner, top, works));
    };
    for block in blocks {
        match sign(&block) {
            Some(Sign::Open(n)) => {
                let said = divs.get(n).cloned().unwrap_or_default();
                open.push((said, Vec::new()));
            }
            Some(Sign::Close) => close(&mut open, &mut out, works),
            Some(Sign::PageBreak) if top && open.is_empty() => out.push(Block::PageBreak),
            Some(Sign::PageBreak) => {}
            None => add(block, last_of(&mut open, &mut out)),
        }
    }
    while !open.is_empty() {
        close(&mut open, &mut out, works);
    }
    out
}

/// Where the next block goes: in what was opened last.
fn last_of<'a>(
    open: &'a mut [(Attributes, Vec<Block>)],
    out: &'a mut Vec<Block>,
) -> &'a mut Vec<Block> {
    match open.last_mut() {
        Some((_, inner)) => inner,
        None => out,
    }
}

fn sign(block: &Block) -> Option<Sign> {
    let Block::Paragraph(runs) = block else {
        return None;
    };
    let [Inline::Text(t)] = &runs[..] else {
        return None;
    };
    Sign::read(t)
}

/// Adds `block`, or makes one figure of a table and the caption beside it.
fn add(mut block: Block, out: &mut Vec<Block>) {
    let figure = |table: Block, (words, label): (Vec<Inline>, Option<String>)| Block::Figure {
        content: Box::new(table),
        caption: Some(words),
        label,
        kind: None,
        across: false,
    };
    let last = out.last_mut();
    match (last, &mut block) {
        (Some(last @ Block::Table(_)), Block::Paragraph(runs)) => {
            if let Some(said) = caption(runs) {
                let table = std::mem::replace(last, Block::Rule);
                *last = figure(table, said);
                return;
            }
        }
        (Some(Block::Paragraph(runs)), Block::Table(_)) => {
            if let Some(said) = caption(runs) {
                out.pop();
                block = figure(block, said);
            }
        }
        _ => {}
    }
    out.push(block);
}

/// The words and the name in `: Boats by month {#tbl-boats}`, which are then
/// taken from `runs`.
fn caption(runs: &mut Vec<Inline>) -> Option<(Vec<Inline>, Option<String>)> {
    let Some(Inline::Text(first)) = runs.first_mut() else {
        return None;
    };
    let words = ["Table: ", "table: ", ": "]
        .iter()
        .find_map(|sign| first.strip_prefix(sign))?;
    // Bookdown puts the name first.
    let (own, words) = match words.strip_prefix("(#").and_then(|w| w.split_once(')')) {
        Some((name, words)) => (Some(name.to_string()), words),
        None => (None, words),
    };
    *first = words.trim_start().to_string();
    let mut runs = std::mem::take(runs);
    let said = Attributes::off_the_end(&mut runs);
    Some((runs, said.id.or(own)))
}

/// What the blocks between a pair of `:::` become.
fn together(said: &Attributes, mut inner: Vec<Block>, top: bool, works: &mut Works) -> Vec<Block> {
    // Shown only on the web, or not at all.
    let web = said
        .get("when-format")
        .is_some_and(|f| f.starts_with("html") || f == "revealjs");
    if (said.has("content-visible") && web)
        || (said.has("content-hidden") && !web && said.get("unless-format").is_none())
    {
        return Vec::new();
    }
    if said.id.as_deref() == Some("refs") {
        if top && !works.is_empty() {
            works.printed = true;
            inner.push(Block::Bibliography {
                path: FILE.into(),
                style: String::new(),
                titled: false,
                full: false,
            });
        }
        return inner;
    }
    if top && said.has("landscape") {
        inner.insert(0, Block::Turn(true));
        inner.push(Block::Turn(false));
        return inner;
    }
    if let Some(kind) = callout(said) {
        // Quarto takes its title from a heading in it.
        let title = match (said.get("title"), inner.first()) {
            (Some(title), _) => vec![Inline::Text(title.into())],
            (None, Some(Block::Heading { .. })) => match inner.remove(0) {
                Block::Heading { body, .. } => body,
                _ => Vec::new(),
            },
            _ => vec![Inline::Text(capital(kind))],
        };
        inner.insert(
            0,
            Block::Paragraph(vec![Inline::Marked(Mark::Strong, title)]),
        );
        return vec![Block::Boxed(boxes::callout(kind).into(), inner)];
    }
    if let Some(id) = said.id.as_ref().filter(|id| is_numbered(id)) {
        return figure(id, inner);
    }
    inner
}

/// The kind of box this is, if it is one.
fn callout(said: &Attributes) -> Option<&str> {
    let kinds = [
        "note",
        "tip",
        "important",
        "warning",
        "caution",
        "danger",
        "info",
    ];
    said.classes.iter().find_map(|class| {
        let kind = class.strip_prefix("callout-").unwrap_or(class);
        kinds.contains(&kind).then_some(kind)
    })
}

pub(super) fn capital(word: &str) -> String {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// A picture, a table or the like named `id`, whose last paragraph is the
/// caption.
fn figure(id: &str, mut inner: Vec<Block>) -> Vec<Block> {
    let caption = match inner.last() {
        Some(Block::Paragraph(runs)) if inner.len() > 1 && !plain(runs).trim().is_empty() => {
            match inner.pop() {
                Some(Block::Paragraph(runs)) => Some(runs),
                _ => None,
            }
        }
        _ => None,
    };
    if let [one] = &mut inner[..] {
        match one {
            Block::Figure {
                caption: own,
                label,
                ..
            } => {
                *label = Some(id.into());
                if caption.is_some() {
                    *own = caption;
                }
                return inner;
            }
            Block::Picture(_) | Block::Table(_) | Block::Code { .. } => {
                let content = Box::new(std::mem::replace(one, Block::Rule));
                return vec![Block::Figure {
                    content,
                    caption: Some(caption.unwrap_or_default()),
                    label: Some(id.into()),
                    kind: None,
                    across: false,
                }];
            }
            _ => {}
        }
    }
    // Several pictures under one caption keep their own.
    let free = inner.iter_mut().rev().find_map(|b| match b {
        Block::Figure { label, .. } if label.is_none() => Some(label),
        _ => None,
    });
    if let Some(label) = free {
        *label = Some(id.into());
    }
    inner.extend(caption.map(Block::Paragraph));
    inner
}
