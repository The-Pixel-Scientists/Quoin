// SPDX-License-Identifier: AGPL-3.0-or-later
//! Headings with no number among those that have one (issue #387), such as
//! Acknowledgements. Each is an ordinary heading with a label, and a rule
//! says that what has the label takes no number.

use std::ops::Range;

use typst_syntax::ast::{self, Arg, AstNode, Expr};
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
        let heading = matches!(self.blocks().get(block)?.kind, BlockKind::Heading(_));
        heading.then(|| self.label_at_end(block))?
    }

    /// The label that ends `block`, whatever that is, with the space before
    /// it.
    pub(crate) fn label_at_end(&self, block: usize) -> Option<(&str, Range<usize>)> {
        let b = self.blocks().get(block)?;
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

    /// `at`, or past the label of the heading it is at the end of: what goes
    /// in there does not come between the two.
    pub(crate) fn past_label(&self, at: usize) -> usize {
        let s = self.source();
        let label = self
            .block_at(at)
            .and_then(|(block, _)| self.label_of_heading(block))
            .map(|(_, label)| label);
        match label {
            Some(l) if at < l.end && s[at..l.end].trim_start().starts_with('<') => l.end,
            _ => at,
        }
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

    /// The heading written as the call that starts at `at`, such as
    /// `#heading(level: 2, numbering: none)[Notes]`, where it says nothing
    /// that signs and a label cannot, and stands on a line of its own.
    pub(crate) fn called_heading(&self, at: usize) -> Option<Called> {
        let s = self.source();
        let (_, block) = self.block_at(at).filter(|(_, b)| b.range.start == at)?;
        let at = at + s[at..].starts_with('#').then_some(1)?;
        let root = LinkedNode::new(self.src.root());
        let node = root
            .children()
            .find(|n| n.range().start == at && n.kind() == SyntaxKind::FuncCall)?;
        let call = node.cast::<ast::FuncCall>()?;
        if !matches!(call.callee(), Expr::Ident(name) if name.as_str() == "heading") {
            return None;
        }
        let (mut level, mut numbered, mut words) = (1, true, None);
        for arg in call.args().items() {
            match arg {
                Arg::Pos(Expr::ContentBlock(body)) if words.is_none() => {
                    let body = node.find(body.span())?.range();
                    words = Some(body.start + 1..body.end - 1);
                }
                Arg::Named(n) => match (n.name().as_str(), n.expr()) {
                    ("level", Expr::Int(n)) if (1..=6).contains(&n.get()) => level = n.get(),
                    ("numbering", Expr::None(_)) => numbered = false,
                    _ => return None,
                },
                _ => return None,
            }
        }
        let words = words.filter(|w| !s[w.clone()].trim().is_empty())?;
        let end = node.range().end;
        let rest = s[end..block.range.end].trim();
        let named = rest.starts_with('<') && rest.ends_with('>') && !rest.contains(' ');
        (rest.is_empty() || named).then(|| Called {
            level: usize::try_from(level).unwrap_or(1),
            numbered,
            words,
            call: block.range.start..end,
            label: named.then(|| rest[1..rest.len() - 1].to_string()),
        })
    }

    /// Patch to write the heading that is a call at `at` with signs, so that
    /// it can be written in like any other. With it, where its words then end.
    pub fn sign_heading(&self, at: usize) -> Result<(Patch, usize), EditError> {
        let heading = self.called_heading(at).ok_or(EditError::WrongKind)?;
        let words = self.on_one_line(heading.words)?;
        let mut text = format!("{} {}", "=".repeat(heading.level), words.trim());
        let signed = text.len();
        let mut edits = Vec::new();
        if !heading.numbered {
            let name = heading.label.as_deref().unwrap_or(UNNUMBERED);
            if heading.label.is_none() {
                text.push_str(&format!(" <{UNNUMBERED}>"));
            }
            if !self.unnumbered().iter().any(|(n, _)| *n == name) {
                let rule = self.settings_patch(unnumbered_rule(name));
                edits.push((rule.range, rule.text));
            }
        }
        let after = text.len() - signed;
        edits.push((heading.call, text));
        // The heading is the last of what changes.
        let patch = self.combine(edits);
        let end = patch.range.start + patch.text.len() - after;
        Ok((patch, end))
    }
}

/// See [`Document::called_heading`].
pub(crate) struct Called {
    level: usize,
    numbered: bool,
    pub(crate) words: Range<usize>,
    call: Range<usize>,
    label: Option<String>,
}
