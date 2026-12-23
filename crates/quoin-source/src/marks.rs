//! Bold, italic, underlined, lowered and raised words (#198): put on a
//! selection, taken off all or part of what has them, or typed.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{Document, EditError, Patch, joins_call};

/// What a button does to the words it is pressed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dressing {
    Strong,
    Emph,
    Underline,
    Sub,
    Super,
}

/// Markup that dresses words: all of it, how it opens and how it closes.
type Dress = (Range<usize>, String, String);

impl Dressing {
    pub(crate) fn func(self) -> &'static str {
        match self {
            Dressing::Strong => "strong",
            Dressing::Emph => "emph",
            Dressing::Underline => "underline",
            Dressing::Sub => "sub",
            Dressing::Super => "super",
        }
    }

    /// The character Typst has for it.
    pub(crate) fn delim(self) -> Option<char> {
        match self {
            Dressing::Strong => Some('*'),
            Dressing::Emph => Some('_'),
            _ => None,
        }
    }

    /// Words are lowered or raised, not both.
    fn instead_of(self) -> Option<Dressing> {
        match self {
            Dressing::Sub => Some(Dressing::Super),
            Dressing::Super => Some(Dressing::Sub),
            _ => None,
        }
    }

    /// Whether `open` is how markup of this kind opens.
    pub(crate) fn opens(self, open: &str) -> bool {
        self.delim().is_some_and(|d| open.starts_with(d))
            || open
                .strip_prefix('#')
                .and_then(|call| call.strip_prefix(self.func()))
                .is_some_and(|rest| rest.starts_with(['[', '(']))
    }

    /// The markup to go either side of `inner`, written after `before` and
    /// ahead of `after`.
    pub(crate) fn around(self, inner: &str, before: &str, after: &str) -> (String, String) {
        let wordy = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let tight = wordy(before.chars().next_back()) || wordy(after.chars().next());
        match self.delim() {
            Some(d) if !tight && !inner.starts_with(' ') && !inner.ends_with(' ') => {
                (d.to_string(), d.to_string())
            }
            _ => (format!("#{}[", self.func()), call_end(after)),
        }
    }
}

/// How a call that ends in `]` closes ahead of `after`.
fn call_end(after: &str) -> String {
    if joins_call(after) { "];" } else { "]" }.into()
}

/// Where a split at `at` goes given the markup `around` it, innermost
/// first, with what to close before it and open again after it.
pub(crate) fn split(around: &[Dress], mut at: usize) -> (usize, String, String) {
    let mut closes = String::new();
    let mut opens = String::new();
    for (whole, open, close) in around {
        let inner = whole.start + open.len()..whole.end - close.len();
        if !closes.is_empty() || (inner.start < at && at < inner.end) {
            closes.push_str(close);
            opens.insert_str(0, open);
        } else if at <= inner.start {
            at = whole.start;
        } else {
            at = whole.end;
        }
    }
    (at, closes, opens)
}

impl Document {
    /// Patch to put `mark` on the text in `range`, or to take it off where
    /// all of that text has it. The rest of what had it keeps it. Answers
    /// where the text then is, too.
    pub fn make_marked(
        &self,
        range: Range<usize>,
        mark: Dressing,
    ) -> Result<(Patch, Range<usize>), EditError> {
        if range.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        self.owned_block_for(&range)?;
        let around = self.dress_around(range.start);
        let holding = |mark: Dressing| {
            around.iter().position(|(whole, open, close)| {
                mark.opens(open)
                    && whole.start + open.len() <= range.start
                    && range.end <= whole.end - close.len()
            })
        };
        if let Some(at) = holding(mark) {
            return Ok(self.change_mark(range, &around[..=at], None));
        }
        if let Some(at) = mark.instead_of().and_then(holding) {
            return Ok(self.change_mark(range, &around[..=at], Some(mark)));
        }

        let whole = self.whole_dress(range.clone());
        self.owned_block_for(&whole)?;
        let s = self.source();
        // What has it already, in the middle of the text, needs it no more.
        let mut gone = Vec::new();
        self.marks_in(&whole, mark, &mut gone);
        gone.sort_by_key(|r| r.start);
        let mut inner = String::new();
        let mut at = whole.start;
        for r in gone {
            inner.push_str(&s[at..r.start]);
            at = r.end;
        }
        inner.push_str(&s[at..whole.end]);
        let (open, close) = mark.around(&inner, &s[..whole.start], &s[whole.end..]);
        let start = whole.start + open.len();
        let selected = if whole == range {
            start..start + inner.len()
        } else {
            let from = start + range.start - whole.start;
            from..from + range.len().min(inner.len())
        };
        let text = format!("{open}{inner}{close}");
        Ok((Patch { range: whole, text }, selected))
    }

    /// Takes the last of `around`, innermost first, off the text in `range`,
    /// which it holds, and puts `new` on in its place.
    fn change_mark(
        &self,
        range: Range<usize>,
        around: &[Dress],
        new: Option<Dressing>,
    ) -> (Patch, Range<usize>) {
        let s = self.source();
        let ((whole, open, close), nested) = around.split_last().expect("the markup to change");
        let inner = whole.start + open.len()..whole.end - close.len();
        let mut at_end = self.dress_around(range.end);
        if let Some(i) = at_end.iter().position(|(r, ..)| r == whole) {
            at_end.truncate(i);
        } else {
            at_end.clear();
        }
        let (from, closes, opens) = split(nested, range.start);
        let (to, shuts, reopens) = split(&at_end, range.end);
        let first = format!("{}{closes}", &s[inner.start..from]);
        let middle = format!("{opens}{}{shuts}", &s[from..to]);
        let last = format!("{reopens}{}", &s[to..inner.end]);

        // As it was written, unless its sign would now touch a letter.
        let again = |piece: &str, before: &str, after: &str| {
            let mark = [Dressing::Strong, Dressing::Emph]
                .into_iter()
                .find(|m| m.delim().is_some_and(|d| open.starts_with(d)));
            let (open, close) = match mark {
                Some(mark) => mark.around(piece, before, after),
                None => (open.clone(), call_end(after)),
            };
            format!("{open}{piece}{close}")
        };
        let mut text = String::new();
        if !first.is_empty() {
            text = again(&first, &s[..whole.start], &middle);
        }
        let ahead = if last.is_empty() {
            &s[whole.end..]
        } else {
            &last
        };
        let (open_new, close_new) = new.map_or(Default::default(), |mark| {
            let before = if text.is_empty() {
                &s[..whole.start]
            } else {
                &text
            };
            mark.around(&middle, before, ahead)
        });
        let start = whole.start + text.len() + open_new.len() + opens.len() + (range.start - from);
        text.push_str(&format!("{open_new}{middle}{close_new}"));
        if !last.is_empty() {
            text.push_str(&again(&last, &text, &s[whole.end..]));
        }
        let patch = Patch {
            range: whole.clone(),
            text,
        };
        (patch, start..start + range.len())
    }

    /// Where markup in `range` that `mark` makes needless opens and closes.
    fn marks_in(&self, range: &Range<usize>, mark: Dressing, out: &mut Vec<Range<usize>>) {
        fn walk(
            node: &LinkedNode,
            s: &str,
            within: &Range<usize>,
            is: &dyn Fn(&str) -> bool,
            out: &mut Vec<Range<usize>>,
        ) {
            let r = node.range();
            if r.end <= within.start || r.start >= within.end {
                return;
            }
            let body = match node.kind() {
                SyntaxKind::Strong | SyntaxKind::Emph => Some(r.start..r.start + 1),
                SyntaxKind::FuncCall if s[..r.start].ends_with('#') => node
                    .children()
                    .next_back()
                    .and_then(|args| args.children().next_back())
                    .filter(|body| body.kind() == SyntaxKind::ContentBlock)
                    .map(|body| r.start - 1..body.range().start + 1),
                _ => None,
            };
            if let Some(open) = body
                && within.start <= open.start
                && r.end <= within.end
                && is(&s[open.clone()])
            {
                let ends =
                    s[r.end..within.end].starts_with(';') && s[open.clone()].starts_with('#');
                out.push(open);
                out.push(r.end - 1..r.end + usize::from(ends));
            }
            for child in node.children() {
                walk(&child, s, within, is, out);
            }
        }
        let is = |open: &str| mark.opens(open) || mark.instead_of().is_some_and(|m| m.opens(open));
        let root = LinkedNode::new(self.syntax());
        walk(&root, self.source(), range, &is, out);
    }
}
