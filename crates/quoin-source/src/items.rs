//! The numbers of the items in numbered lists, and places that point at one
//! (issue #414). Typst has no reference to an item, so the document gets a
//! rule that keeps each list's numbers and says them where `@name` is.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::counting::{SIGNS, set_in};
use crate::labels::Counted;
use crate::{Block, BlockKind, Counting, Document, EditError, Patch, is_item};

/// Keeps the number of each item, as `CLAUSES` does those it makes, and has a
/// reference to a place in an item say that number with those of the items
/// around it: `2(a)`. What else a reference may point at is as it was.
pub const ITEMS: &str = "#show enum: it => if type(it.numbering) == function { it } else { let (children, numbering: way, full, ..rest) = it.fields(); let count(..n) = { let n = n.pos(); let signs = way.matches(regex(\"[1aAiI]\")); let sign = if full or signs == () { numbering(way, ..n) } else { way.slice(0, signs.first().start) + numbering(signs.at(n.len() - 1, default: signs.last()).text, n.last()) + way.slice(signs.last().end) }; state(\"list-number\", ()).update(all => all.slice(0, calc.min(all.len(), n.len() - 1)) + (sign,)); sign }; enum(..rest, full: true, numbering: count, ..children) }\n#show ref: it => { let to = it.element; if it.form != \"normal\" or to == none or to.func() in (heading, figure, footnote) or to.func() == math.equation and to.block { it } else { if type(it.supplement) == content { it.supplement + sym.space.nobreak }; link(it.target, (\"\", ..state(\"list-number\", ()).at(it.target)).join().trim(\".\", at: end)) } }\n";

/// How the items of a list count under the number of the heading they are
/// under: 2.1, then (a), (i) and (A) for the lists in it.
pub const CLAUSES: &str = "(..n) => context { let n = n.pos(); let sign = if n.len() > 1 { numbering((\"(a)\", \"(i)\", \"(A)\").at(n.len() - 2, default: \"(1)\"), n.last()) } else { let over = counter(heading).get(); let over = if heading.numbering != none and over.sum() > 0 { numbering(heading.numbering, ..over) }; if type(over) == str { over.trim(\".\", at: end) + \".\" } + str(n.first()) }; state(\"list-number\", ()).update(all => all.slice(0, calc.min(all.len(), n.len() - 1)) + (sign,)); sign }";

/// What a clause shows `level` lists deep, under the first.
const INNER: [&str; 3] = ["(a)", "(i)", "(A)"];

/// The number of an item, with those of the items it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemNumber {
    pub block: usize,
    /// Such as `2(a)`, with no full stop at its end.
    pub text: String,
    /// How many headings of this file are before it, where the number of the
    /// last of them goes before `text`.
    pub under: Option<usize>,
}

/// `n` as Typst counts with `sign`.
pub(crate) fn counted(sign: char, mut n: usize) -> String {
    let mut out = String::new();
    match sign {
        _ if n == 0 => return "0".into(),
        'a' | 'A' => {
            while n > 0 {
                n -= 1;
                out.insert(0, char::from(b'a' + (n % 26) as u8));
                n /= 26;
            }
        }
        'i' | 'I' => {
            let numerals = [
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
            for (worth, letters) in numerals {
                out.push_str(&letters.repeat(n / worth));
                n %= worth;
            }
        }
        _ => return n.to_string(),
    }
    match sign.is_ascii_uppercase() {
        true => out.to_ascii_uppercase(),
        false => out,
    }
}

/// What an item shows with Typst's `pattern`, `level` lists deep.
fn shown(pattern: &str, level: usize, n: usize) -> String {
    let signs: Vec<(usize, char)> = pattern
        .char_indices()
        .filter(|(_, c)| SIGNS.contains(c))
        .collect();
    let (Some((first, _)), Some((last, end))) = (signs.first(), signs.last()) else {
        return format!("{n}.");
    };
    let sign = signs.get(level).map_or(*end, |(_, sign)| *sign);
    let (before, after) = (&pattern[..*first], &pattern[last + 1..]);
    format!("{before}{}{after}", counted(sign, n))
}

impl Document {
    /// The numbers of all items in numbered lists, as the pages have them.
    /// Those with a number set by other Typst are left out.
    pub fn item_numbers(&self, all: &Counted) -> Vec<ItemNumber> {
        let mut out = Vec::new();
        let mut counting = self.counting_start().clone();
        // The number of the list open at each depth, and what it shows.
        let mut open: Vec<Option<(usize, String)>> = Vec::new();
        for (block, b) in self.blocks.iter().enumerate() {
            if matches!(b.kind, BlockKind::Break | BlockKind::Comment) {
                continue;
            }
            let text = &self.source()[b.range.clone()];
            if !is_item(&b.kind) {
                open.clear();
                if b.kind == BlockKind::Locked
                    && let Some((now, _)) = set_in(text)
                {
                    counting = now;
                }
                continue;
            }
            open.resize(b.depth + 1, None);
            let last = open[b.depth].take();
            if b.kind != BlockKind::EnumItem {
                continue;
            }
            let number = match self.marker(block).0 {
                Some(written) => written,
                None => last.map_or(1, |(n, _)| n.saturating_add(1)),
            };
            let around: Vec<&str> = (open[..b.depth].iter().flatten())
                .map(|(_, shown)| shown.as_str())
                .collect();
            let level = around.len();
            let clauses = counting == Counting::Clauses;
            let shown = match &counting {
                Counting::Clauses if level == 0 => number.to_string(),
                Counting::Clauses => shown(INNER.get(level - 1).unwrap_or(&"(1)"), 0, number),
                other => shown(other.pattern(), level, number),
            };
            let whole = format!("{}{shown}", around.concat());
            open[b.depth] = Some((number, shown));
            out.push(ItemNumber {
                block,
                text: whole.trim_end_matches('.').to_owned(),
                under: clauses.then(|| all.headings.partition_point(|h| *h < b.range.start)),
            });
        }
        out
    }

    /// The numbered item that has the label `label` among its words, and not
    /// in something of its own such as a figure.
    pub(crate) fn item_named<'a>(&self, label: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
        let words = label.parent().filter(|m| m.kind() == SyntaxKind::Markup)?;
        let item = words
            .parent()
            .filter(|i| i.kind() == SyntaxKind::EnumItem)?;
        let before = label.prev_sibling()?;
        let other = match before.kind() {
            SyntaxKind::FuncCall => {
                let call = before.get().full_text();
                ["figure", "math.equation", "footnote", "heading"]
                    .iter()
                    .any(|name| call.starts_with(name))
            }
            SyntaxKind::Equation => crate::stands_alone(&before.get().full_text()),
            _ => false,
        };
        (!other).then(|| item.clone())
    }

    /// The words of an item, for a list of what a reference can point at.
    pub(crate) fn item_words(&self, b: &Block) -> String {
        self.plain_text(self.words_from(b)..b.range.end)
    }

    /// The name that numbered item `b` has, if any, among its own words.
    fn name_of_item(&self, b: &Block) -> Option<Range<usize>> {
        let root = LinkedNode::new(self.src.root());
        let leaf = root.leaf_at(b.range.start, typst_syntax::Side::After)?;
        let item = std::iter::successors(Some(leaf), |n| n.parent().cloned())
            .find(|n| n.kind() == SyntaxKind::EnumItem)?;
        let words = item.children().find(|c| c.kind() == SyntaxKind::Markup)?;
        let mut labels = words.children().filter(|c| c.kind() == SyntaxKind::Label);
        labels
            .find(|l| b.range.contains(&l.range().start) && self.item_named(l).is_some())
            .map(|l| l.range())
    }

    /// Whether numbered item `b` can have a name and has none.
    pub(crate) fn item_nameless(&self, b: &Block) -> bool {
        b.kind == BlockKind::EnumItem
            && self.name_of_item(b).is_none()
            && self.item_name_place(b).is_ok()
    }

    /// Where the name of numbered item `b` goes: after the last of its words,
    /// so that it does not become that of a footnote or an equation.
    pub(crate) fn item_name_place(&self, b: &Block) -> Result<usize, EditError> {
        if self.name_of_item(b).is_some() {
            return Err(EditError::NameTaken);
        }
        let root = LinkedNode::new(self.src.root());
        let leaf = root.leaf_at(b.range.start, typst_syntax::Side::After);
        let words = std::iter::successors(leaf, |n| n.parent().cloned())
            .find(|n| n.kind() == SyntaxKind::EnumItem)
            .and_then(|i| i.children().find(|c| c.kind() == SyntaxKind::Markup))
            .ok_or(EditError::WrongKind)?;
        let after = |n: &LinkedNode| {
            n.range().end <= b.range.end
                && matches!(
                    n.kind(),
                    SyntaxKind::Text
                        | SyntaxKind::Strong
                        | SyntaxKind::Emph
                        | SyntaxKind::Raw
                        | SyntaxKind::Link
                        | SyntaxKind::Ref
                        | SyntaxKind::SmartQuote
                        | SyntaxKind::Shorthand
                        | SyntaxKind::Escape
                )
        };
        // Words in a paragraph of their own under the item are not its last.
        let own = words.children().take_while(|n| {
            !matches!(
                n.kind(),
                SyntaxKind::Parbreak | SyntaxKind::EnumItem | SyntaxKind::ListItem
            )
        });
        own.filter(after)
            .last()
            .map(|n| n.range().end)
            .ok_or(EditError::WrongKind)
    }

    /// Patch to name numbered item `b` `name`.
    pub(crate) fn name_item(&self, b: &Block, name: &str) -> Result<Patch, EditError> {
        let at = self.item_name_place(b)?;
        let last = self.source()[at..].starts_with(['\n', '\r']) || at == self.source().len();
        // A space before a footnote would be on the page.
        let space = if last { " " } else { "" };
        Ok(Patch {
            range: at..at,
            text: format!("{space}<{name}>"),
        })
    }

    /// Patch for the rule that references to items need, or nothing where
    /// the document has it.
    pub(crate) fn ready_items(&self) -> Option<Patch> {
        let there = self.source().contains(ITEMS.trim_end());
        (!there).then(|| self.settings_patch(ITEMS.to_string()))
    }
}
