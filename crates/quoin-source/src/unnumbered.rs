// SPDX-License-Identifier: AGPL-3.0-or-later
//! Headings with no number among those that have one (issue #387), such as
//! Acknowledgements. Each is an ordinary heading with a label, and a rule
//! says that what has the label takes no number.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{BlockKind, Document, EditError, Patch};

/// The label of those that nothing points to by a name of their own.
pub const UNNUMBERED: &str = "unnumbered";

const RULE_END: &str = ">: set heading(numbering: none)";

/// The rule that has the headings labelled `name` take no number.
pub fn unnumbered_rule(name: &str) -> String {
    format!("#show <{name}{RULE_END}\n")
}

impl Document {
    /// The labels whose headings take no number, each with its rule and the
    /// end of that line.
    pub(crate) fn unnumbered(&self) -> Vec<(&str, Range<usize>)> {
        let s = self.source();
        let mut out = Vec::new();
        let mut at = 0;
        for child in self.src.root().children() {
            let start = at;
            at += child.len();
            let name = (child.kind() == SyntaxKind::ShowRule)
                .then(|| s[start..at].strip_prefix("show <"))
                .flatten()
                .and_then(|rule| rule.strip_suffix(RULE_END));
            if let Some(name) = name {
                let line = s[at..].starts_with('\n');
                out.push((name, start.saturating_sub(1)..at + usize::from(line)));
            }
        }
        out
    }

    /// The label that ends heading `block`, with the space before it.
    pub(crate) fn label_of_heading(&self, block: usize) -> Option<(&str, Range<usize>)> {
        let b = self.blocks().get(block)?;
        if !matches!(b.kind, BlockKind::Heading(_)) {
            return None;
        }
        let s = self.source();
        let end = b.range.start + s[b.range.clone()].trim_end().len();
        let root = LinkedNode::new(self.src.root());
        let leaf = root.leaf_at(end, typst_syntax::Side::Before)?;
        let label = std::iter::successors(Some(leaf), |n| n.parent().cloned())
            .find(|n| n.kind() == SyntaxKind::Label)?
            .range();
        // Of several spaces the others are the writer's.
        let space = s[..label.start].ends_with(' ');
        let name = &s[label.start + 1..label.end - 1];
        Some((name, label.start - usize::from(space)..label.end))
    }

    /// The label by which heading `block` takes no number, if it does, going
    /// by what [`Document::unnumbered`] found.
    pub(crate) fn takes_none(
        &self,
        block: usize,
        rules: &[(&str, Range<usize>)],
    ) -> Option<(&str, Range<usize>)> {
        let label = (!rules.is_empty()).then(|| self.label_of_heading(block))??;
        rules.iter().any(|(n, _)| *n == label.0).then_some(label)
    }

    /// The label of heading `block` where it says no more than that it takes
    /// no number.
    pub(crate) fn unnumbered_label(&self, block: usize) -> Option<Range<usize>> {
        let (name, range) = self.takes_none(block, &self.unnumbered())?;
        (name == UNNUMBERED).then_some(range)
    }

    /// Patch to take the number off heading `block`, or to give it back.
    pub fn set_numbered(&self, block: usize, on: bool) -> Result<Patch, EditError> {
        let b = self.blocks().get(block).ok_or(EditError::OutOfBounds)?;
        if !matches!(b.kind, BlockKind::Heading(_)) {
            return Err(EditError::WrongKind);
        }
        let label = self.label_of_heading(block);
        let rules = self.unnumbered();
        if on != self.takes_none(block, &rules).is_some() {
            return Err(EditError::WrongKind);
        }
        let mut edits = Vec::new();
        if on {
            let (name, range) = label.ok_or(EditError::WrongKind)?;
            let shared = name == UNNUMBERED;
            if shared {
                edits.push((range, String::new()));
            }
            let others = (0..self.blocks().len()).filter(|n| *n != block);
            if !shared || { others }
                .all(|n| self.takes_none(n, &rules).is_none_or(|(l, _)| l != name))
            {
                let rule = rules.iter().filter(|(n, _)| *n == name);
                edits.extend(rule.map(|(_, r)| (r.clone(), String::new())));
            }
        } else {
            let name = match label {
                Some((name, _)) => name,
                None => {
                    let words = self.source()[b.range.clone()].trim_end().len();
                    let end = b.range.start + words;
                    edits.push((end..end, format!(" <{UNNUMBERED}>")));
                    UNNUMBERED
                }
            };
            if !rules.iter().any(|(n, _)| *n == name) {
                let rule = self.settings_patch(unnumbered_rule(name));
                edits.push((rule.range, rule.text));
            }
            // Typst stops at a reference to one, unless it is told what to say.
            if name != UNNUMBERED
                && let Some(rule) = self.ready_references("heading")
            {
                edits.push((rule.range, rule.text));
            }
        }
        Ok(self.combine(edits))
    }

    /// Patch to give `name` to heading `block`, which has only the label that
    /// takes its number off. It stays without one.
    pub(crate) fn name_unnumbered(&self, block: usize, name: &str) -> Option<Patch> {
        let label = self.unnumbered_label(block)?;
        let rule = self.settings_patch(unnumbered_rule(name));
        Some(self.combine(vec![(label, format!(" <{name}>")), (rule.range, rule.text)]))
    }

    /// `patch`, which puts what is left of blocks `first` and `last` in one.
    /// The label that takes a heading's number off is to come at the end of
    /// what is a heading still, and nowhere else.
    pub(crate) fn with_its_label(&self, patch: Patch, first: usize, last: usize) -> Patch {
        let s = self.source();
        let [one, other] = [first, last].map(|n| self.unnumbered_label(n));
        let [a, b] = [first, last].map(|n| &self.blocks()[n].range);
        // Where nothing is left of the first, the last stays what it is.
        let stays = patch.range.start > a.start;
        let end = b.start + s[b.clone()].trim_end().len();
        if !stays || patch.range.end > end || (one.is_none() && other.is_none()) {
            return patch;
        }
        let start = patch.range.start;
        let words = match &other {
            Some(label) if label.start < patch.range.end => return patch,
            Some(label) => patch.range.end..label.start,
            None => patch.range.end..end,
        };
        let mut text = format!("{}{}", patch.text, &s[words]);
        let Some(label) = one else {
            return Patch {
                range: start..end,
                text,
            };
        };
        let line = text.find('\n').unwrap_or(text.len());
        let line = text[..line].trim_end().len();
        text.insert_str(line, &s[label.clone()]);
        Patch {
            range: start.min(label.start)..end,
            text,
        }
    }

    /// Patches, the last first, that take the label of [`UNNUMBERED`] out
    /// from where it ends no heading, as after a list pasted into one.
    pub fn stray_labels(&self) -> Vec<Patch> {
        if !self.unnumbered().iter().any(|(n, _)| *n == UNNUMBERED) {
            return Vec::new();
        }
        let s = self.source();
        let label = format!("<{UNNUMBERED}>");
        let ends: Vec<usize> = (0..self.blocks().len())
            .filter_map(|b| Some(self.label_of_heading(b)?.1.end))
            .collect();
        let root = LinkedNode::new(self.src.root());
        let stray = |start: usize| {
            let leaf = root.leaf_at(start, typst_syntax::Side::After)?;
            let label = std::iter::successors(Some(leaf), |n| n.parent().cloned())
                .find(|n| n.kind() == SyntaxKind::Label)?;
            // The rule itself has it too.
            (label.parent_kind() == Some(SyntaxKind::Markup) && !ends.contains(&label.range().end))
                .then(|| start - usize::from(s[..start].ends_with(' '))..label.range().end)
        };
        let all = s.rmatch_indices(&label).filter_map(|(at, _)| stray(at));
        all.map(|range| Patch {
            range,
            text: String::new(),
        })
        .collect()
    }
}
