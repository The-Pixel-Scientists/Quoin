// SPDX-License-Identifier: AGPL-3.0-or-later
//! A caption for a picture, table or chart that has none, and one taken off
//! again (issue #372).
//!
//! What has a caption is a figure, which Typst numbers. One without a caption
//! has no number, or the next one would be Figure 2 with no Figure 1.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::beside::{Row, caption_end, moved_in, moved_out};
use crate::pictures::{arguments, call_of, find};
use crate::wide::{UNCOUNTED, without};
use crate::{Document, EditError, Patch, callee_name};

/// What can have a caption.
const CALLS: [&str; 5] = ["image", "table", "data-table", "data-chart", "grid"];

fn callee(call: &LinkedNode) -> Option<String> {
    callee_name(call.children().next()?.get())
}

/// Whether `call` is all there is in its place in a row of pictures, but for
/// its name.
fn alone_in_row(call: &LinkedNode) -> bool {
    let Some(body) = call.parent().filter(|p| p.kind() == SyntaxKind::Markup) else {
        return false;
    };
    let in_row = body
        .parent()
        .filter(|p| p.kind() == SyntaxKind::ContentBlock)
        .and_then(|p| p.parent()?.parent())
        .and_then(|p| callee_name(p.children().next()?.get()))
        .is_some_and(|callee| callee == "grid");
    let mut kinds = body.children().map(|n| n.kind());
    in_row
        && kinds.all(|k| {
            k.is_trivia()
                || matches!(
                    k,
                    SyntaxKind::Hash | SyntaxKind::FuncCall | SyntaxKind::Label
                )
        })
}

/// Whether `call` is among the words of a list's item, where a figure ends the
/// paragraph as a picture does.
fn in_item(call: &LinkedNode) -> bool {
    let body = call.parent().filter(|p| p.kind() == SyntaxKind::Markup);
    body.and_then(|body| body.parent())
        .is_some_and(|item| crate::item_kind(item.get()).is_some())
}

/// The space between the arguments of `call`: a new line where each is on
/// one of its own.
fn gap<'a>(call: &LinkedNode, source: &'a str) -> &'a str {
    let args = call.children().find(|n| n.kind() == SyntaxKind::Args);
    let space = args.and_then(|a| a.children().nth(1));
    match space.map(|n| &source[n.range()]) {
        Some(space) if space.contains('\n') && space.trim().is_empty() => space,
        _ => " ",
    }
}

impl Document {
    /// The picture, table or chart whose call is at `call`.
    fn captionable<'a>(
        &self,
        root: &LinkedNode<'a>,
        call: &Range<usize>,
    ) -> Result<LinkedNode<'a>, EditError> {
        self.owned_block_for(call)?;
        find(root, call, &CALLS).ok_or(EditError::WrongKind)
    }

    /// Patch that gives the picture, table or chart whose call is at `call` a
    /// caption with no words yet, and where those go.
    pub fn add_caption(&self, call: Range<usize>) -> Result<(Patch, usize), EditError> {
        const EMPTY: &str = "caption: []";
        let root = LinkedNode::new(self.syntax());
        let inner = self.captionable(&root, &call)?;
        // What has it stand at a side, where a figure is in the middle.
        let held = call_of(&inner, "align").unwrap_or_else(|| inner.clone());
        let s = self.source();
        let Some(figure) = call_of(&held, "figure") else {
            if callee(&inner).as_deref() == Some("grid") {
                // The pictures in it have captions of their own.
                return Err(EditError::WrongKind);
            }
            let row = alone_in_row(&held);
            if !row && !in_item(&held) {
                self.alone(&held)?;
            }
            let body = moved_out(&s[inner.range()]);
            let made = format!("figure(\n  {},\n  {EMPTY},\n)", moved_in(&body));
            let text = if row { moved_in(&made) } else { made };
            let range = held.range();
            let caret = text.rfind(EMPTY).map_or(0, |at| at + EMPTY.len() - 1);
            return Ok((
                Patch {
                    text,
                    range: range.clone(),
                },
                range.start + caret,
            ));
        };
        let args = arguments(&figure);
        let named = |name: &str| args.iter().position(|(n, _)| n.as_deref() == Some(name));
        if named("caption").is_some() {
            return Err(EditError::WrongKind);
        }
        let range = figure.range();
        let mut text = s[range.clone()].to_string();
        let mut gone = Vec::new();
        if let Some(i) = named("numbering").filter(|i| &s[args[*i].1.range()] == UNCOUNTED) {
            let old = args[i].1.range();
            if old.start > held.range().start {
                // The caption takes its place.
                let caret = old.start + EMPTY.len() - 1;
                let text = EMPTY.to_string();
                return Ok((Patch { range: old, text }, caret));
            }
            gone = without(&args[i].1, false);
        }
        // Right after what it is the caption of, once the rest is gone.
        gone.sort_by_key(|r| r.start);
        for old in gone.iter().rev() {
            text.replace_range(old.start - range.start..old.end - range.start, "");
        }
        let at = held.range().end - range.start;
        let shorter: usize = gone.iter().map(|r| r.len()).sum();
        let added = format!(",{}{EMPTY}", gap(&figure, s));
        text.insert_str(at - shorter, &added);
        let caret = range.start + at - shorter + added.len() - 1;
        Ok((Patch { range, text }, caret))
    }

    /// Patch that takes the caption off the picture, table or chart whose
    /// call is at `call`. It stays where it is, with no number.
    pub fn take_caption(&self, call: Range<usize>) -> Result<Patch, EditError> {
        let root = LinkedNode::new(self.syntax());
        let inner = self.captionable(&root, &call)?;
        let held = call_of(&inner, "align").unwrap_or(inner);
        let figure = call_of(&held, "figure").ok_or(EditError::WrongKind)?;
        let s = self.source();
        let args = arguments(&figure);
        let named = |name: &str| args.iter().find(|(n, _)| n.as_deref() == Some(name));
        let (_, caption) = named("caption").ok_or(EditError::WrongKind)?;
        if self.has_comment(&caption.range()) {
            return Err(EditError::Locked);
        }
        // Typst refuses a reference to what has no number.
        let after = figure.next_sibling();
        let label = after.filter(|n| n.kind() == SyntaxKind::Label);
        if label.is_some_and(|l| self.is_pointed_at(&s[l.range()])) {
            return Err(EditError::Referred);
        }
        // Where it is numbered in some other way, that goes too.
        let mut text = s[figure.range()].to_string();
        let start = figure.range().start;
        let mut changes = vec![(caption.range(), UNCOUNTED)];
        if let Some((_, old)) = named("numbering") {
            let is_last = args.last().is_some_and(|(_, a)| a.range() == old.range());
            changes.extend(without(old, is_last).into_iter().map(|r| (r, "")));
        }
        changes.sort_by_key(|(at, _)| at.start);
        for (at, with) in changes.into_iter().rev() {
            text.replace_range(at.start - start..at.end - start, with);
        }
        Ok(Patch {
            range: figure.range(),
            text,
        })
    }
    /// Whether something in this file refers to `label`, such as `<low>`.
    fn is_pointed_at(&self, label: &str) -> bool {
        let s = self.source();
        let short = format!("@{}", label.trim_matches(['<', '>']));
        s.contains(&short) || s.matches(label).count() > 1
    }

    /// Patch that has the pictures side by side in `block` share one caption,
    /// or gives each its own again, and where that caption ends (issue #373).
    /// Apply it with [`Document::apply_locked`].
    pub fn one_caption(&self, block: usize, on: bool) -> Result<(Patch, Option<usize>), EditError> {
        let s = self.source();
        let whole = &self
            .blocks()
            .get(block)
            .ok_or(EditError::OutOfBounds)?
            .range;
        let range = whole.start..whole.start + s[whole.clone()].trim_end().len();
        if self.has_comment(&range) {
            return Err(EditError::Locked);
        }
        let text = if on {
            self.shared(self.pictures_of(block).ok_or(EditError::WrongKind)?)?
        } else {
            self.shared_out(&range)?
        };
        // In its own caption, or in that of the first one.
        let first = text.find("[#figure(").filter(|_| !on);
        let caret = caption_end(&text, first.map_or(0, |at| at + 1));
        let caret = caret.map(|at| range.start + at);
        Ok((Patch { range, text }, caret))
    }

    /// The pictures of `row` in one figure.
    fn shared(&self, row: Row) -> Result<String, EditError> {
        if row.parts.len() < 2 {
            return Err(EditError::WrongKind);
        }
        let mut captions = Vec::new();
        let mut name = row.name.clone();
        let mut pointed = !name.is_empty() && self.is_pointed_at(name.trim());
        let mut parts = Vec::new();
        for part in &row.parts {
            let doc = Document::open(part.as_str(), self.config.clone());
            let uses = doc.picture_uses();
            let picture = uses.first().ok_or(EditError::WrongKind)?;
            parts.push(format!("#{}", &part[picture.range.clone()]));
            let root = LinkedNode::new(doc.syntax());
            let figure = root.children().find(|n| n.kind() == SyntaxKind::FuncCall);
            let figure = figure.ok_or(EditError::WrongKind)?;
            captions.push(caption_of(&figure, part).unwrap_or_default());
            let label = figure.next_sibling().map(|n| part[n.range()].to_string());
            if let Some(label) = label.filter(|l| l.starts_with('<')) {
                // All of them have one number, which one name can stand for.
                let this = self.is_pointed_at(&label);
                if this && pointed {
                    return Err(EditError::Referred);
                }
                if name.is_empty() || this {
                    name = format!(" {label}");
                }
                pointed |= this;
            }
        }
        let caption = match captions.iter().filter(|c| !c.is_empty()).count() {
            0 | 1 => captions.concat(),
            _ => lettered(&captions),
        };
        let row = Row {
            parts,
            name: String::new(),
            ..row
        };
        let (grid, _) = row.written();
        let grid = moved_in(grid.trim_start_matches('#'));
        Ok(format!(
            "#figure(\n  {grid},\n  caption: [{caption}],\n){name}"
        ))
    }

    /// The pictures of the one figure at `range`, each on its own in a row.
    fn shared_out(&self, range: &Range<usize>) -> Result<String, EditError> {
        let s = self.source();
        let root = LinkedNode::new(self.syntax());
        let call = root
            .children()
            .find(|n| n.kind() == SyntaxKind::FuncCall && range.contains(&n.offset()))
            .filter(|n| callee(n).as_deref() == Some("figure"))
            .ok_or(EditError::WrongKind)?;
        let args = arguments(&call);
        let body = args.iter().find(|(name, _)| name.is_none());
        let row = body.and_then(|(_, grid)| self.row_of(grid));
        let mut row = row.ok_or(EditError::WrongKind)?;
        // What is in the figure is two spaces further in.
        for part in &mut row.parts {
            *part = moved_out(part);
        }
        let caption = caption_of(&call, s).unwrap_or_default();
        let each = unlettered(&caption, row.parts.len()).unwrap_or_else(|| vec![caption]);
        let label = call
            .next_sibling()
            .filter(|n| n.kind() == SyntaxKind::Label);
        for (i, caption) in each.iter().enumerate() {
            let name = label
                .as_ref()
                .filter(|_| i == 0)
                .map_or(String::new(), |l| format!(" {}", &s[l.range()]));
            let picture = row.parts[i].trim_start_matches('#');
            row.parts[i] = format!(
                "#figure(\n  {},\n  caption: [{caption}],\n){name}",
                moved_in(picture)
            );
        }
        Ok(row.written().0)
    }
}

/// The words of `figure`'s caption, as written in `source`.
fn caption_of(figure: &LinkedNode, source: &str) -> Option<String> {
    let args = arguments(figure);
    let (_, caption) = args
        .iter()
        .find(|(name, _)| name.as_deref() == Some("caption"))?;
    let words = caption.children().next_back()?;
    let words = &source[words.range()];
    let words = words.strip_prefix('[')?.strip_suffix(']')?;
    Some(words.trim().to_string())
}

/// What stands before each part of a caption: `(a)`.
fn letter(i: usize) -> String {
    let letter = u8::try_from(i).map_or('?', |i| char::from(b'a' + i.min(25)));
    format!("({letter}) ")
}

/// The captions of several pictures as one: `(a) Low, (b) High`.
fn lettered(captions: &[String]) -> String {
    let mut out = String::new();
    for (i, caption) in captions.iter().enumerate() {
        if i > 0 {
            let ended = out.ends_with(['.', ';', ':', '?', '!', ',']);
            out.push_str(if ended { " " } else { ", " });
        }
        out.push_str(&letter(i));
        out.push_str(caption);
    }
    out.trim_end().to_string()
}

/// The captions in one with `count` letters in it, and nothing before them.
fn unlettered(caption: &str, count: usize) -> Option<Vec<String>> {
    let mut rest = caption.strip_prefix(&letter(0))?;
    let mut out = Vec::new();
    for i in 1..count {
        let (words, after) = rest.split_once(&letter(i))?;
        out.push(words.trim_end().trim_end_matches(',').to_string());
        rest = after;
    }
    out.push(rest.to_string());
    Some(out)
}
