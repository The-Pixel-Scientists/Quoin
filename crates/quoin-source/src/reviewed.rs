// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Word copy that comes home with changes and comments (issue #278):
//! finding each in the document it was made from.
//!
//! Word keeps none of Quoin's own marks, so a paragraph is found by its
//! words: first those that read just the same, in order, then those most
//! alike between them. Inside a paragraph the words Word started from are
//! compared with the document's, and a change is offered only where the two
//! still agree. Everything else is given with the reason it has no place, so
//! that nothing goes missing in silence.

use std::cmp::Ordering;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffOp, capture_diff_slices};
use typst_syntax::SyntaxKind;

use crate::reading::{Cell, cells};
use crate::table::TableChange;
use crate::{
    Arg, BlockKind, BlockKindView, BlockView, Did, Document, EditError, Inline, Patch, escape_text,
};

/// Stands for a picture, an equation or a footnote's number, which are not
/// words.
pub const THING: char = '\u{fffc}';

/// Starts the line that a comment gets on its way out to Word when its words
/// are nowhere in the file. The words follow, in quotation marks.
pub const NOT_HERE: &str = "On words that are not in this file: ";

/// A Word file as someone sent it back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reviewed {
    pub paragraphs: Vec<Paragraph>,
    /// Where the words of each comment start and end, by paragraph and by
    /// character of what it read before the changes.
    pub comments: Vec<Option<(Spot, Spot)>>,
}

pub type Spot = (usize, usize);

/// A paragraph of the file as it was before the changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub pieces: Vec<Written>,
    /// What it is, and for each line break in its added pieces what the
    /// paragraph after that is.
    pub kinds: Vec<LineKind>,
    /// Starts with a name and a number that the document does not hold.
    pub caption: bool,
    /// Who took out the end of it, so that it runs on into the next.
    pub joined: Option<(String, String)>,
    /// The table, the row and the column that it is in.
    pub cell: Option<(usize, usize, usize)>,
    /// How each character looks that was there before the changes.
    pub looks: Vec<u32>,
    /// Someone changed how some of it looks, and Word kept track of that.
    pub looked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", content = "level")]
pub enum LineKind {
    #[default]
    Paragraph,
    Heading(u8),
    ListItem,
    EnumItem,
}

impl From<LineKind> for BlockKind {
    fn from(k: LineKind) -> Self {
        match k {
            LineKind::Paragraph => Self::Paragraph,
            LineKind::Heading(level) => Self::Heading(level),
            LineKind::ListItem => Self::ListItem,
            LineKind::EnumItem => Self::EnumItem,
        }
    }
}

/// Words that stayed, were added or were taken out.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub text: String,
    pub did: Did,
    pub by: String,
    pub at: String,
}

impl Paragraph {
    /// What it read before the changes.
    fn before(&self) -> Vec<char> {
        let kept = self.pieces.iter().filter(|p| p.did != Did::Added);
        kept.flat_map(|p| p.text.chars()).collect()
    }

    /// What it reads with all of them made.
    fn after(&self) -> String {
        let kept = self.pieces.iter().filter(|p| p.did != Did::Removed);
        kept.map(|p| p.text.as_str()).collect()
    }

    fn changed(&self) -> bool {
        self.joined.is_some() || self.pieces.iter().any(|p| p.did != Did::Kept)
    }
}

/// One change, with a little of what is round it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// Empty when Word did not keep track of it.
    pub by: String,
    pub at: String,
    pub before: String,
    pub removed: String,
    pub added: String,
    pub after: String,
    /// Whether it takes out the end of a paragraph.
    pub joins: bool,
    /// Whether what it adds is rows of a table, a line for each.
    pub row: bool,
    /// The file it is in, when its paragraph was found, and the words there
    /// that are nearest to it.
    pub file: Option<String>,
    #[serde(skip)]
    pub near: Option<Range<usize>>,
    /// What taking it does, or why it cannot be taken.
    pub take: Option<Take>,
    pub why: Option<Why>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// No paragraph of the document reads like the one it is in.
    NoParagraph,
    /// The words there are others now.
    Changed,
    /// It would touch something other than words, or part of a structure.
    Structure,
    /// The document makes the words itself, such as a figure from its data
    /// or the number of a table.
    Made,
}

/// A change to the source, for [`Document::take`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub from: usize,
    pub to: usize,
    /// The source there, which must not have changed.
    pub was: String,
    pub act: Act,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Act {
    /// Puts `words` there, with new paragraphs before and after the one it
    /// is in.
    Words {
        words: String,
        above: Vec<(LineKind, String)>,
        below: Vec<(LineKind, String)>,
    },
    /// Takes the whole paragraph out.
    Remove,
    /// Runs the paragraph on into the next.
    Join,
    /// Puts rows of a table under or over the one that it is in.
    Rows { rows: Vec<Vec<String>>, below: bool },
}

/// What came home.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub changes: Vec<Proposal>,
    /// Where the words of each comment are now: the file and the bytes.
    pub comments: Vec<Option<(String, Range<usize>)>>,
    /// How many changes the document has already.
    pub had: usize,
    /// Words that look different, where Word did not keep track of it.
    pub looks: Vec<String>,
}

/// Words that stand together in the document: a paragraph, a cell, a
/// caption or a footnote.
struct Stretch {
    doc: usize,
    block: usize,
    /// Whether they are the block, but for its footnotes.
    alone: bool,
    cells: Vec<Cell>,
}

fn fold(c: char) -> char {
    match c {
        '\u{a0}' | '\u{202f}' | '\t' | '\n' => ' ',
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        '\u{2011}' => '-',
        c => c,
    }
}

fn folded(text: &[char]) -> String {
    let all: String = text.iter().copied().map(fold).collect();
    all.trim().to_owned()
}

impl Stretch {
    fn text(&self) -> Vec<char> {
        self.cells.iter().map(|c| c.ch).collect()
    }
}

fn has_words(inlines: &[Inline]) -> bool {
    inlines
        .iter()
        .any(|i| matches!(i, Inline::Text { text, .. } if !text.trim().is_empty()))
}

/// Whether the first stretch of a block is all of it, as in a paragraph
/// and not in a table.
fn is_whole(b: &BlockView) -> bool {
    let set =
        |i: &Inline| matches!(i, Inline::Call { name, .. } if name == "align" || name == "quote");
    has_words(&b.inlines) || b.style.is_some() || (b.inlines.len() == 1 && set(&b.inlines[0]))
}

/// Splits what a block holds into stretches.
fn stretches(inlines: &[Inline], out: &mut Vec<Vec<Cell>>) {
    let words = has_words(inlines);
    let mut here = Vec::new();
    let mut apart = Vec::new();
    for i in inlines {
        match i {
            Inline::Call {
                name, args, range, ..
            } => {
                // Word hides one, and it is no part of what is read.
                if crate::MARKS.contains(&name.as_str()) {
                    continue;
                }
                let note = name == "footnote";
                if note || !words {
                    held(args, &mut apart);
                }
                if words && !note && args.iter().any(|a| matches!(a, Arg::Content { .. })) {
                    for a in args {
                        if let Arg::Content { inlines, .. } = a {
                            cells(inlines, &mut here);
                        }
                    }
                } else if words {
                    here.push(Cell::thing(THING, range.clone()));
                }
            }
            Inline::Math { range, .. } | Inline::Chip { range, .. } | Inline::Ref { range, .. } => {
                here.push(Cell::thing(THING, range.clone()));
            }
            Inline::Raw { text, range, .. } => {
                here.extend(text.chars().map(|c| Cell::thing(c, range.clone())));
            }
            i => cells(std::slice::from_ref(i), &mut here),
        }
    }
    if !here.is_empty() {
        out.push(here);
    }
    out.append(&mut apart);
}

fn held(args: &[Arg], out: &mut Vec<Vec<Cell>>) {
    for a in args {
        match a {
            Arg::Content { inlines, .. } => stretches(inlines, out),
            Arg::Call { args, .. } => held(args, out),
            _ => {}
        }
    }
}

/// Words, and every other character by itself.
fn tokens(text: &[char]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, c) in text.iter().enumerate() {
        match out.last_mut() {
            Some(last) if c.is_alphanumeric() && text[i - 1].is_alphanumeric() => last.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn said(text: &[char], tokens: &[Range<usize>]) -> Vec<String> {
    let one = |r: &Range<usize>| text[r.clone()].iter().copied().map(fold).collect();
    tokens.iter().map(one).collect()
}

/// The words of a paragraph in an order of their own, for comparing.
struct Words(Vec<u64>);

impl Words {
    fn of(text: &str) -> Self {
        let mut all: Vec<u64> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut h = DefaultHasher::new();
                w.to_lowercase().hash(&mut h);
                h.finish()
            })
            .collect();
        all.sort_unstable();
        Self(all)
    }

    /// How alike two paragraphs are, from 0 to 1, by the words they share.
    /// When `within`, this one may have more than the other.
    fn alike(&self, other: &Self, within: bool) -> f64 {
        let (a, b) = (&self.0, &other.0);
        if a.is_empty() || b.is_empty() {
            return 0.0;
        }
        let (mut i, mut j, mut shared) = (0, 0, 0_u32);
        while i < a.len() && j < b.len() {
            match a[i].cmp(&b[j]) {
                Ordering::Less => i += 1,
                Ordering::Greater => j += 1,
                Ordering::Equal => {
                    shared += 1;
                    (i, j) = (i + 1, j + 1);
                }
            }
        }
        let of = if within {
            2 * b.len()
        } else {
            a.len() + b.len()
        };
        2.0 * f64::from(shared) / of as f64
    }
}

/// Below this, two paragraphs are not the same one changed.
const ALIKE: f64 = 0.5;

/// How many paragraphs on the same one is looked for.
const AHEAD: usize = 60;

/// Which stretch each paragraph is.
fn match_up(
    paragraphs: &[Paragraph],
    places: &[Stretch],
    wanted: &HashSet<usize>,
) -> Vec<Option<usize>> {
    let old: Vec<String> = paragraphs.iter().map(|p| folded(&p.before())).collect();
    let new: Vec<String> = places.iter().map(|s| folded(&s.text())).collect();
    let words: Vec<Words> = new.iter().map(|t| Words::of(t)).collect();
    let mut found = vec![None; old.len()];
    let mut used = vec![false; new.len()];
    for op in capture_diff_slices(Algorithm::Myers, &old, &new) {
        if let DiffOp::Equal {
            old_index,
            new_index,
            len,
        } = op
        {
            for i in 0..len {
                if !old[old_index + i].is_empty() {
                    found[old_index + i] = Some(new_index + i);
                    used[new_index + i] = true;
                }
            }
        }
    }
    let exact: HashMap<&str, usize> = (new.iter().enumerate())
        .filter(|(i, t)| !used[*i] && !t.is_empty())
        .map(|(i, t)| (t.as_str(), i))
        .collect();
    let mut wanted: Vec<usize> = wanted.iter().copied().collect();
    wanted.sort_unstable();
    for p in wanted {
        if found[p].is_some() || old[p].is_empty() {
            continue;
        }
        if let Some(&s) = exact.get(old[p].as_str()).filter(|s| !used[**s]) {
            found[p] = Some(s);
            used[s] = true;
            continue;
        }
        // What the document may read once some changes are taken.
        let before = Words::of(&old[p]);
        let after = Words::of(&paragraphs[p].after());
        let from = (found[..p].iter().rev().flatten().next()).map_or(0, |s| s + 1);
        let to = (found[p..].iter().flatten().next().copied()).unwrap_or(new.len());
        let within = paragraphs[p].caption;
        let score = |s: usize| {
            let there = &words[s];
            (before.alike(there, within)).max(after.alike(there, within))
        };
        let best = |among: &mut dyn Iterator<Item = usize>| {
            among
                .filter(|s| !used[*s])
                .map(|s| (score(s), s))
                .filter(|(n, _)| *n >= ALIKE)
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        };
        let near = best(&mut (from..to.max(from)));
        if let Some((_, s)) = near.or_else(|| best(&mut (0..new.len()))) {
            found[p] = Some(s);
            used[s] = true;
        }
    }
    found
}

/// A change to one paragraph: what goes from `at`, and what comes.
struct Edit {
    at: Range<usize>,
    added: String,
    by: String,
    when: String,
    /// The line breaks added before it in the paragraph.
    lines: usize,
}

fn edits(p: &Paragraph) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    let (mut at, mut lines, mut open) = (0, 0, false);
    for w in &p.pieces {
        let len = w.text.chars().count();
        if w.did == Did::Kept {
            at += len;
            open = open && len == 0;
            continue;
        }
        if !open {
            out.push(Edit {
                at: at..at,
                added: String::new(),
                by: w.by.clone(),
                when: w.at.clone(),
                lines,
            });
            open = true;
        }
        let Some(last) = out.last_mut() else { continue };
        if w.did == Did::Removed {
            at += len;
            last.at.end = at;
        } else {
            last.added.push_str(&w.text);
            lines += w.text.matches('\n').count();
        }
    }
    out
}

/// Where a change stands in the words of the document.
#[derive(Debug, Clone, PartialEq)]
enum Stands {
    Here(Range<usize>),
    Taken,
    Not,
}

/// The words of a paragraph as Word had them beside the document's.
struct Pair<'a> {
    old: &'a [char],
    new: &'a [char],
    old_tokens: Vec<Range<usize>>,
    new_tokens: Vec<Range<usize>>,
    /// Which of the document's each of Word's is.
    same: Vec<Option<usize>>,
}

impl<'a> Pair<'a> {
    fn new(old: &'a [char], new: &'a [char]) -> Self {
        // The end of the line in the source, which Word does not have, would
        // pass for a space between two words.
        let end = new.iter().rposition(|c| !c.is_whitespace());
        let new = match old.last().is_some_and(|c| c.is_whitespace()) {
            true => new,
            false => &new[..end.map_or(0, |e| e + 1)],
        };
        let (old_tokens, new_tokens) = (tokens(old), tokens(new));
        let mut same = vec![None; old_tokens.len()];
        let ops = capture_diff_slices(
            Algorithm::Myers,
            &said(old, &old_tokens),
            &said(new, &new_tokens),
        );
        for op in ops {
            if let DiffOp::Equal {
                old_index,
                new_index,
                len,
            } = op
            {
                for i in 0..len {
                    same[old_index + i] = Some(new_index + i);
                }
            }
        }
        Self {
            old,
            new,
            old_tokens,
            new_tokens,
            same,
        }
    }

    /// The tokens that `at` takes in, or for a place between two of them
    /// the one after it.
    fn covering(&self, at: &Range<usize>) -> Range<usize> {
        let first = self.old_tokens.partition_point(|t| t.end <= at.start);
        let last = self.old_tokens.partition_point(|t| t.start < at.end);
        first..last.max(first)
    }

    /// The tokens that `at` takes in, and those either side of them for as
    /// far as they are not the same.
    fn differs(&self, at: &Range<usize>) -> Range<usize> {
        let mut at = self.covering(at);
        while at.start > 0 && self.same[at.start - 1].is_none() {
            at.start -= 1;
        }
        while at.end < self.same.len() && self.same[at.end].is_none() {
            at.end += 1;
        }
        at
    }

    /// What the document has where `edit` would go.
    fn instead(&self, edit: &Edit) -> Option<Range<usize>> {
        self.between(&self.differs(&edit.at))
    }

    /// The document's words between Word's tokens `at`.
    fn between(&self, at: &Range<usize>) -> Option<Range<usize>> {
        let start = match at.start.checked_sub(1) {
            Some(t) => self.new_tokens[self.same[t]?].end,
            None => 0,
        };
        let end = match self.same.get(at.end) {
            Some(t) => self.new_tokens[(*t)?].start,
            None => self.new.len(),
        };
        (start <= end).then_some(start..end)
    }

    fn reads(&self, at: Range<usize>, text: &[char]) -> bool {
        let new = &self.new[at];
        new.len() == text.len() && new.iter().zip(text).all(|(a, b)| fold(*a) == fold(*b))
    }

    /// Where a change stands when all the words it touches are as they were.
    fn plainly(&self, edit: &Edit) -> Option<Stands> {
        let at = self.covering(&edit.at);
        let added: Vec<char> = edit.added.chars().collect();
        let new = |t: usize| Some(&self.new_tokens[(*self.same.get(t)?)?]);
        if at.is_empty() {
            let before = at.start.checked_sub(1).and_then(new).map(|t| t.end);
            let after = new(at.start).map(|t| t.start);
            let n = added.len();
            let had = before
                .is_some_and(|b| b + n <= self.new.len() && self.reads(b..b + n, &added))
                || after.is_some_and(|a| a >= n && self.reads(a - n..a, &added));
            if had {
                return Some(Stands::Taken);
            }
            let ends = self.new.is_empty().then_some(0);
            return before.or(after).or(ends).map(|p| Stands::Here(p..p));
        }
        let first = self.same[at.start]?;
        for (i, t) in at.clone().enumerate() {
            if self.same[t]? != first + i {
                return None;
            }
        }
        let start = self.new_tokens[first].start;
        let into = |c: usize| start + c - self.old_tokens[at.start].start;
        Some(Stands::Here(into(edit.at.start)..into(edit.at.end)))
    }

    /// Where `text` starts among the document's words at `within`, and how
    /// many of its characters come before that. The first and the last of
    /// them, as many as `loose` says, may be missing where the document has
    /// something else for them, such as a reference that Word shows as
    /// "Equation 1", or the number of a heading when it is `named`.
    fn find(
        &self,
        within: &Range<usize>,
        text: &[char],
        loose: (usize, usize),
        named: bool,
    ) -> Option<(usize, usize)> {
        if self.reads(within.clone(), text) {
            return Some((within.start, 0));
        }
        // What stands for the missing ones is there, or right beside there.
        let word = |c: &&char| !c.is_whitespace();
        let made_before = |to: usize| {
            self.new[within.start..to].contains(&THING)
                || self.new[..to].iter().rfind(word) == Some(&THING)
                || named && to == 0
        };
        let made_after = |from: usize| {
            self.new[from..within.end].contains(&THING)
                || self.new[from..].iter().find(word) == Some(&THING)
        };
        for (before, after) in [(loose.0, 0), (0, loose.1), loose] {
            let words = &text[before..text.len() - after];
            if before + after == 0 || !words.iter().any(|c| c.is_alphanumeric()) {
                continue;
            }
            let Some(room) = within.len().checked_sub(words.len()) else {
                continue;
            };
            let found = (within.start..=within.start + room).rev().find(|start| {
                let end = start + words.len();
                let fits_before = match before {
                    0 => *start == within.start,
                    _ => made_before(*start),
                };
                let fits_after = match after {
                    0 => end == within.end,
                    _ => made_after(end),
                };
                fits_before && fits_after && self.reads(*start..end, words)
            });
            if let Some(start) = found {
                return Some((start, before));
            }
        }
        None
    }

    /// Where each of `edits` stands.
    fn stand(&self, edits: &[Edit], named: bool) -> Vec<Stands> {
        /// More changes than this together are not told apart.
        const MOST: usize = 10;
        let mut out = vec![Stands::Not; edits.len()];
        let mut hard: Vec<(Range<usize>, Range<usize>)> = Vec::new();
        for (i, e) in edits.iter().enumerate() {
            if let Some(stands) = self.plainly(e) {
                out[i] = stands;
                continue;
            }
            let at = self.differs(&e.at);
            match hard.last_mut() {
                Some((last, which)) if at.start < last.end && which.end == i => {
                    last.end = last.end.max(at.end);
                    which.end = i + 1;
                }
                _ => hard.push((at, i..i + 1)),
            }
        }
        for (at, which) in hard {
            let Some(place) = self.between(&at).filter(|_| which.len() <= MOST) else {
                continue;
            };
            let from = self
                .old_tokens
                .get(at.start)
                .map_or(self.old.len(), |t| t.start);
            let to = at.end.checked_sub(1).map_or(0, |t| self.old_tokens[t].end);
            let loose = (
                edits[which.start].at.start.saturating_sub(from),
                to.saturating_sub(edits[which.end - 1].at.end),
            );
            // Which of them the document has already.
            for taken in 0..1_u32 << which.len() {
                let has = |i: usize| taken >> (i - which.start) & 1 == 1;
                let mut text: Vec<char> = Vec::new();
                let mut stands = Vec::new();
                let mut done = from;
                for i in which.clone() {
                    let e = &edits[i];
                    text.extend(&self.old[done..e.at.start]);
                    let start = text.len();
                    if has(i) {
                        text.extend(e.added.chars());
                        stands.push(Stands::Taken);
                    } else {
                        text.extend(&self.old[e.at.clone()]);
                        stands.push(Stands::Here(start..text.len()));
                    }
                    done = e.at.end;
                }
                text.extend(&self.old[done..to.max(done)]);
                if let Some((start, before)) = self.find(&place, &text, loose, named) {
                    let there = |i: usize| start + i - before;
                    for (out, stands) in out[which.clone()].iter_mut().zip(stands) {
                        *out = match stands {
                            Stands::Here(at) => Stands::Here(there(at.start)..there(at.end)),
                            stands => stands,
                        };
                    }
                    break;
                }
            }
        }
        out
    }

    /// The document's character for the one at `at` in Word's words, or the
    /// nearest after it, and before it when `back`.
    fn near(&self, at: usize, back: bool) -> Option<usize> {
        let t = self
            .covering(&(at..at + 1))
            .start
            .min(self.old_tokens.len().checked_sub(1)?);
        let exact = |t: usize| {
            let old = &self.old_tokens[t];
            let into = at.clamp(old.start, old.end - 1) - old.start;
            self.same[t].map(|n| self.new_tokens[n].start + into)
        };
        if back {
            (0..=t).rev().find_map(exact)
        } else {
            (t..self.old_tokens.len()).find_map(exact)
        }
    }
}

/// The changes between two readings of a paragraph, for a file that was
/// changed without keeping track.
fn untracked(own: &Paragraph, theirs: &Paragraph) -> Paragraph {
    let (old, new) = (own.before(), theirs.before());
    let pair = Pair::new(&old, &new);
    let piece = |text: &[char], did: Did| Written {
        text: text.iter().collect(),
        did,
        by: String::new(),
        at: String::new(),
    };
    let mut pieces = Vec::new();
    let (mut a, mut b) = (0, 0);
    let gap = |a: Range<usize>, b: Range<usize>, pieces: &mut Vec<Written>| {
        if !a.is_empty() {
            pieces.push(piece(&old[a], Did::Removed));
        }
        if !b.is_empty() {
            pieces.push(piece(&new[b], Did::Added));
        }
    };
    for (t, same) in pair.same.iter().enumerate() {
        let Some(s) = same else { continue };
        let (o, n) = (&pair.old_tokens[t], &pair.new_tokens[*s]);
        // A space between two changes is no reason to have two.
        let more = pair.same[t + 1..]
            .iter()
            .next()
            .is_some_and(Option::is_none);
        if o.len() == 1 && old[o.start] == ' ' && a < o.start && more {
            continue;
        }
        gap(a..o.start, b..n.start, &mut pieces);
        pieces.push(piece(&old[o.clone()], Did::Kept));
        (a, b) = (o.end, n.end);
    }
    gap(a..old.len(), b..new.len(), &mut pieces);
    Paragraph {
        pieces,
        ..own.clone()
    }
}

/// Finds the changes and comments of `theirs` in the files of a document.
/// `own` is the same document sent out to Word now, for telling what they
/// changed without keeping track.
pub fn come_home(files: &[(String, &Document)], theirs: &Reviewed, own: &Reviewed) -> Found {
    let mut places = Vec::new();
    for (doc, (_, d)) in files.iter().enumerate() {
        for b in d.view() {
            if matches!(b.kind, BlockKindView::Break | BlockKindView::Comment) {
                continue;
            }
            let mut all = Vec::new();
            stretches(&b.inlines, &mut all);
            // Word has what a term means in a paragraph of its own.
            if let (Some(means), Some(first)) = (d.meaning(b.index), all.first_mut()) {
                let at = first.partition_point(|c| c.range.start < means);
                let rest = first.split_off(at);
                all.insert(1, rest);
            }
            let whole = is_whole(&b) && b.kind != BlockKindView::TermItem;
            places.extend(all.into_iter().enumerate().map(|(n, cells)| Stretch {
                doc,
                block: b.index,
                alone: whole && n == 0,
                cells,
            }));
        }
    }

    let mut paragraphs = theirs.paragraphs.clone();
    let mut extra: HashMap<usize, Vec<Proposal>> = HashMap::new();
    let texts = |r: &Reviewed| -> Vec<String> {
        r.paragraphs.iter().map(|p| folded(&p.before())).collect()
    };
    let (ours, read) = (texts(own), texts(theirs));
    let words = |all: &[String]| -> Vec<Words> { all.iter().map(|t| Words::of(t)).collect() };
    let (our_words, read_words) = (words(&ours), words(&read));
    let changed = theirs.paragraphs.iter().map(Paragraph::after);
    let made: Vec<String> = changed.collect();
    let made_words = words(&made);
    // What theirs reads with the changes made is no news either.
    let made: HashSet<String> = (made.iter().flat_map(|t| t.split('\n')))
        .map(|t| folded(&t.chars().collect::<Vec<_>>()))
        .collect();
    let mut out = Found::default();
    let mut news: HashSet<usize> = HashSet::new();
    for op in capture_diff_slices(Algorithm::Myers, &ours, &read) {
        let (old, new) = (op.old_range(), op.new_range());
        if matches!(op, DiffOp::Equal { .. }) {
            let pairs = old.zip(new);
            let looks =
                pairs.filter_map(|(o, n)| other_look(&own.paragraphs[o], &theirs.paragraphs[n]));
            out.looks.extend(looks);
            continue;
        }
        let new = match old.is_empty() {
            true => from_a_row(&theirs.paragraphs, &read, new),
            false => new,
        };
        // The likeliest pairs, in order.
        let mut from = old.start;
        let mut gone: Vec<usize> = Vec::new();
        for n in new.clone() {
            let to = old.end.min(from + AHEAD);
            let pair = (from..to).find(|o| {
                let ours = &our_words[*o];
                ours.alike(&read_words[n], false) >= ALIKE
                    || ours.alike(&made_words[n], false) >= ALIKE
            });
            let Some(o) = pair else {
                let joined = n > 0 && theirs.paragraphs[n - 1].joined.is_some();
                if !paragraphs[n].changed() && !joined {
                    news.insert(n);
                }
                continue;
            };
            gone.extend(from..o);
            from = o + 1;
            if !paragraphs[n].changed() {
                paragraphs[n] = untracked(&own.paragraphs[o], &theirs.paragraphs[n]);
            }
        }
        gone.extend(from..old.end);
        let known = |o: &usize| !ours[*o].is_empty() && !made.contains(&ours[*o]);
        for o in gone.into_iter().filter(known) {
            let whole = whole(ours[o].clone(), String::new());
            extra.entry(new.end).or_default().push(whole);
        }
    }

    let mut wanted: HashSet<usize> = (theirs.comments.iter().flatten())
        .flat_map(|(from, to)| from.0..=to.0)
        .collect();
    wanted.extend((0..paragraphs.len()).filter(|p| paragraphs[*p].changed()));
    let additions = additions(&paragraphs, &news);
    let is_new: HashSet<usize> = additions.iter().flat_map(|a| a.at.clone()).collect();
    for a in &additions {
        wanted.extend(beside(&paragraphs, a, &is_new, true));
        wanted.extend(beside(&paragraphs, a, &is_new, false));
    }
    wanted.retain(|p| *p < paragraphs.len());
    let found = match_up(&paragraphs, &places, &wanted);

    let whole_new = |a: &Addition| add(files, a, &paragraphs, &is_new, &found, &places);
    let mut added: HashMap<usize, Vec<Proposal>> = HashMap::new();
    for a in &additions {
        match a.row && has_rows(a, &places) {
            true => out.had += 1,
            false => drop(added.insert(a.at.start, whole_new(a))),
        }
    }
    for (n, p) in paragraphs.iter().enumerate() {
        out.changes
            .append(&mut extra.remove(&n).unwrap_or_default());
        out.changes
            .append(&mut added.remove(&n).unwrap_or_default());
        if p.changed() && !is_new.contains(&n) {
            let next = paragraphs.get(n + 1);
            offer(files, p, next, found[n], &places, &mut out);
        }
    }
    out.changes.extend(extra.into_values().flatten());

    // A comment stays on its words whatever else was changed round them.
    let nearest = |spot: &Spot, back: bool| {
        let place = &places[found.get(spot.0).copied().flatten()?];
        let (old, new) = (theirs.paragraphs[spot.0].before(), place.text());
        let pair = Pair::new(&old, &new);
        let at = if back { spot.1.checked_sub(1)? } else { spot.1 };
        let c = &place.cells[pair.near(at, back).or_else(|| pair.near(at, !back))?];
        Some((place.doc, c.range.clone()))
    };
    let on = |(from, to): &(Spot, Spot)| {
        let first = nearest(from, false).or_else(|| nearest(to, true))?;
        let last = nearest(to, true)
            .filter(|l| l.0 == first.0)
            .unwrap_or_else(|| first.clone());
        let mut at = first.1.start.min(last.1.start)..last.1.end.max(first.1.end);
        if from == to {
            at = word_at(files[first.0].1.source(), &last.1);
        }
        Some((files[first.0].0.clone(), at))
    };
    out.comments = theirs.comments.iter().map(|c| on(c.as_ref()?)).collect();
    out
}

/// Paragraphs or rows of a table that only the Word file has.
struct Addition {
    at: Range<usize>,
    row: bool,
    /// The kind and the words of each, or for rows those of each cell.
    lines: Vec<Vec<(LineKind, String)>>,
    by: String,
    when: String,
}

/// The words that look different in two readings of the same paragraph.
fn other_look(own: &Paragraph, theirs: &Paragraph) -> Option<String> {
    let text = own.before();
    if theirs.looked || theirs.changed() || text != theirs.before() {
        return None;
    }
    let differs =
        |i: &usize| text[*i].is_alphanumeric() && own.looks.get(*i) != theirs.looks.get(*i);
    let first = (0..text.len()).find(differs)?;
    let last = (0..text.len()).rev().find(differs)?;
    Some(text[first..=last].iter().take(2 * AROUND).collect())
}

/// `new`, paragraphs that were put in, from the start of a row where they are
/// cells of a table: where the cells before them read like the last of them,
/// either may be the new ones.
fn from_a_row(all: &[Paragraph], read: &[String], new: Range<usize>) -> Range<usize> {
    let row = |n: usize| all[n].cell.map(|(table, row, _)| (table, row));
    let starts = |n: usize| n == 0 || row(n) != row(n - 1);
    let (mut from, mut to) = (new.start, new.end);
    while from < to && row(from).is_some() && !starts(from) {
        if read[from - 1] != read[to - 1] {
            return new;
        }
        (from, to) = (from - 1, to - 1);
    }
    from..to
}

/// What is new as a whole among `paragraphs`: `news`, which Word did not
/// keep track of, and rows that it did.
fn additions(paragraphs: &[Paragraph], news: &HashSet<usize>) -> Vec<Addition> {
    let mut out: Vec<Addition> = Vec::new();
    let mut n = 0;
    while n < paragraphs.len() {
        let start = n;
        let row = |n: usize| paragraphs[n].cell.map(|(table, row, _)| (table, row));
        let here = row(n);
        n += 1;
        while here.is_some() && n < paragraphs.len() && row(n) == here {
            n += 1;
        }
        let own = &paragraphs[start..n];
        let tracked = |p: &Paragraph| p.pieces.iter().all(|w| w.did == Did::Added);
        let first = own.iter().flat_map(|p| &p.pieces).next();
        let is_new = match first.map(|w| w.did) {
            Some(Did::Added) => here.is_some() && own.iter().all(tracked),
            Some(_) => (start..n).all(|p| news.contains(&p)),
            None => false,
        };
        let by = first.map(|w| w.by.clone()).unwrap_or_default();
        let blank = own.iter().all(|p| p.after().trim().is_empty());
        if !is_new || blank {
            // Some cells of a row that was there are told of on their own.
            continue;
        }
        let mut line: Vec<(LineKind, String)> = Vec::new();
        for p in own {
            let kind = p.kinds.first().copied().unwrap_or_default();
            let words = p.after().split_whitespace().collect::<Vec<_>>().join(" ");
            let column = p.cell.map_or(0, |(_, _, column)| column);
            line.resize_with(line.len().max(column + 1), Default::default);
            let cell = &mut line[column];
            match cell.1.is_empty() {
                true => *cell = (kind, words),
                false => cell.1 = format!("{} {words}", cell.1),
            }
        }
        let table = |n: usize| paragraphs[n].cell.map(|(table, ..)| table);
        match out.last_mut() {
            Some(last)
                if last.at.end == start
                    && last.by == by
                    && table(last.at.start) == table(start) =>
            {
                last.at.end = n;
                last.lines.push(line);
            }
            _ => out.push(Addition {
                at: start..n,
                row: here.is_some(),
                lines: vec![line],
                by,
                when: first.map(|w| w.at.clone()).unwrap_or_default(),
            }),
        }
    }
    out
}

/// The paragraphs before or after `a` that say where it goes: the nearest
/// that has words, or all those of the row beside it.
fn beside(all: &[Paragraph], a: &Addition, new: &HashSet<usize>, before: bool) -> Vec<usize> {
    let table = |n: usize| all[n].cell.map(|(table, ..)| table);
    let row = |n: usize| all[n].cell.map(|(table, row, _)| (table, row));
    let says = |n: &usize| !new.contains(n) && !all[*n].before().iter().all(|c| c.is_whitespace());
    let nearest = match before {
        true => (0..a.at.start).rev().find(says),
        false => (a.at.end..all.len()).find(says),
    };
    match nearest.filter(|n| table(*n) == table(a.at.start)) {
        Some(n) if a.row => (0..all.len()).filter(|m| row(*m) == row(n)).collect(),
        Some(n) => vec![n],
        None => Vec::new(),
    }
}

/// Whether the document has the rows of `a` already.
fn has_rows(a: &Addition, places: &[Stretch]) -> bool {
    let cells = a.lines.iter().flatten().map(|(_, words)| words);
    let read = |t: &str| folded(&t.chars().collect::<Vec<_>>());
    let cells: Vec<String> = cells.map(|w| read(w)).filter(|w| !w.is_empty()).collect();
    let there: Vec<String> = (places.iter().map(|p| folded(&p.text())))
        .filter(|w| !w.is_empty())
        .collect();
    !cells.is_empty() && there.windows(cells.len()).any(|w| w == cells)
}

/// `a` as one change, or as what is only told of where there is no place
/// for it.
fn add(
    files: &[(String, &Document)],
    a: &Addition,
    all: &[Paragraph],
    new: &HashSet<usize>,
    found: &[Option<usize>],
    places: &[Stretch],
) -> Vec<Proposal> {
    let words = |line: &Vec<(LineKind, String)>| {
        let words: Vec<&str> = line.iter().map(|(_, w)| w.as_str()).collect();
        words.join(" | ")
    };
    for below in [true, false] {
        for n in beside(all, a, new, below) {
            let Some(place) = found[n].map(|s| &places[s]) else {
                continue;
            };
            let doc = files[place.doc].1;
            let (Some(first), Some(last)) = (place.cells.first(), place.cells.last()) else {
                continue;
            };
            let (at, act) = if a.row {
                let cells =
                    |line: &Vec<(LineKind, String)>| line.iter().map(|(_, w)| w.clone()).collect();
                let rows = a.lines.iter().map(cells).collect();
                (first.range.start, Act::Rows { rows, below })
            } else if place.alone {
                let lines: Vec<_> = a.lines.iter().flatten().cloned().collect();
                let (above, under) = if below {
                    (Vec::new(), lines)
                } else {
                    (lines, Vec::new())
                };
                let act = Act::Words {
                    words: String::new(),
                    above,
                    below: under,
                };
                let at = if below {
                    last.range.end
                } else {
                    first.range.start
                };
                (at, act)
            } else {
                continue;
            };
            let take = Take {
                from: at,
                to: at,
                was: String::new(),
                act,
            };
            if doc.take(std::slice::from_ref(&take)).is_err() {
                continue;
            }
            let text = all[n].before();
            let lines: Vec<String> = a.lines.iter().map(words).collect();
            return vec![Proposal {
                by: a.by.clone(),
                at: a.when.clone(),
                before: match below && !a.row {
                    true => text[text.len().saturating_sub(AROUND)..].iter().collect(),
                    false => String::new(),
                },
                removed: String::new(),
                added: match a.row {
                    true => lines.join("\n"),
                    false if below => format!("\n{}", lines.join("\n")),
                    false => format!("{}\n", lines.join("\n")),
                },
                after: match below || a.row {
                    true => String::new(),
                    false => text.iter().take(AROUND).collect(),
                },
                joins: false,
                row: a.row,
                file: Some(files[place.doc].0.clone()),
                near: Some(word_at(doc.source(), &(at..at))),
                take: Some(take),
                why: None,
            }];
        }
    }
    let told = |line| Proposal {
        by: a.by.clone(),
        at: a.when.clone(),
        row: a.row,
        ..whole(String::new(), words(line))
    };
    a.lines.iter().map(told).collect()
}

/// The whole of the word that `at` is in.
fn word_at(source: &str, at: &Range<usize>) -> Range<usize> {
    let gap = |c: char| !c.is_alphanumeric();
    let round = |at: Range<usize>| {
        let before = source[..at.start].trim_end_matches(|c| !gap(c)).len();
        let after = source[at.end..].find(gap).unwrap_or(source.len() - at.end);
        before..at.end + after
    };
    if !source[at.clone()].trim().is_empty() {
        return round(at.clone());
    }
    // Beside a space it is the word after that, without the space, or the
    // one before it where a mark such as a star comes next.
    let next = round(at.end..at.end);
    match next.is_empty() {
        true => round(at.start..at.start),
        false => next,
    }
}

/// A paragraph added or taken out without a word of who did it. It may as
/// well be a change to the document since, so it is only told of.
fn whole(removed: String, added: String) -> Proposal {
    Proposal {
        by: String::new(),
        at: String::new(),
        before: String::new(),
        removed,
        added,
        after: String::new(),
        joins: false,
        row: false,
        file: None,
        near: None,
        take: None,
        why: Some(Why::NoParagraph),
    }
}

/// How many characters are shown either side of a change.
const AROUND: usize = 40;

/// Whether the paragraphs a change adds beside its own, or the one it takes
/// out, are as it would have them already.
fn is_made(e: &Edit, old: &[char], place: Option<usize>, places: &[Stretch]) -> bool {
    let blank = |c: &[char]| c.iter().all(|c| c.is_whitespace());
    let Some(place) = place else {
        return e.added.is_empty() && blank(&old[..e.at.start]) && blank(&old[e.at.end..]);
    };
    if !e.added.contains('\n') || !e.at.is_empty() {
        return false;
    }
    let lines: Vec<String> = (e.added.split('\n'))
        .map(|l| folded(&l.chars().collect::<Vec<_>>()))
        .filter(|l| !l.is_empty())
        .collect();
    // Its own footnotes are not beside it.
    let own = (places[place].doc, places[place].block);
    let others = |s: &&Stretch| (s.doc, s.block) != own;
    let read = |s: &Stretch| folded(&s.text());
    let after = places[place..].iter().filter(others).take(lines.len());
    let before = places[..place].iter().rev().filter(others);
    let before = before.take(lines.len());
    !lines.is_empty()
        && (after.map(read).eq(lines.iter().cloned())
            || before.map(read).eq(lines.iter().rev().cloned()))
}

fn offer(
    files: &[(String, &Document)],
    p: &Paragraph,
    next: Option<&Paragraph>,
    at: Option<usize>,
    places: &[Stretch],
    out: &mut Found,
) {
    let place = at.map(|s| &places[s]);
    let old = p.before();
    let edits = edits(p);
    let new = place.map(Stretch::text).unwrap_or_default();
    let pair = Pair::new(&old, &new);
    // Word shows a name or a number first, which the document works out.
    let named = p.caption || matches!(p.kinds.first(), Some(LineKind::Heading(_)));
    let stands = pair.stand(&edits, named);
    let text = |at: Range<usize>| -> String { old[at].iter().collect() };
    let show = |e: &Edit| Proposal {
        by: e.by.clone(),
        at: e.when.clone(),
        before: text(e.at.start.saturating_sub(AROUND)..e.at.start),
        removed: text(e.at.clone()),
        added: e.added.clone(),
        after: text(e.at.end..(e.at.end + AROUND).min(old.len())),
        joins: false,
        row: false,
        file: place.map(|s| files[s.doc].0.clone()),
        near: place.and_then(|s| {
            let at = pair
                .near(e.at.start, false)
                .or_else(|| pair.near(e.at.start, true))?;
            Some(word_at(files[s.doc].1.source(), &s.cells[at].range))
        }),
        take: None,
        why: None,
    };
    let mut offer = |mut shown: Proposal, take: Result<Take, Why>| {
        let take = take.and_then(|t| {
            let doc = place.map(|s| files[s.doc].1).ok_or(Why::NoParagraph)?;
            doc.take(std::slice::from_ref(&t))
                .map_err(|_| Why::Structure)?;
            Ok(t)
        });
        match take {
            Ok(t) => shown.take = Some(t),
            Err(why) => shown.why = Some(why),
        }
        out.changes.push(shown);
    };
    let mut had = 0;
    for (e, stands) in edits.iter().zip(stands) {
        if is_made(e, &old, at, places) {
            had += 1;
            continue;
        }
        let Some(place) = place else {
            offer(show(e), Err(Why::NoParagraph));
            continue;
        };
        match stands {
            Stands::Taken => had += 1,
            Stands::Not => {
                let made = pair.instead(e).is_some_and(|at| {
                    let words = !text(e.at.clone()).contains(THING);
                    words && place.cells[at].iter().any(|c| c.ch == THING)
                });
                offer(show(e), Err(if made { Why::Made } else { Why::Changed }));
            }
            Stands::Here(at) => {
                let take = taking(files[place.doc].1, place, p, e, at);
                offer(show(e), take);
            }
        }
    }
    // The next one's words come after its own already.
    let runs_on = next.is_some_and(|next| {
        let all = folded(&new);
        [next.after(), next.before().iter().collect()]
            .iter()
            .any(|n| {
                let n = folded(&n.chars().collect::<Vec<_>>());
                !n.is_empty() && all.ends_with(&n)
            })
    });
    if p.joined.is_some() && runs_on {
        had += 1;
    } else if let (Some((by, when)), Some(place)) = (&p.joined, place) {
        let end = old.len()..old.len();
        let mut shown = show(&Edit {
            at: end,
            added: String::new(),
            by: by.clone(),
            when: when.clone(),
            lines: 0,
        });
        shown.joins = true;
        let doc = files[place.doc].1;
        let at = doc.blocks()[place.block].range.clone();
        let whole = pair.same.iter().all(Option::is_some);
        let take = match (place.alone, whole) {
            (false, _) => Err(Why::Structure),
            (_, false) => Err(Why::Changed),
            _ => Ok(Take {
                was: doc.source()[at.clone()].to_owned(),
                from: at.start,
                to: at.end,
                act: Act::Join,
            }),
        };
        offer(shown, take);
    }
    out.had += had;
}

/// What it takes to make a change whose words are at `at` in `place`.
fn taking(
    doc: &Document,
    place: &Stretch,
    p: &Paragraph,
    e: &Edit,
    at: Range<usize>,
) -> Result<Take, Why> {
    let s = doc.source();
    let blank = |cells: &[Cell]| cells.iter().all(|c| c.ch.is_whitespace());
    let (above, below) = (&place.cells[..at.start], &place.cells[at.end..]);
    if e.added.trim().is_empty() && !at.is_empty() && blank(above) && blank(below) {
        if !place.alone {
            return Err(Why::Structure);
        }
        let range = doc.blocks()[place.block].range.clone();
        let take = Take {
            was: s[range.clone()].to_owned(),
            from: range.start,
            to: range.end,
            act: Act::Remove,
        };
        // What is under a list item stays, where it can stand without it.
        let nested = doc.subtree(place.block).is_ok_and(|r| r.len() > 1);
        if nested && doc.clone().take_one(&take).is_err() {
            return Err(Why::Structure);
        }
        return Ok(take);
    }
    // New paragraphs can start at either end of this one.
    let mut lines: Vec<&str> = e.added.split('\n').collect();
    let kind = |line: usize| p.kinds.get(e.lines + line).copied().unwrap_or_default();
    let words;
    let mut before = Vec::new();
    let mut after = Vec::new();
    if lines.len() == 1 {
        words = e.added.clone();
    } else {
        let new = |(i, l): (usize, &&str)| (kind(i), l.trim().to_owned());
        let full = |(_, l): &(LineKind, String)| !l.is_empty();
        if !place.alone {
            return Err(Why::Structure);
        } else if blank(below) && !blank(above) {
            after = lines
                .iter()
                .enumerate()
                .skip(1)
                .map(new)
                .filter(full)
                .collect();
            words = lines.remove(0).to_owned();
        } else if blank(above) {
            let last = lines.len() - 1;
            before = lines
                .iter()
                .enumerate()
                .take(last)
                .map(new)
                .filter(full)
                .collect();
            words = lines.remove(last).to_owned();
        } else {
            return Err(Why::Structure);
        }
    }
    let cells = &place.cells[at.clone()];
    let marked = |c: &Cell| c.is_text();
    let range = match doc.source_of(&place.cells, at.clone(), words.is_empty()) {
        Ok(range) => range,
        Err(_) if !cells.is_empty() && cells.iter().all(marked) => {
            cells[0].range.start..cells[cells.len() - 1].range.end
        }
        Err(_) => return Err(Why::Structure),
    };
    Ok(Take {
        was: s[range.clone()].to_owned(),
        from: range.start,
        to: range.end,
        act: Act::Words {
            words,
            above: before,
            below: after,
        },
    })
}

impl Document {
    /// Where what a term means starts, when `block` is a term.
    fn meaning(&self, block: usize) -> Option<usize> {
        let block = &self.blocks()[block];
        if block.kind != BlockKind::TermItem {
            return None;
        }
        let mut at = block.range.start;
        let item = crate::find_node_at(self.src.root(), 0, at, SyntaxKind::TermItem)?;
        for part in item.children() {
            at += part.len();
            if part.kind() == SyntaxKind::Colon {
                return Some(at);
            }
        }
        None
    }

    /// One patch that makes all of `takes`, each with its place in the
    /// source as it is now.
    pub fn take(&self, takes: &[Take]) -> Result<Patch, EditError> {
        let mut takes: Vec<&Take> = takes.iter().collect();
        // From the end, so that the places before stay as they are.
        takes.sort_by_key(|t| std::cmp::Reverse((t.from, t.to)));
        let mut doc = self.clone();
        for t in takes {
            if self.source().get(t.from..t.to) != Some(t.was.as_str()) {
                return Err(EditError::OutOfBounds);
            }
            doc.take_one(t)?;
        }
        let (old, new) = (self.source(), doc.source());
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
            a.zip(b)
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum::<usize>()
        };
        let start = same(&mut old.chars(), &mut new.chars());
        let (old, new) = (&old[start..], &new[start..]);
        let end = same(&mut old.chars().rev(), &mut new.chars().rev());
        Ok(Patch {
            range: start..start + old.len() - end,
            text: new[..new.len() - end].to_owned(),
        })
    }

    /// Patch to put the words of the next block after those of `block`,
    /// without the sign that a heading or a list item starts with.
    fn run_on(&self, block: usize) -> Result<Patch, EditError> {
        let blocks = self.blocks();
        let next = blocks[block + 1..]
            .iter()
            .find(|b| b.kind != BlockKind::Break)
            .ok_or(EditError::NoNeighbour)?;
        let s = self.source();
        let words = &s[next.range.clone()];
        let sign = match next.kind {
            // The space left where its first word was.
            BlockKind::Paragraph => words.len() - words.trim_start_matches(' ').len(),
            BlockKind::Heading(_)
            | BlockKind::ListItem
            | BlockKind::TickItem(_)
            | BlockKind::EnumItem => crate::sign_len(words),
            _ => return Err(EditError::WrongKind),
        };
        let here = blocks[block].range.clone();
        Ok(Patch {
            range: here.start + s[here.clone()].trim_end().len()..next.range.start + sign,
            text: " ".into(),
        })
    }

    /// Moves what is nested under the list item `block` out to where that is,
    /// from the last on, so that none ends up under another.
    fn free_nested(&mut self, block: usize) -> Result<(), EditError> {
        while let Ok(tree) = self.subtree(block) {
            let depth = self.blocks()[block].depth + 1;
            let under = |i: &usize| {
                let b = &self.blocks()[*i];
                b.kind != BlockKind::Break && b.depth == depth
            };
            let Some(last) = tree.skip(1).rev().find(under) else {
                break;
            };
            let patch = self.outdent_item(last)?;
            self.apply(&patch)?;
        }
        Ok(())
    }

    /// Puts `rows` under or over the row of the table that `at` is in.
    fn add_rows(&mut self, at: usize, rows: &[Vec<String>], below: bool) -> Result<(), EditError> {
        let mut at = at;
        let change = match below {
            true => TableChange::RowBelow,
            false => TableChange::RowAbove,
        };
        // Over a row the last comes first.
        let order: Vec<&Vec<String>> = match below {
            true => rows.iter().collect(),
            false => rows.iter().rev().collect(),
        };
        for cells in order {
            let (call, row, _) = self.cell_at(at).ok_or(EditError::WrongKind)?;
            let (patch, caret) = self.change_table(call, row, 0, change)?;
            self.apply(&patch)?;
            let cell = |(n, words): (usize, &String)| (0, n, escape_text(words, None, None));
            let cells: Vec<_> = cells.iter().enumerate().map(cell).collect();
            let (patch, caret) = self.fill_cells(caret, &cells)?;
            self.apply(&patch)?;
            at = caret;
        }
        Ok(())
    }

    fn take_one(&mut self, t: &Take) -> Result<(), EditError> {
        // Words taken out of a paragraph have moved the end of it.
        let to = if t.act == Act::Join { t.from } else { t.to };
        let holds = |b: &crate::Block| b.range.start <= t.from && to <= b.range.end;
        let real = |b: &crate::Block| b.kind != BlockKind::Break;
        let block = (self.blocks().iter())
            .position(|b| real(b) && holds(b))
            .ok_or(EditError::OutOfBounds)?;
        let refused = |_| EditError::BreaksSyntax;
        let (words, above, below) = match &t.act {
            Act::Remove => {
                self.free_nested(block)?;
                let patch = self.remove_block(block).map_err(refused)?;
                return self.apply(&patch).map(drop);
            }
            Act::Join => {
                let patch = self.run_on(block)?;
                return self.apply(&patch).map(drop);
            }
            Act::Rows { rows, below } => return self.add_rows(t.from, rows, *below),
            Act::Words {
                words,
                above,
                below,
            } => (words, above, below),
        };
        for (kind, line) in below.iter().rev() {
            let patch = self
                .insert_words(Some(block), (*kind).into(), line)
                .map_err(refused)?;
            self.apply(&patch)?;
        }
        if t.from < t.to || !words.is_empty() {
            let known = match (words.is_empty(), t.from == t.to) {
                (true, _) => self.delete_range(t.from..t.to),
                (_, true) => Err(EditError::OutOfBounds),
                _ => self.replace_text(t.from..t.to, words),
            };
            // In a caption or a cell the words are not a paragraph's own.
            let s = self.source();
            let patch = known.unwrap_or_else(|_| Patch {
                range: t.from..t.to,
                text: escape_text(
                    words,
                    s[..t.from].chars().next_back(),
                    s[t.to..].chars().next(),
                ),
            });
            self.apply(&patch)?;
        }
        let previous = self.blocks()[..block].iter().rposition(real);
        for (kind, line) in above.iter().rev() {
            match previous {
                Some(b) => {
                    let patch = self
                        .insert_words(Some(b), (*kind).into(), line)
                        .map_err(refused)?;
                    self.apply(&patch)?;
                }
                None => {
                    let at = self.blocks()[block].range.start;
                    let new = self
                        .insert_words(None, (*kind).into(), line)
                        .map_err(refused)?;
                    let text = format!("{}\n\n", new.text.trim());
                    self.apply(&Patch {
                        range: at..at,
                        text,
                    })?;
                }
            }
        }
        Ok(())
    }
}
