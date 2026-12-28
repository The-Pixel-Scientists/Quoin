//! Bold, italic, underlined, lowered and raised words (#198), and
//! highlighted, struck through and coloured ones (#281), and larger or
//! smaller ones (#475), and those of another language (#497): put on a selection, taken off all or part of what has them, or typed.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind, SyntaxNode, ast};

use crate::{Document, EditError, Patch, joins_call};

/// What a button does to the words it is pressed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dressing {
    Strong,
    Emph,
    Underline,
    Sub,
    Super,
    Highlight,
    Strike,
    /// Words in a colour of their own; `None` for the document's.
    Colour(Option<[u8; 3]>),
    /// Words of another size, in hundredths of that around them; `None` for
    /// the same.
    Size(Option<u16>),
    /// Words of another language; `None` for the document's.
    Language(Option<Language>),
}

/// The two or three letters that a language has for a code, such as `cy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language([u8; 3]);

impl Language {
    /// The language that `code` stands for, if it could be one.
    pub fn new(code: &str) -> Option<Self> {
        let letters = code.as_bytes();
        if !(2..=3).contains(&letters.len()) || !letters.iter().all(u8::is_ascii_lowercase) {
            return None;
        }
        let mut own = [b' '; 3];
        own[..letters.len()].copy_from_slice(letters);
        Some(Language(own))
    }

    pub fn code(&self) -> &str {
        str::from_utf8(&self.0).unwrap_or_default().trim_end()
    }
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
            Dressing::Highlight => "highlight",
            Dressing::Strike => "strike",
            Dressing::Colour(_) | Dressing::Size(_) | Dressing::Language(_) => "text",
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

    /// What a call to `text` says for it, when it is one that takes a value.
    fn says(self) -> Option<&'static str> {
        match self {
            Dressing::Colour(_) => Some("fill"),
            Dressing::Size(_) => Some("size"),
            Dressing::Language(_) => Some("lang"),
            _ => None,
        }
    }

    /// Whether it only takes such a value off.
    fn takes_off(self) -> bool {
        matches!(
            self,
            Dressing::Colour(None) | Dressing::Size(None) | Dressing::Language(None)
        )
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
        if let Some(name) = self.says() {
            return opens_text(open, name);
        }
        self.delim().is_some_and(|d| open.starts_with(d))
            || open
                .strip_prefix('#')
                .and_then(|call| call.strip_prefix(self.func()))
                .is_some_and(|rest| rest.starts_with(['[', '(']))
    }

    /// Whether words with this mark need `open` no more.
    fn replaces(self, open: &str) -> bool {
        self.opens(open) || self.instead_of().is_some_and(|m| m.opens(open))
    }

    /// The markup to go either side of `inner`, written after `before` and
    /// ahead of `after`.
    pub(crate) fn around(self, inner: &str, before: &str, after: &str) -> (String, String) {
        let wordy = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let tight = wordy(before.chars().next_back()) || wordy(after.chars().next());
        if self.takes_off() {
            return Default::default();
        }
        if let Dressing::Colour(Some([r, g, b])) = self {
            let open = format!("#text(fill: rgb(\"#{r:02x}{g:02x}{b:02x}\"))[");
            return (open, call_end(after));
        }
        if let Dressing::Size(Some(size)) = self {
            let open = format!("#text(size: {}em)[", f64::from(size) / 100.0);
            return (open, call_end(after));
        }
        if let Dressing::Language(Some(language)) = self {
            let open = format!("#text(lang: \"{}\")[", language.code());
            return (open, call_end(after));
        }
        match self.delim() {
            Some(d) if !tight && !inner.starts_with(' ') && !inner.ends_with(' ') => {
                (d.to_string(), d.to_string())
            }
            _ => (format!("#{}[", self.func()), call_end(after)),
        }
    }
}

/// What the one thing is that `args`, those of a call to `text`, give its
/// words: a colour, a size or a language. `None` for another, or for more.
pub(crate) fn only_gives(args: &SyntaxNode) -> Option<&'static str> {
    let args = args.cast::<ast::Args>()?;
    let mut gives = None;
    let mut words = 0;
    for arg in args.items() {
        match arg {
            ast::Arg::Named(named) if gives.is_none() => {
                gives = GIVEN.into_iter().find(|n| *n == named.name().as_str());
                gives?;
            }
            ast::Arg::Pos(ast::Expr::ContentBlock(_)) => words += 1,
            _ => return None,
        }
    }
    gives.filter(|_| words == 1)
}

/// What Quoin has a call to `text` give words, one in each call.
pub(crate) const GIVEN: [&str; 3] = ["fill", "size", "lang"];

/// Whether `open` is how a call that only gives its words `name` opens.
fn opens_text(open: &str, name: &str) -> bool {
    if !open.starts_with("#text(") {
        return false;
    }
    let call = typst_syntax::parse_code(&format!("{}]", &open[1..]));
    let args = call
        .children()
        .next()
        .and_then(|c| c.children().next_back());
    args.and_then(only_gives) == Some(name)
}

/// How a call that ends in `]` closes ahead of `after`.
pub(crate) fn call_end(after: &str) -> String {
    if joins_call(after) { "];" } else { "]" }.into()
}

/// The patch that makes `was` read `now`.
pub(crate) fn between(was: &str, now: &str) -> Patch {
    let same = |a: &mut dyn Iterator<Item = (char, char)>| {
        a.take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>()
    };
    let head = same(&mut was.chars().zip(now.chars()));
    let tail = same(&mut was[head..].chars().rev().zip(now[head..].chars().rev()));
    Patch {
        range: head..was.len() - tail,
        text: now[head..now.len() - tail].into(),
    }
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
    /// `range` with each end that lies in dressed words it takes no letter
    /// of moved out of them.
    fn off_edges(&self, range: Range<usize>) -> Range<usize> {
        let Range { mut start, mut end } = range;
        for (whole, _, close) in &self.dress_around(start) {
            if start == whole.end - close.len() && whole.end < end {
                start = whole.end;
            }
        }
        for (whole, open, _) in &self.dress_around(end) {
            if end == whole.start + open.len() && start < whole.start {
                end = whole.start;
            }
        }
        start..end
    }

    /// [`Document::make_marked`] for words in one paragraph.
    pub(crate) fn mark_words(
        &self,
        range: Range<usize>,
        mark: Dressing,
    ) -> Result<(Patch, Range<usize>), EditError> {
        let range = self.off_edges(range);
        if range.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        self.owned_block_for(&range)?;
        // From inside what a note or other call holds to outside it.
        if self.held_in(range.start) != self.held_in(range.end) {
            return Err(EditError::CrossesBlocks);
        }
        if mark.says().is_some()
            && let Some(made) = self.given_again(&range, mark)?
        {
            return Ok(made);
        }
        let around = self.dress_around(range.start);
        let holding = |mark: Dressing| {
            around.iter().position(|(whole, open, close)| {
                mark.opens(open)
                    && whole.start + open.len() <= range.start
                    && range.end <= whole.end - close.len()
            })
        };
        if let Some(at) = holding(mark) {
            return self.same_words(self.change_mark(range, &around[..=at], None));
        }
        if let Some(at) = mark.instead_of().and_then(holding) {
            return self.same_words(self.change_mark(range, &around[..=at], Some(mark)));
        }

        let off = mark.takes_off() || self.all_marked(&range, mark);

        // What dresses the words at only one end of the range is closed
        // ahead of the mark and opened again in it, or the other way round.
        let (whole, closes, opens) = self.crossing_dress(range.clone());
        self.owned_block_for(&whole)?;
        let s = self.source();
        let at_end = self.dress_around(range.end);
        let alone = |others: &[Dress], one: &Dress| others.iter().all(|(r, ..)| *r != one.0);
        // What has it already needs it no more.
        let mut gone = Vec::new();
        self.marks_in(&whole, mark, &mut gone);
        let mut reopens = String::new();
        for d in around.iter().filter(|d| alone(&at_end, d)) {
            let (dress, open, close) = d;
            if dress.start >= whole.start {
                continue;
            }
            if mark.replaces(open) {
                gone.push(dress.end - close.len()..dress.end);
            } else {
                reopens.insert_str(0, open);
            }
        }
        let mut shuts = String::new();
        for d in at_end.iter().filter(|d| alone(&around, d)) {
            let (dress, open, close) = d;
            if dress.end <= whole.end {
                continue;
            }
            if mark.replaces(open) {
                gone.push(dress.start..dress.start + open.len());
            } else {
                shuts.push_str(close);
            }
        }
        gone.sort_by_key(|r| r.start);
        let mut inner = reopens;
        let mut at = whole.start;
        // Where each end of the range is in what is written.
        let mut ends = [range.start, range.end].map(|end| (end, inner.len()));
        gone.push(whole.end..whole.end);
        for r in gone {
            for (end, to) in &mut ends {
                if at <= *end {
                    *to = inner.len() + (*end).min(r.start) - at;
                }
            }
            inner.push_str(&s[at..r.start]);
            let code = inner.ends_with(']') && self.call_ends_at(r.start);
            if code && joins_call(&s[r.end..whole.end]) {
                inner.push(';');
            }
            at = r.end;
        }
        inner.push_str(&shuts);
        let before = format!("{}{closes}", &s[..whole.start]);
        let after = format!("{opens}{}", &s[whole.end..]);
        let (open, close) = if off {
            // With no mark of their own, the words may carry on a call before
            // them, and what follows a call that they end in.
            let code = if closes.is_empty() {
                self.call_ends_at(whole.start)
            } else {
                closes.ends_with(']')
            };
            let ends = inner.ends_with(']') && !inner.ends_with("\\]");
            let apart = |yes: bool| if yes { ";" } else { "" }.to_owned();
            (
                apart(code && joins_call(&inner)),
                apart(ends && joins_call(&after)),
            )
        } else {
            mark.around(&inner, &before, &after)
        };
        let start = whole.start + closes.len() + open.len();
        let selected = start + ends[0].1..start + ends[1].1;
        let text = format!("{closes}{open}{inner}{close}{opens}");
        self.same_words((Patch { range: whole, text }, selected))
    }

    /// [`Document::make_marked`] for words that are inside a colour already,
    /// or a size or a language. That is taken off first, so that one never holds another.
    /// `None` where they are in none.
    fn given_again(
        &self,
        range: &Range<usize>,
        mark: Dressing,
    ) -> Result<Option<(Patch, Range<usize>)>, EditError> {
        let around = self.dress_around(range.start);
        let held = around.iter().position(|(whole, open, close)| {
            mark.opens(open)
                && whole.start + open.len() <= range.start
                && range.end <= whole.end - close.len()
        });
        let Some(at) = held else {
            return Ok(None);
        };
        let s = self.source();
        let made = self.same_words(self.change_mark(range.clone(), &around[..=at], None))?;
        let (Patch { range: r, text }, bare) = made;
        let next = format!("{}{text}{}", &s[..r.start], &s[r.end..]);
        let next = Document::open(next, self.config.clone());
        let (Patch { range: r, text }, selected) = next.mark_words(bare, mark)?;
        let t = next.source();
        let made = format!("{}{text}{}", &t[..r.start], &t[r.end..]);
        Ok(Some((between(s, &made), selected)))
    }

    /// `made`, unless it changes what the text says, as a mark that starts
    /// or ends between two brackets the person typed would.
    pub(crate) fn same_words(
        &self,
        made: (Patch, Range<usize>),
    ) -> Result<(Patch, Range<usize>), EditError> {
        let s = self.source();
        let Patch { range, text } = &made.0;
        let next = format!("{}{text}{}", &s[..range.start], &s[range.end..]);
        let next = Document::open(next, self.config.clone());
        if next.plain_text(0..next.source().len()) != self.plain_text(0..s.len()) {
            return Err(EditError::BreaksSyntax);
        }
        Ok(made)
    }

    /// Where each piece of text in `range` starts.
    pub(crate) fn text_in(&self, range: &Range<usize>) -> Vec<usize> {
        fn words(node: &LinkedNode, within: &Range<usize>, out: &mut Vec<usize>) {
            let r = node.range();
            if r.end <= within.start || r.start >= within.end {
                return;
            }
            match node.kind() {
                SyntaxKind::Text
                | SyntaxKind::Space
                | SyntaxKind::Escape
                | SyntaxKind::SmartQuote
                | SyntaxKind::Shorthand => out.push(r.start.max(within.start)),
                SyntaxKind::Equation | SyntaxKind::Raw => {}
                kind => {
                    let said = matches!(kind, SyntaxKind::Args | SyntaxKind::Named);
                    for child in node.children() {
                        // What a call holds, or one in it such as a figure's
                        // table, not what is said of it.
                        let holds = [
                            SyntaxKind::ContentBlock,
                            SyntaxKind::FuncCall,
                            SyntaxKind::Named,
                        ];
                        if !said || holds.contains(&child.kind()) {
                            words(&child, within, out);
                        }
                    }
                }
            }
        }
        let mut at = Vec::new();
        words(&LinkedNode::new(self.syntax()), range, &mut at);
        at
    }

    /// Whether all the text in `range` has `mark`, in pieces of its own.
    pub(crate) fn all_marked(&self, range: &Range<usize>, mark: Dressing) -> bool {
        if mark.says().is_some() {
            return false;
        }
        let at = self.text_in(range);
        !at.is_empty() && at.into_iter().all(|at| self.has_mark(at, mark))
    }

    /// Whether any of the text in `range` has `mark`.
    pub(crate) fn any_marked(&self, range: &Range<usize>, mark: Dressing) -> bool {
        let at = self.text_in(range);
        at.into_iter().any(|at| self.has_mark(at, mark))
    }

    /// Whether the text that starts at `at` has `mark`.
    fn has_mark(&self, at: usize, mark: Dressing) -> bool {
        let around = self.dress_around(at + 1);
        around
            .iter()
            .any(|(whole, open, _)| mark.opens(open) && whole.start + open.len() <= at)
    }

    /// Whether a call in the text ends at `at`, where a bracket or a full
    /// stop would carry it on.
    pub(crate) fn call_ends_at(&self, at: usize) -> bool {
        let leaf = LinkedNode::new(self.syntax()).leaf_at(at, Side::Before);
        std::iter::successors(leaf, |n| n.parent().cloned())
            .take_while(|n| n.range().end == at)
            .any(|n| n.kind() == SyntaxKind::FuncCall)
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
        // With no mark of their own, the words may carry on a call before
        // them, and what follows a call that they end in.
        let bare = new.is_none();
        if bare && text.is_empty() && self.call_ends_at(whole.start) && joins_call(&middle) {
            text.push(';');
        }
        let ends_call = if shuts.is_empty() {
            self.call_ends_at(to)
        } else {
            shuts.ends_with(']')
        };
        let close_new = if bare && last.is_empty() && ends_call && joins_call(ahead) {
            ";".into()
        } else {
            close_new
        };
        // The words may start after the end of something they do not hold.
        let first_word = range.start.max(from);
        let start = whole.start + text.len() + open_new.len() + opens.len() + (first_word - from);
        text.push_str(&format!("{open_new}{middle}{close_new}"));
        if !last.is_empty() {
            text.push_str(&again(&last, &text, &s[whole.end..]));
        }
        let patch = Patch {
            range: whole.clone(),
            text,
        };
        (patch, start..start + range.end.saturating_sub(first_word))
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
        let is = |open: &str| mark.replaces(open);
        let root = LinkedNode::new(self.syntax());
        walk(&root, self.source(), range, &is, out);
    }
}
