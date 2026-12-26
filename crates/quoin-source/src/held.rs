// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! What was copied in Quoin and is pasted in the same document, with nothing
//! left out (issue #339): pictures, live data, chapters and other Typst.
//! Another file of the document names other files its own way, and may not
//! have all the functions yet.

use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

use typst_syntax::ast::{self, Expr};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::{Document, EditError, Patch, UNNUMBERED, is_setting};

/// The calls whose first argument is the way to a file from the one it is
/// written in. Quoin's own functions start from the document's folder.
const READS_FILES: [&str; 10] = [
    "image",
    "read",
    "csv",
    "json",
    "toml",
    "yaml",
    "xml",
    "cbor",
    "bibliography",
    "plugin",
];

/// What the top of a file has names for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Made here, with `#let`.
    pub own: HashSet<String>,
    /// Each name brought in, and the file it is from as written.
    pub imported: Vec<(String, String)>,
    /// The files that all is brought in from.
    pub all_of: Vec<String>,
}

/// What the top of `source` has names for.
pub fn named_in(source: &str) -> Named {
    let mut out = Named::default();
    for node in typst_syntax::parse(source).children() {
        if let Some(made) = node.cast::<ast::LetBinding>() {
            let names = made.kind().bindings().into_iter();
            out.own.extend(names.map(|n| n.get().to_string()));
        }
        let Some(import) = node.cast::<ast::ModuleImport>() else {
            continue;
        };
        let Expr::Str(from) = import.source() else {
            continue;
        };
        let from = from.get().to_string();
        match import.imports() {
            Some(ast::Imports::Wildcard) => out.all_of.push(from),
            Some(ast::Imports::Items(items)) => {
                let names = items.iter().map(|i| i.bound_name().get().to_string());
                out.imported.extend(names.map(|n| (n, from.clone())));
            }
            None => {}
        }
    }
    out
}

/// The names that `source` uses, Typst's own among them.
pub fn names_used(source: &str) -> BTreeSet<String> {
    fn walk(node: &SyntaxNode, out: &mut BTreeSet<String>) {
        match node.kind() {
            SyntaxKind::Ident | SyntaxKind::MathIdent => {
                out.insert(node.leaf_text().to_string());
            }
            // What follows a dot or stands before a colon is not one.
            SyntaxKind::FieldAccess => {
                if let Some(of) = node.children().next() {
                    walk(of, out);
                }
            }
            SyntaxKind::Named => node.children().skip(1).for_each(|c| walk(c, out)),
            _ => node.children().for_each(|c| walk(c, out)),
        }
    }
    let mut out = BTreeSet::new();
    walk(&typst_syntax::parse(source), &mut out);
    out
}

/// Where `source` names a file beside it, with what is written there and
/// whether it is one to include.
pub fn files_named(source: &str) -> Vec<(Range<usize>, String, bool)> {
    fn walk(node: &LinkedNode, out: &mut Vec<(Range<usize>, String, bool)>) {
        let mut parts = node.children();
        match node.kind() {
            SyntaxKind::ModuleInclude => {
                if let Some(file) = parts.find(|c| c.kind() == SyntaxKind::Str) {
                    written(&file, true, out);
                }
            }
            SyntaxKind::FuncCall => {
                let reads = |c: LinkedNode| READS_FILES.contains(&&c.leaf_text()[..]);
                let args = parts.next().filter(|c| reads(c.clone())).and(parts.next());
                let given =
                    |c: &LinkedNode| matches!(c.kind(), SyntaxKind::Str | SyntaxKind::Array);
                if let Some(file) = args.and_then(|a| a.children().find(given)) {
                    written(&file, false, out);
                }
            }
            _ => {}
        }
        node.children().for_each(|c| walk(&c, out));
    }
    fn written(node: &LinkedNode, include: bool, out: &mut Vec<(Range<usize>, String, bool)>) {
        match node.get().cast::<ast::Str>() {
            Some(file) => out.push((node.range(), file.get().to_string(), include)),
            // A bibliography can have a list of them.
            None => node.children().for_each(|c| written(&c, include, out)),
        }
    }
    let mut out = Vec::new();
    walk(&LinkedNode::new(&typst_syntax::parse(source)), &mut out);
    out
}

impl Document {
    /// The markup of what is selected, to be pasted elsewhere in Quoin with
    /// nothing left out. A name in `known` is somewhere else already, so it
    /// is not in it. One in `reached` is in a chapter that comes with it. Settings, rules, imports and definitions are not
    /// either: deleting leaves them where they are.
    pub fn held(
        &self,
        range: Range<usize>,
        known: &HashSet<String>,
        reached: &HashSet<String>,
    ) -> Result<String, EditError> {
        let s = self.source();
        if range.is_empty() || !s.is_char_boundary(range.start) || !s.is_char_boundary(range.end) {
            return Err(EditError::OutOfBounds);
        }
        let on = |b: &&crate::Block| b.range.start < range.end && range.start < b.range.end;
        let blocks: Vec<_> = self.blocks.iter().filter(on).collect();
        let first = blocks.first().ok_or(EditError::OutOfBounds)?;
        let last = blocks.last().ok_or(EditError::OutOfBounds)?;
        // With no words before it in its block, or after it, that is whole.
        let blank = |r: Range<usize>| r.is_empty() || self.plain_text(r).trim().is_empty();
        let (start, opens) = match blank(first.range.start..range.start.max(first.range.start)) {
            true => (first.range.start, String::new()),
            false => {
                let (at, _, opens) = self.split_markup(range.start, None);
                (at, opens)
            }
        };
        let (end, closes) = match blank(range.end.min(last.range.end)..last.range.end) {
            true => (last.range.end, String::new()),
            false => {
                let (at, closes, _) = self.split_markup(range.end, None);
                (at, closes)
            }
        };
        let mut text = s[start..end].to_string();
        // Pages on their side come along when they are turned back in it too.
        let turned = self.turns_on(&range);
        let whole = turned.first().map(|t| t.1) != turned.last().map(|t| t.1);
        let left = |b: &&&crate::Block| {
            !b.kind.is_owned()
                && is_setting(s[b.range.clone()].trim())
                && !(whole && turned.iter().any(|t| t.0 == b.range))
        };
        for b in blocks.iter().filter(left).rev() {
            let gone = b.range.start.max(start) - start..b.range.end.min(end) - start;
            text.replace_range(gone, "");
        }
        let text = format!("{opens}{}{closes}", text.trim_matches(['\n', '\r']));
        let doc = Document::open(text, self.config.clone());
        let mut names = Vec::new();
        let mut refers = Vec::new();
        marks_in(&LinkedNode::new(doc.syntax()), &mut names, &mut refers);
        let own: HashSet<&str> = names.iter().map(|(_, n)| n.as_str()).collect();
        let lost = refers
            .iter()
            .any(|n| !known.contains(n) && !reached.contains(n) && !own.contains(n.as_str()));
        // Cut through the middle of a call, its brackets would be words.
        let brackets = |d: &Self, r| {
            let text: String = d.plain_text(r);
            text.chars().filter(|c| "[]()".contains(*c)).count()
        };
        let whole = brackets(&doc, 0..doc.source().len()) == brackets(self, start..end);
        if doc.error_count() > 0 || lost || !whole {
            return Err(EditError::BreaksSyntax);
        }
        let mut text = doc.source().to_string();
        // The label that takes a number off is only ever that of a heading.
        let ends: HashSet<usize> = (0..doc.blocks.len())
            .filter_map(|b| Some(doc.label_of_heading(b)?.1.end))
            .collect();
        let stray = |at: &Range<usize>, n: &str| n == UNNUMBERED && !ends.contains(&at.end);
        let gone = |(at, n): &&(Range<usize>, String)| known.contains(n) || stray(at, n);
        for (at, _) in names.iter().filter(gone).rev() {
            let words = text[..at.start].trim_end_matches(' ');
            // A line break keeps its space, or it would take in what follows.
            let signs = words.len() - words.trim_end_matches('\\').len();
            let before = words.len() + signs % 2;
            text.replace_range(before.min(at.start)..at.end, "");
        }
        match text.trim().is_empty() {
            true => Err(EditError::OutOfBounds),
            false => Ok(text),
        }
    }

    /// Whether what is at `range` in `source`, from this document, can be
    /// pasted whole.
    pub fn can_paste_held(
        &self,
        source: &str,
        range: Range<usize>,
        known: &HashSet<String>,
        reached: &HashSet<String>,
    ) -> bool {
        let copied = Self::open(source, self.config.clone());
        match copied.held(range, known, reached) {
            Ok(_) => true,
            // Only the settings between two blocks.
            Err(e) => e == EditError::OutOfBounds,
        }
    }

    /// Patch to put what is at `range` in `source`, copied from this
    /// document or a chapter of it, at `at`, as [`Document::held`] has it.
    pub fn paste_held(
        &self,
        at: usize,
        source: &str,
        range: Range<usize>,
        known: &HashSet<String>,
        reached: &HashSet<String>,
    ) -> Result<(Patch, usize), EditError> {
        let copied = Document::open(source, self.config.clone());
        // Headings without a number share a label, which needs its rule here.
        let mut known = known.clone();
        match self.unnumbered().iter().any(|(n, _)| *n == UNNUMBERED) {
            true => known.remove(UNNUMBERED),
            false => known.insert(UNNUMBERED.into()),
        };
        let (patch, end) = self.paste_written(at, &copied.held(range, &known, reached)?)?;
        self.go_on_under(patch, end)
    }
}

/// Finds the names given to things, where each is, and the names referred to.
fn marks_in(node: &LinkedNode, names: &mut Vec<(Range<usize>, String)>, refers: &mut Vec<String>) {
    let text = node.leaf_text();
    match node.kind() {
        SyntaxKind::Label => {
            let name = text.trim_matches(['<', '>']).to_string();
            // An argument, as in `cite(<smith>)`, names nothing.
            match node.parent_kind() {
                Some(SyntaxKind::Args | SyntaxKind::Named) => refers.push(name),
                _ => names.push((node.range(), name)),
            }
        }
        SyntaxKind::RefMarker => refers.push(text.trim_start_matches('@').to_string()),
        _ => node.children().for_each(|c| marks_in(&c, names, refers)),
    }
}
