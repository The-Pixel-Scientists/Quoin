// SPDX-License-Identifier: AGPL-3.0-or-later
//! How numbered lists show their numbers: 1, 2, 3, or letters, or Roman
//! numerals (issue #257). A list says how each of its levels counts; Typst
//! has one pattern for all levels, which holds from where it is set. So the
//! pattern is set before a list that the last one does not suit.

use quoin_source::CLAUSES;

use crate::model::{Block, Doc, Inline, Table, each_runs};
use crate::typst::string;

/// How the numbers of one list show, such as `(a)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// Typst's sign for it: `1`, `a`, `A`, `i` or `I`.
    pub(crate) kind: char,
    before: String,
    after: String,
    /// The number comes after that of the heading the list is under.
    clause: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self::new('1', "", ".")
    }
}

impl Form {
    pub fn new(kind: char, before: &str, after: &str) -> Self {
        let (before, after) = match (before.trim_start(), after.trim_end()) {
            (b, a) if is_safe(b) && is_safe(a) => (b, a),
            _ => ("", "."),
        };
        Self {
            kind,
            before: before.into(),
            after: after.into(),
            clause: false,
        }
    }

    /// The same, for a list that counts under its heading or does not.
    pub fn clause(self, clause: bool) -> Self {
        Self { clause, ..self }
    }

    pub(crate) fn is_clause(&self) -> bool {
        self.clause
    }

    /// A number as this form counts, with nothing around it.
    pub fn count(&self, n: u64) -> String {
        let upper = |s: String| s.to_uppercase();
        match self.kind {
            'a' => letters(n),
            'A' => upper(letters(n)),
            'i' => roman(n),
            'I' => upper(roman(n)),
            _ => n.to_string(),
        }
    }

    /// A number as it stands before its item.
    pub fn show(&self, n: u64) -> String {
        format!("{}{}{}", self.before, self.count(n), self.after)
    }
}

/// Whether `text` can go around a number in Typst's pattern, where a letter
/// may be a sign to count with.
pub(crate) fn is_safe(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c, '(' | ')' | '[' | ']' | '.' | ':' | '-' | '/' | '–' | ' '))
}

/// a to z, then aa, ab and so on.
fn letters(mut n: u64) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    if out.is_empty() {
        return "0".into();
    }
    out.iter().rev().map(|b| char::from(*b)).collect()
}

fn roman(mut n: u64) -> String {
    const SIGNS: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    // Nobody can read more than this, and it need not fill the memory.
    if n == 0 || n > 9999 {
        return n.to_string();
    }
    let mut out = String::new();
    for (worth, sign) in SIGNS {
        while n >= worth {
            out.push_str(sign);
            n -= worth;
        }
    }
    out
}

/// What Typst's `enum` counts with: a kind for each level, and what stands
/// around the number at all of them.
#[derive(Clone)]
struct Pattern {
    kinds: Vec<char>,
    before: String,
    after: String,
    clauses: bool,
}

/// What Typst has no room for in the lists of a document.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Mixed {
    /// Two lists in one, at the same level, count in different ways.
    pub levels: bool,
    /// The lists in clauses count in another way than `CLAUSES` does.
    pub clauses: bool,
}

/// What lists in clauses count with, from the first level down.
const INNER: [char; 4] = ['a', 'i', 'A', '1'];

impl Pattern {
    /// The pattern a list needs, from the first list at each level.
    fn of(forms: &[Form]) -> Option<Self> {
        let first = forms.first()?;
        Some(Self {
            kinds: forms.iter().map(|f| f.kind).collect(),
            before: first.before.clone(),
            after: first.after.clone(),
            clauses: first.clause,
        })
    }

    /// The last kind goes for every level below it too.
    fn kind(&self, level: usize) -> Option<char> {
        self.kinds.get(level).or(self.kinds.last()).copied()
    }

    /// Whether a list that needs `other` is right as things stand.
    fn suits(&self, other: &Self) -> bool {
        if self.clauses || other.clauses {
            return self.clauses == other.clauses;
        }
        self.before == other.before
            && self.after == other.after
            && (0..other.kinds.len()).all(|l| self.kind(l) == other.kind(l))
    }

    /// The rule for it, where the lists before it counted as `last`.
    fn typst(mut self, last: &Self) -> String {
        if self.clauses {
            return format!("full: true, numbering: {CLAUSES}");
        }
        while let [.., a, b] = self.kinds.as_slice()
            && a == b
        {
            self.kinds.pop();
        }
        let kinds: Vec<String> = self.kinds.iter().map(char::to_string).collect();
        let pattern = format!("{}{}{}", self.before, kinds.join("."), self.after);
        let full = if last.clauses { "full: false, " } else { "" };
        format!("{full}numbering: {}", string(&pattern))
    }
}

/// Has the numbered lists of `doc` count as they did. Clauses that are the
/// first lists in it count so for the whole document, so that any section
/// can move to the top.
pub fn settle(doc: &mut Doc) -> Mixed {
    let mixed = number_lists(&mut doc.blocks);
    let first = doc.blocks.iter().position(|b| {
        holds(b, &mut |b| {
            matches!(b, Block::Numbers(_) | Block::List { start: Some(_), .. })
        })
    });
    if let Some(at) = first
        && matches!(&doc.blocks[at], Block::Numbers(rule) if rule.starts_with("full: true"))
    {
        doc.blocks.remove(at);
        doc.clauses = true;
    }
    mixed
}

/// Whether `is` holds for `block` or one that is in it.
fn holds(block: &Block, is: &mut dyn FnMut(&Block) -> bool) -> bool {
    if is(block) {
        return true;
    }
    match block {
        Block::List { items, .. } => items.iter().flatten().any(|b| holds(b, is)),
        Block::Terms(items) => items.iter().flat_map(|i| &i.1).any(|b| holds(b, is)),
        Block::Quote(body) | Block::Aligned(_, body) | Block::Boxed(_, body) => {
            body.iter().any(|b| holds(b, is))
        }
        Block::Table(t) => {
            let mut cells = t.header.iter().chain(&t.rows).flatten();
            cells.any(|c| c.blocks.iter().any(|b| holds(b, is)))
        }
        Block::Figure { content, .. } => holds(content, is),
        _ => false,
    }
}

/// Sets the pattern before each list that needs another than the one before
/// it had. Answers what there is no room for: of two lists in one, at the same
/// level, that count in different ways, the first goes for both.
fn number_lists(blocks: &mut Vec<Block>) -> Mixed {
    let plain = [Form::default()];
    let mut mixed = Mixed::default();
    if let Some(now) = Pattern::of(&plain) {
        within(blocks, now, &mut mixed);
    }
    mixed
}

/// What is set in a cell, a note or a quotation holds only there, so each
/// starts from what holds around it.
fn within(blocks: &mut Vec<Block>, mut now: Pattern, mixed: &mut Mixed) {
    let mut out = Vec::with_capacity(blocks.len());
    for mut block in std::mem::take(blocks) {
        let mut forms = Vec::new();
        needed(&block, 0, &mut forms, mixed);
        if let Some(wanted) = Pattern::of(&forms)
            && !now.suits(&wanted)
        {
            let last = std::mem::replace(&mut now, wanted.clone());
            out.push(Block::Numbers(wanted.typst(&last)));
        }
        inside(&mut block, &now, mixed);
        out.push(block);
    }
    *blocks = out;
}

fn needed(block: &Block, level: usize, forms: &mut Vec<Form>, mixed: &mut Mixed) {
    let Block::List {
        start, form, items, ..
    } = block
    else {
        return;
    };
    let below = level + usize::from(start.is_some());
    if start.is_some() {
        match forms.get(level) {
            Some(first) => mixed.levels |= first.kind != form.kind,
            None => forms.push(form.clone()),
        }
        if let (true, Some(at)) = (forms[0].clause, level.checked_sub(1)) {
            mixed.clauses |= form.kind != INNER[at.min(INNER.len() - 1)];
        }
    }
    for b in items.iter().flatten() {
        needed(b, below, forms, mixed);
    }
}

/// Goes on into what `block` holds, apart from lists in lists, which the
/// pattern before the outer one covers.
fn inside(block: &mut Block, now: &Pattern, mixed: &mut Mixed) {
    match block {
        Block::List { items, .. } => {
            for b in items.iter_mut().flatten() {
                inside(b, now, mixed);
            }
        }
        Block::Terms(items) => {
            for (term, meaning) in items {
                notes(term, now, mixed);
                within(meaning, now.clone(), mixed);
            }
        }
        Block::Quote(body) | Block::Aligned(_, body) | Block::Boxed(_, body) => {
            within(body, now.clone(), mixed)
        }
        Block::Table(table) => cells(table, now, mixed),
        Block::Figure {
            content, caption, ..
        } => {
            inside(content, now, mixed);
            if let Some(caption) = caption {
                notes(caption, now, mixed);
            }
        }
        // Only what holds runs and no other blocks is left.
        other => each_runs(std::slice::from_mut(other), &mut |runs| {
            notes(runs, now, mixed)
        }),
    }
}

fn cells(table: &mut Table, now: &Pattern, mixed: &mut Mixed) {
    for cell in table.header.iter_mut().chain(&mut table.rows).flatten() {
        within(&mut cell.blocks, now.clone(), mixed);
    }
}

/// Lists in the footnotes of some runs.
fn notes(runs: &mut [Inline], now: &Pattern, mixed: &mut Mixed) {
    for run in runs {
        match run {
            Inline::Footnote { body, .. } => within(body, now.clone(), mixed),
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Jump { body, .. }
            | Inline::Styled { body, .. } => notes(body, now, mixed),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_count_in_letters_and_numerals() {
        let show = |kind, n| Form::new(kind, "(", ")").show(n);
        assert_eq!(show('1', 12), "(12)");
        assert_eq!(show('a', 1), "(a)");
        assert_eq!(show('a', 26), "(z)");
        assert_eq!(show('A', 28), "(AB)");
        assert_eq!(show('i', 1994), "(mcmxciv)");
        assert_eq!(show('I', 4), "(IV)");
        assert_eq!(show('i', u64::MAX), format!("({})", u64::MAX));
    }

    #[test]
    fn words_round_a_number_are_not_taken_for_signs() {
        assert_eq!(Form::new('a', "Article ", ":"), Form::new('a', "", "."));
    }

    fn list(form: Form, items: Vec<Vec<Block>>) -> Block {
        Block::List {
            start: Some(1),
            form,
            loose: false,
            items,
        }
    }

    fn set(blocks: &[Block]) -> Vec<&str> {
        fn one(b: &Block) -> Option<&str> {
            match b {
                Block::Numbers(p) => Some(p.as_str()),
                _ => None,
            }
        }
        blocks.iter().filter_map(one).collect()
    }

    #[test]
    fn a_pattern_is_set_only_where_the_last_one_will_not_do() {
        let letters = || list(Form::new('a', "(", ")"), vec![vec![]]);
        let numbers = || list(Form::default(), vec![vec![]]);
        let nested = || list(Form::default(), vec![vec![letters()]]);
        let mut blocks = vec![numbers()];
        assert_eq!(number_lists(&mut blocks), Mixed::default());
        assert_eq!(set(&blocks), Vec::<&str>::new());

        // The brackets of an inner level are lost: Typst has one pair for all.
        let mut blocks = vec![numbers(), nested(), numbers(), letters(), letters()];
        number_lists(&mut blocks);
        assert_eq!(set(&blocks), ["numbering: \"1.a.\"", "numbering: \"(a)\""]);

        let mut blocks = vec![letters(), Block::Quote(vec![numbers()]), letters()];
        number_lists(&mut blocks);
        assert_eq!(set(&blocks), ["numbering: \"(a)\""]);
        assert!(matches!(&blocks[2], Block::Quote(q) if set(q) == ["numbering: \"1.\""]));

        // Typst has no room for a second way at the same level.
        let items = vec![vec![letters()], vec![numbers()]];
        assert!(number_lists(&mut vec![list(Form::default(), items)]).levels);
    }
}
