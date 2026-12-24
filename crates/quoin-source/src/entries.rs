//! Words marked for the index or the glossary (#307), where they stand in
//! the writing. Each mark is a call to a function in [`INDEX_FILE`], a plain
//! Typst file kept in the document's folder, right after the words that it
//! is for. The two lists are pieces of their own (pieces.rs).

use std::ops::Range;

use serde::{Deserialize, Serialize};
use typst_syntax::ast::{self, Expr};
use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::{Document, EditError, Patch, callee_name, escape_text, string_literal};

/// The Typst file that holds the functions, at the top of the document's
/// folder.
pub const INDEX_FILE: &str = "quoin-index.typ";

/// What [`INDEX_FILE`] holds.
pub const INDEX_TYPST: &str = include_str!("../typst/quoin-index.typ");

/// What a mark says of the words before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Entry {
    /// The index has this page for `word`.
    Index {
        word: String,
        /// The entry that `word` goes below.
        #[serde(default)]
        under: Option<String>,
    },
    /// The glossary says what `word` means.
    Glossary { word: String, meaning: String },
}

/// A mark in the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryUse {
    /// The whole call, from its `#`.
    pub range: Range<usize>,
    /// Nothing when it is written in a way the editor could not write back,
    /// such as with emphasis in what a word means.
    pub entry: Option<Entry>,
}

/// The functions that mark a word.
pub static MARKS: [&str; 2] = ["index-mark", "glossary-mark"];

/// `words` on one line, with single spaces.
fn tidy(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Entry {
    /// The function that makes the mark.
    pub fn function(&self) -> &'static str {
        match self {
            Self::Index { .. } => MARKS[0],
            Self::Glossary { .. } => MARKS[1],
        }
    }

    /// The call as Typst, without a `#`. `None` when something is empty.
    pub fn to_call(&self) -> Option<String> {
        let name = self.function();
        let given = |words: &str| Some(tidy(words)).filter(|w| !w.is_empty());
        Some(match self {
            Self::Index { word, under } => {
                let word = string_literal(&given(word)?);
                match under.as_deref().and_then(given) {
                    Some(under) => format!("{name}({word}, under: {})", string_literal(&under)),
                    None => format!("{name}({word})"),
                }
            }
            Self::Glossary { word, meaning } => format!(
                "{name}({}, [{}])",
                string_literal(&given(word)?),
                escape_text(&given(meaning)?, Some('['), Some(']'))
            ),
        })
    }

    fn read(node: &SyntaxNode) -> Option<Self> {
        let call = node.cast::<ast::FuncCall>()?;
        let mut given = Vec::new();
        let mut under = None;
        for arg in call.args().items() {
            match arg {
                ast::Arg::Pos(e) => given.push(e),
                ast::Arg::Named(n) => match (n.name().get().as_str(), n.expr()) {
                    ("under", Expr::Str(s)) => under = Some(s.get().to_string()),
                    ("under", Expr::None(_)) => {}
                    _ => return None,
                },
                ast::Arg::Spread(_) => return None,
            }
        }
        let read = match (callee_name(node.children().next()?)?.as_str(), &given[..]) {
            ("index-mark", [Expr::Str(word)]) => Self::Index {
                word: word.get().to_string(),
                under,
            },
            ("glossary-mark", [Expr::Str(word), Expr::ContentBlock(meaning)])
                if under.is_none() =>
            {
                Self::Glossary {
                    word: word.get().to_string(),
                    meaning: plain(meaning.body())?,
                }
            }
            _ => return None,
        };
        // Only what is written back the same.
        let same = |a: &str| a.split_whitespace().collect::<String>();
        (same(&read.to_call()?) == same(&node.full_text())).then_some(read)
    }
}

/// The words of `body`, when there is nothing else in it.
fn plain(body: ast::Markup) -> Option<String> {
    let mut out = String::new();
    for e in body.exprs() {
        match e {
            Expr::Text(t) => out.push_str(t.get()),
            Expr::Space(_) => out.push(' '),
            Expr::Escape(e) => out.push(e.get()),
            Expr::Shorthand(s) => out.push(s.get()),
            Expr::SmartQuote(q) => out.push(if q.double() { '"' } else { '\'' }),
            _ => return None,
        }
    }
    Some(tidy(&out))
}

impl Document {
    /// Every mark for the index and the glossary, in source order.
    pub fn entries(&self) -> Vec<EntryUse> {
        fn walk(node: &LinkedNode, out: &mut Vec<EntryUse>) {
            if is_mark(node.get()) {
                let hash = node
                    .prev_sibling()
                    .is_some_and(|n| n.kind() == SyntaxKind::Hash);
                out.push(EntryUse {
                    range: node.range().start - usize::from(hash)..node.range().end,
                    entry: Entry::read(node.get()).filter(|_| hash),
                });
                return;
            }
            node.children().for_each(|child| walk(&child, out));
        }
        let mut out = Vec::new();
        walk(&LinkedNode::new(self.syntax()), &mut out);
        out
    }

    /// Patch to mark the words that end at `at`. The file needs
    /// [`Document::import_index`] as well.
    pub fn insert_entry(&self, at: usize, entry: &Entry) -> Result<Patch, EditError> {
        self.insert_code(at, &entry.to_call().ok_or(EditError::WrongKind)?)
    }

    /// Patch to have the mark at `call`, as [`Document::entries`] gives it,
    /// say `entry`.
    pub fn set_entry(&self, call: Range<usize>, entry: &Entry) -> Result<Patch, EditError> {
        self.owned_block_for(&call)?;
        if !self
            .entries()
            .iter()
            .any(|e| e.range == call && e.entry.is_some())
        {
            return Err(EditError::WrongKind);
        }
        Ok(Patch {
            range: call,
            text: format!("#{}", entry.to_call().ok_or(EditError::WrongKind)?),
        })
    }

    /// Patch to import `functions` from [`INDEX_FILE`], or nothing when the
    /// file already does. Apply it with [`Document::apply_locked`].
    pub fn import_index(&self, functions: &[&str]) -> Option<Patch> {
        self.import_names(INDEX_FILE, functions)
    }
}

fn is_mark(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::FuncCall
        && node
            .children()
            .next()
            .and_then(callee_name)
            .is_some_and(|name| MARKS.contains(&name.as_str()))
}
