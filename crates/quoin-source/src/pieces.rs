// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Contents lists and page breaks (#199), `#outline()` and `#pagebreak()`,
//! and chapters (#207), `#include "a.typ"`: each a block of its own. A page
//! break that turns the pages after it (#277) is `#set page(flipped: true)`,
//! which starts a page by itself, and `false` turns them upright again.

use serde::Deserialize;
use std::ops::Range;
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{
    Block, BlockKind, Document, EditError, Patch, Restart, escape_markup, is_item, string_literal,
};

/// Which page the words after a page break go on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NextPage {
    #[default]
    Any,
    Odd,
    Even,
}

/// What a contents list lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Listed {
    Headings,
    Figures,
    Tables,
    /// The words marked for the index (#307).
    Index,
    /// The words marked for the glossary, with what they mean.
    Glossary,
}

impl Listed {
    /// The function that makes the list: Typst's own, or one of
    /// [`crate::INDEX_FILE`].
    pub fn function(self) -> &'static str {
        match self {
            Self::Headings | Self::Figures | Self::Tables => "outline",
            Self::Index => "index-list",
            Self::Glossary => "glossary-list",
        }
    }
}

/// The calls that are contents lists.
const LISTS: [&str; 3] = ["outline", "index-list", "glossary-list"];

/// The calls that stand on the page as a picture, a table or a chart.
const FIGURES: [&str; 6] = [
    "figure",
    "image",
    "table",
    "data-table",
    "data-chart",
    "align",
];

/// What makes the headings after it an appendix: letters, from A.
pub const APPENDIX: &str =
    "#set heading(numbering: \"A.1\", supplement: [Appendix])\n#counter(heading).update(0)\n\n";

/// Deepest level of heading a contents list can stop at.
pub const DEEPEST: u8 = 6;

/// A line from one side of the text to the other (#374).
pub(crate) const ACROSS: &str = "#line(length: 100%)";

/// What stands between two scenes of a story (#445).
const STARS: &str = "#align(center)[\\* \\* \\*]";

/// Empty space (#427) as `high` says: a length such as `3em` or `2cm`, or a
/// share such as `1fr` of what the page has left.
fn space(high: &str) -> Result<String, EditError> {
    let digits = high.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let unit = &high[digits.len()..];
    let known = ["em", "cm", "mm", "pt", "in", "fr"].contains(&unit);
    let plain = digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let much: f64 = digits.parse().map_err(|_| EditError::OutOfBounds)?;
    if !known || !plain || !(much > 0.0 && much <= 1000.0) {
        return Err(EditError::OutOfBounds);
    }
    Ok(format!("#v({high})"))
}

/// The arguments the contents dialog sets. No title is Typst's own, in the
/// document's language, and an empty one is none at all. What it lists stays
/// as it is when `of` does not say.
fn contents(
    of: Option<Listed>,
    title: Option<&str>,
    depth: Option<u8>,
) -> Result<Vec<Argument>, EditError> {
    if depth.is_some_and(|d| !(1..=DEEPEST).contains(&d)) {
        return Err(EditError::OutOfBounds);
    }
    let title = title.map(|t| t.split_ascii_whitespace().collect::<Vec<_>>().join(" "));
    let title = title.map(|t| match &t[..] {
        "" => "none".to_owned(),
        _ => format!("[{}]", escape_markup(&t)),
    });
    let mut set = vec![("title", title), ("depth", depth.map(|d| d.to_string()))];
    if let Some(of) = of {
        let kind = |kind| Some(format!("figure.where(kind: {kind})"));
        let target = match of {
            Listed::Headings => None,
            Listed::Figures => kind("image"),
            Listed::Tables => kind("table"),
            Listed::Index | Listed::Glossary => {
                set.truncate(1);
                return Ok(set);
            }
        };
        set.insert(1, ("target", target));
    }
    Ok(set)
}

fn break_to(next: NextPage) -> Vec<Argument> {
    let side = match next {
        NextPage::Any => None,
        NextPage::Odd => Some("\"odd\"".to_owned()),
        NextPage::Even => Some("\"even\"".to_owned()),
    };
    vec![("to", side)]
}

/// An argument's name, and its value or that it has none.
type Argument = (&'static str, Option<String>);

/// `#name(..)` with the arguments that have a value, and then `kept`.
fn call(name: &str, arguments: Vec<Argument>, kept: &[&str]) -> String {
    let set = arguments
        .into_iter()
        .filter_map(|(name, value)| Some(format!("{name}: {}", value?)));
    let all: Vec<String> = set.chain(kept.iter().map(|k| (*k).to_owned())).collect();
    format!("#{name}({})", all.join(", "))
}

/// A block that a patch puts in, and the document with it there.
struct PutIn {
    patch: Patch,
    made: Document,
    /// Where it begins, and which block it is.
    start: usize,
    block: usize,
}

impl Document {
    /// The call that is all there is in `block`.
    pub(crate) fn only_call(&self, block: usize) -> Option<LinkedNode<'_>> {
        let b = self.blocks().get(block)?;
        if b.kind != BlockKind::Paragraph {
            return None;
        }
        let whole = self.source()[b.range.clone()].trim_end();
        let end = b.range.start + whole.trim_end_matches(';').len();
        let call = self
            .tops()
            .find(|n| n.kind() == SyntaxKind::FuncCall && n.range().start == b.range.start + 1)?;
        // Its name may stand behind it.
        let named = |n: &LinkedNode| n.kind() == SyntaxKind::Label && n.range().end == end;
        let gap = call.range().end..end;
        let alone = match self.tops().find(named).map(|n| n.range().start) {
            Some(name) => self.source().get(gap.start..name)?.trim().is_empty(),
            None => gap.is_empty(),
        };
        alone.then_some(call)
    }

    /// Whether another file is all there is in `block`: a chapter.
    pub(crate) fn is_chapter(&self, block: usize) -> bool {
        self.blocks().get(block).is_some_and(|b| {
            let whole = self.source()[b.range.clone()].trim_end();
            let whole = whole.trim_end_matches(';');
            let range = b.range.start + 1..b.range.start + whole.len();
            self.tops().any(|n| {
                n.kind() == SyntaxKind::ModuleInclude
                    && n.range() == range
                    && n.children().any(|c| c.kind() == SyntaxKind::Str)
            })
        })
    }

    /// Whether `block` is a page break, which Typst refuses inside anything.
    pub(crate) fn is_page_break(&self, block: usize) -> bool {
        self.only_call(block)
            .and_then(|call| call.children().next())
            .is_some_and(|callee| callee.leaf_text() == "pagebreak")
            || self.restart(block).is_some()
    }

    /// Whether what follows `block` can only be on another page, which Typst
    /// refuses in a box.
    pub(crate) fn starts_page(&self, block: usize) -> bool {
        self.is_page_break(block) || self.papers_on_pages(block)
    }

    /// Patch to put a contents list at byte `at`, with where the cursor goes.
    pub fn insert_contents(
        &self,
        at: usize,
        of: Option<Listed>,
        title: Option<&str>,
        depth: Option<u8>,
    ) -> Result<(Patch, usize), EditError> {
        let name = of.unwrap_or(Listed::Headings).function();
        self.insert_piece(at, &call(name, contents(of, title, depth)?, &[]))
    }

    /// Patch to put a page break at byte `at`, with where the cursor goes, or
    /// one after which the pages count from the start again. Apply that with
    /// [`Document::apply_locked`].
    pub fn insert_page_break(
        &self,
        at: usize,
        next: NextPage,
        restart: Option<&Restart>,
    ) -> Result<(Patch, usize), EditError> {
        let markup = match restart {
            Some(restart) => restart.write(next)?,
            None => call("pagebreak", break_to(next), &[]),
        };
        self.insert_piece(at, &markup)
    }

    /// Patch to put a break to the next column at byte `at` (#458), with where
    /// the cursor goes.
    pub fn insert_column_break(&self, at: usize) -> Result<(Patch, usize), EditError> {
        self.insert_piece(at, "#colbreak()")
    }

    /// Patch to put a line across the page at byte `at`, or three stars in the
    /// middle of one of their own, with where the cursor goes.
    pub fn insert_line(&self, at: usize, stars: bool) -> Result<(Patch, usize), EditError> {
        self.insert_piece(at, if stars { STARS } else { ACROSS })
    }

    /// Patch to put empty space as high as `high` says at byte `at`, with
    /// where the cursor goes.
    pub fn insert_space(&self, at: usize, high: &str) -> Result<(Patch, usize), EditError> {
        self.insert_piece(at, &space(high)?)
    }

    /// Patch to have the empty space in `block` as high as `high` says.
    pub fn set_space(&self, block: usize, high: &str) -> Result<Patch, EditError> {
        let call = self.only_call(block);
        let call = call.filter(|c| c.children().next().is_some_and(|n| n.leaf_text() == "v"));
        let range = call.ok_or(EditError::WrongKind)?.range();
        Ok(Patch {
            range: range.start - 1..range.end,
            text: space(high)?,
        })
    }

    /// Patch to put the file at `path`, as this one names it, at byte `at`,
    /// with where the cursor goes. The first `appendix` starts the letters.
    pub fn insert_chapter(
        &self,
        at: usize,
        path: &str,
        appendix: bool,
    ) -> Result<(Patch, usize), EditError> {
        let markup = format!("#include {}", string_literal(path));
        let (mut patch, mut caret) = self.insert_piece(at, &markup)?;
        if appendix && !self.appendices_before(at) {
            let start = patch.text.find(&markup).ok_or(EditError::BreaksSyntax)?;
            patch.text.insert_str(start, APPENDIX);
            caret += APPENDIX.len();
            // The appendices there already follow on from this one, so the
            // place where they started is one no more.
            let later = self.letters_from().into_iter().find(|r| r.start >= at);
            if let Some(later) = later {
                let s = self.source();
                let start = s[..later.start].rfind('\n').map_or(0, |i| i + 1);
                let rest = s[start..]
                    .strip_prefix(APPENDIX.trim_end())
                    .filter(|_| patch.range.end <= start)
                    .ok_or(EditError::Locked)?;
                let end = s.len() - rest.trim_start().len();
                patch.text.push_str(&s[patch.range.end..start]);
                patch.range.end = end;
            }
        }
        Ok((patch, caret))
    }

    /// Patch to have the headings of the appendices as they were before
    /// [`Document::start_appendices`].
    pub fn stop_appendices(&self) -> Result<Patch, EditError> {
        let s = self.source();
        let mut blocks = self.blocks().iter();
        let start = blocks.find(|b| s[b.range.clone()].trim_end() == APPENDIX.trim_end());
        let start = start.ok_or(EditError::Locked)?.range.start;
        let rest = &s[start + APPENDIX.trim_end().len()..];
        let end = s.len() - rest.trim_start_matches(['\n', '\r']).len();
        Ok(Patch {
            range: start..end,
            text: String::new(),
        })
    }

    /// Patch to have the headings from byte `at` on lettered as appendices
    /// (#491). The heading at `at` is the first of them, or a new one that
    /// says `title`, after what is there. Answers what to select: those
    /// words, or nothing at where the cursor is.
    pub fn start_appendices(
        &self,
        at: usize,
        title: &str,
    ) -> Result<(Patch, Range<usize>), EditError> {
        if !self.letters_from().is_empty() {
            return Err(EditError::LetteredAlready);
        }
        let s = self.source();
        let here = |b: &&Block| b.range.start <= at && at <= b.range.end;
        let on = self.blocks().iter().filter(here);
        let first = |b: &&Block| b.kind == BlockKind::Heading(1);
        let (patch, words) = match on.clone().find(first) {
            Some(heading) => {
                let start = s[..heading.range.start].rfind('\n').map_or(0, |i| i + 1);
                let patch = Patch {
                    range: start..start,
                    text: APPENDIX.into(),
                };
                (patch, at + APPENDIX.len()..at + APPENDIX.len())
            }
            None => {
                // Not between the words of a paragraph.
                let mut on = on.filter(|b| b.kind != BlockKind::Break && b.range.start < at);
                let at = on.next().map_or(at, |b| b.range.end);
                let title = escape_markup(title);
                let markup = format!("{APPENDIX}= {title}");
                let patch = self.insert_block(at, &markup)?;
                let there = patch.text.find(&markup).ok_or(EditError::BreaksSyntax)?;
                let end = patch.range.start + there + markup.len();
                (patch, end - title.len()..end)
            }
        };
        let mut made = s.to_string();
        made.replace_range(patch.range.clone(), &patch.text);
        let made = Self::open(made, self.config.clone());
        // In a box or a list they would be lettered no further than its end.
        let holds = |b: &&Block| b.range.start <= words.start && words.end <= b.range.end;
        let starts = made.blocks().iter().filter(first).any(|b| holds(&b));
        match starts && made.appendices_before(words.start) {
            true => Ok((patch, words)),
            false => Err(EditError::NotHere),
        }
    }

    /// Patch to change what is listed, the title and depth of the contents list in `block`.
    pub fn set_contents(
        &self,
        block: usize,
        of: Option<Listed>,
        title: Option<&str>,
        depth: Option<u8>,
    ) -> Result<Patch, EditError> {
        let there = self
            .only_call(block)
            .and_then(|c| Some(c.children().next()?.leaf_text().to_string()));
        let name = there
            .as_deref()
            .and_then(|n| LISTS.iter().find(|l| **l == n));
        let name = *name.ok_or(EditError::WrongKind)?;
        // An index stays one: it is another file's, with settings of its own.
        if of.is_some_and(|of| of.function() != name) {
            return Err(EditError::WrongKind);
        }
        let mut arguments = contents(of, title, depth)?;
        if name != "outline" {
            arguments.truncate(1);
        }
        self.set_piece(block, name, arguments)
    }

    /// Patch to say which page the words after the page break in `block` go
    /// on, that the pages count from the start again there, or that they lie
    /// on their side or stand upright from there on. Those start on the next
    /// page, whichever it is, and count on. Apply it with
    /// [`Document::apply_locked`]: a set rule is locked in the visual editor.
    pub fn set_page_break(
        &self,
        block: usize,
        next: NextPage,
        side: Option<bool>,
        restart: Option<&Restart>,
    ) -> Result<Patch, EditError> {
        let turned = self.turn(block).is_some() || self.restart(block).is_some();
        if side.is_none() && restart.is_none() && !turned {
            return self.set_piece(block, "pagebreak", break_to(next));
        }
        if !turned && !self.is_page_break(block) {
            return Err(EditError::WrongKind);
        }
        let start = self.blocks()[block].range.start;
        let whole = self.source()[self.blocks()[block].range.clone()].trim_end();
        Ok(Patch {
            range: start..start + whole.len(),
            text: match side {
                Some(side) => format!("#set page(flipped: {side})"),
                None => match restart {
                    Some(restart) => restart.write(next)?,
                    None => call("pagebreak", break_to(next), &[]),
                },
            },
        })
    }

    /// Whether the pages from `block` on lie on their side, where turning
    /// them is all that it does and it is not a setting of the whole document.
    pub(crate) fn turn(&self, block: usize) -> Option<bool> {
        let b = self.blocks().get(block)?;
        let whole = self.source()[b.range.clone()].trim_end();
        let whole = b.range.start..b.range.start + whole.trim_end_matches(';').len();
        self.turned_at(&whole)
    }

    /// The page breaks in `range` that turn the pages after them, with
    /// whether those are on their side.
    pub(crate) fn turns_on(&self, range: &Range<usize>) -> Vec<(Range<usize>, bool)> {
        let on = |b: &Range<usize>| b.start < range.end && range.start < b.end;
        let all = self.blocks().iter().enumerate();
        all.filter(|(_, b)| b.kind == BlockKind::Locked && on(&b.range))
            .filter_map(|(i, b)| Some((b.range.clone(), self.turn(i)?)))
            .collect()
    }

    /// Patch to take out the contents list, page or column break, line, space, chapter,
    /// picture, table or chart in `block`, with where the cursor goes. A chapter's
    /// file stays.
    pub fn remove_piece(&self, block: usize) -> Result<(Patch, usize), EditError> {
        let callee = self.only_call(block).and_then(|c| c.children().next());
        let is_piece = self.turn(block).is_some()
            || self.restart(block).is_some()
            || callee.is_some_and(|c| {
                let name = &c.leaf_text()[..];
                ["pagebreak", "colbreak", "line", "v"].contains(&name)
                    || LISTS.contains(&name)
                    || FIGURES.contains(&name)
            });
        if !is_piece && !self.is_chapter(block) && !self.has_papers(block) {
            return Err(EditError::WrongKind);
        }
        let s = self.source();
        let range = self.blocks()[block].range.clone();
        let (start, end) = (range.start, range.start + s[range.clone()].trim_end().len());
        let rest = &s[end..];
        let gap = rest.len() - rest.trim_start().len();
        let mut lines = rest[..gap].match_indices('\n').map(|(i, _)| i + 1);
        let take = |range, text: &str| {
            let text = text.to_owned();
            Ok((Patch { range, text }, start))
        };
        // The empty line that kept it apart from what follows goes too.
        if let Some(second) = lines.nth(1) {
            return take(start..end + second, "");
        }
        if gap < rest.len() {
            return take(start..end + gap, "");
        }
        let above = s[..start].trim_end().len();
        let words_above = self.blocks()[..block]
            .iter()
            .any(|b| b.kind.is_owned() && !matches!(b.kind, BlockKind::Break | BlockKind::Comment));
        if words_above {
            return Ok((
                Patch {
                    range: above..end,
                    text: String::new(),
                },
                above,
            ));
        }
        // Only settings are left, and a line to write on under them.
        take(start..s.len(), if above == 0 { "" } else { "\n" })
    }

    /// Patch to put `markup` in the paragraph at `at` where that is in or at
    /// the edge of bold or other marked words, which close before it and open
    /// again after it, as they do for Enter.
    fn split_around(&self, at: usize, markup: &str) -> Result<Option<Patch>, EditError> {
        let block = self.block_at(at.saturating_sub(1)).map(|(_, b)| b);
        let block = match self.blocks().iter().find(|b| b.range.start == at) {
            Some(starts) => Some(starts),
            None => block,
        };
        let Some(block) = block.filter(|b| b.kind == BlockKind::Paragraph) else {
            return Ok(None);
        };
        let (to, closes, opens) = self.split_markup(at, None);
        if closes.is_empty() {
            return match to == at {
                true => Ok(None),
                false => self.insert_block(to, markup).map(Some),
            };
        }
        let s = self.source();
        let start = s[block.range.start..to].trim_end_matches(' ').len() + block.range.start;
        let end = to + s[to..].len() - s[to..].trim_start_matches(' ').len();
        Ok(Some(Patch {
            range: start..end,
            text: format!("{closes}\n\n{markup}\n\n{opens}"),
        }))
    }

    /// `markup` as a block, with where the writing goes on: at the words it
    /// was put in front of, or in an empty paragraph made after it. Anywhere
    /// else the next words typed would join a heading or paragraph that has
    /// nothing to do with them (#217).
    pub(crate) fn insert_piece(
        &self,
        at: usize,
        markup: &str,
    ) -> Result<(Patch, usize), EditError> {
        let at = self.past_label(at);
        let split = match self.before_heading(at, markup) {
            Some(before) => Some(before),
            None if self.empty_dressed(at).is_some() => None,
            None => self.split_around(at, markup)?,
        };
        let split = split.and_then(|patch| self.put_in(patch));
        let put = match split {
            Some(split) => split,
            None => self
                .put_in(self.insert_block(at, markup)?)
                .ok_or(EditError::BreaksSyntax)?,
        };
        let inside = |s: &crate::Slot| s.declared && !s.main && s.content.contains(&put.start);
        if put.made.starts_page(put.block) && put.made.slots().iter().any(inside) {
            return Err(EditError::PageBreakInSlot);
        }
        self.go_on(at, put)
    }

    /// `patch`, which puts a figure in at `at`, with where the writing goes
    /// on after it, as for a page break. One that stands among other things
    /// is left as it is.
    pub fn insert_and_go_on(&self, at: usize, patch: Patch) -> Result<(Patch, usize), EditError> {
        match self.put_in(patch.clone()) {
            Some(put) => self.go_on(at, put),
            None => {
                let end = patch.text.trim_end_matches('\n').len();
                Ok((patch.clone(), patch.range.start + end))
            }
        }
    }

    /// `patch`, which puts a table in at `at`, with an empty line under it
    /// where nothing that can be written in is there already (#365).
    pub fn insert_with_room(&self, at: usize, patch: Patch) -> Result<Patch, EditError> {
        let Some(put) = self.put_in(patch.clone()) else {
            return Ok(patch);
        };
        let blocks = put.made.blocks();
        let next = (put.block + 1..blocks.len()).find(|b| blocks[*b].kind != BlockKind::Break);
        // The next slot's marker is a paragraph too, and not one to write in.
        if next.is_some_and(|b| {
            blocks[b].kind == BlockKind::Paragraph && put.made.slot_marker(b).is_none()
        }) {
            return Ok(patch);
        }
        self.go_on(at, put).map(|(patch, _)| patch)
    }

    /// `patch`, which puts blocks in at `at` that end at `end`, and where the
    /// writing goes on: under them when the last is a figure or the like, in
    /// what stands there already if there is something.
    pub(crate) fn go_on_under(
        &self,
        patch: Patch,
        end: usize,
    ) -> Result<(Patch, usize), EditError> {
        let mut made = self.source().to_string();
        made.replace_range(patch.range.clone(), &patch.text);
        let made = Document::open(made, self.config.clone());
        let last = |b: &crate::Block| b.range.start < end && end <= b.range.end;
        match made.blocks().iter().position(last) {
            Some(block) if made.only_call(block).is_some() => {
                let start = made.blocks()[block].range.start;
                self.go_on(
                    self.source().len(),
                    PutIn {
                        patch,
                        made,
                        start,
                        block,
                    },
                )
            }
            _ => Ok((patch, end)),
        }
    }

    /// The document with `patch` made, which puts one block in.
    fn put_in(&self, patch: Patch) -> Option<PutIn> {
        let s = self.source();
        let (before, after) = (&s[..patch.range.start], &s[patch.range.end..]);
        let made = format!("{before}{}{after}", patch.text);
        let made = Document::open(made, self.config.clone());
        let start = patch.range.start + patch.text.find(['#', '`'])?;
        let block = made.blocks().iter().position(|b| b.range.start == start)?;
        let one = made.only_call(block).is_some()
            || made.is_chapter(block)
            || made.is_code(block)
            || made.has_papers(block)
            || made.restart(block).is_some();
        one.then_some(PutIn {
            patch,
            made,
            start,
            block,
        })
    }

    fn go_on(&self, at: usize, put: PutIn) -> Result<(Patch, usize), EditError> {
        let PutIn {
            mut patch,
            made,
            start,
            block: piece,
        } = put;
        // One empty line apart: a second is a paragraph to write in.
        let end = made.blocks()[piece].range.end;
        let rest = &made.source()[start + made.source()[start..end].trim_end().len()..];
        let gap = &rest[..rest.len() - rest.trim_start().len()];
        let next = piece + 2;
        if let Some(b) = made
            .blocks()
            .get(next)
            .filter(|b| gap.matches('\n').count() <= 2 && self.was_ahead(at, &patch, b.range.start))
        {
            let words = &made.source()[b.range.clone()];
            if b.kind == BlockKind::Paragraph && made.only_call(next).is_none() {
                return Ok((patch, b.range.start));
            }
            if matches!(b.kind, BlockKind::Heading { .. }) || is_item(&b.kind) {
                // After the marker, which is not words.
                let marker = words.find([' ', '\t']).unwrap_or(0);
                let space = words[marker..].len() - words[marker..].trim_start().len();
                return Ok((patch, b.range.start + marker + space));
            }
        }
        let (room, caret) = made.start_after(piece)?;
        let at = room.range.start - patch.range.start;
        if let Some(more) = at.checked_sub(patch.text.len()) {
            // Under lines that were there already.
            let end = patch.range.end + more;
            patch.text.push_str(&self.source()[patch.range.end..end]);
            patch.range.end = end;
        }
        patch.text.insert_str(at, &room.text);
        Ok((patch, caret))
    }

    /// Patch to put `markup` in front of the heading whose first word is at
    /// `at`: from there, the heading is what it moves on.
    fn before_heading(&self, at: usize, markup: &str) -> Option<Patch> {
        let s = self.source();
        let heading = self.blocks().iter().find(|b| {
            matches!(b.kind, BlockKind::Heading { .. })
                && b.range.start < at
                && at < b.range.end
                && s[b.range.start..at].trim_end().chars().all(|c| c == '=')
        })?;
        let start = heading.range.start;
        let above = s[..start].trim_end_matches([' ', '\t', '\r', '\n']).len();
        let gap = if above == 0 || s[above..start].matches('\n').count() > 1 {
            ""
        } else {
            "\n"
        };
        Some(Patch {
            range: start..start,
            text: format!("{gap}{markup}\n\n"),
        })
    }

    /// Whether the block that starts at `start` once `patch` is made holds
    /// the words that came after the cursor at `at` in its own block.
    fn was_ahead(&self, at: usize, patch: &Patch, start: usize) -> bool {
        let Some(after) = start.checked_sub(patch.range.start + patch.text.len()) else {
            return true;
        };
        let was = patch.range.end + after;
        self.blocks().iter().any(|b| {
            let words = self.source()[b.range.clone()].trim_end().len();
            b.range.start <= at && b.range.start <= was && was < b.range.start + words
        })
    }

    fn set_piece(
        &self,
        block: usize,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Patch, EditError> {
        let node = self.only_call(block).ok_or(EditError::WrongKind)?;
        let mut parts = node.children();
        if parts.next().is_none_or(|c| c.leaf_text() != name) {
            return Err(EditError::WrongKind);
        }
        let args = parts.next().ok_or(EditError::WrongKind)?;
        let mut kept = Vec::new();
        for arg in args.children() {
            match arg.kind() {
                SyntaxKind::Named => {
                    let named = arg.children().next().map(|n| n.leaf_text().to_string());
                    if !arguments.iter().any(|(n, _)| named.as_deref() == Some(*n)) {
                        kept.push(&self.source()[arg.range()]);
                    }
                }
                SyntaxKind::LeftParen
                | SyntaxKind::RightParen
                | SyntaxKind::Comma
                | SyntaxKind::Space => {}
                // A comment, or something these do not take.
                _ => return Err(EditError::Locked),
            }
        }
        Ok(Patch {
            range: node.range().start - 1..node.range().end,
            text: call(name, arguments, &kept),
        })
    }
}
