//! Lists to tick off (issue #404): items that start with a box, `- ☐ Words`
//! or `- ☑ Words`. A rule prints the box in place of the bullet.

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::view::Inline;
use crate::{Block, BlockKind, Config, Document, EditError, Patch};

const BOX: char = '☐';
const TICKED: char = '☑';
/// The last is ticked too, in what others write.
pub(crate) const BOXES: [char; 3] = [BOX, TICKED, '☒'];

/// Prints a list whose items all start with a box without its bullets, with
/// the words of each lined up after the box. DejaVu Sans Mono comes with
/// Typst, and the sign after the box asks for a plain one, not an emoji. An
/// item with nothing in it yet has no first word.
const TICKS: &str = "#show list: it => if it.body-indent != 1.4em and it.children.all(i => i.body.fields().at(\"children\", default: (i.body,)).first(default: []).fields().at(\"text\", default: \"\").starts-with(regex(\"[☐☑☒]\"))) { show regex(\"^[☐☑☒]( |$)\"): t => h(-1.4em) + box(width: 1.4em, text(1.2em, font: \"DejaVu Sans Mono\", t.text.first() + \"\\u{fe0e}\")) + h(0pt, weak: true); list(marker: [], body-indent: 1.4em, tight: it.tight, ..it.children) } else { it }\n";

/// What an item with a box starts with.
pub(crate) fn sign(done: bool) -> String {
    format!("- {} ", if done { TICKED } else { BOX })
}

/// `text` with the rule that prints boxes in place of bullets, where it has
/// items to tick off.
pub fn with_ticks(text: String) -> String {
    if !text.contains(BOXES) {
        return text;
    }
    let mut document = Document::open(text, Config::default());
    if document.ticks() > 0
        && let Some(patch) = document.ready_ticks()
    {
        // It only adds a line to the settings, so it always fits.
        let _ = document.apply_locked(&patch);
    }
    document.source().to_string()
}

/// Whether the words of an item start with a box, then whether it is ticked
/// and how long it is, with the space after it.
pub(crate) fn boxed(words: &str) -> Option<(bool, usize)> {
    let sign = words.chars().next()?;
    let done = match sign {
        BOX => false,
        TICKED | '☒' => true,
        _ => return None,
    };
    let rest = &words[sign.len_utf8()..];
    let space = rest.starts_with([' ', '\t']);
    (rest.is_empty() || rest.starts_with(char::is_whitespace))
        .then_some((done, sign.len_utf8() + usize::from(space)))
}

/// `words` with a box where they start with Markdown's, `[ ] Words`.
pub(crate) fn from_markdown(words: &str) -> Option<String> {
    let (done, words) = [("[ ] ", BOX), ("[x] ", TICKED), ("[X] ", TICKED)]
        .into_iter()
        .find_map(|(sign, is)| Some((is, words.strip_prefix(sign)?)))?;
    Some(format!("{done} {}", words.trim_start()))
}

/// The kind of block that the list item `node` is.
pub(crate) fn kind_of(node: &SyntaxNode) -> BlockKind {
    let mut kids = node
        .children()
        .rfind(|c| c.kind() == SyntaxKind::Markup)
        .into_iter()
        .flat_map(SyntaxNode::children);
    let first = kids.next().filter(|n| n.kind() == SyntaxKind::Text);
    let alone = kids
        .next()
        .is_none_or(|n| matches!(n.kind(), SyntaxKind::Space | SyntaxKind::Parbreak));
    match first.map(|n| (n.leaf_text(), boxed(n.leaf_text()))) {
        Some((text, Some((done, len)))) if text.len() > len || text.ends_with(' ') || alone => {
            BlockKind::TickItem(done)
        }
        _ => BlockKind::ListItem,
    }
}

impl Document {
    /// How many items to tick off there are.
    pub fn ticks(&self) -> usize {
        let blocks = self.blocks.iter();
        blocks
            .filter(|b| matches!(b.kind, BlockKind::TickItem(_)))
            .count()
    }

    /// Patch to tick the item `block`, or to take the tick off it.
    pub fn set_tick(&self, block: usize, done: bool) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if !matches!(b.kind, BlockKind::TickItem(_)) {
            return Err(EditError::WrongKind);
        }
        let text = &self.source()[b.range.clone()];
        let at = text.find(BOXES).ok_or(EditError::BreaksSyntax)?;
        let at = b.range.start + at;
        Ok(Patch {
            range: at..at + BOX.len_utf8(),
            text: if done { TICKED } else { BOX }.into(),
        })
    }

    /// Patch that has the pages show boxes in place of bullets, or nothing
    /// where the document says so already.
    pub fn ready_ticks(&self) -> Option<Patch> {
        let rule = TICKS.trim_end();
        if self.source().contains(rule) {
            return None;
        }
        // At first it stopped the pages at an item with nothing in it.
        let before = rule.replacen("first(default: [])", "first()", 1);
        Some(match self.source().find(&before) {
            Some(at) => Patch {
                range: at..at + before.len(),
                text: rule.into(),
            },
            None => self.settings_patch(TICKS.to_string()),
        })
    }

    /// What a space makes of `[]`, `[ ]` or `[x]` typed ahead of `at` where
    /// `block` starts, as in Markdown.
    pub(crate) fn tick_typed(&self, block: &Block, at: usize) -> Option<Patch> {
        let start = match block.kind {
            BlockKind::Paragraph => block.range.start,
            BlockKind::ListItem | BlockKind::EnumItem | BlockKind::TickItem(_) => {
                self.words_from(block)
            }
            _ => return None,
        };
        let typed = self.source().get(start..at)?.replace('\\', "");
        let done = match typed.as_str() {
            "[]" | "[ ]" => false,
            "[x]" | "[X]" => true,
            _ => return None,
        };
        Some(Patch {
            range: block.range.start..at,
            text: sign(done),
        })
    }

    /// Takes the box off `inlines`, those of the item `block`: it is a sign,
    /// as the bullet is.
    pub(crate) fn without_box(&self, block: &Block, inlines: &mut Vec<Inline>) {
        let words = self.words_from(block);
        inlines.retain(|i| i.end() > words);
        if let Some(Inline::Text { text, range, .. }) = inlines.first_mut()
            && range.start < words
        {
            let gone = self.source()[range.start..words].chars().count();
            *text = text.chars().skip(gone).collect();
            range.start = words;
        }
    }
}
