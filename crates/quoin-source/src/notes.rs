//! Changing what a footnote says, where a link goes and what a reference
//! points at, once they are in the document (#186). Each change touches only
//! what changed, so emphasis in a note and a citation's page number stay.

use std::ops::Range;

use serde::Serialize;
use similar::{Algorithm, DiffOp, capture_diff_slices};
use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::reading::{Cell, cells};
use crate::{Arg, Document, EditError, Inline, Patch, PhraseError};
use crate::{callee_name, escape_text, string_literal};

/// A footnote and its words, for changing them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// The whole call, from its `#`.
    pub range: Range<usize>,
    /// The words as a reader sees them. Anything that is not text stands in
    /// for itself, such as `@smith` or `$x$`.
    pub words: String,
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

/// Whether `url` is an address a link may go to.
pub(crate) fn address_ok(url: &str) -> bool {
    ["https://", "http://", "mailto:"]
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
        let mut found = Vec::new();
        for b in self.view() {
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
    /// `label` instead. Its page number or other words after it stay.
    pub fn point_reference(
        &self,
        reference: Range<usize>,
        label: &str,
    ) -> Result<Patch, EditError> {
        let name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.');
        if label.is_empty() || !label.chars().all(name) || label.ends_with(['.', ':']) {
            return Err(EditError::WrongKind);
        }
        self.owned_block_for(&reference)?;
        let s = self.source();
        if let Some(node) = crate::find_node(self.src.root(), 0, &reference)
            && matches!(node.kind(), SyntaxKind::Ref | SyntaxKind::RefMarker)
        {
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
        Ok(Patch {
            range: key.range(),
            text: format!("<{label}>"),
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

    /// `gone` widened to the whole call when it is all that a link or
    /// another call that only dresses words holds. What was left would show
    /// nothing, and nobody could find it to take it out.
    pub(crate) fn with_empty_dress(&self, mut gone: Range<usize>) -> Range<usize> {
        let s = self.source();
        while !gone.is_empty() && s[..gone.start].ends_with('[') && s[gone.end..].starts_with(']') {
            let Some(leaf) = LinkedNode::new(self.src.root()).leaf_at(gone.end, Side::After) else {
                break;
            };
            let call = std::iter::successors(Some(leaf), |n| n.parent().cloned())
                .find(|n| n.kind() == SyntaxKind::FuncCall);
            let Some(call) = call.filter(|c| c.range().end == gone.end + 1) else {
                break;
            };
            let name = call.children().next().and_then(|c| callee_name(c.get()));
            let dresses = name.is_some_and(|n| {
                DRESS.contains(&n.as_str()) || self.config.character_styles.contains(&n)
            });
            let start = call.range().start;
            if !dresses || !s[..start].ends_with('#') {
                break;
            }
            let end = gone.end + 1;
            gone = start - 1..end + usize::from(s[end..].starts_with(';'));
        }
        gone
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
