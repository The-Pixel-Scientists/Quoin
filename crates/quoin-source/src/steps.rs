// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures and lines of code in the items of a list: a screenshot or a
//! command belongs to its step, and the numbers go on after it (issue #420).
//! One after the list ends it, and the next item is number 1 again.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::code::has_own_lines;
use crate::pictures::{arguments, call_of};
use crate::wide::UNCOUNTED;
use crate::{
    Block, BlockKind, Document, EditError, Patch, callee_name, escape_markup, escape_text, is_item,
    item_kind, sign_len,
};

/// How wide a new picture in a cell is. A photo of its own size would take the
/// room of every other column.
const IN_CELL: &str = "width: 4cm";

/// Whether the content at `node` is that of a cell of a table.
pub(crate) fn is_cell(node: &LinkedNode) -> bool {
    let Some(args) = node.parent().filter(|p| p.kind() == SyntaxKind::Args) else {
        return false;
    };
    let call = args.parent().and_then(|call| call.children().next());
    call.and_then(|callee| callee_name(callee.get()))
        .is_some_and(|name| ["table", "table.cell", "table.header"].contains(&name.as_str()))
}

impl Document {
    /// Patch to put `markup`, a picture or code as a block, in the item of a list that
    /// `at` is in, under the paragraph there, and where the writing goes on.
    /// `None` where `at` is not in an item.
    pub fn insert_in_item(&self, at: usize, markup: &str) -> Option<(Patch, usize)> {
        let s = self.source();
        let item = self
            .blocks()
            .iter()
            .find(|b| b.kind != BlockKind::Break && b.range.start <= at && at <= b.range.end)
            .filter(|b| is_item(&b.kind))?;
        let text = &s[item.range.clone()];
        let end = item.range.start + text.trim_end().len();
        let indent = self.indent_in(item.range.start);
        let lines = markup.split('\n').map(|line| match line {
            "" => String::new(),
            _ => format!("{indent}{line}"),
        });
        let markup = lines.collect::<Vec<_>>().join("\n");
        let markup = markup.trim_start();
        if text[sign_len(text).min(text.len())..].trim().is_empty() {
            // Nothing else is in it.
            let text = format!(" {markup}");
            let caret = end + text.len();
            let range = end..item.range.end;
            return Some((Patch { range, text }, caret));
        }
        let end = self.paragraph_end(&item.range, at).unwrap_or(end);
        let text = format!("\n\n{indent}{markup}");
        let caret = end + text.len();
        // Spaces after the words would come after it.
        let spaces = s[end..].len() - s[end..].trim_start_matches(' ').len();
        let range = end..end + spaces;
        Some((Patch { range, text }, caret))
    }

    /// Patch to put `markup`, a picture as a block, in the cell of a table that
    /// `at` is in, after its words, and where the writing goes on. One with no
    /// caption is only the picture there. `None` where `at` is not in a cell.
    pub fn insert_in_cell(&self, at: usize, markup: &str) -> Option<(Patch, usize)> {
        let root = LinkedNode::new(self.syntax());
        let mut node = root.leaf_at(at, Side::Before)?;
        let cell = loop {
            if node.kind() == SyntaxKind::ContentBlock
                && node.range().start < at
                && at < node.range().end
                && is_cell(&node)
            {
                break node;
            }
            node = node.parent()?.clone();
        };
        let put = Document::open(markup, self.config.clone());
        let picture = put.picture_uses().first()?.range.clone();
        let markup = match markup.contains(UNCOUNTED) {
            true => format!("#{}, {IN_CELL})", markup[picture].strip_suffix(')')?),
            false => markup.to_string(),
        };
        let words = cell.range().start + 1..cell.range().end - 1;
        let held = self.source()[words.clone()].trim_end();
        let gap = if held.trim().is_empty() { "" } else { " " };
        let range = words.start + held.len()..words.end;
        let text = format!("{gap}{markup}");
        let caret = range.start + text.len();
        Some((Patch { range, text }, caret))
    }

    /// Where the paragraph that `at` is in ends, when another one follows it
    /// in the item at `item`.
    fn paragraph_end(&self, item: &Range<usize>, at: usize) -> Option<usize> {
        let root = LinkedNode::new(self.syntax());
        let mut node = root.leaf_at(item.start, Side::After)?;
        while item_kind(node.get()).is_none() {
            node = node.parent()?.clone();
        }
        let body = node.children().rfind(|n| n.kind() == SyntaxKind::Markup)?;
        body.children()
            .find(|n| n.kind() == SyntaxKind::Parbreak && at <= n.offset())
            .map(|n| n.offset())
            .filter(|end| *end < item.end)
    }

    /// The figure, picture or lines of code in an item that end at `at`.
    fn figure_before(&self, at: usize) -> Option<LinkedNode<'_>> {
        let root = LinkedNode::new(self.syntax());
        let mut node = root.leaf_at(at, Side::Before)?;
        let whole = [SyntaxKind::FuncCall, SyntaxKind::Raw];
        while !whole.contains(&node.kind()) || node.parent_kind() != Some(SyntaxKind::Markup) {
            node = node.parent()?.clone();
        }
        item_kind(node.parent()?.parent()?.get())?;
        if node.kind() == SyntaxKind::Raw {
            let lines = has_own_lines(&self.source()[node.range()]);
            return (lines && node.range().end == at).then_some(node);
        }
        let name = callee_name(node.children().next()?.get())?;
        let one = ["figure", "image"].contains(&name.as_str());
        (one && node.range().end == at).then_some(node)
    }

    /// Patch to put `text`, typed right after a picture in an item or after
    /// lines of code, in a paragraph of its own under it, as the pages show
    /// it.
    pub(crate) fn under_figure(&self, at: usize, text: &str) -> Option<Patch> {
        if text.trim().is_empty() {
            return None;
        }
        if let Some(patch) = self.under_code(at, text) {
            return Some(patch);
        }
        let figure = self.figure_before(at)?;
        if figure
            .next_sibling()
            .is_some_and(|n| n.kind() != SyntaxKind::Parbreak)
        {
            return None;
        }
        let indent = self.indent_in(figure.parent()?.parent()?.offset());
        let text = escape_text(text, Some('\n'), self.source()[at..].chars().next());
        Some(Patch {
            range: at..at,
            text: format!("\n\n{indent}{text}"),
        })
    }

    /// The same for lines of code that are a block of the page.
    fn under_code(&self, at: usize, text: &str) -> Option<Patch> {
        let own = |b: &Block| b.range.end == at && b.kind == BlockKind::Paragraph;
        let block = self.blocks().iter().position(own)?;
        let code = &self.source()[self.blocks()[block].range.clone()];
        (self.is_code(block) && has_own_lines(code)).then(|| Patch {
            range: at..at,
            text: format!("\n\n{}", escape_text(text.trim_start(), Some('\n'), None)),
        })
    }

    /// Patch to take the picture at `range` out of an item, with the empty
    /// line before it when it is a paragraph of its own.
    pub(crate) fn take_from_item(&self, range: &Range<usize>) -> Option<Patch> {
        let figure = self.figure_before(range.end)?;
        let code = figure.kind() == SyntaxKind::Raw;
        let hash = usize::from(!code);
        if !code && figure.prev_sibling_kind()? != SyntaxKind::Hash
            || figure.offset() != range.start + hash
        {
            return None;
        }
        let kids: Vec<_> = figure.parent()?.children().collect();
        let nth = kids.iter().position(|n| n.offset() == range.start)?;
        let gap = nth.checked_sub(1).map(|n| &kids[n])?;
        let alone = kids
            .get(nth + 1 + hash)
            .is_none_or(|n| n.kind() == SyntaxKind::Parbreak);
        (gap.kind() == SyntaxKind::Parbreak && alone).then(|| Patch {
            range: gap.offset()..range.end,
            text: String::new(),
        })
    }

    /// The spaces that a line of the item that begins at `start` has.
    fn indent_in(&self, start: usize) -> String {
        let s = self.source();
        let line = s[..start].rfind('\n').map_or(0, |i| i + 1);
        // An item that starts on the line of another is further in.
        let signs = s[line..start].chars();
        signs
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .chain("  ".chars())
            .collect()
    }

    /// Patch to give the picture whose call is at `call` the caption `words`,
    /// or to take its caption off when there are none.
    pub fn set_caption(&self, call: Range<usize>, words: &str) -> Result<Patch, EditError> {
        let words = words.trim();
        if words.is_empty() {
            return self.take_caption(call);
        }
        let root = LinkedNode::new(self.syntax());
        let picture = crate::pictures::find(&root, &call, &["image"]);
        let picture = picture.ok_or(EditError::WrongKind)?;
        let held = call_of(&picture, "align").unwrap_or(picture);
        let caption = call_of(&held, "figure").and_then(|figure| {
            let args = arguments(&figure).into_iter();
            let mut named = args.filter(|(name, _)| name.as_deref() == Some("caption"));
            named.next().map(|(_, caption)| caption)
        });
        let words = escape_markup(words);
        let Some(caption) = caption else {
            let (mut patch, caret) = self.add_caption(call)?;
            let at = caret - patch.range.start;
            patch.text.insert_str(at, &words);
            return Ok(patch);
        };
        self.owned_block_for(&caption.range())?;
        if self.has_comment(&caption.range()) {
            return Err(EditError::Locked);
        }
        let old = caption.children().next_back().ok_or(EditError::WrongKind)?;
        Ok(Patch {
            range: old.range(),
            text: format!("[{words}]"),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{Config, Document};

    const PICTURE: &str = "#figure(\n  image(\"/a.png\"),\n  numbering: none,\n)";

    fn put(source: &str) -> String {
        let at = source.find('|').unwrap();
        let mut doc = Document::open(source.replace('|', ""), Config::default());
        let (patch, caret) = doc.insert_in_item(at, PICTURE).unwrap();
        doc.apply(&patch).unwrap();
        let mut made = doc.source().to_string();
        made.insert(caret, '|');
        // Return there makes the next item.
        let next = doc.split_block(caret).unwrap();
        doc.apply(&next).unwrap();
        made
    }

    #[test]
    fn a_picture_goes_in_its_step() {
        let made = "+ Open\n+ Press\n\n  #figure(\n    image(\"/a.png\"),\n    numbering: none,\n  )|\n+ Pay\n";
        assert_eq!(put("+ Open\n+ Pre|ss\n+ Pay\n"), made);
        // A space after the words is not left behind it.
        assert_eq!(put("+ Open\n+ Press |\n+ Pay\n"), made);
        // At the end of the file, and further in.
        assert!(put("+ Open\n  - Press|").ends_with(
            "Press\n\n    #figure(\n      image(\"/a.png\"),\n      numbering: none,\n    )|"
        ));
        assert!(put("- Open|\n  - Press\n").contains("Open\n\n  #figure("));
        // In an empty one, and between two paragraphs of one.
        assert!(put("+ Open\n+ |\n").contains("+ #figure(\n    image("));
        assert!(put("+ Open|\n\n  And wait\n+ Pay\n").contains("  )|\n\n  And wait\n+ Pay"));
    }

    #[test]
    fn words_go_under_it_and_it_goes_with_its_line() {
        let source = "+ Open\n\n  #image(\"a.png\")\n+ Pay\n";
        let mut doc = Document::open(source, Config::default());
        let at = source.find("\n+ Pay").unwrap();
        let words = doc.insert_text(at, "- wait").unwrap();
        doc.apply(&words).unwrap();
        let more = "+ Open\n\n  #image(\"a.png\")\n\n  \\- wait\n+ Pay\n";
        assert_eq!(doc.source(), more);
        let gone = doc.delete_range(10..at).unwrap();
        doc.apply(&gone).unwrap();
        assert_eq!(doc.source(), "+ Open\n\n  \\- wait\n+ Pay\n");
        let doc = Document::open(source, Config::default());
        let gone = doc.delete_range(10..at).unwrap();
        assert_eq!(gone.range, 6..at);
        // One that is all there is leaves the item empty.
        let mut doc = Document::open("+ #image(\"a.png\")\n", Config::default());
        let gone = doc.delete_range(2..17).unwrap();
        doc.apply(&gone).unwrap();
        assert_eq!(doc.source(), "+ \n");
    }

    #[test]
    fn a_picture_goes_in_a_cell() {
        let put = |source: &str, caption: bool| {
            let at = source.find('|').unwrap();
            let mut doc = Document::open(source.replace('|', ""), Config::default());
            let markup = match caption {
                true => PICTURE.replace(super::UNCOUNTED, "caption: [A]"),
                false => PICTURE.to_string(),
            };
            let (patch, caret) = doc.insert_in_cell(at, &markup)?;
            doc.apply(&patch).unwrap();
            let mut made = doc.source().to_string();
            made.insert(caret, '|');
            Some(made)
        };
        let table = |cell: &str| format!("#table(columns: 2, [One], {cell})\n");
        let put_in = |cell: &str| put(&table(cell), false);
        assert_eq!(
            put_in("[|]"),
            Some(table("[#image(\"/a.png\", width: 4cm)|]"))
        );
        assert_eq!(
            put_in("[A *bo|at*]"),
            Some(table("[A *boat* #image(\"/a.png\", width: 4cm)|]"))
        );
        assert_eq!(
            put_in("table.cell(colspan: 2)[|]"),
            Some(table(
                "table.cell(colspan: 2)[#image(\"/a.png\", width: 4cm)|]"
            ))
        );
        assert!(put(&table("[|]"), true).unwrap().contains("[#figure(\n"));
        assert_eq!(
            put("#figure(image(\"b.png\"), caption: [A|])\n", false),
            None
        );
        assert_eq!(put("Wo|rds\n", false), None);
    }

    #[test]
    fn a_picture_elsewhere_does_not() {
        for source in ["Words\n", "= Head\n", "+ One\n\nWords\n"] {
            let doc = Document::open(source, Config::default());
            assert!(doc.insert_in_item(source.len() - 2, PICTURE).is_none());
        }
    }

    #[test]
    fn a_caption_is_written_changed_and_taken_off() {
        let source =
            "+ Open\n\n  #figure(\n    image(\"a.png\"),\n    numbering: none,\n  )\n+ Pay\n";
        let mut doc = Document::open(source, Config::default());
        let mut set = |words: &str| {
            let call = doc.picture_uses()[0].range.clone();
            let patch = doc.set_caption(call, words).unwrap();
            doc.apply(&patch).unwrap();
            doc.source().to_string()
        };
        let with = |words: &str| source.replace("numbering: none", &format!("caption: [{words}]"));
        assert_eq!(set("The *page*"), with("The \\*page\\*"));
        assert_eq!(set(" Two "), with("Two"));
        assert_eq!(set(""), source);
        // One with no figure round it gets one.
        let mut doc = Document::open("+ #image(\"a.png\")\n", Config::default());
        let patch = doc.set_caption(3..17, "Here").unwrap();
        doc.apply(&patch).unwrap();
        assert!(doc.source().starts_with("+ #figure(\n"), "{}", doc.source());
        assert!(doc.source().contains("caption: [Here]"));
    }
}
