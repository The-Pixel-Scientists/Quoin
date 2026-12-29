// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a table's cell turned on their side (issue #542), as a narrow
//! column wants of its heading. Each is written one way,
//! `#rotate(-90deg, reflow: true)[Likelihood]`, and known again by that.

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::EditError;
use crate::table::on_one_line;

/// Which way words on their side read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    /// From the bottom up.
    Up,
    /// From the top down.
    Down,
}

impl Way {
    const ALL: [Self; 2] = [Self::Up, Self::Down];

    /// The call that turns `words`, as it is after its `#`.
    fn call(self, words: &str) -> String {
        format!("{}{words}]", self.opens())
    }

    fn opens(self) -> &'static str {
        match self {
            Self::Up => "rotate(-90deg, reflow: true)[",
            Self::Down => "rotate(90deg, reflow: true)[",
        }
    }

    /// `words` in markup, turned this way.
    pub fn typst(self, words: &str) -> String {
        format!("#{}", self.call(words))
    }

    /// The way that `call` turns the words it holds, when that is all it does.
    pub(crate) fn of(call: &SyntaxNode) -> Option<Self> {
        let args = call.children().next_back()?;
        let held = |kind| args.children().filter(|a| a.kind() == kind).count();
        if held(SyntaxKind::ContentBlock) != 1 {
            return None;
        }
        let written = call.full_text();
        Self::ALL
            .into_iter()
            .find(|way| written.starts_with(way.opens()))
    }
}

/// `body`, the markup of a cell, turned `way`, or upright without one.
pub(crate) fn turned(body: &str, way: Option<Way>) -> Result<String, EditError> {
    let was = upright(body);
    let words = was.as_ref().map_or(body, |(_, words)| words);
    let Some(way) = way.filter(|_| !words.trim().is_empty()) else {
        return Ok(words.to_owned());
    };
    // More than words that go on in one line, such as a list, stays as it is.
    on_one_line(words)?;
    Ok(way.typst(words.trim()))
}

/// The words of a cell that are on their side, without what turns them, and
/// which way it does.
pub(crate) fn upright(body: &str) -> Option<(Way, String)> {
    let whole = typst_syntax::parse(body.trim());
    let mut parts = whole.children();
    let hash = parts.next()?;
    let call = parts.next().filter(|_| hash.kind() == SyntaxKind::Hash)?;
    let ends = parts.all(|n| n.kind() == SyntaxKind::Semicolon);
    if !ends || call.kind() != SyntaxKind::FuncCall {
        return None;
    }
    let way = Way::of(call)?;
    let written = call.full_text();
    let words = written.strip_prefix(way.opens())?.strip_suffix(']')?;
    Some((way, words.to_owned()))
}
