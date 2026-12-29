// SPDX-License-Identifier: AGPL-3.0-or-later
//! Naming a bibliography file in the document (#21), so that a citation
//! from a reference manager finds its entry.

use typst_syntax::ast::{self, Arg, Expr};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::{Document, Patch, string_literal};

/// What it takes for the document's bibliography to read a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    /// The document names the file already.
    Listed,
    /// This change names it. Apply it with [`Document::apply_locked`]: it
    /// may change locked source.
    Add(Patch),
    /// The bibliography takes its files from code this cannot follow, so
    /// only the person can add one.
    ByHand,
}

/// What a file has rules for on every page, as a document's design does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct PageSets {
    pub header: bool,
    pub footer: bool,
    /// It numbers the pages, by a rule or by counting them itself.
    pub numbers: bool,
}

/// What one Typst file reads, as far as its text says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    /// It holds a bibliography.
    pub bibliography: bool,
    /// The files it includes or imports, as written.
    pub modules: Vec<String>,
    /// Those of them it imports: for what they define, not to print them.
    pub imports: Vec<String>,
    /// Those of them it includes, which print where it does.
    pub includes: Vec<String>,
    /// What it sets for the pages, anywhere in it.
    pub pages: PageSets,
    /// It includes a file that code chooses, so there are more modules than
    /// these.
    pub computed: bool,
    /// Everything it has in quotation marks.
    pub words: Vec<String>,
}

/// What `source` reads.
pub fn reads(source: &str) -> Reads {
    fn walk(node: &SyntaxNode, out: &mut Reads) {
        let from = match node.cast::<Expr>() {
            Some(Expr::ModuleImport(m)) => Some(m.source()),
            Some(Expr::ModuleInclude(m)) => Some(m.source()),
            Some(Expr::FuncCall(c)) => {
                out.bibliography |= is_bibliography(c);
                out.pages.numbers |= counts_pages(c);
                None
            }
            Some(Expr::SetRule(rule)) => {
                page_sets(rule, &mut out.pages);
                None
            }
            _ => None,
        };
        match from {
            Some(Expr::Str(s)) => {
                out.modules.push(s.get().to_string());
                match node.kind() {
                    SyntaxKind::ModuleImport => &mut out.imports,
                    _ => &mut out.includes,
                }
                .push(s.get().to_string());
            }
            // A name is most often a module that was imported before.
            None | Some(Expr::Ident(_) | Expr::FieldAccess(_)) => {}
            Some(_) => out.computed = true,
        }
        if let Some(s) = node.cast::<ast::Str>() {
            out.words.push(s.get().to_string());
        }
        node.children().for_each(|c| walk(c, out));
    }
    let mut out = Reads::default();
    walk(&typst_syntax::parse(source), &mut out);
    out
}

/// Whether this is `counter(page)`.
fn counts_pages(call: ast::FuncCall) -> bool {
    let named = |e: Expr, name: &str| matches!(e, Expr::Ident(i) if i.as_str() == name);
    named(call.callee(), "counter")
        && matches!(call.args().items().next(), Some(Arg::Pos(e)) if named(e, "page"))
}

fn page_sets(rule: ast::SetRule, out: &mut PageSets) {
    if !matches!(rule.target(), Expr::Ident(i) if i.as_str() == "page") {
        return;
    }
    for arg in rule.args().items() {
        let Arg::Named(named) = arg else { continue };
        if matches!(named.expr(), Expr::None(_) | Expr::Auto(_)) {
            continue;
        }
        match named.name().as_str() {
            "header" => out.header = true,
            "footer" => out.footer = true,
            "numbering" => out.numbers = true,
            _ => {}
        }
    }
}

/// Whether `source` has `file`, at the top of the document's folder, in
/// quotation marks anywhere.
pub fn names_file(source: &str, file: &str) -> bool {
    mentions(&typst_syntax::parse(source), file)
}

fn mentions(node: &SyntaxNode, file: &str) -> bool {
    node.cast::<ast::Str>().is_some_and(|s| is_file(&s, file))
        || node.children().any(|c| mentions(c, file))
}

/// Whether `written` is a way to write `file`, whichever folder it is
/// written in.
fn is_file(written: &ast::Str, file: &str) -> bool {
    let written = written.get();
    let mut plain = written.as_str();
    while let Some(rest) = ["/", "./", "../"]
        .iter()
        .find_map(|start| plain.strip_prefix(start))
    {
        plain = rest;
    }
    plain == file.trim_start_matches('/')
}

impl Document {
    /// How to have the document's bibliography read `file`, a path from
    /// the document's folder: by adding the file to the
    /// `#bibliography(...)` call that is there, or a call at the end when
    /// there is none.
    pub fn list_bibliography(&self, file: &str) -> Listing {
        let path = string_literal(&format!("/{}", file.trim_start_matches('/')));
        let text = self.source();
        let Some(call) = find(&LinkedNode::new(self.src.root())) else {
            let gap = if text.is_empty() || text.ends_with("\n\n") {
                ""
            } else if text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            return Listing::Add(Patch {
                range: text.len()..text.len(),
                text: format!("{gap}#bibliography({path})\n"),
            });
        };
        // A name for a list of files, say, that has it.
        if mentions(self.src.root(), file) {
            return Listing::Listed;
        }
        match self.join_bibliography(&call, &path) {
            Some(patch) => Listing::Add(patch),
            None => Listing::ByHand,
        }
    }

    /// Whether the list of sources, on a line of its own, ends at `at`. What
    /// is typed next goes under it (issue #524).
    pub fn ends_in_sources(&self, at: usize) -> bool {
        find(&LinkedNode::new(self.src.root())).is_some_and(|call| {
            let before = self.source()[..call.offset()].trim_end_matches([' ', '#']);
            call.range().end == at && (before.is_empty() || before.ends_with('\n'))
        })
    }

    /// Adds `path`, a string literal, to the files `call` reads. Nothing
    /// when they are not written in the call itself.
    fn join_bibliography(&self, call: &LinkedNode, path: &str) -> Option<Patch> {
        let text = self.source();
        let args = call.children().find(|c| c.kind() == SyntaxKind::Args)?;
        let sources = args
            .children()
            .find(|c| matches!(c.kind(), SyntaxKind::Str | SyntaxKind::Array))?;
        let range = sources.range();
        let written = &text[range.clone()];
        let changed = match sources.get().cast::<Expr>()? {
            Expr::Str(_) => format!("({written}, {path})"),
            Expr::Array(array) => {
                // Files from somewhere else could have this one among them.
                if array
                    .items()
                    .any(|i| matches!(i, ast::ArrayItem::Spread(_)))
                {
                    return None;
                }
                // Straight after the last item, so that a comment behind it
                // stays a comment and hides nothing.
                let last = sources
                    .children()
                    .rfind(|c| c.get().cast::<Expr>().is_some())
                    .map(|c| c.range().end - range.start);
                match last {
                    Some(at) => format!("{}, {path}{}", &written[..at], &written[at..]),
                    // One item needs its comma to stay a list.
                    None => format!("({path},{}", written.strip_prefix('(')?),
                }
            }
            _ => return None,
        };
        // Locked source changes only whole blocks at a time.
        let block = self
            .blocks
            .iter()
            .find(|b| b.range.start <= range.start && range.end <= b.range.end)?;
        Some(Patch {
            range: block.range.clone(),
            text: format!(
                "{}{changed}{}",
                &text[block.range.start..range.start],
                &text[range.end..block.range.end]
            ),
        })
    }
}

/// Whether `call` is `bibliography(...)` or `bibliography.with(...)`.
fn is_bibliography(call: ast::FuncCall) -> bool {
    let named = |e: Expr| matches!(e, Expr::Ident(i) if i.get() == "bibliography");
    match call.callee() {
        Expr::FieldAccess(f) => f.field().get() == "with" && named(f.target()),
        callee => named(callee),
    }
}

/// The first bibliography call.
fn find<'a>(node: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let ours = node
        .get()
        .cast::<ast::FuncCall>()
        .is_some_and(is_bibliography);
    if ours {
        return Some(node.clone());
    }
    node.children().find_map(|c| find(&c))
}
