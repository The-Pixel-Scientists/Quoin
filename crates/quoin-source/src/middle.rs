// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is on a page goes in the middle of it, from top to bottom, as on a
//! certificate or a page with a title alone: with a `#v(1fr)` above and
//! another below, which share what the page has left (issue #478).

use std::ops::Range;

use typst_syntax::LinkedNode;

use crate::{BlockKind, Document, EditError, Patch};

const REST: &str = "#v(1fr)";

impl Document {
    /// The first and the last block on the page that byte `at` is on, less the
    /// rules at the start of the file.
    fn on_page(&self, at: usize) -> Option<(usize, usize)> {
        let blocks = self.blocks();
        let ends = |i: usize| self.is_page_break(i) || self.turn(i).is_some();
        let here = blocks.iter().rposition(|b| b.range.start <= at)?;
        // On a page break itself, the page is the one it starts.
        let from = (0..=here).rev().find(|i| ends(*i)).map_or(0, |i| i + 1);
        let to = (from..blocks.len())
            .find(|i| ends(*i))
            .unwrap_or(blocks.len());
        let is_rule = |i: &usize| {
            let text = &self.source()[blocks[*i].range.clone()];
            let starts = ["#set ", "#show", "#import ", "#let "];
            blocks[*i].kind == BlockKind::Locked && starts.iter().any(|s| text.starts_with(s))
        };
        let shows = |i: &usize| {
            !matches!(blocks[*i].kind, BlockKind::Break | BlockKind::Comment) && !is_rule(i)
        };
        let first = (from..to).find(shows)?;
        Some((first, (first..to).rfind(shows)?))
    }

    /// `range` with all of the calls that it starts or ends in, such as the one
    /// round paragraphs at a side.
    fn with_calls(&self, range: Range<usize>) -> Range<usize> {
        let mut out = range.clone();
        let root = LinkedNode::new(self.src.root());
        let mut before = 0;
        for node in root.children() {
            let own = node.range();
            if own.start < range.start && range.start < own.end && node.children().len() > 0 {
                out.start = before;
            }
            if own.start < range.end && range.end < own.end && node.children().len() > 0 {
                out.end = own.end;
            }
            // The sign that starts the call is a node of its own.
            before = own.start;
        }
        out
    }

    /// Whether the page that `at` is on has the space to be in the middle.
    fn is_middle(&self, (first, last): (usize, usize)) -> bool {
        let is_rest = |i: usize| self.source()[self.blocks()[i].range.clone()].trim() == REST;
        first < last && is_rest(first) && is_rest(last)
    }

    /// Patch to put what is on the page that byte `at` is on in the middle of
    /// it, or back at the top where it is there already, with where the place
    /// `at` is then and whether it is in the middle now.
    pub fn middle(&self, at: usize) -> Result<(Patch, usize, bool), EditError> {
        let page = self.on_page(at).ok_or(EditError::WrongKind)?;
        let (first, last) = page;
        let s = self.source();
        let blocks = self.blocks();
        let whole = self.with_calls(blocks[first].range.start..blocks[last].range.end);
        let whole = whole.start..whole.start + s[whole].trim_end().len();
        // A template sets out its slots itself, wherever they are written.
        let slots = self.markers();
        if slots.iter().any(|(_, r)| whole.contains(&r.start)) {
            return Err(EditError::SeveralSlots);
        }
        let was = &s[whole.clone()];
        let made = |text: String, caret: usize, on: bool| {
            let range = whole.clone();
            let mut then = s.to_string();
            then.replace_range(range.clone(), &text);
            let caret = caret.clamp(range.start, range.start + text.len());
            // A list or a call that was not at its end would take the space in.
            let kept = !on || {
                let after = Document::open(&then, self.config.clone());
                let page = after.on_page(caret);
                page.is_some_and(|page| after.is_middle(page))
            };
            match kept {
                true => Ok((Patch { range, text }, caret, on)),
                false => Err(EditError::BreaksSyntax),
            }
        };
        let lead = REST.len() + 2;
        if self.is_middle(page) {
            let inside = was.trim().strip_prefix(REST).unwrap_or(was);
            let inside = inside.strip_suffix(REST).unwrap_or(inside).trim();
            // There may be empty lines under the space.
            let gone = was.find(inside).unwrap_or(0);
            return made(inside.to_string(), at.saturating_sub(gone), false);
        }
        made(format!("{REST}\n\n{was}\n\n{REST}"), at + lead, true)
    }

    /// The bytes of the space that puts a page in the middle, above and below
    /// what is on it, for the page that `at` is on.
    #[cfg(test)]
    fn rests(&self, at: usize) -> Option<[Range<usize>; 2]> {
        let page = self.on_page(at).filter(|page| self.is_middle(*page))?;
        let range = |i: usize| self.blocks()[i].range.clone();
        Some([range(page.0), range(page.1)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn put(text: &str, on: &str) -> Result<(String, bool), EditError> {
        let doc = Document::open(text, Default::default());
        let at = text.find(on).unwrap() + 1;
        let (patch, caret, middle) = doc.middle(at)?;
        let mut out = text.to_string();
        out.replace_range(patch.range, &patch.text);
        assert_eq!(caret, out.find(on).unwrap() + 1, "{out}");
        let after = Document::open(&out, Default::default());
        assert_eq!(after.rests(caret).is_some(), middle);
        Ok((out, middle))
    }

    #[test]
    fn a_page_goes_in_the_middle_and_back() {
        let rules = "#set page(paper: \"a4\")\n#set text(size: 12pt)\n\n";
        let one = "#title[Certificate]\n\nFor *Ann*\n\n- one\n- two";
        let text = format!("{rules}{one}\n");
        let (middle, on) = put(&text, "Ann").unwrap();
        assert!(on);
        assert_eq!(middle, format!("{rules}#v(1fr)\n\n{one}\n\n#v(1fr)\n"));
        assert_eq!(put(&middle, "Ann").unwrap(), (text.clone(), false));

        let apart = text.replace("#title", "#v(1fr)\n\n\n\n#title") + "\n#v(1fr)\n";
        assert_eq!(put(&apart, "Ann").unwrap(), (text, false));

        let text = "#align(center)[This is for\n\nAnn\n\nwho was there.]\n";
        let (middle, _) = put(text, "Ann").unwrap();
        assert_eq!(
            middle,
            format!("#v(1fr)\n\n{}\n\n#v(1fr)\n", text.trim_end())
        );
        assert_eq!(put(&middle, "Ann").unwrap(), (text.to_string(), false));
    }

    #[test]
    fn only_the_page_with_the_cursor_goes() {
        let text = "First\n\n#pagebreak()\n\nSecond\n\nmore\n\n#pagebreak()\n\nThird\n";
        assert_eq!(
            put(text, "Second").unwrap().0,
            "First\n\n#pagebreak()\n\n#v(1fr)\n\nSecond\n\nmore\n\n#v(1fr)\n\n#pagebreak()\n\nThird\n"
        );
        assert_eq!(
            put(text, "First").unwrap().0,
            text.replace("First", "#v(1fr)\n\nFirst\n\n#v(1fr)")
        );
        assert!(put("#set page(paper: \"a4\")\n", "a4").is_err());
    }

    #[test]
    fn a_template_has_its_slots_where_it_wants_them() {
        let text = "#slot(\"title\")\n\nTides\n\n#slot(\"body\")\n\nOne\n\n#pagebreak()\n\nTwo\n";
        let config = Config {
            template_functions: vec!["slot".into()],
            ..Config::default()
        };
        let doc = Document::open(text, config);
        let at = |on: &str| text.find(on).unwrap();
        for on in ["Tides", "One"] {
            assert_eq!(doc.middle(at(on)), Err(EditError::SeveralSlots));
        }
        let (patch, ..) = doc.middle(at("Two")).unwrap();
        assert_eq!(patch.text, "#v(1fr)\n\nTwo\n\n#v(1fr)");
    }
}
