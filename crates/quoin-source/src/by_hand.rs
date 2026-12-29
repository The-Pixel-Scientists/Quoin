//! Headings, lists, captions and a title that only look like it (issue #528):
//! a bold line in larger letters, paragraphs that start with a typed bullet or
//! number, and "Table 1: Budget" under a table. Word files are full of them.
//! Made real, they show in the outline and the table of contents, count by
//! themselves, and tell a screen reader what they are.

mod clauses;
mod figures;
mod mentions;

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::counting::SIGNS;
use crate::items::counted;
use crate::marks::between;
use crate::own_styles::LEVEL;
use crate::pieces::ACROSS;
use crate::settings::{HEADING_TEXT, RULED, quote};
use crate::tabs::TAB;
use crate::{
    Across, Block, BlockKind, Document, EditError, Patch, StyleLook, callee_name, sign_len,
};

/// The most letters a heading made by hand has.
const LONGEST: usize = 100;
/// Letters this much larger than the text around them stand out.
const LARGER: f64 = 1.14;
/// How many paragraphs there may be down to the title, with it.
const NEAR_TOP: usize = 3;
/// How many paragraphs a page has at most to be a cover.
const ON_COVER: usize = 12;
/// More lines than this one after another that look the same are no headings,
/// but an address, say.
const MOST_IN_A_ROW: usize = 2;
/// Signs that people type for a bullet, and that nothing else starts with.
const BULLETS: &str = "•·▪▫◦●○■□‣⁃∙➢➤✓✔";
/// Boxes that people type to tick, of which the last two are ticked.
const TYPED_BOXES: [char; 4] = ['□', '☐', '☑', '☒'];
/// Signs that start other lines too, such as a line of a play.
const DASHES: &str = "-–—*";
/// What people write over a table of contents.
pub const CONTENTS: &[&str] = &[
    "contents",
    "table of contents",
    "content",
    "in this document",
];
/// What people write over a list of what they have read.
const WORKS: &[&str] = &[
    "works cited",
    "work cited",
    "references",
    "reference list",
    "bibliography",
    "sources",
];

/// What something made by hand is meant to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meant {
    Title,
    /// A heading of this level.
    Heading(u8),
    /// The numbers typed before the headings, which Quoin can keep.
    HeadingNumbers,
    Bullets,
    /// Lines that start with a box to tick.
    Boxes,
    Numbers,
    /// Clauses such as 2.1 and (a), numbered under the headings.
    Clauses,
    /// Places that say the typed number of one of them.
    Mentions,
    Caption,
    /// Places that say the typed number of a table or figure.
    FigureMentions,
    /// A table of contents, with the page of each heading typed after it.
    Contents,
}

/// Something in the document that only looks like what it is meant to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByHand {
    pub what: Meant,
    /// Its blocks, from the first to the last.
    pub blocks: Range<usize>,
    /// The words of the first of them, without a bullet or number.
    pub words: String,
    /// How many paragraphs, or headings with a number.
    pub count: usize,
}

/// How the whole of a paragraph looks.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    size: f64,
    strong: bool,
    underlined: bool,
    centred: bool,
}

impl Look {
    fn stands_out(&self) -> bool {
        self.size >= LARGER || (self.size > 0.95 && (self.strong || self.underlined))
    }

    /// Of two looks for a heading, the greater one is that of the main one.
    fn weight(&self) -> (i64, bool, bool) {
        let size = (self.size * 20.0).round() as i64;
        (size, self.strong, self.underlined)
    }
}

/// A paragraph that is all words.
struct Line {
    block: usize,
    /// Without what puts it in the middle.
    range: Range<usize>,
    text: String,
    look: Look,
    /// The colour of all its letters, as Typst.
    colour: Option<String>,
    /// Whether it has more in it than words, such as an equation.
    mixed: bool,
    /// Whether it is in a style with a colour behind it.
    boxed: bool,
}

/// A number typed before some words.
struct Typed<'a> {
    before: &'static str,
    /// Such as `2`, `b` or `iv`, or `2.1` before a heading.
    number: &'a str,
    after: &'static str,
    /// How many letters it is, with the space after it.
    long: usize,
}

/// The number that `text` starts with. Only one with dots in it, before a
/// heading, needs no sign after it.
fn number_before(text: &str) -> Option<Typed<'_>> {
    let start = text.trim_start();
    let open = start.strip_prefix('(');
    let rest = open.unwrap_or(start);
    let most = |c: char| c.is_ascii_alphanumeric() || c == '.';
    let end = rest.find(|c| !most(c)).unwrap_or(rest.len());
    let dotted = &rest[..end];
    let number = dotted.trim_end_matches('.');
    let (after, behind) = match (open, rest[end..].strip_prefix(')')) {
        (Some(_), Some(behind)) if dotted == number => (")", behind),
        (None, Some(behind)) if dotted == number => (")", behind),
        (None, None) if dotted.len() == number.len() + 1 => (".", &rest[end..]),
        (None, None) if dotted == number && number.contains('.') => ("", &rest[end..]),
        _ => return None,
    };
    let parts = number.split('.');
    let digits = |p: &str| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let numeral = |p: &str| {
        let low = p.to_ascii_lowercase();
        (p == low || p == p.to_ascii_uppercase())
            && (p.len() == 1 || (p.len() < 6 && low.bytes().all(|b| b"ivxl".contains(&b))))
    };
    let known = match number.contains('.') {
        true => parts.clone().all(digits),
        false => digits(number) || (!number.is_empty() && numeral(number)),
    };
    let words = behind.trim_start();
    if !known || words.is_empty() || words.len() == behind.len() {
        return None;
    }
    Some(Typed {
        before: open.map_or("", |_| "("),
        number,
        after,
        long: text[..text.len() - words.len()].chars().count(),
    })
}

/// What a line of a table of contents typed by hand is about, and the page
/// after it.
fn contents_line(text: &str) -> Option<(&str, u32)> {
    let text = text.trim();
    let front = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let page: u32 = text[front.len()..].parse().ok()?;
    let words = front.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '…'));
    let leader = &front[words.len()..];
    // Dots that Quoin draws itself are one, with a space at each side.
    let drawn = leader.trim() == "." && leader.starts_with(char::is_whitespace);
    let led = leader.contains(['…', '\t']) || leader.matches('.').count() > 2 || drawn;
    (led && !words.is_empty()).then_some((words, page))
}

/// What a heading is called, however it is written and numbered.
fn named(text: &str) -> String {
    let long = number_before(text).map_or(0, |t| t.long);
    let words: String = text.chars().skip(long).collect();
    words.trim().trim_end_matches(':').to_lowercase()
}

/// The bullet that `text` starts with, and how many letters it is with the
/// space after it.
fn bullet_before(text: &str) -> Option<(char, usize)> {
    let start = text.trim_start();
    let sign = start.chars().next()?;
    let behind = &start[sign.len_utf8()..];
    let words = behind.trim_start();
    let spaced = words.len() < behind.len() || BULLETS.contains(sign);
    // Word's hollow bullet is a letter in another font.
    let hollow = sign == 'o' && behind.starts_with(['\t', '\u{a0}']);
    if TYPED_BOXES.contains(&sign) && words.contains(TYPED_BOXES) {
        return None;
    }
    ((spaced || hollow)
        && !words.is_empty()
        && (hollow || BULLETS.contains(sign) || DASHES.contains(sign)))
    .then(|| (sign, text[..text.len() - words.len()].chars().count()))
}

/// Whether the box that `text` starts with is ticked, and how many letters it
/// is with the space after it. A line with more of them is a row of answers.
fn box_before(text: &str) -> Option<(bool, usize)> {
    let start = text.trim_start();
    let words = start.strip_prefix(TYPED_BOXES)?;
    let done = start.starts_with(&TYPED_BOXES[2..]);
    let said = words.trim_start();
    (said.len() < words.len() && !said.is_empty() && !said.contains(TYPED_BOXES))
        .then(|| (done, text[..text.len() - said.len()].chars().count()))
}

/// How many letters `sign` is before the words of `text`, a line under others
/// that start with it, where people forget the space.
fn sign_before(text: &str, sign: char) -> Option<usize> {
    let known = bullet_before(text).filter(|(s, _)| *s == sign);
    let close = || {
        let start = text.trim_start();
        let words = start.strip_prefix(sign)?;
        let word = words.starts_with(char::is_alphabetic) && DASHES.contains(sign);
        word.then(|| text[..text.len() - words.len()].chars().count())
    };
    known.map(|(_, long)| long).or_else(close)
}

/// The words after "Table 1:" and the like.
fn caption_words(text: &str) -> Option<&str> {
    let text = text.trim();
    let word = text.split(char::is_whitespace).next()?;
    let known = [
        "table", "figure", "fig", "chart", "picture", "image", "photo",
    ];
    let plain = word.trim_end_matches('.').to_lowercase();
    if !known.contains(&plain.as_str()) {
        return None;
    }
    let rest = text[word.len()..].trim_start();
    let number = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let words = rest[number..].trim_start_matches([':', '–', '—', '-', ' ', '\u{a0}', '\t']);
    let counted = rest.starts_with(|c: char| c.is_ascii_digit());
    // "Table 1 shows that" goes on as a sentence, where a caption has a sign
    // after its number or starts with a capital.
    let apart = rest[..number].ends_with('.')
        || rest[number..]
            .trim_start()
            .starts_with([':', '–', '—', '-'])
        || words.starts_with(char::is_uppercase);
    (counted && apart && !words.is_empty()).then_some(words)
}

/// Whether a caption is typed as that of a table, and the number in it. Charts
/// and photos count for themselves, as nothing in Quoin does.
fn caption_number(text: &str) -> Option<(bool, usize)> {
    caption_words(text)?;
    let (word, rest) = text.trim().split_once(char::is_whitespace)?;
    let table = match word.trim_end_matches('.').to_lowercase().as_str() {
        "table" => true,
        "figure" | "fig" => false,
        _ => return None,
    };
    let rest = rest.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    // One such as 2.1 counts under its chapter.
    let within = rest[end..].strip_prefix('.');
    let within = within.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let number = rest[..end].parse().ok().filter(|_| !within)?;
    Some((table, number))
}

/// The words that a mark or a call holds.
fn held_in<'a>(node: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let last = |n: &LinkedNode<'a>, kind| n.children().rfind(|c| c.kind() == kind);
    let node = match node.kind() {
        SyntaxKind::FuncCall => last(&last(node, SyntaxKind::Args)?, SyntaxKind::ContentBlock)?,
        _ => node.clone(),
    };
    last(&node, SyntaxKind::Markup)
}

/// How the whole of `text` looks, and whether it is plain words but for that.
fn look_of(text: &str) -> (Look, Option<String>, bool) {
    let mut colour = None;
    let mut look = Look {
        size: 1.0,
        strong: false,
        underlined: false,
        centred: false,
    };
    let root = typst_syntax::parse(text);
    let mut node = LinkedNode::new(&root);
    loop {
        let quiet = |k: SyntaxKind| matches!(k, SyntaxKind::Space | SyntaxKind::Hash);
        let parts: Vec<LinkedNode> = node.children().filter(|n| !quiet(n.kind())).collect();
        // A number, a tab and the words may each be in bold.
        let strong = |n: &LinkedNode| n.kind() == SyntaxKind::Strong;
        let tab = |n: &LinkedNode| n.kind() == SyntaxKind::Escape && n.leaf_text() == TAB;
        if parts.len() > 1 && parts.iter().all(|n| strong(n) || tab(n)) {
            look.strong = true;
        }
        let [one] = parts.as_slice() else { break };
        let Some(next) = held_in(one) else { break };
        let callee = one.children().next().and_then(|c| callee_name(c.get()));
        match (one.kind(), callee.as_deref()) {
            (SyntaxKind::Strong, _) | (SyntaxKind::FuncCall, Some("strong")) => look.strong = true,
            (SyntaxKind::Emph, _) | (SyntaxKind::FuncCall, Some("emph" | "smallcaps")) => {}
            (SyntaxKind::FuncCall, Some("underline")) => look.underlined = true,
            (SyntaxKind::FuncCall, Some("text")) => {
                let size = text[one.offset()..next.offset()].split_once("size: ");
                let size = size.and_then(|(_, s)| s[..s.find("em")?].trim().parse::<f64>().ok());
                look.size *= size.unwrap_or(1.0);
                let fill = text[one.offset()..next.offset()].split_once("fill: ");
                let fill = fill.and_then(|(_, s)| Some(&s[..s.find(')')? + 1]));
                let known = |c: &&str| c.starts_with("rgb(\"") && c.ends_with("\")");
                colour = colour.or(fill.filter(known).map(str::to_string));
            }
            _ => break,
        }
        node = next;
    }
    let words = |n: &SyntaxNode| {
        matches!(
            n.kind(),
            SyntaxKind::Text
                | SyntaxKind::Space
                | SyntaxKind::Escape
                | SyntaxKind::Shorthand
                | SyntaxKind::SmartQuote
                | SyntaxKind::Emph
                | SyntaxKind::Strong
                | SyntaxKind::Link
        )
    };
    (look, colour, node.get().children().all(words))
}

impl Document {
    /// What in this document only looks like a heading, a list, a caption or
    /// the title, in the order it is written.
    pub fn by_hand(&self) -> Vec<ByHand> {
        let blocks = self.blocks();
        let solid = self.solid_blocks();
        let lines: Vec<Option<Line>> = solid.iter().map(|i| self.line(*i)).collect();
        let mut taken = vec![false; solid.len()];
        let mut found = Vec::new();

        for (n, line) in lines.iter().enumerate() {
            let Some(line) = line else { continue };
            let beside = [n.checked_sub(1), Some(n + 1)];
            let bare = |m: &Option<usize>| {
                let call = m
                    .and_then(|m| solid.get(m))
                    .map(|b| self.bare_figure(&blocks[*b]));
                call.flatten().is_some()
            };
            if let Some(words) = caption_words(&line.text).filter(|_| beside.iter().any(bare)) {
                taken[n] = true;
                found.push(ByHand {
                    what: Meant::Caption,
                    blocks: line.block..line.block + 1,
                    words: words.to_string(),
                    count: 1,
                });
            }
        }
        self.contents_by_hand(&solid, &lines, &mut taken, &mut found);
        self.lists_by_hand(&lines, &mut taken, &mut found);
        self.headings_by_hand(&solid, &lines, &mut taken, &mut found);
        self.clauses_by_hand(&solid, &lines, &mut found);
        self.figure_mentions(&mut found);
        // With no heading there is nothing to list.
        let real = |b: &Block| matches!(b.kind, BlockKind::Heading(_));
        if !blocks.iter().any(real) && !found.iter().any(|f| matches!(f.what, Meant::Heading(_))) {
            found.retain(|f| f.what != Meant::Contents);
        }
        found.sort_by_key(|f| (f.blocks.start, f.what != Meant::HeadingNumbers));
        found
    }

    /// Where there are words that are no part of a call, but for one round
    /// whole paragraphs, such as a box.
    fn own_texts(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut stack = vec![LinkedNode::new(self.syntax())];
        while let Some(node) = stack.pop() {
            let (kind, range) = (node.kind(), node.range());
            let within = |b: &Block| b.range.start <= range.start && range.end <= b.range.end;
            match kind {
                SyntaxKind::Text => out.push(range),
                SyntaxKind::Raw | SyntaxKind::Equation => {}
                SyntaxKind::FuncCall if self.blocks().iter().any(within) => {}
                _ => stack.extend(node.children().rev()),
            }
        }
        out
    }

    /// What stands next to each other, whatever is between.
    fn solid_blocks(&self) -> Vec<usize> {
        let blocks = self.blocks();
        (0..blocks.len())
            .filter(|i| !matches!(blocks[*i].kind, BlockKind::Break | BlockKind::Comment))
            .collect()
    }

    /// The paragraph at `block`, where it is words of its own.
    fn line(&self, block: usize) -> Option<Line> {
        let b = &self.blocks()[block];
        if b.kind != BlockKind::Paragraph
            || !b.locked.is_empty()
            || self.title_words(block).is_some()
            || self.is_quotation(block)
            || self.is_page_break(block)
            || self.slot_marker(block).is_some()
        {
            return None;
        }
        let boxed = self.boxed(block);
        if self.styled_words(block).is_some() && self.hung(block).is_none() && boxed.is_none() {
            return None;
        }
        let s = self.source();
        let aligned = self.aligned_words(block);
        let centred = aligned.is_some() && s[b.range.clone()].starts_with(Across::Centre.open());
        if aligned.is_some() && !centred {
            return None;
        }
        let whole = b.range.start..b.range.start + s[b.range.clone()].trim_end().len();
        let range = aligned.map_or(whole, |(words, _)| words);
        let range = self.hung(block).or(boxed.clone()).unwrap_or(range);
        let text = self.plain_text(range.clone());
        let (look, colour, plain) = look_of(&s[range.clone()]);
        // Only a heading is more than the box that it is in.
        let short = look.stands_out() && plain && text.chars().count() <= LONGEST;
        (!text.trim().is_empty() && (boxed.is_none() || short)).then_some(Line {
            block,
            range,
            text,
            look: Look { centred, ..look },
            colour,
            mixed: !plain,
            boxed: boxed.is_some(),
        })
    }

    /// The words of the paragraph at `block` where its style puts a colour
    /// behind them or a line beside them.
    fn boxed(&self, block: usize) -> Option<Range<usize>> {
        let words = self.styled_words(block)?;
        let name = self.paragraph_style(block)?;
        let style = self.own_styles().iter().find(|s| s.name == name)?;
        let look = style.look.as_ref()?;
        (look.fill.is_some() || look.bar.is_some()).then_some(words)
    }

    /// Has the box of the paragraph at `block` go round it, for it to be a
    /// heading in there. Answers where it is then.
    fn box_round(&mut self, block: usize) -> Result<usize, EditError> {
        let (Some(words), Some(name)) = (self.boxed(block), self.paragraph_style(block)) else {
            return Ok(block);
        };
        let text = format!("#{name}[\n\n{}\n\n]", &self.source()[words]);
        let range = self.own_words(block);
        self.apply_locked(&Patch { range, text })?;
        let words = |b: &Block| b.kind == BlockKind::Paragraph;
        let inside = self.blocks()[block..].iter().position(words);
        inside.map(|n| block + n).ok_or(EditError::WrongKind)
    }

    /// The words of the paragraph at `block` where its style does no more than
    /// set its other lines further in, as those with a typed number often are,
    /// or keep its first where the others are.
    fn hung(&self, block: usize) -> Option<Range<usize>> {
        let words = self.styled_words(block)?;
        let name = self.paragraph_style(block)?;
        let style = self.own_styles().iter().find(|s| s.name == name)?;
        let look = style.look.as_ref()?;
        let only = StyleLook {
            hang: look.hang,
            indent: look.indent,
            ..StyleLook::default()
        };
        let level = name.starts_with(LEVEL) && *look == StyleLook::default();
        (level || look.hang.is_some() && *look == only).then_some(words)
    }

    /// Has the paragraph at `block` start its lines where the others do.
    fn unhang(&mut self, block: usize) -> Result<(), EditError> {
        let Some(words) = self.hung(block) else {
            return Ok(());
        };
        let patch = Patch {
            range: self.own_words(block),
            text: self.source()[words].into(),
        };
        self.apply_locked(&patch)?;
        Ok(())
    }

    /// The table or picture in block `b` that has no caption: where its call is.
    fn bare_figure(&self, b: &Block) -> Option<Range<usize>> {
        let s = self.source();
        let text = s[b.range.clone()].trim_end();
        let named = ["#table(", "#image("].iter().any(|c| text.starts_with(c));
        let call = b.range.start + 1..b.range.start + text.len();
        (named && self.add_caption(call.clone()).is_ok()).then_some(call)
    }

    fn lists_by_hand(&self, lines: &[Option<Line>], taken: &mut [bool], found: &mut Vec<ByHand>) {
        // Up to the last that `goes` on from the one before.
        let run = |from: usize, goes: &dyn Fn(usize, &str) -> bool| {
            let rest = lines[from..].iter().enumerate();
            rest.take_while(|(k, l)| {
                l.as_ref()
                    .is_some_and(|l| !l.look.centred && !l.boxed && goes(*k, &l.text))
            })
            .count()
        };
        let mut n = 0;
        while n < lines.len() {
            let line = lines[n].as_ref().filter(|_| !taken[n]);
            let Some(line) = line.filter(|l| !l.look.centred && !l.boxed) else {
                n += 1;
                continue;
            };
            let bullet = bullet_before(&line.text);
            let number = number_before(&line.text);
            let made = if let Some((_, long)) = box_before(&line.text) {
                let count = run(n, &|_, t| box_before(t).is_some());
                Some((Meant::Boxes, long, count))
            } else if let Some((sign, long)) = bullet {
                let count = run(n, &|_, t| sign_before(t, sign).is_some());
                (count > 1 || BULLETS.contains(sign)).then_some((Meant::Bullets, long, count))
            } else if let Some(first) = number {
                let sign = SIGNS.iter().find(|s| counted(**s, 1) == first.number);
                let count = sign.map_or(0, |sign| {
                    run(n, &|k, t| {
                        number_before(t).is_some_and(|t| {
                            t.number == counted(*sign, k + 1)
                                && (t.before, t.after) == (first.before, first.after)
                        })
                    })
                });
                (count > 1).then_some((Meant::Numbers, first.long, count))
            } else {
                None
            };
            let Some((what, long, count)) = made else {
                n += 1;
                continue;
            };
            let these = || lines[n..n + count].iter().flatten();
            // Bold lines with a number each are headings, close together.
            let headings = what == Meant::Numbers && these().all(|l| l.look.stands_out());
            let signs = |l: &Line| match what {
                Meant::Bullets => sign_before(&l.text, bullet?.0),
                Meant::Boxes => box_before(&l.text).map(|(_, long)| long),
                _ => number_before(&l.text).map(|t| t.long),
            };
            let cut = |l: &Line| signs(l).and_then(|long| self.after_letters(&l.range, long));
            if !headings && these().all(|l| cut(l).is_some()) {
                taken[n..n + count].fill(true);
                found.push(ByHand {
                    what,
                    blocks: line.block..these().last().map_or(line.block, |l| l.block) + 1,
                    words: line.text.chars().skip(long).collect(),
                    count,
                });
            }
            n += count;
        }
    }

    /// The table of contents, with the line over it that says so. The lines
    /// name headings, as those of a price list do not.
    fn contents_by_hand(
        &self,
        solid: &[usize],
        lines: &[Option<Line>],
        taken: &mut [bool],
        found: &mut Vec<ByHand>,
    ) {
        let words = |n: usize| {
            let text = self.plain_text(self.own_words(solid[n]));
            named(&text)
        };
        let line = |n: usize| contents_line(&lines.get(n)?.as_ref()?.text);
        let Some(first) = (0..lines.len()).find(|n| line(*n).is_some()) else {
            return;
        };
        let mut pages = 0;
        let these: Vec<String> = (first..)
            .map_while(line)
            .take_while(|(_, page)| *page >= std::mem::replace(&mut pages, *page))
            .map(|(words, _)| named(words))
            .collect();
        let end = first + these.len();
        let short = |n: &usize| {
            let kind = &self.blocks()[solid[*n]].kind;
            matches!(kind, BlockKind::Paragraph | BlockKind::Heading(_))
        };
        let after: HashSet<String> = (end..lines.len()).filter(short).map(words).collect();
        let known = these.iter().filter(|t| after.contains(*t)).count();
        if these.len() < 2 || known * 2 < these.len() {
            return;
        }
        let titled = |n: &usize| short(n) && CONTENTS.contains(&words(*n).as_str());
        let start = first.checked_sub(1).filter(titled).unwrap_or(first);
        let whole =
            self.blocks()[solid[start]].range.start..self.blocks()[solid[end - 1]].range.end;
        // A comment between them would be lost.
        let blank = |b: &Block| b.kind != BlockKind::Comment;
        let inside = |b: &&Block| b.range.start >= whole.start && b.range.end <= whole.end;
        if !self.blocks().iter().filter(inside).all(blank) {
            return;
        }
        taken[start..end].fill(true);
        found.push(ByHand {
            what: Meant::Contents,
            blocks: solid[start]..solid[end - 1] + 1,
            words: line(first).map_or("", |(words, _)| words).into(),
            count: these.len(),
        });
    }

    fn contents_of(&mut self, one: &ByHand) -> Result<(), EditError> {
        let end = self.own_words(one.blocks.end - 1).end;
        let patch = Patch {
            range: self.blocks()[one.blocks.start].range.start..end,
            text: "#outline()".into(),
        };
        self.apply_locked(&patch)?;
        Ok(())
    }

    /// Whether `line` is the title of a chart in the block `under` it, which
    /// an import has there in the middle.
    fn names_a_chart(&self, under: Option<&usize>, line: Option<&Line>) -> bool {
        let under = under.map(|n| &self.source()[self.blocks()[*n].range.clone()]);
        line.is_some_and(|l| l.look.centred) && under.is_some_and(|b| b.contains("data-chart("))
    }

    fn headings_by_hand(
        &self,
        solid: &[usize],
        lines: &[Option<Line>],
        taken: &mut [bool],
        found: &mut Vec<ByHand>,
    ) {
        let kind = |n: usize| &self.blocks()[solid[n]].kind;
        let like = |line: &Line| {
            let text = line.text.trim();
            line.look.stands_out()
                && !line.mixed
                && text.chars().count() <= LONGEST
                && text.chars().filter(|c| c.is_alphabetic()).count() > 1
                && !text.ends_with(['.', ';', ','])
        };
        // The list at the end of an essay often has its name in the middle and
        // nothing else.
        let of_works = |line: &Line| line.look.centred && WORKS.contains(&&*named(&line.text));
        let mut likely: Vec<usize> = (0..lines.len())
            .filter(|n| {
                let line = lines[*n].as_ref();
                !taken[*n]
                    && line.is_some_and(|l| like(l) || of_works(l))
                    && !self.names_a_chart(solid.get(n + 1), line)
            })
            .collect();
        let look = |n: usize| lines[n].as_ref().map(|l| l.look);

        // The title is near the top and larger than the rest.
        let real = (0..lines.len().min(40)).find(|n| self.title_words(solid[*n]).is_some());
        let first_heading = (0..lines.len()).find(|n| matches!(kind(*n), BlockKind::Heading(_)));
        let title = likely.first().copied().filter(|n| {
            let mine = look(*n);
            let less = |m: &usize| {
                let (a, b) = (mine, look(*m));
                a.zip(b).is_some_and(|(a, b)| {
                    a.weight() > b.weight() || (a.weight() == b.weight() && a.centred && !b.centred)
                })
            };
            real.is_none()
                && self.title_is_typsts()
                && lines[..*n].iter().flatten().count() < NEAR_TOP
                && first_heading.is_none_or(|h| h > *n)
                && mine.is_some_and(|l| l.size >= LARGER || l.centred)
                && lines[*n]
                    .as_ref()
                    .is_some_and(|l| number_before(&l.text).is_none())
                && likely[1..].iter().all(less)
        });
        // One in capitals in the middle, as on the front of a manuscript, needs
        // no more to stand out.
        let capitals = |n: &usize| {
            let line = lines[*n].as_ref();
            line.is_some_and(|l| {
                let letters = || l.text.chars().filter(|c| c.is_alphabetic());
                l.look.centred
                    && !l.mixed
                    && letters().count() > 3
                    && !letters().any(char::is_lowercase)
            })
        };
        // As on an essay, with the text itself right under it.
        let alone_in_the_middle = |n: &usize| {
            let line = lines[*n].as_ref();
            let centred = |m: usize| look(m).is_some_and(|l| l.centred);
            let under = lines.get(n + 1).and_then(Option::as_ref);
            line.is_some_and(|l| {
                let text = l.text.trim();
                l.look.centred
                    && !l.mixed
                    && text.contains(' ')
                    && text.chars().count() <= LONGEST
                    && !text.ends_with(['.', ';', ',', ':'])
            }) && (*n == 0 || !centred(n - 1))
                && under.is_some_and(|l| !l.look.centred && l.text.chars().count() > LONGEST)
        };
        // On a cover it is the largest line, wherever that is, and larger than
        // those after it.
        let cover = self.cover(solid, lines);
        let title = title.or_else(|| {
            let weight = |n: usize| look(n).map(|l| l.weight());
            let on = |n: &&usize| **n < cover;
            let most = likely.iter().filter(on).filter_map(|n| weight(*n)).max()?;
            let first = likely.iter().find(|n| weight(**n) == Some(most))?;
            let less = |n: &usize| weight(*n) < Some(most);
            let main = likely.iter().filter(|n| !on(n)).all(less);
            let known = real.is_some() || !self.title_is_typsts();
            (main && !known).then_some(*first)
        });
        let title = title.or_else(|| {
            let before = likely
                .first()
                .copied()
                .into_iter()
                .chain(first_heading)
                .min()?;
            let near = |most| (0..before).filter(|n| lines[*n].is_some()).take(most);
            near(NEAR_TOP)
                .find(capitals)
                .or_else(|| near(NEAR_TOP * 2).find(alone_in_the_middle))
                .filter(|_| real.is_none() && self.title_is_typsts())
        });
        if let Some(n) = real.or(title) {
            // What is under it in the middle too, such as a date, is no heading,
            // but for one that looks like others further down.
            let end = (n + 1..lines.len())
                .find(|m| !look(*m).is_some_and(|l| l.centred))
                .unwrap_or(lines.len());
            let again = |m: &usize| likely.iter().any(|l| *l > end && look(*l) == look(*m));
            let first = (likely.iter().copied())
                .find(|m| (n + 1..end).contains(m) && again(m))
                .unwrap_or(end);
            likely.retain(|m| *m >= first.max(cover) && *m > n);
        }
        if let Some(n) = title {
            taken[n] = true;
            if let Some(line) = &lines[n] {
                found.push(ByHand {
                    what: Meant::Title,
                    blocks: line.block..line.block + 1,
                    words: line.text.trim().to_string(),
                    count: 1,
                });
            }
        }

        // One that nothing comes after has nothing to be the heading of, and
        // several in a row are something else.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for n in likely {
            match groups.last_mut() {
                Some(g) if g.last() == Some(&(n - 1)) && look(n) == look(n - 1) => g.push(n),
                _ => groups.push(vec![n]),
            }
        }
        groups.retain(|g| g.len() <= MOST_IN_A_ROW);
        let mut likely: Vec<usize> = groups.concat();
        let mut end = lines.len();
        while likely.last().is_some_and(|n| n + 1 == end) {
            likely.pop();
            end -= 1;
        }

        let above = |n: usize| {
            let real = (0..n).rev().find_map(|m| match kind(m) {
                BlockKind::Heading(level) => Some(*level),
                _ => None,
            });
            real.unwrap_or(0)
        };
        let deepest = likely.iter().map(|n| above(*n)).max().unwrap_or(0);
        let number = |n: usize| lines[n].as_ref().and_then(|l| number_before(&l.text));
        let is_works = |n: usize| lines[n].as_ref().is_some_and(of_works);
        let mut looks: Vec<_> = likely
            .iter()
            .filter(|n| !is_works(**n))
            .filter_map(|n| look(*n).map(|l| l.weight()))
            .collect();
        looks.sort_unstable_by(|a, b| b.cmp(a));
        looks.dedup();
        // Where one has a number such as 1.2, the numbers say how deep each is,
        // and with that how deep others that look the same are.
        let dotted = likely
            .iter()
            .any(|n| number(*n).is_some_and(|t| t.number.contains('.')));
        let by_number = |n: usize| {
            let typed = number(n).filter(|_| dotted)?;
            Some(typed.number.matches('.').count())
        };
        let mut depths = Vec::new();
        for weight in &looks {
            let same = |n: &&usize| look(**n).is_some_and(|l| l.weight() == *weight);
            let known = likely.iter().filter(same).find_map(|n| by_number(*n));
            let next = depths.last().map_or(0, |(_, d)| d + 1);
            depths.push((*weight, known.unwrap_or(next)));
        }
        let level = |n: usize| {
            let by_look = || {
                let weight = look(n)?.weight();
                Some(depths.iter().find(|(w, _)| *w == weight)?.1)
            };
            let works = is_works(n).then_some(0);
            let under = works
                .or_else(|| by_number(n))
                .or_else(by_look)
                .unwrap_or(0)
                .min(2) as u8;
            (deepest + 1 + under).min(6)
        };
        let numbered = self.numbers_run(&likely, &level, &number);
        for n in &likely {
            let Some(line) = &lines[*n] else { continue };
            taken[*n] = true;
            found.push(ByHand {
                what: Meant::Heading(level(*n)),
                blocks: line.block..line.block + 1,
                words: line.text.trim().to_string(),
                count: 1,
            });
        }
        if let (Some(count), [first, .., last]) = (numbered, likely.as_slice()) {
            found.push(ByHand {
                what: Meant::HeadingNumbers,
                blocks: solid[*first]..solid[*last] + 1,
                words: String::new(),
                count,
            });
        }
    }

    /// How many of the pieces at `solid` are the cover: a first page with only
    /// a few short lines on it, up to where the next page starts.
    fn cover(&self, solid: &[usize], lines: &[Option<Line>]) -> usize {
        let Some(end) = solid.iter().position(|b| self.is_page_break(*b)) else {
            return 0;
        };
        let heading = |b: &usize| matches!(self.blocks()[*b].kind, BlockKind::Heading(_));
        let short = |l: &Line| l.text.chars().count() <= LONGEST * 2;
        let few = lines[..end].iter().flatten().count() <= ON_COVER
            && lines[..end].iter().flatten().all(short)
            && !solid[..end].iter().any(heading);
        // One with nothing after it is all there is.
        if few && end + 1 < solid.len() { end } else { 0 }
    }

    /// How many of the headings at `likely` have a number typed before them,
    /// where Quoin would give each the same one.
    fn numbers_run<'a>(
        &self,
        likely: &[usize],
        level: &dyn Fn(usize) -> u8,
        number: &dyn Fn(usize) -> Option<Typed<'a>>,
    ) -> Option<usize> {
        let real = |b: &Block| matches!(b.kind, BlockKind::Heading(_));
        if self.blocks().iter().any(real) || self.argument("heading", "numbering").is_some() {
            return None;
        }
        let (mut now, mut count) = ([0_usize; 6], 0);
        for n in likely {
            let Some(typed) = number(*n) else { continue };
            let depth = usize::from(level(*n));
            now[depth - 1] += 1;
            now[depth..].fill(0);
            let ours: Vec<String> = now[..depth].iter().map(usize::to_string).collect();
            if typed.number != ours.join(".") {
                return None;
            }
            count += 1;
        }
        (count > 1).then_some(count)
    }

    /// Where the words in `range` go on after their first `count` letters,
    /// which are to be plain.
    fn after_letters(&self, range: &Range<usize>, count: usize) -> Option<usize> {
        let mut at = range.start;
        let mut left = count;
        while left > 0 {
            let leaf = LinkedNode::new(self.syntax()).leaf_at(at, typst_syntax::Side::After)?;
            let long = match leaf.kind() {
                SyntaxKind::Text => self.source()[at..].chars().next()?.len_utf8(),
                SyntaxKind::Space | SyntaxKind::Escape | SyntaxKind::Shorthand => {
                    leaf.range().end - at
                }
                _ => return None,
            };
            at += long;
            left -= 1;
        }
        (at < range.end).then_some(at)
    }

    /// Patch to make what [`Document::by_hand`] answers at the places in
    /// `chosen` what it is meant to be. Apply it with
    /// [`Document::apply_locked`].
    pub fn make_real(&self, chosen: &[usize]) -> Result<Patch, EditError> {
        let all = self.by_hand();
        let mut these = Vec::new();
        for i in chosen {
            these.push(all.get(*i).ok_or(EditError::OutOfBounds)?);
        }
        let numbers = these.iter().any(|t| t.what == Meant::HeadingNumbers);
        // Under a heading that keeps its typed number, they keep theirs.
        let numbered =
            |t: &ByHand| matches!(t.what, Meant::Heading(_)) && number_before(&t.words).is_some();
        let clauses = numbers
            && these.iter().any(|t| t.what == Meant::Clauses)
            && all
                .iter()
                .filter(|t| numbered(t))
                .all(|t| these.contains(&t));
        let runs = if clauses {
            self.all_clauses(&all)
        } else {
            Vec::new()
        };
        let pieces: Vec<ByHand> = runs.iter().map(clauses::Run::by_hand).collect();
        let mentions = clauses && these.iter().any(|t| t.what == Meant::Mentions);
        let follow = these.iter().any(|t| t.what == Meant::FigureMentions);
        let captions = these.iter().filter(|t| t.what == Meant::Caption);
        let typed = self.typed_numbers(&captions.copied().collect::<Vec<_>>());
        let one_by_one = |t: &&ByHand| {
            !matches!(
                t.what,
                Meant::Clauses | Meant::Mentions | Meant::FigureMentions
            )
        };
        these.retain(one_by_one);
        these.extend(&pieces);
        let mut doc = self.clone();
        let mut centred = false;
        // For each heading, whether it had no number.
        let mut without = Vec::new();
        let shared = self.shared_colour(&these);
        let sides = self.shared_sides(&these);
        // From the last, so that the ones before stay where they are.
        these.sort_by_key(|t| std::cmp::Reverse(t.blocks.start));
        for one in &these {
            let mut next = doc.clone();
            // One that can't be is left as it is, and the others are made.
            let run = pieces.iter().position(|p| std::ptr::eq(p, *one));
            let made = match run {
                Some(n) => next.make_clauses(&runs[n]),
                None => next.make_one(one, numbers, shared.as_deref()),
            };
            match made {
                Ok(()) => doc = next,
                Err(_) => continue,
            }
            match one.what {
                Meant::Title => {
                    centred = self.line(one.blocks.start).is_some_and(|l| l.look.centred);
                }
                Meant::Heading(_) => without.insert(0, number_before(&one.words).is_none()),
                _ => {}
            }
        }
        if numbers {
            let patch = doc.set_doc_setting("heading", "numbering", Some("\"1.1\""))?;
            doc.apply_locked(&patch)?;
            // They are all the headings there are.
            for (n, _) in without.iter().enumerate().filter(|(_, none)| **none) {
                let real = |b: &Block| matches!(b.kind, BlockKind::Heading(_));
                let mut all = (0..doc.blocks().len()).filter(|i| real(&doc.blocks()[*i]));
                let block = all.nth(n).ok_or(EditError::OutOfBounds)?;
                let patch = doc.set_numbered(block, false)?;
                doc.apply_locked(&patch)?;
            }
        }
        if these.iter().any(|t| t.what == Meant::Boxes)
            && doc.ticks() > 0
            && let Some(patch) = doc.ready_ticks()
        {
            doc.apply_locked(&patch)?;
        }
        if !pieces.is_empty() {
            doc.count_clauses()?;
            let mut next = doc.clone();
            let said: Vec<String> = runs.iter().flat_map(clauses::Run::numbers).collect();
            if mentions && next.point_mentions(&said).is_ok() {
                doc = next;
            }
        }
        if follow {
            let mut next = doc.clone();
            if next.point_figures(&typed).is_ok() {
                doc = next;
            }
        }
        if let Some(title) = these.iter().find(|t| t.what == Meant::Title) {
            // What the file calls itself was its name, or a guess.
            let words = quote(title.words.trim());
            let patch = doc.set_doc_setting("document", "title", Some(&words))?;
            doc.apply_locked(&patch)?;
        }
        if centred {
            let patch = doc.set_doc_setting("title", "align", Some("center"))?;
            doc.apply_locked(&patch)?;
        }
        if let Some(colour) = &shared {
            let patch = doc.set_doc_setting(HEADING_TEXT, "fill", Some(colour))?;
            doc.apply_locked(&patch)?;
        }
        for level in sides {
            let name = format!("align {level}");
            let patch = doc.set_doc_setting("heading", &name, Some("center"))?;
            doc.apply_locked(&patch)?;
        }
        if !without.is_empty() {
            let mut next = doc.clone();
            if next.rule_headings().is_ok() {
                doc = next;
            }
        }
        Ok(self.whole_between(&doc))
    }

    /// The colour that the main headings among `these` have, where no other
    /// heading has a different one and the document has none already.
    fn shared_colour(&self, these: &[&ByHand]) -> Option<String> {
        let real = |b: &Block| matches!(b.kind, BlockKind::Heading(_));
        if self.blocks().iter().any(real) {
            return None;
        }
        let heads = these.iter().filter_map(|t| match t.what {
            Meant::Heading(level) => Some((level, self.line(t.blocks.start)?.colour)),
            _ => None,
        });
        let heads: Vec<(u8, Option<String>)> = heads.collect();
        let main = heads.iter().map(|(level, _)| *level).min()?;
        let shared = heads.iter().find_map(|(_, colour)| colour.clone())?;
        let goes = |(level, colour): &(u8, Option<String>)| match colour {
            Some(colour) => *colour == shared,
            None => *level > main,
        };
        heads.iter().all(goes).then_some(shared)
    }

    /// The levels whose headings among `these` all stand in the middle, where
    /// the document has no others.
    fn shared_sides(&self, these: &[&ByHand]) -> Vec<u8> {
        let real = |b: &Block| matches!(b.kind, BlockKind::Heading(_));
        if self.blocks().iter().any(real) {
            return Vec::new();
        }
        let mut levels: BTreeMap<u8, bool> = BTreeMap::new();
        for t in these {
            if let Meant::Heading(level) = t.what {
                let centred = self.line(t.blocks.start).is_some_and(|l| l.look.centred);
                *levels.entry(level).or_insert(true) &= centred;
            }
        }
        let centred = levels.into_iter().filter(|(_, centred)| *centred);
        centred.map(|(level, _)| level).collect()
    }

    /// Has the main headings draw the line under them, where each of them has
    /// one of its own there.
    fn rule_headings(&mut self) -> Result<(), EditError> {
        let blocks = self.blocks();
        let lines: Option<Vec<usize>> = (0..blocks.len())
            .filter(|i| blocks[*i].kind == BlockKind::Heading(1))
            .map(|i| {
                let solid = |n: &usize| !matches!(blocks[*n].kind, BlockKind::Break);
                let next = (i + 1..blocks.len()).find(solid)?;
                let text = self.source()[blocks[next].range.clone()].trim();
                (text == ACROSS).then_some(next)
            })
            .collect();
        let Some(lines) = lines.filter(|l| l.len() > 1) else {
            return Ok(());
        };
        for line in lines.into_iter().rev() {
            let (patch, _) = self.remove_piece(line)?;
            self.apply_locked(&patch)?;
        }
        if self.ruled().is_none() {
            let (func, name) = RULED;
            let patch = self.set_doc_setting(func, name, Some("true"))?;
            self.apply_locked(&patch)?;
        }
        Ok(())
    }

    /// The patch that makes this document read as `next` does, which cuts
    /// into no piece of code of either, so that it can be undone as well.
    fn whole_between(&self, next: &Document) -> Patch {
        let (was, now) = (self.source(), next.source());
        let patch = between(was, now);
        // How much is the same at the start and at the end.
        let (mut head, mut tail) = (patch.range.start, was.len() - patch.range.end);
        let pieces: Vec<(Range<usize>, usize)> = [self, next]
            .iter()
            .flat_map(|d| d.locked_ranges().into_iter().map(|r| (r, d.source().len())))
            .collect();
        loop {
            let before = (head, tail);
            for (piece, len) in &pieces {
                if piece.start < head && piece.end > head {
                    head = piece.start;
                }
                if piece.start < len - tail && piece.end > len - tail {
                    tail = len - piece.end;
                }
            }
            if before == (head, tail) {
                break;
            }
        }
        Patch {
            range: head..was.len() - tail,
            text: now[head..now.len() - tail].into(),
        }
    }

    /// Makes `one` of them real, a heading without the number typed before it
    /// where Quoin is to number them.
    fn make_one(
        &mut self,
        one: &ByHand,
        numbers: bool,
        shared: Option<&str>,
    ) -> Result<(), EditError> {
        let first = one.blocks.start;
        if !matches!(one.what, Meant::Contents | Meant::HeadingNumbers) {
            for block in one.blocks.clone() {
                self.unhang(block)?;
            }
        }
        match &one.what {
            Meant::HeadingNumbers | Meant::Clauses | Meant::Mentions | Meant::FigureMentions => {}
            Meant::Title => {
                self.aside(first)?;
                let colour = self.line(first).and_then(|l| l.colour);
                self.plainly(first)?;
                // The rule for the headings is one for the title too.
                if let Some(colour) = colour.filter(|c| shared != Some(c)) {
                    let words = self.own_words(first);
                    let text = format!("#text(fill: {colour})[{}]", &self.source()[words.clone()]);
                    let patch = Patch { range: words, text };
                    self.apply(&patch)?;
                }
                let patch = self.set_title(first)?;
                self.apply(&patch)?;
            }
            Meant::Heading(level) => {
                let first = self.box_round(first)?;
                self.aside(first)?;
                let patch = self.set_block_kind(first, BlockKind::Heading(*level))?;
                self.apply(&patch)?;
                // Without its look, a number would start a list elsewhere.
                self.plainly(first)?;
                let numbered = number_before(&one.words).map(|t| t.long);
                if let Some(long) = numbered.filter(|_| numbers) {
                    self.cut_letters(first, long)?;
                }
            }
            Meant::Bullets | Meant::Boxes | Meant::Numbers => self.list_of(one)?,
            Meant::Caption => self.caption_of(one)?,
            Meant::Contents => self.contents_of(one)?,
        }
        Ok(())
    }

    /// Puts the paragraph at `block` back at the side the others are at.
    fn aside(&mut self, block: usize) -> Result<(), EditError> {
        if self.is_aligned(block) {
            let at = self.blocks()[block].range.start;
            let (patch, _) = self.set_side(block, block, None, at)?;
            self.apply(&patch)?;
        }
        Ok(())
    }

    /// The words of a paragraph or heading, without the signs before them.
    fn own_words(&self, block: usize) -> Range<usize> {
        let b = &self.blocks()[block];
        let text = self.source()[b.range.clone()].trim_end();
        let signs = match b.kind {
            BlockKind::Heading(_) => sign_len(text),
            _ => 0,
        };
        b.range.start + signs..b.range.start + text.len()
    }

    /// Takes the look of its own off the paragraph or heading at `block`.
    fn plainly(&mut self, block: usize) -> Result<(), EditError> {
        if let Some((patch, _)) = self.make_plain(self.own_words(block))? {
            self.apply(&patch)?;
        }
        Ok(())
    }

    /// Takes the first `count` letters off the words at `block`.
    fn cut_letters(&mut self, block: usize, count: usize) -> Result<(), EditError> {
        let range = self.own_words(block);
        let at = self.after_letters(&range, count);
        let gone = Patch {
            range: range.start..at.ok_or(EditError::PartlyFormatted)?,
            text: String::new(),
        };
        self.apply(&gone)?;
        Ok(())
    }

    fn list_of(&mut self, one: &ByHand) -> Result<(), EditError> {
        let (first, last) = (one.blocks.start, one.blocks.end - 1);
        let kind = match one.what {
            Meant::Bullets => BlockKind::ListItem,
            Meant::Boxes => BlockKind::TickItem(false),
            _ => BlockKind::EnumItem,
        };
        let mut counts = None;
        let mut ticked = Vec::new();
        let bullet = self.line(first).and_then(|l| bullet_before(&l.text));
        for block in (first..=last).rev() {
            let Some(line) = self.line(block) else {
                continue;
            };
            let long = if one.what == Meant::Bullets {
                bullet.and_then(|(sign, _)| sign_before(&line.text, sign))
            } else if one.what == Meant::Boxes {
                box_before(&line.text).map(|(done, long)| {
                    ticked.extend(done.then_some(block));
                    long
                })
            } else {
                number_before(&line.text).map(|t| {
                    let sign = SIGNS.iter().find(|s| counted(**s, 1) == t.number);
                    counts = sign.map(|sign| (*sign, t.before, t.after));
                    t.long
                })
            };
            self.cut_letters(block, long.ok_or(EditError::WrongKind)?)?;
        }
        let range = self.blocks()[first].range.start..self.blocks()[last].range.end;
        let (patch, _) = self.set_block_kinds(first, last, &kind, range)?;
        self.apply(&patch)?;
        for block in ticked {
            let patch = self.set_tick(block, true)?;
            self.apply_locked(&patch)?;
        }
        if let Some((sign, before, after)) = counts.filter(|c| *c != ('1', "", ".")) {
            let (patch, _) = self.set_counting(first, sign, before, after)?;
            self.apply_locked(&patch)?;
        }
        Ok(())
    }

    fn caption_of(&mut self, one: &ByHand) -> Result<(), EditError> {
        let line = one.blocks.start;
        let solid = |i: &usize| {
            !matches!(
                self.blocks()[*i].kind,
                BlockKind::Break | BlockKind::Comment
            )
        };
        let above = (0..line).rev().find(solid);
        let below = (line + 1..self.blocks().len()).find(solid);
        let call = |b: Option<usize>| b.and_then(|b| self.bare_figure(&self.blocks()[b]));
        // It is mostly under a picture and over a table. Of two, the one that
        // is above has it.
        let (call, after) = match (call(above), call(below)) {
            (Some(call), _) => (call, false),
            (None, Some(call)) => (call, true),
            (None, None) => return Err(EditError::NoNeighbour),
        };
        let (mut caption, caret) = self.add_caption(call)?;
        let words = crate::escape_markup(&one.words);
        caption.text.insert_str(caret - caption.range.start, &words);
        let gone = self.remove_block(line).map_err(|_| EditError::Locked)?;
        // The one further down first.
        let patches = match after {
            true => [caption, gone],
            false => [gone, caption],
        };
        for patch in &patches {
            self.apply(patch)?;
        }
        Ok(())
    }
}
