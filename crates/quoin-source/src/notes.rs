//! Changing what a footnote says, where a link goes and what a reference
//! points at, once they are in the document (#186). Each change touches only
//! what changed, so emphasis in a note and a citation's page number stay.

use std::ops::Range;

use serde::Serialize;
use similar::{Algorithm, DiffOp, capture_diff_slices};
use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::marks::{GIVEN, only_gives};
use crate::reading::{Cell, cells};
use crate::turned::Way;
use crate::{Arg, BlockView, Document, EditError, Inline, Patch, PhraseError};
use crate::{callee_name, escape_text, joins_call, string_literal};

/// A footnote and its words, for changing them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// The whole call, from its `#`.
    pub range: Range<usize>,
    /// The words as a reader sees them. Anything that is not text stands in
    /// for itself, such as `@smith` or `$x$`.
    pub words: String,
}

/// Whether `label` is one that a reference can name.
pub(crate) fn is_label(label: &str) -> bool {
    !label.is_empty() && label.chars().all(in_label) && !label.ends_with(['.', ':'])
}

fn in_label(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

/// The words after a reference, as Typst content. Nothing when there are
/// none.
fn supplement(words: &str) -> Option<String> {
    // Not at a space that keeps "p." and its number on one line.
    let words = words.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    (!words.is_empty()).then(|| format!("[{}]", escape_text(&words, None, Some(']'))))
}

/// Whether `node`, or the inside of a content block, is words and emphasis
/// and nothing else, so that a reading of it holds all there is.
fn only_words(node: &typst_syntax::SyntaxNode) -> bool {
    match node.kind() {
        SyntaxKind::Str
        | SyntaxKind::Text
        | SyntaxKind::Space
        | SyntaxKind::Escape
        | SyntaxKind::Shorthand
        | SyntaxKind::SmartQuote
        | SyntaxKind::Star
        | SyntaxKind::Underscore
        | SyntaxKind::LeftBracket
        | SyntaxKind::RightBracket => true,
        SyntaxKind::ContentBlock | SyntaxKind::Markup | SyntaxKind::Strong | SyntaxKind::Emph => {
            node.children().all(only_words)
        }
        _ => false,
    }
}

/// A reference to `label` with `words` after it, written between `before`
/// and `after`.
pub(crate) fn reference(label: &str, words: &str, before: &str, after: &str) -> String {
    let words = supplement(words);
    let runs_in = before
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);
    // `@label[` would take what is in the brackets for its own. A full stop
    // or colon that ends a sentence is no part of the name.
    let joined = after.split(|c| !in_label(c)).next().unwrap_or("");
    let runs_on = words.is_none()
        && (after.starts_with('[') || !joined.trim_end_matches(['.', ':']).is_empty());
    if !runs_in && !runs_on {
        return format!("@{label}{}", words.unwrap_or_default());
    }
    let words = words.map_or(String::new(), |w| format!(", supplement: {w}"));
    let end = if joins_call(after) { ";" } else { "" };
    format!("#ref(<{label}>{words}){end}")
}

/// A reference to the page that `label` is on, written before `after`.
pub(crate) fn page_reference(label: &str, after: &str) -> String {
    let end = if joins_call(after) { ";" } else { "" };
    format!("#ref(<{label}>, form: \"page\"){end}")
}

/// Calls that only dress the words they hold: an empty one is nothing.
const DRESS: &[&str] = &[
    "link",
    "strong",
    "emph",
    "underline",
    "strike",
    "highlight",
    "smallcaps",
    "sub",
    "super",
];

/// Whether a call to `text` with these arguments only gives its words a
/// colour, or only a size.
fn only_one(args: &[Arg]) -> bool {
    let mut given = 0;
    args.iter().all(|a| match a {
        Arg::Content { name: None, .. } => true,
        Arg::Value { name, .. } | Arg::Call { name, .. } => {
            given += 1;
            given == 1 && name.as_deref().is_some_and(|n| GIVEN.contains(&n))
        }
        _ => false,
    })
}

/// Whether `url` is an address a link may go to.
pub(crate) fn address_ok(url: &str) -> bool {
    ["https://", "http://", "mailto:", "tel:"]
        .iter()
        .any(|s| url.starts_with(s) && url.len() > s.len())
        && !url.chars().any(char::is_whitespace)
}

/// The footnotes among `inlines`, those inside captions and cells too.
fn notes_in(inlines: &[Inline], out: &mut Vec<(Range<usize>, Vec<Cell>)>) {
    fn in_args(args: &[Arg], out: &mut Vec<(Range<usize>, Vec<Cell>)>) {
        for a in args {
            match a {
                Arg::Content { inlines, .. } => notes_in(inlines, out),
                Arg::Call { args, .. } => in_args(args, out),
                Arg::Value { .. } | Arg::Chip { .. } => {}
            }
        }
    }
    for i in inlines {
        let Inline::Call {
            name, args, range, ..
        } = i
        else {
            continue;
        };
        if name == "footnote" {
            let body = args.iter().find_map(|a| match a {
                Arg::Content {
                    name: None,
                    inlines,
                    ..
                } => Some(inlines),
                _ => None,
            });
            // `#footnote(<other>)` repeats a note and has no words.
            if let Some(body) = body {
                let mut row = Vec::new();
                cells(body, &mut row);
                out.push((range.clone(), row));
            }
        }
        in_args(args, out);
    }
}

/// `text` in words and the characters between them.
fn tokens(text: &[char]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_word = false;
    for &c in text {
        let word = c.is_alphanumeric();
        match out.last_mut() {
            Some(last) if word && in_word => last.push(c),
            _ => out.push(c.to_string()),
        }
        in_word = word;
    }
    out
}

impl Document {
    /// Every footnote that has words of its own, in the order of the source.
    pub fn notes(&self) -> Vec<Note> {
        Note::all(&self.view())
    }
}

impl Note {
    /// The footnotes of a document whose view is `blocks`, where that has
    /// been worked out already.
    pub fn all(blocks: &[BlockView]) -> Vec<Self> {
        let mut found = Vec::new();
        for b in blocks {
            notes_in(&b.inlines, &mut found);
        }
        found
            .into_iter()
            .map(|(range, row)| Note {
                range,
                words: row.iter().map(|c| c.ch).collect(),
            })
            .collect()
    }
}

impl Document {
    /// Patch to make the footnote at `call` read `words`, where it now reads
    /// as [`Document::notes`] says. Only the words that differ are written,
    /// so what is emphasised or cited in the rest of the note stays.
    pub fn set_note(&self, call: Range<usize>, words: &str) -> Result<Patch, PhraseError> {
        let mut found = Vec::new();
        for b in self.view() {
            notes_in(&b.inlines, &mut found);
        }
        let row = found
            .into_iter()
            .find_map(|(range, row)| (range == call).then_some(row))
            .ok_or(EditError::WrongKind)?;
        self.owned_block_for(&call)?;
        let old: Vec<char> = row.iter().map(|c| c.ch).collect();
        let new: Vec<char> = words.chars().collect();
        if old == new {
            return Err(PhraseError::Same);
        }
        if words.trim().is_empty() {
            return Err(PhraseError::Empties);
        }
        let s = self.source();
        if row.is_empty() {
            // `#footnote[]`: between the brackets.
            if words.contains(['\n', '\r']) || !s[call.clone()].ends_with("[]") {
                return Err(EditError::WrongKind.into());
            }
            return Ok(Patch {
                range: call.end - 1..call.end - 1,
                text: escape_text(words, Some('['), Some(']')),
            });
        }
        let (a, b) = (tokens(&old), tokens(&new));
        let place = |all: &[String], n: usize| -> usize {
            all[..n].iter().map(|t| t.chars().count()).sum()
        };
        let mut changes: Vec<(Range<usize>, String)> = Vec::new();
        for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
            if matches!(op, DiffOp::Equal { .. }) {
                continue;
            }
            let (_, o, n) = op.as_tag_tuple();
            let was = place(&a, o.start)..place(&a, o.end);
            let now = &new[place(&b, n.start)..place(&b, n.end)];
            // A word that only grew or shrank keeps the letters it has.
            let most = was.len().min(now.len());
            let head = (0..most)
                .take_while(|&k| old[was.start + k] == now[k])
                .count();
            let tail = (0..most - head)
                .take_while(|&k| old[was.end - 1 - k] == now[now.len() - 1 - k])
                .count();
            let words: String = now[head..now.len() - tail].iter().collect();
            if words.contains(['\n', '\r']) {
                return Err(EditError::LineBreak.into());
            }
            let range = self.source_of(&row, was.start + head..was.end - tail, words.is_empty())?;
            let text = escape_text(
                &words,
                s[..range.start].chars().next_back(),
                s[range.end..].chars().next(),
            );
            changes.push((range, text));
        }
        let (Some(first), Some(last)) = (changes.first(), changes.last()) else {
            return Err(PhraseError::Same);
        };
        let whole = first.0.start..last.0.end;
        let mut text = String::new();
        let mut at = whole.start;
        for (range, new) in &changes {
            if range.start < at {
                return Err(PhraseError::CrossesMarkup);
            }
            text.push_str(&s[at..range.start]);
            text.push_str(new);
            at = range.end;
        }
        let patch = Patch { range: whole, text };
        // Tried on a copy: the note must read as asked.
        let mut copy = self.clone();
        copy.apply(&patch)?;
        let end = call.end - patch.range.len() + patch.text.len();
        let reads = copy
            .notes()
            .into_iter()
            .find(|n| n.range == (call.start..end));
        match reads {
            Some(n) if crate::reading::same_reading(&n.words, words) => Ok(patch),
            _ => Err(EditError::BreaksSyntax.into()),
        }
    }

    /// Patch to have the reference at `reference` say the page that `label`
    /// is on, or with `page` false what it is, whatever it says now.
    pub fn turn_reference(
        &self,
        reference: Range<usize>,
        label: &str,
        page: bool,
    ) -> Result<Patch, EditError> {
        // It has to be one, and `label` a name.
        self.point_reference(reference.clone(), label, None)?;
        let s = self.source();
        let mut range = reference;
        // What ends the call would be a semicolon after a sign.
        if s[range.clone()].starts_with('#') && s[range.end..].starts_with(';') {
            range.end += 1;
        }
        let (before, after) = (&s[..range.start], &s[range.end..]);
        let text = match page {
            true => page_reference(label, after),
            false => crate::notes::reference(label, "", before, after),
        };
        Ok(Patch { range, text })
    }

    /// Patch to send the link at `link`, a call or a bare address, to `url`.
    /// The words of the link stay as they are.
    pub fn set_link(&self, link: Range<usize>, url: &str) -> Result<Patch, EditError> {
        if !address_ok(url) {
            return Err(EditError::WrongKind);
        }
        self.owned_block_for(&link)?;
        if let Some(node) = crate::find_node(self.src.root(), 0, &link)
            && node.kind() == SyntaxKind::Link
        {
            return Ok(Patch {
                range: link,
                text: format!("#link({})", string_literal(url)),
            });
        }
        let args = self.call_args(&link, "link")?;
        let to = args
            .children()
            .find(|c| c.kind() == SyntaxKind::Str)
            .ok_or(EditError::Locked)?;
        Ok(Patch {
            range: to.range(),
            text: string_literal(url),
        })
    }

    /// Patch to take away the link at `link` and keep its words.
    pub fn remove_link(&self, link: Range<usize>) -> Result<Patch, EditError> {
        self.owned_block_for(&link)?;
        let args = self.call_args(&link, "link")?;
        let body = args
            .children()
            .find(|c| c.kind() == SyntaxKind::ContentBlock)
            .ok_or(EditError::WrongKind)?
            .range();
        Ok(Patch {
            text: self.source()[body.start + 1..body.end - 1].to_string(),
            range: link,
        })
    }

    /// Patch to point the cross-reference or citation at `reference` at
    /// `label` instead. `words` are its page number or other words after it;
    /// empty takes them away, and `None` leaves them as they are.
    pub fn point_reference(
        &self,
        reference: Range<usize>,
        label: &str,
        words: Option<&str>,
    ) -> Result<Patch, EditError> {
        if !is_label(label) {
            return Err(EditError::WrongKind);
        }
        self.owned_block_for(&reference)?;
        let s = self.source();
        if let Some(node) = crate::find_node(self.src.root(), 0, &reference)
            && matches!(node.kind(), SyntaxKind::Ref | SyntaxKind::RefMarker)
        {
            if let Some(words) = words {
                let block = node
                    .children()
                    .find(|c| c.kind() == SyntaxKind::ContentBlock);
                if !words.is_empty() && !block.is_none_or(only_words) {
                    return Err(EditError::WordsByHand);
                }
                let (before, after) = (&s[..reference.start], &s[reference.end..]);
                return Ok(Patch {
                    text: crate::notes::reference(label, words, before, after),
                    range: reference,
                });
            }
            let start = reference.start + 1;
            let marker = s[start..reference.end]
                .find('[')
                .map_or(reference.end, |i| start + i);
            return Ok(Patch {
                range: start..marker,
                text: label.to_string(),
            });
        }
        let args = self
            .call_args(&reference, "ref")
            .or_else(|_| self.call_args(&reference, "cite"))?;
        let key = args
            .children()
            .find(|c| c.kind() == SyntaxKind::Label)
            .ok_or(EditError::Locked)?;
        let label = format!("<{label}>");
        let Some(words) = words else {
            return Ok(Patch {
                range: key.range(),
                text: label,
            });
        };
        let written = args.children().find(|a| {
            a.kind() == SyntaxKind::Named
                && a.children()
                    .next()
                    .is_some_and(|n| n.leaf_text() == "supplement")
        });
        let value = written.as_ref().and_then(|a| a.children().next_back());
        if !words.is_empty() && !value.is_none_or(|v| only_words(&v)) {
            return Err(EditError::WordsByHand);
        }
        let mut changes = vec![(key.range(), label)];
        match (written, supplement(words)) {
            (Some(a), Some(words)) => changes.push((a.range(), format!("supplement: {words}"))),
            (None, Some(words)) => changes[0].1 += &format!(", supplement: {words}"),
            // With the comma before it, or after it when it comes first.
            (Some(a), None) => {
                let comma = |s: &str| s.trim_end().ends_with(',');
                let r = a.range();
                let before = &s[args.offset() + 1..r.start];
                let gone = if comma(before) {
                    r.start - before.len() + before.trim_end().len() - 1..r.end
                } else {
                    let after = s[r.end..].trim_start().trim_start_matches(',').trim_start();
                    r.start..s.len() - after.len()
                };
                changes.push((gone, String::new()));
            }
            (None, None) => {}
        }
        changes.sort_by_key(|(r, _)| r.start);
        let mut text = String::new();
        let mut at = reference.start;
        for (range, new) in changes {
            text.push_str(&s[at..range.start]);
            text.push_str(&new);
            at = range.end;
        }
        text.push_str(&s[at..reference.end]);
        Ok(Patch {
            range: reference,
            text,
        })
    }

    /// The arguments of the call to `name` at exactly `call`, its `#`
    /// included.
    fn call_args(&self, call: &Range<usize>, name: &str) -> Result<LinkedNode<'_>, EditError> {
        if !self
            .source()
            .get(call.clone())
            .is_some_and(|t| t.starts_with('#'))
        {
            return Err(EditError::WrongKind);
        }
        let end = call.start + self.source()[call.clone()].trim_end_matches(';').len();
        let mut node = LinkedNode::new(self.src.root())
            .leaf_at(call.start + 1, Side::After)
            .ok_or(EditError::WrongKind)?;
        loop {
            if node.kind() == SyntaxKind::FuncCall && node.range() == (call.start + 1..end) {
                break;
            }
            node = node.parent().cloned().ok_or(EditError::WrongKind)?;
        }
        if node.children().next().and_then(|c| callee_name(c.get())) != Some(name.to_string()) {
            return Err(EditError::WrongKind);
        }
        node.children()
            .find(|c| c.kind() == SyntaxKind::Args)
            .ok_or(EditError::WrongKind)
    }

    /// The brackets around `at`, innermost, of a call that does more than
    /// dress the words in them, such as a note.
    pub(crate) fn held_in(&self, at: usize) -> Option<Range<usize>> {
        let mut found = None;
        let mut node = LinkedNode::new(self.src.root());
        let mut dresses = false;
        loop {
            match node.kind() {
                SyntaxKind::FuncCall => dresses = self.call_dresses(&node),
                SyntaxKind::ContentBlock if !dresses => found = Some(node.range()),
                _ => {}
            }
            let next = node
                .children()
                .find(|c| c.range().start < at && at < c.range().end);
            match next {
                Some(child) => node = child,
                None => return found,
            }
        }
    }

    /// The bold and italic text, links and other calls that dress words
    /// around `at`, innermost first: the whole of each, what opens it and
    /// what closes it.
    pub(crate) fn dress_around(&self, at: usize) -> Vec<(Range<usize>, String, String)> {
        let s = self.source();
        let mut out = Vec::new();
        let mut node = LinkedNode::new(self.src.root());
        loop {
            let r = node.range();
            match node.kind() {
                SyntaxKind::Strong | SyntaxKind::Emph => {
                    let mark = s[r.start..r.start + 1].to_string();
                    out.insert(0, (r, mark.clone(), mark));
                }
                SyntaxKind::FuncCall if s[..r.start].ends_with('#') => {
                    let body = node
                        .children()
                        .next_back()
                        .and_then(|args| args.children().next_back());
                    if let Some(body) = body
                        && body.kind() == SyntaxKind::ContentBlock
                        && self.call_dresses(&node)
                    {
                        let end = r.end + usize::from(s[r.end..].starts_with(';'));
                        out.insert(
                            0,
                            (
                                r.start - 1..end,
                                s[r.start - 1..body.range().start + 1].to_string(),
                                s[r.end - 1..end].to_string(),
                            ),
                        );
                    }
                }
                _ => {}
            }
            let next = node
                .children()
                .find(|c| c.range().start < at && at < c.range().end);
            match next {
                Some(child) => node = child,
                None => return out,
            }
        }
    }

    /// Whether `call` only dresses the words it holds.
    pub(crate) fn call_dresses(&self, call: &LinkedNode) -> bool {
        let mut parts = call.children();
        let name = parts.next().and_then(|c| callee_name(c.get()));
        name.is_some_and(|name| {
            self.dresses(&name)
                || (name == "rotate" && Way::of(call.get()).is_some())
                || (name == "text"
                    && parts
                        .next_back()
                        .is_some_and(|a| only_gives(a.get()).is_some()))
        })
    }

    /// Whether the call to `name` with `args` only dresses the words it
    /// holds, or gives them a colour or a size.
    pub(crate) fn only_dresses(&self, name: &str, args: &[Arg]) -> bool {
        self.dresses(name) || name == "rotate" || (name == "text" && only_one(args))
    }

    /// Whether the call to `name` only dresses the words it holds.
    fn dresses(&self, name: &str) -> bool {
        DRESS.contains(&name) || self.config.character_styles.iter().any(|c| c == name)
    }

    /// `range` with each end that lies at the edge of a link or other
    /// dressed words moved outside them, where the other end is outside too.
    /// Then what to close and what to open for the dressed words that the
    /// range takes only a part of.
    pub(crate) fn crossing_dress(&self, range: Range<usize>) -> (Range<usize>, String, String) {
        let (mut start, mut end) = (range.start, range.end);
        let (mut closes, mut opens) = (String::new(), String::new());
        if range.is_empty() || end > self.source().len() {
            return (range, closes, opens);
        }
        let (first, last) = (self.dress_around(start), self.dress_around(end));
        let shared = |others: &[(Range<usize>, String, String)], whole: &Range<usize>| {
            others.iter().any(|(r, ..)| r == whole)
        };
        for (whole, open, close) in first.iter().filter(|d| !shared(&last, &d.0)) {
            if closes.is_empty() && start <= whole.start + open.len() {
                start = whole.start;
            } else {
                closes.push_str(close);
            }
        }
        for (whole, open, close) in last.iter().filter(|d| !shared(&first, &d.0)) {
            if opens.is_empty() && end >= whole.end - close.len() {
                end = whole.end;
            } else {
                opens.insert_str(0, open);
            }
        }
        (start..end, closes, opens)
    }

    /// `range` moved outside the dressed words it takes in whole, as
    /// [`Document::crossing_dress`] does.
    pub(crate) fn whole_dress(&self, range: Range<usize>) -> Range<usize> {
        match self.crossing_dress(range.clone()) {
            (whole, closes, opens) if closes.is_empty() && opens.is_empty() => whole,
            _ => range,
        }
    }

    /// Patch to correct a word that is dressed only in part, such as
    /// `un#strong[braek]able`. Only the letters that differ change. Where
    /// they are not all dressed alike, the new ones look as the first does.
    pub(crate) fn replace_dressed(
        &self,
        range: Range<usize>,
        text: &str,
    ) -> Result<Patch, EditError> {
        let mut row = Vec::new();
        for b in self.view() {
            if b.range.start < range.end && range.start < b.range.end {
                self.letters(&b.inlines, &range, &mut row)?;
            }
        }
        let was: Vec<char> = row.iter().map(|c| c.ch).collect();
        let now: Vec<char> = text.chars().collect();
        let short = was.len().min(now.len());
        let head = (0..short).take_while(|&k| was[k] == now[k]).count();
        let tail = (0..short - head)
            .take_while(|&k| was[was.len() - 1 - k] == now[now.len() - 1 - k])
            .count();
        let changed = head..was.len() - tail;
        let middle: String = now[head..now.len() - tail].iter().collect();
        let Ok(gone) = self.source_of(&row, changed.clone(), middle.is_empty()) else {
            return Ok(self.combine(self.put_over(&row[changed], &middle)?));
        };
        let gone = if middle.is_empty() {
            self.with_empty_dress(gone)
        } else {
            gone
        };
        let s = self.source();
        Ok(Patch {
            text: escape_text(
                &middle,
                s[..gone.start].chars().next_back(),
                s[gone.end..].chars().next(),
            ),
            range: gone,
        })
    }

    /// The plain letters of `inlines` that lie in `range`, through any
    /// dressing. Anything else there is refused.
    fn letters(
        &self,
        inlines: &[Inline],
        range: &Range<usize>,
        out: &mut Vec<Cell>,
    ) -> Result<(), EditError> {
        for i in inlines {
            match i {
                Inline::Text { range: r, .. } if r.start < range.end && range.start < r.end => {
                    let mut own = Vec::new();
                    cells(std::slice::from_ref(i), &mut own);
                    out.extend(
                        own.into_iter()
                            .filter(|c| range.start <= c.range.start && c.range.end <= range.end),
                    );
                }
                Inline::Call { name, args, .. } if self.only_dresses(name, args) => {
                    for a in args {
                        if let Arg::Content { inlines, .. } = a {
                            self.letters(inlines, range, out)?;
                        }
                    }
                }
                Inline::Text { .. } => {}
                other => {
                    let mut own = Vec::new();
                    cells(std::slice::from_ref(other), &mut own);
                    if own
                        .iter()
                        .any(|c| c.range.start < range.end && range.start < c.range.end)
                    {
                        return Err(EditError::WrongKind);
                    }
                }
            }
        }
        Ok(())
    }

    /// `patch`, with a second `;` where the text after it starts with one
    /// that Typst would now take as the end of the code before it, and so
    /// no longer print.
    pub fn keep_semicolon(&self, patch: Patch) -> Patch {
        let s = self.source();
        if !s[patch.range.end..].starts_with(';') || !patch.text.ends_with([']', ')']) {
            return patch;
        }
        let ends_code = |source: &typst_syntax::Source, at: usize| {
            LinkedNode::new(source.root())
                .leaf_at(at, Side::After)
                .is_some_and(|n| n.kind() == SyntaxKind::Semicolon)
        };
        let mut next = self.src.clone();
        next.edit(patch.range.clone(), &patch.text);
        if ends_code(&self.src, patch.range.end)
            || !ends_code(&next, patch.range.start + patch.text.len())
        {
            return patch;
        }
        Patch {
            text: format!("{};", patch.text),
            ..patch
        }
    }

    /// `gone` widened to the whole call when it is all that a link or
    /// another call that only dresses words holds. What was left would show
    /// nothing, and nobody could find it to take it out.
    pub(crate) fn with_empty_dress(&self, mut gone: Range<usize>) -> Range<usize> {
        let s = self.source();
        while !gone.is_empty() {
            // Bold or italic with nothing in it prints as nothing.
            if let Some(whole) = self.signs_round(&gone) {
                gone = whole;
                continue;
            }
            if !s[..gone.start].ends_with('[') || !s[gone.end..].starts_with(']') {
                break;
            }
            let Some(leaf) = LinkedNode::new(self.src.root()).leaf_at(gone.end, Side::After) else {
                break;
            };
            let call = std::iter::successors(Some(leaf), |n| n.parent().cloned())
                .find(|n| n.kind() == SyntaxKind::FuncCall);
            let Some(call) = call.filter(|c| c.range().end == gone.end + 1) else {
                break;
            };
            let dresses = self.call_dresses(&call);
            let start = call.range().start;
            if !dresses || !s[..start].ends_with('#') {
                break;
            }
            let end = gone.end + 1;
            gone = start - 1..end + usize::from(s[end..].starts_with(';'));
        }
        gone
    }

    /// `*bold*` or `_italic_` whose words are `all`, with its signs.
    fn signs_round(&self, all: &Range<usize>) -> Option<Range<usize>> {
        let whole = all.start.checked_sub(1)?..all.end + 1;
        let inside = LinkedNode::new(self.src.root()).leaf_at(all.start, Side::After)?;
        std::iter::successors(Some(inside), |n| n.parent().cloned())
            .take_while(|n| n.range().start >= whole.start)
            .find(|n| {
                matches!(n.kind(), SyntaxKind::Strong | SyntaxKind::Emph) && n.range() == whole
            })
            .map(|_| whole)
    }

    /// `patch`, which puts text in at one place, with a `;` first where the
    /// text would otherwise carry on the code before it: a bracket typed
    /// after a link, or the letter after its full stop. Typst takes the
    /// semicolon as the end of the code and never prints it.
    pub(crate) fn apart_from_code(&self, patch: Patch) -> Patch {
        let s = self.source();
        let at = patch.range.start;
        if !patch.range.is_empty() {
            return patch;
        }
        if patch.text.starts_with(';') {
            // The first one is the end of the code, and the second is read.
            let mut next = self.src.clone();
            next.edit(patch.range.clone(), &patch.text);
            let taken = LinkedNode::new(next.root())
                .leaf_at(at, Side::After)
                .is_some_and(|n| n.kind() == SyntaxKind::Semicolon);
            return Patch {
                text: format!("{}{}", if taken { ";" } else { "" }, patch.text),
                ..patch
            };
        }
        let typed = patch.text.trim_start_matches('\\');
        let dot = s[..at].ends_with('.');
        let end = if dot { at - 1 } else { at };
        let carries = if dot {
            typed.starts_with(|c: char| c.is_alphabetic() || c == '_')
        } else {
            typed.starts_with(['(', '[', '.'])
        };
        if !carries || !s[..end].ends_with([']', ')']) {
            return patch;
        }
        // How many pieces of code run on past `end`.
        let past = |root: LinkedNode, text: &str| {
            std::iter::successors(root.leaf_at(end, Side::After), |n| n.parent().cloned())
                .filter(|n| matches!(n.kind(), SyntaxKind::FuncCall | SyntaxKind::FieldAccess))
                .filter(|n| n.range().start < end && end < n.range().end)
                .filter(|n| text[..n.range().start].ends_with('#'))
                .count()
        };
        let mut next = self.src.clone();
        next.edit(patch.range.clone(), &patch.text);
        if past(LinkedNode::new(next.root()), next.text())
            <= past(LinkedNode::new(self.src.root()), s)
        {
            return patch;
        }
        Patch {
            text: format!(";{}{}", &s[end..at], patch.text),
            range: end..at,
        }
    }
}
