//! How the numbered lists of a document count (#257): 1, 2, 3, or letters,
//! or Roman numerals. Typst has one pattern for all levels of a list, set
//! with `#set enum(numbering: "1.a.")`, which holds from there on. So a list
//! that counts its own way has the rule before it, and the pattern the lists
//! after it had is set again behind it.

use std::ops::Range;

use typst_syntax::ast::{self, Arg, Expr};

use crate::{BlockKind, Document, EditError, Patch, is_item, string_literal};

/// The signs Typst counts with that the editor offers.
const SIGNS: [char; 5] = ['1', 'a', 'A', 'i', 'I'];
const PLAIN: &str = "1.";

/// The pattern a `#set enum(numbering: "...")` sets, and whether that is all
/// it does.
fn pattern_set(text: &str) -> Option<(String, bool)> {
    if !text.starts_with("#set") {
        return None;
    }
    let root = typst_syntax::parse(text);
    let rule = root.children().find_map(|n| n.cast::<ast::SetRule>())?;
    if !matches!(rule.target(), Expr::Ident(i) if i.as_str() == "enum") {
        return None;
    }
    let args = rule.args();
    let pattern = args.items().find_map(|arg| match arg {
        Arg::Named(named) if named.name().as_str() == "numbering" => match named.expr() {
            Expr::Str(s) => Some(s.get().to_string()),
            _ => None,
        },
        _ => None,
    })?;
    Some((
        pattern,
        args.items().count() == 1 && rule.condition().is_none(),
    ))
}

fn rule(pattern: &str) -> String {
    format!("#set enum(numbering: {})", string_literal(pattern))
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
    fn counting_rule(&self, i: usize) -> Option<(String, bool)> {
        let b = self.blocks.get(i)?;
        (b.kind == BlockKind::Locked).then(|| pattern_set(&self.source()[b.range.clone()]))?
    }

    /// The pattern that holds at block `i`.
    fn counting_at(&self, i: usize) -> String {
        let set = (0..i).rev().find_map(|i| self.counting_rule(i));
        set.map_or_else(|| PLAIN.into(), |(pattern, _)| pattern)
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
        let mut signs: Vec<char> = (0..=deepest).map(|l| sign_at(&old, l)).collect();
        signs[level] = sign;
        while let [.., a, b] = signs.as_slice()
            && a == b
        {
            signs.pop();
        }
        let signs: Vec<String> = signs.iter().map(char::to_string).collect();
        let new = format!("{before}{}{after}", signs.join("."));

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
        if new != above {
            if !ends_blank(&s[..from]) {
                head.push('\n');
            }
            head.push_str(&rule(&new));
            head.push_str("\n\n");
        }

        // What follows goes on counting as it did.
        let next = (list.end + 1..self.blocks.len()).find(words);
        let mut to = end;
        let mut tail = String::new();
        match next.and_then(|i| Some((i, self.counting_rule(i)?))) {
            Some((i, (pattern, true))) if pattern == new => to = self.blocks[i].range.end,
            Some(_) => {}
            None => {
                let more = (list.end + 1..self.blocks.len())
                    .take_while(|i| self.counting_rule(*i).is_none())
                    .any(|i| self.blocks[i].kind == BlockKind::EnumItem);
                if more && new != old {
                    tail = format!("\n\n{}", rule(&old));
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
