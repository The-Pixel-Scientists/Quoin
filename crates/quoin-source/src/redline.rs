//! A redline: the newer of two texts, with what was added underlined and
//! what was removed struck through (issue #40).
//!
//! The result is Typst source for one compile, never saved. It is always
//! the newer text with pieces put in between, so everything the newer text
//! sets up still works. Removed text goes in as a plain string: what it was
//! made of, such as a label, a function or a picture, may no longer exist.
//! Settings and code are not marked, since they have no place on a page;
//! they are in the list of changes like everything else.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use serde::Serialize;
use similar::{Algorithm, DiffOp, capture_diff_slices};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode, parse};

use crate::{BlockKind, Config, Document};

/// What happened to a block, or to some words in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Did {
    Added,
    Removed,
    Changed,
    /// Words that stayed, shown around those that did not.
    Kept,
}

/// What kind of block a change is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    Paragraph,
    Heading,
    ListItem,
    Figure,
    Table,
    Picture,
    /// A call to any other function.
    Call,
    /// A set or show rule, an import, a definition or other code.
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub did: Did,
    pub text: String,
}

/// One changed block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub did: Did,
    pub what: What,
    /// The words, in order: kept, removed and added.
    pub parts: Vec<Part>,
    /// Whether the pages show it.
    pub drawn: bool,
    /// Where it is in [`Redline::source`].
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redline {
    pub source: String,
    pub changes: Vec<Change>,
}

/// Defines the two marks. Colour is never the only sign: added text is
/// underlined and removed text is struck through.
const MARKS: &str = "#let quoin-added(it) = underline(text(fill: rgb(\"#0a53a8\"), it))\n#let quoin-removed(it) = strike(text(fill: rgb(\"#b3261e\"), it))\n";

/// Compares two texts of one file. The numbers in `plain` are changes to
/// leave off the pages, for a caller that found one Typst cannot draw.
pub fn redline(old: &str, new: &str, plain: &HashSet<usize>) -> Redline {
    let mut marker = Marker {
        old,
        new,
        plain,
        patches: Vec::new(),
        found: Vec::new(),
    };
    marker.blocks(0..old.len(), 0..new.len(), true);
    marker.finish()
}

struct Found {
    did: Did,
    what: What,
    parts: Vec<Part>,
    /// This change's part of `Marker::patches`.
    patches: Range<usize>,
    /// Where it is in the newer text.
    range: Range<usize>,
}

struct Marker<'a> {
    old: &'a str,
    new: &'a str,
    plain: &'a HashSet<usize>,
    /// Pieces to put into the newer text, in order.
    patches: Vec<(usize, String)>,
    found: Vec<Found>,
}

/// A block of either text.
struct Piece {
    range: Range<usize>,
    kind: BlockKind,
    code: bool,
    text: String,
}

impl Piece {
    fn is_item(&self) -> bool {
        matches!(
            self.kind,
            BlockKind::ListItem
                | BlockKind::TickItem(_)
                | BlockKind::EnumItem
                | BlockKind::TermItem
        )
    }

    fn what(&self) -> What {
        if self.code {
            return What::Code;
        }
        match self.kind {
            BlockKind::Heading(_) => What::Heading,
            _ if self.is_item() => What::ListItem,
            _ => match lone_call(&self.text).as_deref() {
                Some("table") => What::Table,
                Some("image") => What::Picture,
                Some("figure") => What::Figure,
                Some(_) => What::Call,
                None => What::Paragraph,
            },
        }
    }
}

/// The function's name, when the block is one call and nothing else.
fn lone_call(text: &str) -> Option<String> {
    let root = parse(text);
    let mut name = None;
    for node in root.children() {
        match node.kind() {
            SyntaxKind::Hash | SyntaxKind::Space | SyntaxKind::Label | SyntaxKind::Semicolon => {}
            SyntaxKind::FuncCall if name.is_none() => name = Some(callee(node)),
            _ => return None,
        }
    }
    name
}

fn callee(call: &SyntaxNode) -> String {
    call.children()
        .next()
        .map(|c| c.full_text().to_string())
        .unwrap_or_default()
}

fn is_code(text: &str) -> bool {
    parse(text).children().any(|n| {
        matches!(
            n.kind(),
            SyntaxKind::LetBinding
                | SyntaxKind::SetRule
                | SyntaxKind::ShowRule
                | SyntaxKind::ModuleImport
                | SyntaxKind::ModuleInclude
                | SyntaxKind::Conditional
                | SyntaxKind::ForLoop
                | SyntaxKind::WhileLoop
                | SyntaxKind::CodeBlock
                | SyntaxKind::Contextual
                | SyntaxKind::DestructAssignment
                | SyntaxKind::FuncReturn
        )
    })
}

fn pieces(text: &str, within: &Range<usize>) -> Vec<Piece> {
    let document = Document::open(&text[within.clone()], Config::default());
    document
        .blocks()
        .iter()
        .filter(|b| !matches!(b.kind, BlockKind::Break | BlockKind::Comment))
        .filter_map(|b| {
            let range = b.range.start + within.start..b.range.end + within.start;
            let body = text[range.clone()].trim_end();
            (!body.is_empty()).then(|| Piece {
                range: range.start..range.start + body.len(),
                kind: b.kind.clone(),
                code: is_code(body),
                text: body.to_string(),
            })
        })
        .collect()
}

/// How alike two blocks are, from 0 to 1, by the words they share.
fn alike(a: &Piece, b: &Piece) -> f64 {
    if a.code != b.code {
        return 0.0;
    }
    let words = |t: &str| {
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    let (a, b) = (words(&a.text), words(&b.text));
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for w in &a {
        *counts.entry(w).or_default() += 1;
    }
    let shared = b
        .iter()
        .filter(|w| {
            counts
                .get_mut(w.as_str())
                .is_some_and(|n| std::mem::replace(n, n.saturating_sub(1)) > 0)
        })
        .count();
    2.0 * shared as f64 / (a.len() + b.len()) as f64
}

/// Blocks less alike than this are one removed and one added.
const ALIKE: f64 = 0.4;

/// Pairs `old` with `new` in order, so that the pairs are as alike as they
/// can be.
fn pair(old: &[Piece], new: &[Piece]) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (old.len(), new.len());
    // A gap this large is a rewrite. Matching it up would be slow and
    // tell the reader little.
    let small = n * m <= 40_000;
    let mut best = vec![vec![0.0_f64; m + 1]; if small { n + 1 } else { 0 }];
    let mut score = vec![vec![0.0_f64; m]; if small { n } else { 0 }];
    if small {
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                let s = alike(&old[i], &new[j]);
                score[i][j] = if s >= ALIKE { s } else { 0.0 };
                best[i][j] = (best[i + 1][j + 1] + score[i][j])
                    .max(best[i + 1][j])
                    .max(best[i][j + 1]);
            }
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m && small {
        if score[i][j] > 0.0 && best[i][j] == best[i + 1][j + 1] + score[i][j] {
            out.push((Some(i), Some(j)));
            i += 1;
            j += 1;
        } else if best[i][j] == best[i + 1][j] {
            out.push((Some(i), None));
            i += 1;
        } else {
            out.push((None, Some(j)));
            j += 1;
        }
    }
    out.extend((i..n).map(|i| (Some(i), None)));
    out.extend((j..m).map(|j| (None, Some(j))));
    out
}

/// A word, a space, or a piece of markup that is taken as a whole.
#[derive(Debug, Clone)]
struct Token {
    range: Range<usize>,
    /// The source, less any label: a renamed label is not a change to read.
    key: String,
    /// What a reader sees.
    plain: String,
    kind: TokenKind,
}

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Word,
    /// Spaces and marks between words, which match by chance.
    Weak,
    /// A comment, which is never marked.
    Comment,
    /// Strong or emphasised text, or a call, and the content in it.
    Holds {
        name: String,
        contents: Vec<Range<usize>>,
    },
    Whole,
}

fn tokens(node: &LinkedNode, at: usize, text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut hash = None;
    // The end of the last thing a label could belong to.
    let mut labelled: Option<usize> = None;
    for child in node.children() {
        let range = child.range().start + at..child.range().end + at;
        let mut add = |range: Range<usize>, plain: String, kind: TokenKind| {
            out.push(Token {
                key: text[range.clone()].to_string(),
                range,
                plain,
                kind,
            });
        };
        match child.kind() {
            SyntaxKind::Hash => {
                hash = Some(range.start);
                continue;
            }
            SyntaxKind::Text => {
                for (range, word) in words(&text[range.clone()], range.start) {
                    let plain = text[range.clone()].to_string();
                    let kind = if word {
                        TokenKind::Word
                    } else {
                        TokenKind::Weak
                    };
                    add(range, plain, kind);
                }
            }
            SyntaxKind::Space | SyntaxKind::Parbreak | SyntaxKind::Linebreak => {
                add(range, " ".into(), TokenKind::Weak);
                if child.kind() == SyntaxKind::Space
                    && let Some(space) = out.last_mut()
                {
                    // Where the source's lines end is not a change to read.
                    space.key = " ".into();
                }
                continue;
            }
            SyntaxKind::Escape | SyntaxKind::Shorthand | SyntaxKind::SmartQuote => {
                add(range, plain(child.get()), TokenKind::Weak);
            }
            SyntaxKind::LineComment | SyntaxKind::BlockComment => {
                add(range, String::new(), TokenKind::Comment);
                continue;
            }
            SyntaxKind::Semicolon | SyntaxKind::Label => {
                // Belongs to what came before it, spaces and all.
                if let Some(owner) = labelled {
                    out.truncate(owner + 1);
                    out[owner].range.end = range.end;
                } else {
                    add(range, String::new(), TokenKind::Comment);
                }
                continue;
            }
            SyntaxKind::Strong | SyntaxKind::Emph => {
                let contents = child
                    .children()
                    .filter(|c| c.kind() == SyntaxKind::Markup)
                    .map(|c| c.range().start + at..c.range().end + at)
                    .collect();
                let name = format!("{:?}", child.kind());
                add(
                    range,
                    plain(child.get()),
                    TokenKind::Holds { name, contents },
                );
            }
            SyntaxKind::FuncCall => {
                let start = hash.take().unwrap_or(range.start);
                let mut contents = Vec::new();
                find_contents(&child, at, &mut contents);
                let name = callee(child.get());
                add(
                    start..range.end,
                    plain(child.get()),
                    TokenKind::Holds { name, contents },
                );
            }
            _ => {
                let start = hash.take().unwrap_or(range.start);
                add(start..range.end, plain(child.get()), TokenKind::Whole);
            }
        }
        labelled = Some(out.len() - 1);
        hash = None;
    }
    out
}

/// The insides of the content blocks in a call's arguments, also those of
/// calls and arrays among them.
fn find_contents(node: &LinkedNode, at: usize, out: &mut Vec<Range<usize>>) {
    for child in node.children() {
        match child.kind() {
            SyntaxKind::ContentBlock => out.extend(
                child
                    .children()
                    .filter(|c| c.kind() == SyntaxKind::Markup)
                    .map(|c| c.range().start + at..c.range().end + at),
            ),
            SyntaxKind::Args | SyntaxKind::Named | SyntaxKind::FuncCall | SyntaxKind::Array => {
                find_contents(&child, at, out);
            }
            _ => {}
        }
    }
}

/// Splits text into words and what is between them.
fn words(text: &str, at: usize) -> Vec<(Range<usize>, bool)> {
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    for (i, c) in text.char_indices() {
        let word = c.is_alphanumeric();
        let end = at + i + c.len_utf8();
        match out.last_mut() {
            // Scripts written without spaces go character by character.
            Some((range, true)) if word && !unspaced(c) => range.end = end,
            _ => out.push((at + i..end, word)),
        }
    }
    out
}

fn unspaced(c: char) -> bool {
    matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{3ffff}')
}

/// The words a reader would see, near enough: maths and code as written,
/// a call as the content given to it.
fn plain(node: &SyntaxNode) -> String {
    fn walk(node: &SyntaxNode, out: &mut String) {
        match node.kind() {
            SyntaxKind::Text | SyntaxKind::SmartQuote | SyntaxKind::Link => {
                out.push_str(node.leaf_text());
            }
            SyntaxKind::Shorthand => out.push_str(match node.leaf_text().as_str() {
                "~" => "\u{a0}",
                "--" => "–",
                "---" => "—",
                "..." => "…",
                "-?" => "",
                other => other,
            }),
            SyntaxKind::Escape => {
                let mut whole = String::new();
                crate::collect_plain(node, 0, &(0..node.len()), true, &mut whole);
                out.push_str(&whole);
            }
            SyntaxKind::Space | SyntaxKind::Parbreak | SyntaxKind::Linebreak => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            SyntaxKind::Equation => {
                let text = node.full_text();
                out.push_str(text.trim_matches('$').trim());
            }
            SyntaxKind::Raw => {
                let text = node.full_text();
                out.push_str(text.trim_matches('`').trim());
            }
            SyntaxKind::Ref => out.push_str(&node.full_text()),
            SyntaxKind::Label
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::Str
            | SyntaxKind::Ident
            | SyntaxKind::FieldAccess
            | SyntaxKind::ListMarker
            | SyntaxKind::EnumMarker
            | SyntaxKind::HeadingMarker => {}
            SyntaxKind::ContentBlock => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                node.children().for_each(|c| walk(c, out));
            }
            SyntaxKind::FuncCall if callee(node) == "footnote" => {
                let mut note = String::new();
                node.children().for_each(|c| walk(c, &mut note));
                out.push_str(&format!(" ({})", note.trim()));
            }
            _ => node.children().for_each(|c| walk(c, out)),
        }
    }
    let mut out = String::new();
    walk(node, &mut out);
    out
}

fn string(text: &str) -> String {
    format!(
        "#quoin-removed(\"{}\");",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(['\n', '\r'], " ")
    )
}

impl Marker<'_> {
    fn block_text(&self, new: bool, range: &Range<usize>) -> &str {
        &(if new { self.new } else { self.old })[range.clone()]
    }

    /// Compares two stretches of markup block by block. At the `top` each
    /// block that differs is a change of its own.
    fn blocks(&mut self, old: Range<usize>, new: Range<usize>, top: bool) {
        let before = pieces(self.old, &old);
        let after = pieces(self.new, &new);
        if !top
            && let ([was], [now]) = (&before[..], &after[..])
            && was.code == now.code
        {
            // A table cell or a caption is itself, however much it changes.
            if was.text != now.text {
                self.changed(was, now, false);
            }
            return;
        }
        let keys = |all: &[Piece]| all.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
        let ops = capture_diff_slices(Algorithm::Myers, &keys(&before), &keys(&after));
        // The last block of the newer text gone past.
        let mut last: Option<usize> = None;
        for op in ops {
            let (_, o, n) = op.as_tag_tuple();
            if matches!(op, DiffOp::Equal { .. }) {
                last = Some(n.end - 1);
                continue;
            }
            for (i, j) in pair(&before[o.clone()], &after[n.clone()]) {
                let was = i.map(|i| &before[o.start + i]);
                let now = j.map(|j| (n.start + j, &after[n.start + j]));
                match (was, now) {
                    (Some(was), Some((_, now))) => self.changed(was, now, top),
                    (None, Some((_, now))) => self.added(now, top),
                    (Some(was), None) => {
                        let previous = last.map(|k| &after[k]);
                        let next = after.get(last.map_or(0, |k| k + 1));
                        self.removed(was, previous, next, &new, top);
                    }
                    (None, None) => {}
                }
                if let Some((k, _)) = now {
                    last = Some(k);
                }
            }
        }
    }

    fn begin(&mut self, top: bool, did: Did, what: What, range: Range<usize>) {
        if top {
            self.found.push(Found {
                did,
                what,
                parts: Vec::new(),
                patches: self.patches.len()..self.patches.len(),
                range,
            });
        } else {
            self.part(Did::Kept, " ");
        }
    }

    fn end(&mut self, top: bool) {
        if !top {
            return;
        }
        let number = self.found.len() - 1;
        let Some(change) = self.found.last_mut() else {
            return;
        };
        if self.plain.contains(&number) {
            self.patches.truncate(change.patches.start);
        }
        change.patches.end = self.patches.len();
    }

    fn part(&mut self, did: Did, text: &str) {
        let Some(change) = self.found.last_mut() else {
            return;
        };
        match change.parts.last_mut() {
            Some(last) if last.did == did => last.text.push_str(text),
            _ => change.parts.push(Part {
                did,
                text: text.to_string(),
            }),
        }
    }

    fn put(&mut self, at: usize, text: impl Into<String>) {
        self.patches.push((at, text.into()));
    }

    fn added(&mut self, now: &Piece, top: bool) {
        self.begin(top, Did::Added, now.what(), now.range.clone());
        if now.code {
            self.part(Did::Added, &now.text);
        } else {
            for body in bodies(now) {
                let all = self.read(true, &body);
                self.add_run(&all);
            }
        }
        self.end(top);
    }

    fn removed(
        &mut self,
        was: &Piece,
        previous: Option<&Piece>,
        next: Option<&Piece>,
        within: &Range<usize>,
        top: bool,
    ) {
        let at = previous.map_or(next.map_or(within.start, |n| n.range.start), |p| {
            p.range.end
        });
        self.begin(top, Did::Removed, was.what(), at..at);
        if was.code {
            self.part(Did::Removed, &was.text);
        } else {
            let text = plain(&parse(&was.text));
            let text = text.trim();
            self.part(Did::Removed, text);
            if !text.is_empty() {
                let mark = string(text);
                let between =
                    previous.is_some_and(Piece::is_item) && next.is_some_and(Piece::is_item);
                if between {
                    // A paragraph here would split the list in two, and
                    // start its numbers again.
                    self.put(at, format!("#linebreak();{mark}"));
                } else if previous.is_some() {
                    self.put(at, format!("\n\n{mark}"));
                } else if next.is_some() {
                    self.put(at, format!("{mark}\n\n"));
                } else {
                    self.put(at, mark);
                }
            }
        }
        self.end(top);
    }

    fn changed(&mut self, was: &Piece, now: &Piece, top: bool) {
        self.begin(top, Did::Changed, now.what(), now.range.clone());
        if now.code {
            self.part(Did::Removed, &was.text);
            self.part(Did::Added, &now.text);
        } else {
            let (old, new) = (bodies(was), bodies(now));
            if old.len() == new.len() {
                for (old, new) in old.iter().zip(&new) {
                    let (old, new) = (self.read(false, old), self.read(true, new));
                    self.inline(&old, &new);
                }
            } else {
                let text = plain(&parse(&was.text));
                self.remove_run(new[0].start, &text);
                for body in &new {
                    let all = self.read(true, body);
                    self.add_run(&all);
                }
            }
            if top && let Some(change) = self.found.last() {
                let marked = change.parts.iter().any(|p| p.did != Did::Kept);
                if !marked {
                    if was.kind == now.kind && squash(&was.text) == squash(&now.text) {
                        // Only the spacing of the source differs.
                        self.found.pop();
                        return;
                    }
                    // Something other than words: a heading's level, a
                    // picture's file. The source shows it.
                    self.part_reset(&was.text, &now.text);
                }
            }
        }
        self.end(top);
    }

    fn part_reset(&mut self, old: &str, new: &str) {
        if let Some(change) = self.found.last_mut() {
            change.parts.clear();
        }
        self.part(Did::Removed, old);
        self.part(Did::Added, new);
    }

    fn read(&self, new: bool, range: &Range<usize>) -> Vec<Token> {
        let root = parse(self.block_text(new, range));
        tokens(
            &LinkedNode::new(&root),
            range.start,
            if new { self.new } else { self.old },
        )
    }

    /// Compares two runs of words and markup.
    fn inline(&mut self, old: &[Token], new: &[Token]) {
        let keys = |all: &[Token]| all.iter().map(|t| t.key.clone()).collect::<Vec<_>>();
        let ops = capture_diff_slices(Algorithm::Myers, &keys(old), &keys(new));
        // Spaces and commas match by chance. A match with no word in it,
        // between two changes, is part of the change.
        let mut runs: Vec<(bool, Range<usize>, Range<usize>)> = Vec::new();
        let count = ops.len();
        for (i, op) in ops.iter().enumerate() {
            let (_, o, n) = op.as_tag_tuple();
            let inside = i > 0 && i + 1 < count;
            let same = matches!(op, DiffOp::Equal { .. })
                && !(inside && new[n.clone()].iter().all(|t| t.kind == TokenKind::Weak));
            match runs.last_mut() {
                Some((false, lo, ln)) if !same => {
                    lo.end = o.end;
                    ln.end = n.end;
                }
                _ => runs.push((same, o, n)),
            }
        }
        for (same, o, n) in runs {
            if same {
                let text: String = new[n].iter().map(|t| t.plain.as_str()).collect();
                self.part(Did::Kept, &text);
            } else {
                let at = new
                    .get(n.start)
                    .map(|t| t.range.start)
                    .or(new.last().map(|t| t.range.end));
                self.replaced(&old[o], &new[n], at);
            }
        }
    }

    /// `old` became `new`, which starts at `at`.
    fn replaced(&mut self, old: &[Token], new: &[Token], at: Option<usize>) {
        let name = |t: &Token| match &t.kind {
            TokenKind::Holds { name, contents } if !contents.is_empty() => Some(name.clone()),
            _ => None,
        };
        // The same function on both sides: look inside it.
        let twin = new.iter().enumerate().find_map(|(j, t)| {
            let wanted = name(t)?;
            let i = old.iter().position(|o| name(o).as_ref() == Some(&wanted))?;
            Some((i, j))
        });
        if let Some((i, j)) = twin {
            self.replaced(&old[..i], &new[..j], at);
            self.inside(&old[i], &new[j]);
            self.replaced(&old[i + 1..], &new[j + 1..], Some(new[j].range.end));
            return;
        }
        let gone: String = old.iter().map(|t| t.plain.as_str()).collect();
        if let Some(at) = at {
            self.remove_run(at, &gone);
        }
        self.add_run(new);
    }

    /// Two calls of one function, or two stretches of strong text.
    fn inside(&mut self, old: &Token, new: &Token) {
        let (TokenKind::Holds { contents: o, .. }, TokenKind::Holds { contents: n, .. }) =
            (&old.kind, &new.kind)
        else {
            return;
        };
        let texts = |new: bool, all: &[Range<usize>]| {
            all.iter()
                .map(|r| self.block_text(new, r).to_string())
                .collect::<Vec<_>>()
        };
        let ops = capture_diff_slices(Algorithm::Myers, &texts(false, o), &texts(true, n));
        for op in ops {
            let (_, a, b) = op.as_tag_tuple();
            if matches!(op, DiffOp::Equal { .. }) {
                continue;
            }
            let both = a.len().min(b.len());
            for k in 0..both {
                self.part(Did::Kept, " ");
                self.blocks(o[a.start + k].clone(), n[b.start + k].clone(), false);
            }
            for r in &o[a.start + both..a.end] {
                // A table row that has gone leaves no place to show it.
                let text = plain(&parse(self.block_text(false, r)));
                self.part(Did::Kept, " ");
                self.part(Did::Removed, &text);
            }
            for r in &n[b.start + both..b.end] {
                self.part(Did::Kept, " ");
                let all = self.read(true, r);
                self.add_run(&all);
            }
        }
    }

    fn remove_run(&mut self, at: usize, text: &str) {
        if !text.trim().is_empty() {
            self.part(Did::Removed, text);
            self.put(at, string(text));
        }
    }

    /// Wraps `run` in the mark for added text, in pieces where a comment
    /// is in the way.
    fn add_run(&mut self, run: &[Token]) {
        for run in run.split(|t| t.kind == TokenKind::Comment) {
            let text: String = run.iter().map(|t| t.plain.as_str()).collect();
            if !text.is_empty() {
                self.part(Did::Added, &text);
            }
            // Spaces and line breaks at the ends stay outside the mark.
            let shown =
                |t: &Token| !t.plain.trim().is_empty() || !t.key.trim().is_empty() && t.key != "\\";
            let (Some(first), Some(last)) = (
                run.iter().find(|t| shown(t)),
                run.iter().rfind(|t| shown(t)),
            ) else {
                continue;
            };
            // What looks like a heading or list item at the start of a
            // content block would become one.
            let start = self.new[first.range.start..last.range.end]
                .split_whitespace()
                .next()
                .unwrap_or("");
            let number = start.strip_suffix('.').unwrap_or("");
            let opens = matches!(start, "-" | "+" | "/")
                || start.chars().all(|c| c == '=')
                || !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
            self.put(
                first.range.start,
                if opens {
                    "#quoin-added[#none;"
                } else {
                    "#quoin-added["
                },
            );
            self.put(last.range.end, "];");
        }
    }

    fn finish(self) -> Redline {
        let mut source = String::with_capacity(self.new.len() + MARKS.len() + 64);
        source.push_str(MARKS);
        // Nested calls are gone into after what is around them, so put the
        // pieces in order; those at one place keep theirs.
        let mut order: Vec<usize> = (0..self.patches.len()).collect();
        order.sort_by_key(|&i| self.patches[i].0);
        let mut places = vec![(0, 0); self.patches.len()];
        let mut done = 0;
        for i in order {
            let (at, text) = &self.patches[i];
            source.push_str(&self.new[done..*at]);
            done = *at;
            places[i] = (source.len(), source.len() + text.len());
            source.push_str(text);
        }
        source.push_str(&self.new[done..]);
        let moved = |at: usize| {
            let before: usize = self
                .patches
                .iter()
                .filter(|(p, _)| *p < at)
                .map(|(_, t)| t.len())
                .sum();
            MARKS.len() + at + before
        };
        let changes = self
            .found
            .iter()
            .map(|c| {
                let own = &places[c.patches.clone()];
                let range = match (own.first(), own.last()) {
                    (Some(first), Some(last)) => first.0..last.1,
                    _ => moved(c.range.start)..moved(c.range.end),
                };
                Change {
                    did: c.did,
                    what: c.what,
                    parts: c.parts.clone(),
                    drawn: !own.is_empty(),
                    range,
                }
            })
            .collect();
        Redline { source, changes }
    }
}

/// The parts of a block that hold words: a heading's or an item's text
/// without its marker, a term and its description, or the whole block.
fn bodies(piece: &Piece) -> Vec<Range<usize>> {
    let at = piece.range.start;
    if matches!(piece.kind, BlockKind::Heading(_)) || piece.is_item() {
        let root = parse(&piece.text);
        let linked = LinkedNode::new(&root);
        let found: Vec<_> = linked
            .children()
            .find(|c| {
                matches!(
                    c.kind(),
                    SyntaxKind::Heading
                        | SyntaxKind::ListItem
                        | SyntaxKind::EnumItem
                        | SyntaxKind::TermItem
                )
            })
            .into_iter()
            .flat_map(|c| c.children().collect::<Vec<_>>())
            .filter(|c| c.kind() == SyntaxKind::Markup)
            .map(|c| c.range().start + at..c.range().end + at)
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    vec![piece.range.clone()]
}

/// The source without its spaces, to tell a change from a new layout of it.
fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
