//! How the numbered lists of a document count (#257): 1, 2, 3, or letters,
//! or Roman numerals. Typst has one pattern for all levels of a list, set
//! with `#set enum(numbering: "1.a.")`, which holds from there on. So a list
//! that counts its own way has the rule before it, and the pattern the lists
//! after it had is set again behind it.

use std::ops::Range;

use typst_syntax::ast::{self, Arg, AstNode, Expr};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::{BlockKind, CLAUSES, Document, EditError, Patch, is_item, string_literal};

/// The signs Typst counts with that the editor offers.
pub(crate) const SIGNS: [char; 5] = ['1', 'a', 'A', 'i', 'I'];
const PLAIN: &str = "1.";
/// The highest number a list can be made to count from.
const MOST: usize = 9999;

/// What numbered lists count with at some place in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Counting {
    /// Typst's pattern, such as `1.a.`.
    Pattern(String),
    /// Under the number of the heading they are under, 2.1 and then (a), as
    /// [`CLAUSES`] says.
    Clauses,
    /// Other Typst that this file sets, such as a function.
    Source(String),
    /// Something set in another file, that means nothing in this one.
    Unknown,
}

impl Default for Counting {
    fn default() -> Self {
        Self::Pattern(PLAIN.into())
    }
}

impl Counting {
    /// The pattern, or Typst's own where there is none to read.
    pub fn pattern(&self) -> &str {
        match self {
            Self::Pattern(pattern) => pattern,
            Self::Clauses | Self::Source(_) | Self::Unknown => PLAIN,
        }
    }

    /// The same as another file sees it.
    pub fn from_outside(self) -> Self {
        match self {
            Self::Source(_) => Self::Unknown,
            known => known,
        }
    }
}

/// How a set rule has lists count, if it says.
fn set_by(rule: ast::SetRule) -> Option<Counting> {
    if !matches!(rule.target(), Expr::Ident(i) if i.as_str() == "enum") {
        return None;
    }
    rule.args().items().find_map(|arg| match arg {
        Arg::Named(named) if named.name().as_str() == "numbering" => Some(match named.expr() {
            Expr::Str(s) => Counting::Pattern(s.get().to_string()),
            other => match other.to_untyped().full_text() {
                own if own == CLAUSES => Counting::Clauses,
                own => Counting::Source(own.to_string()),
            },
        }),
        _ => None,
    })
}

/// What a `#set enum(numbering: ...)` sets, and whether that is all it does.
pub(crate) fn set_in(text: &str) -> Option<(Counting, bool)> {
    if !text.starts_with("#set") {
        return None;
    }
    let root = typst_syntax::parse(text);
    let rule = root.children().find_map(|n| n.cast::<ast::SetRule>())?;
    let counting = set_by(rule)?;
    // `full` goes with the numbering where Quoin writes it.
    let known = |arg| match arg {
        Arg::Named(named) => match named.name().as_str() {
            "numbering" => true,
            "full" => match named.expr() {
                Expr::Bool(full) => full.get() == (counting == Counting::Clauses),
                _ => false,
            },
            _ => false,
        },
        _ => false,
    };
    let alone = rule.args().items().all(known) && rule.condition().is_none();
    Some((counting, alone))
}

/// How lists count where a document starts: what the functions it is set in,
/// with `#show: name`, say of it. `modules` are the files of its own that it
/// reads. A rule in any other function holds only where that is called.
pub fn counting_at_start(main: &str, modules: &[String]) -> Counting {
    fn last_set(node: &SyntaxNode) -> Option<Counting> {
        let own = node.cast::<ast::SetRule>().and_then(set_by);
        own.or_else(|| node.children().rev().find_map(last_set))
    }
    let root = typst_syntax::parse(main);
    let over_all = root.children().filter_map(|n| {
        let rule = n.cast::<ast::ShowRule>()?;
        if rule.selector().is_some() {
            return None;
        }
        // `#show: name` or `#show: name.with(...)`.
        let mut by = rule.transform();
        if let Expr::FuncCall(call) = by {
            by = call.callee();
        }
        if let Expr::FieldAccess(access) = by {
            by = access.target();
        }
        match by {
            Expr::Ident(name) => Some(name.as_str().to_string()),
            _ => None,
        }
    });
    let names: Vec<String> = over_all.collect();
    let parsed: Vec<SyntaxNode> = modules.iter().map(|m| typst_syntax::parse(m)).collect();
    let defined = |name: &String| {
        parsed.iter().chain([&root]).find_map(|file| {
            file.children().find_map(|n| {
                let binding = n.cast::<ast::LetBinding>()?;
                let named = binding.kind().bindings().iter().any(|b| b.as_str() == name);
                named.then(|| last_set(n)).flatten()
            })
        })
    };
    let set = names.iter().rev().find_map(defined);
    set.unwrap_or_default().from_outside()
}

/// The rule for lists to count as `to`, where they counted as `from`.
fn rule(to: &Counting, from: &Counting) -> Result<String, EditError> {
    let value = match to {
        Counting::Pattern(pattern) => string_literal(pattern),
        Counting::Clauses => return Ok(format!("#set enum(full: true, numbering: {CLAUSES})")),
        Counting::Source(source) => source.clone(),
        Counting::Unknown => return Err(EditError::CountingElsewhere),
    };
    let full = match from {
        Counting::Clauses => "full: false, ",
        _ => "",
    };
    Ok(format!("#set enum({full}numbering: {value})"))
}

/// The sign a pattern has for lists `level` deep: the last goes for every
/// level below it too.
fn sign_at(pattern: &str, level: usize) -> char {
    let signs: Vec<char> = pattern.chars().filter(|c| SIGNS.contains(c)).collect();
    *signs.get(level).or(signs.last()).unwrap_or(&'1')
}

/// Whether a blank line, or nothing at all, is where `text` ends.
fn ends_blank(text: &str) -> bool {
    let trimmed = text.trim_end();
    trimmed.is_empty() || text[trimmed.len()..].matches('\n').count() > 1
}

impl Document {
    /// The set rule in block `i`, if it sets how lists count.
    fn counting_rule(&self, i: usize) -> Option<(Counting, bool)> {
        let b = self.blocks.get(i)?;
        (b.kind == BlockKind::Locked).then(|| set_in(&self.source()[b.range.clone()]))?
    }

    /// How lists count at block `i`.
    pub fn counting_at(&self, i: usize) -> Counting {
        let set = (0..i).rev().find_map(|i| self.counting_rule(i));
        set.map_or_else(|| self.config.counting.clone(), |(counting, _)| counting)
    }

    /// Says how lists count where this file starts, which other files decide.
    pub fn starts_counting(&mut self, counting: Counting) {
        self.config.counting = counting;
    }

    /// How lists count where this file starts.
    pub fn counting_start(&self) -> &Counting {
        &self.config.counting
    }

    /// The first and last item of the list that block `i` is in.
    fn list_around(&self, i: usize) -> Range<usize> {
        let ends =
            |i: &usize| !matches!(self.blocks[*i].kind, BlockKind::Break | BlockKind::Comment);
        let items = |i: &usize| is_item(&self.blocks[*i].kind);
        let first = (0..i).rev().filter(ends).take_while(items).last();
        let last = (i..self.blocks.len()).filter(ends).take_while(items).last();
        first.unwrap_or(i)..last.unwrap_or(i)
    }

    /// The number written at the start of numbered item `i`, and the length
    /// of its marker without the space: `5.` or `+`.
    pub(crate) fn marker(&self, i: usize) -> (Option<usize>, usize) {
        let text = &self.source()[self.blocks[i].range.clone()];
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        match text[..digits].parse() {
            Ok(number) if text[digits..].starts_with('.') => (Some(number), digits + 1),
            _ => (None, 1),
        }
    }

    /// Patch to have numbered item `block` count as `number`, with what comes
    /// after it in its list counting on from there. The second answer is how
    /// far the words of the item move.
    pub fn set_number(&self, block: usize, number: usize) -> Result<(Patch, isize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if b.kind != BlockKind::EnumItem || number > MOST {
            return Err(EditError::WrongKind);
        }
        let list = self.list_around(block);
        let deep = b.depth;
        // The items beside it, from the last that ends another list.
        let level = |range: Range<usize>| {
            range.filter(move |i| {
                let b = &self.blocks[*i];
                is_item(&b.kind) && b.depth <= deep
            })
        };
        let beside = |i: &usize| {
            let b = &self.blocks[*i];
            b.depth == deep && b.kind == BlockKind::EnumItem
        };
        let mut last = 0;
        for i in level(list.start..block) {
            last = match beside(&i) {
                true => self.marker(i).0.unwrap_or(last + 1),
                false => 0,
            };
        }

        let (written, length) = self.marker(block);
        let mark = match number == last + 1 {
            true => "+".to_string(),
            false => format!("{number}."),
        };
        let moved = mark.len() as isize - length as isize;
        let start = b.range.start;
        let mut to = start + length;
        let mut text = mark;
        // Numbers that are written out and go up by one still do.
        let (mut was, mut now) = (written.unwrap_or(last + 1), number);
        for i in level(block + 1..list.end + 1).take_while(beside) {
            (was, now) = (was.saturating_add(1), now + 1);
            let (written, length) = self.marker(i);
            match written {
                None => {}
                Some(n) if n == was => {
                    let at = self.blocks[i].range.start;
                    text.push_str(&self.source()[to..at]);
                    text.push_str(&format!("{now}."));
                    to = at + length;
                }
                Some(_) => break,
            }
        }
        let range = start..to;
        Ok((Patch { range, text }, moved))
    }

    /// Patch to have the numbered list that block `block` is in count with
    /// `sign`, with `before` and `after` around each number. Lists above and
    /// below that level keep their signs, but Typst has one `before` and
    /// `after` for them all. The second answer is how far the list moves.
    pub fn set_counting(
        &self,
        block: usize,
        sign: char,
        before: &str,
        after: &str,
    ) -> Result<(Patch, isize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        // Letters around a number could be signs themselves.
        let around = |t: &str| {
            t.chars()
                .all(|c| matches!(c, '(' | ')' | '[' | ']' | '.' | ':'))
        };
        if b.kind != BlockKind::EnumItem
            || !SIGNS.contains(&sign)
            || !around(before)
            || !around(after)
        {
            return Err(EditError::WrongKind);
        }
        let list = self.list_around(block);

        // How many numbered lists each item is in, as Typst counts them.
        let mut open: Vec<bool> = Vec::new();
        let (mut level, mut deepest) = (0, 0);
        for i in list.start..=list.end {
            let b = &self.blocks[i];
            if !is_item(&b.kind) {
                continue;
            }
            open.resize(b.depth + 1, false);
            open[b.depth] = b.kind == BlockKind::EnumItem;
            if open[b.depth] {
                let here = open[..b.depth].iter().filter(|n| **n).count();
                deepest = deepest.max(here);
                if i == block {
                    level = here;
                }
            }
        }

        let old = self.counting_at(list.start);
        let mut signs: Vec<char> = (0..=deepest).map(|l| sign_at(old.pattern(), l)).collect();
        signs[level] = sign;
        while let [.., a, b] = signs.as_slice()
            && a == b
        {
            signs.pop();
        }
        let signs: Vec<String> = signs.iter().map(char::to_string).collect();
        let new = format!("{before}{}{after}", signs.join("."));
        let new = Counting::Pattern(new);
        match self.without_clauses(&list, &new) {
            Some(made) => Ok(made),
            None => self.count_as(list, &old, &new),
        }
    }

    /// Patch to have the numbered list that block `block` is in count under
    /// the number of its heading, 2.1 and then (a), and with it those after
    /// it, up to one that counts in a way of its own: an agreement has its
    /// clauses under every heading. The second answer is how far the list
    /// moves.
    pub fn set_clauses(&self, block: usize) -> Result<(Patch, isize), EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if b.kind != BlockKind::EnumItem {
            return Err(EditError::WrongKind);
        }
        let list = self.list_around(block);
        let old = self.counting_at(list.start);
        let ruled = (0..list.start).any(|i| self.counting_rule(i).is_some());
        if ruled || old == Counting::Clauses || !self.is_first(&list) {
            return self.count_as(list, &old, &Counting::Clauses);
        }
        // With the settings it stays above every list, whichever section
        // moves to the top.
        let line = rule(&Counting::Clauses, &old)? + "\n";
        let mut patch = self.settings_patch(line);
        let moved = patch.text.len() as isize;
        let below =
            (list.end + 1..self.blocks.len()).find_map(|i| Some((i, self.counting_rule(i)?)));
        if let Some((i, (counting, true))) = below
            && counting != Counting::Clauses
        {
            let b = &self.blocks[i].range;
            patch.text += &self.source()[patch.range.start..b.start];
            patch.text += &rule(&counting, &Counting::Clauses)?;
            patch.range.end = b.end;
        }
        Ok((patch, moved))
    }

    /// Whether no numbered list comes before `list`, in a table or a
    /// quotation either.
    fn is_first(&self, list: &Range<usize>) -> bool {
        fn counts(node: LinkedNode, to: usize) -> bool {
            node.range().start < to
                && (node.kind() == SyntaxKind::EnumItem || node.children().any(|n| counts(n, to)))
        }
        let start = self.blocks[list.start].range.start;
        !counts(LinkedNode::new(self.src.root()), start)
    }

    /// Patch to take away the rule for clauses that is with the settings, to
    /// have all lists count as `new` again.
    fn without_clauses(&self, list: &Range<usize>, new: &Counting) -> Option<(Patch, isize)> {
        let at = (0..list.start)
            .rev()
            .find(|i| self.counting_rule(*i).is_some())?;
        let clauses = self.counting_rule(at) == Some((Counting::Clauses, true));
        if !clauses || self.counting_at(at) != *new || !self.is_first(list) {
            return None;
        }
        let mut range = self.blocks[at].range.clone();
        if self.source()[range.end..].starts_with('\n') {
            range.end += 1;
        }
        let moved = -(range.len() as isize);
        let text = String::new();
        Some((Patch { range, text }, moved))
    }

    /// Patch to have the items of `list` count as `new`, and what comes
    /// after them as before, which was `old`, unless they are to be clauses.
    fn count_as(
        &self,
        list: Range<usize>,
        old: &Counting,
        new: &Counting,
    ) -> Result<(Patch, isize), EditError> {
        let s = self.source();
        let words = |i: &usize| self.blocks[*i].kind != BlockKind::Break;
        let start = self.blocks[list.start].range.start;
        let end = self.blocks[list.end].range.end;
        let lead = s[..start].len() - s[..start].trim_end_matches([' ', '\t']).len();
        let start = start - lead;

        // A rule of the list's own, right before it, gives way.
        let own = (0..list.start).rev().find(words);
        let own = own.filter(|i| self.counting_rule(*i).is_some_and(|(_, alone)| alone));
        let from = own.map_or(start, |i| self.blocks[i].range.start);
        let above = own.map_or_else(|| old.clone(), |i| self.counting_at(i));
        let mut head = String::new();
        if above != *new {
            if !ends_blank(&s[..from]) {
                head.push('\n');
            }
            head.push_str(&rule(new, &above)?);
            head.push_str("\n\n");
        }

        // What follows goes on counting as it did, lists in tables, notes and
        // other files too, so the rule does not wait for a list to be seen.
        let next = (list.end + 1..self.blocks.len())
            .find(|i| !matches!(self.blocks[*i].kind, BlockKind::Break | BlockKind::Comment));
        let mut to = end;
        let mut tail = String::new();
        if let Some(i) = next {
            // Clauses go on to the next rule, wherever that is.
            let next = (i..self.blocks.len()).find(|i| self.counting_rule(*i).is_some());
            let far = next.filter(|n| *new == Counting::Clauses && *n > i);
            match self.counting_rule(far.unwrap_or(i)) {
                Some((counting, true)) if counting == *new && far.is_some() => {}
                Some((counting, true)) if counting == *new => to = self.blocks[i].range.end,
                // It has to say that the numbers are not in full.
                Some((counting, true)) if *new == Counting::Clauses => {
                    let i = far.unwrap_or(i);
                    to = self.blocks[i].range.end;
                    let gap = &s[end..self.blocks[i].range.start];
                    tail = format!("{gap}{}", rule(&counting, new)?);
                }
                Some(_) => {}
                None if old == new || *new == Counting::Clauses => {}
                // The list that clauses begin at takes them all back.
                None if *old == Counting::Clauses && own.is_some() && above == *new => {}
                None => {
                    tail = format!("\n\n{}", rule(old, new)?);
                    let rest = &s[end..];
                    let gap = &rest[..rest.len() - rest.trim_start().len()];
                    if gap.matches('\n').count() < 2 {
                        tail.push('\n');
                    }
                }
            }
        }

        let moved = head.len() as isize - (start - from) as isize;
        Ok((
            Patch {
                range: from..to,
                text: format!("{head}{}{tail}", &s[start..end]),
            },
            moved,
        ))
    }
}
