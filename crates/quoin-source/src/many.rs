//! Bold and the other marks on a selection over several paragraphs. Typst's
//! signs stop at an empty line, so each paragraph gets its own.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::marks::{Dressing, between};
use crate::{Document, EditError, Patch, callee_name, is_block_code};

/// Calls that make a block of their own. A mark goes on the words in them.
const APART: &[&str] = &[
    "align",
    "bibliography",
    "block",
    "colbreak",
    "columns",
    "data-chart",
    "data-table",
    "figure",
    "grid",
    "heading",
    "line",
    "outline",
    "pad",
    "pagebreak",
    "place",
    "quote",
    "stack",
    "table",
    "title",
    "v",
];

/// Words that one mark can hold: a paragraph, a heading, an item or a cell.
struct Words {
    all: Range<usize>,
    /// The part of them that is selected, without spaces at its ends.
    selected: Range<usize>,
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
        let words = self.words_in(&range);
        let within = |w: &Words| w.all.start <= range.start && range.end <= w.all.end;
        match words.as_slice() {
            [] => return self.mark_words(range, mark),
            [one] if within(one) => return self.mark_words(range, mark),
            [one] => return self.mark_words(one.selected.clone(), mark),
            _ => {}
        }
        // Taken off only when all of it has the mark.
        let marked = |w: &Words| self.all_marked(&w.selected, mark);
        let off = words.iter().all(marked);
        let s = self.source();
        let (mut whole, mut selected): (Option<Range<usize>>, Range<usize>) = (None, 0..0);
        let mut text = String::new();
        for w in &words {
            if !off && marked(w) {
                let shift = text.len() as isize - whole.as_ref().map_or(0, Range::len) as isize;
                selected.end = w.selected.end.saturating_add_signed(shift);
                selected.start = match &whole {
                    Some(_) => selected.start,
                    None => w.selected.start,
                };
                whole.get_or_insert(w.selected.start..w.selected.start);
                continue;
            }
            let (patch, now) = self.mark_words(w.selected.clone(), mark)?;
            let done = whole.get_or_insert_with(|| {
                selected.start = now.start;
                patch.range.start..patch.range.start
            });
            if patch.range.start < done.end {
                // Something holds more than one of them.
                return Err(EditError::CrossesBlocks);
            }
            text.push_str(&s[done.end..patch.range.start]);
            done.end = patch.range.start;
            let shift = text.len() as isize - done.len() as isize;
            selected.end = now.end.saturating_add_signed(shift);
            text.push_str(&patch.text);
            done.end = patch.range.end;
        }
        let range = whole.ok_or(EditError::OutOfBounds)?;
        self.same_words((Patch { range, text }, selected))
    }

    /// Patch to take every mark, colour and size off the text in `range`, and where
    /// the text then is. Its languages, its links and the styles of its paragraphs stay.
    /// `None` when it has none.
    pub fn make_plain(
        &self,
        range: Range<usize>,
    ) -> Result<Option<(Patch, Range<usize>)>, EditError> {
        let mut doc = self.clone();
        let mut at = range;
        for mark in [
            Dressing::Strong,
            Dressing::Emph,
            Dressing::Underline,
            Dressing::Sub,
            Dressing::Super,
            Dressing::Highlight,
            Dressing::Strike,
            Dressing::Colour(None),
            Dressing::Size(None),
        ] {
            // Where some of it has the mark, the first turn gives it to the rest.
            for _ in 0..2 {
                if !doc.any_marked(&at, mark) {
                    break;
                }
                let (patch, now) = doc.make_marked(at, mark)?;
                doc.apply(&patch)?;
                at = now;
            }
        }
        if doc.source() == self.source() {
            return Ok(None);
        }
        let patch = between(self.source(), doc.source());
        Ok(Some((patch, at)))
    }

    /// Patch for the text in `range` to look as other text does, with `marks`
    /// and in character style `style` and nothing else, and where the text
    /// then is. `None` when it looks so.
    pub fn make_alike(
        &self,
        range: Range<usize>,
        marks: &[Dressing],
        style: Option<&str>,
    ) -> Result<Option<(Patch, Range<usize>)>, EditError> {
        let mut doc = self.clone();
        let mut at = range;
        if let Some((patch, now)) = doc.make_plain(at.clone())? {
            doc.apply(&patch)?;
            at = now;
        }
        while let Some((_, call)) = doc.character_style_at(at.start)
            && at.end <= call.end
        {
            let patch = doc.clear_character_style(at.start)?;
            let ahead = doc.source()[call.start..at.start].find('[');
            let ahead = ahead.ok_or(EditError::WrongKind)? + 1;
            doc.apply(&patch)?;
            at = at.start - ahead..at.end - ahead;
        }
        if let Some(style) = style {
            let patch = doc.set_character_style(at, style)?;
            let start = patch.range.start + style.len() + 2;
            at = start..start + patch.range.len();
            doc.apply(&patch)?;
        }
        for mark in marks {
            let (patch, now) = doc.make_marked(at, *mark)?;
            doc.apply(&patch)?;
            at = now;
        }
        if doc.source() == self.source() {
            return Ok(None);
        }
        Ok(Some((between(self.source(), doc.source()), at)))
    }

    /// How many bytes of `range` are text, not the markup that dresses it.
    pub fn text_len(&self, range: Range<usize>) -> usize {
        let within = |at: usize| {
            let leaf = LinkedNode::new(self.syntax()).leaf_at(at, Side::After);
            leaf.map_or(0, |n| n.range().end.min(range.end) - at.min(range.end))
        };
        let from = |at: usize| at.max(range.start);
        self.text_in(&range).into_iter().map(from).map(within).sum()
    }

    /// The paragraphs, headings, items and cells that `range` has words of.
    fn words_in(&self, range: &Range<usize>) -> Vec<Words> {
        let mut out = Vec::new();
        self.gather(&LinkedNode::new(self.syntax()), range, &mut out);
        // Typst the editor leaves alone stays as it is.
        out.retain(|w| {
            self.owned_block_for(&w.selected).is_ok() && !self.text_in(&w.selected).is_empty()
        });
        out
    }

    /// Whether the editor changes what is at the start of `node`.
    fn is_owned_at(&self, node: &LinkedNode) -> bool {
        let block = self.block_at(node.range().start);
        block.is_some_and(|(_, b)| b.kind.is_owned())
    }

    /// Whether `code` holds a paragraph in one of the styles for them, whose
    /// words are no other paragraph's.
    fn is_styled(&self, code: &LinkedNode) -> bool {
        let callee = code
            .children()
            .next()
            .filter(|_| code.kind() == SyntaxKind::FuncCall);
        let name = callee.and_then(|c| callee_name(c.get()));
        name.is_some_and(|name| self.config.paragraph_styles.contains(&name))
    }

    fn gather(&self, node: &LinkedNode, range: &Range<usize>, out: &mut Vec<Words>) {
        let r = node.range();
        if r.end <= range.start || range.end <= r.start {
            return;
        }
        if node.kind() != SyntaxKind::Markup {
            for kid in node.children() {
                self.gather(&kid, range, out);
            }
            return;
        }
        // The words from here to there, once something ends them.
        let mut line: Option<Words> = None;
        let mut kids = node.children().peekable();
        while let Some(kid) = kids.next() {
            let mut of = kid.range();
            // Nothing yet, for the first of them that is selected to start.
            let none = r.end..r.end;
            let code = kids.next_if(|_| kid.kind() == SyntaxKind::Hash);
            let mut inside = !ends_words(kid.kind());
            if let Some(code) = &code {
                of.end = code.range().end;
                inside = !stands_apart(code) && !self.is_styled(code);
            }
            if inside {
                let bare = matches!(
                    kid.kind(),
                    SyntaxKind::Space | SyntaxKind::Linebreak | SyntaxKind::Semicolon
                );
                if bare && line.is_none() {
                    continue;
                }
                let words = line.get_or_insert(Words {
                    all: of.clone(),
                    selected: none,
                });
                words.all.end = of.end;
                let selected = of.start.max(range.start)..of.end.min(range.end);
                if !bare && !selected.is_empty() {
                    words.selected.start = words.selected.start.min(selected.start);
                    words.selected.end = selected.end;
                }
                continue;
            }
            out.extend(line.take().filter(|w| !w.selected.is_empty()));
            let holds = |c: &LinkedNode| c.kind() == SyntaxKind::FuncCall && self.is_owned_at(c);
            match code {
                Some(code) if !holds(&code) => {}
                Some(code) => self.gather(&code, range, out),
                None => self.gather(&kid, range, out),
            }
        }
        out.extend(line.filter(|w| !w.selected.is_empty()));
    }
}

/// Whether the call or other code is not of the words around it.
pub(crate) fn stands_apart(code: &LinkedNode) -> bool {
    match code.kind() {
        SyntaxKind::FuncCall => {
            let name = code.children().next().and_then(|c| callee_name(c.get()));
            name.is_some_and(|name| APART.contains(&name.as_str()))
        }
        _ => is_block_code(code.get()),
    }
}

/// Whether what comes after it is not of the same words.
fn ends_words(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Parbreak
            | SyntaxKind::Heading
            | SyntaxKind::ListItem
            | SyntaxKind::EnumItem
            | SyntaxKind::TermItem
    )
}
