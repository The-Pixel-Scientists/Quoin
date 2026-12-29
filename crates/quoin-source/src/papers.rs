// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of a PDF in a document, such as a paper that goes with a set of
//! minutes (issue #531). They are one piece of Typst, however many there are,
//! so that they go in, change and go out together.

use std::fmt::Write as _;

use serde::Deserialize;

use crate::notes::is_label;
use crate::{BlockKind, Document, EditError, Patch, escape_text, string_literal};

/// The most pages that go in at once.
pub const MOST_PAPERS: usize = 300;

/// Which pages of which PDF, and how they go in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Papers {
    /// The file, from the document's folder.
    pub path: String,
    /// Counted from 1, in the order that they go in.
    pub pages: Vec<usize>,
    /// Those of them that are wider than they are high.
    #[serde(default)]
    pub wide: Vec<usize>,
    /// What a screen reader says for each, before its number: `Budget, page `.
    pub said: String,
    /// Each fills a page of its own, or else they stand in the text.
    pub own: bool,
    /// The name of a heading over the first, where they are in the table of
    /// contents (issue #533). Nothing shows of it on the page.
    #[serde(default)]
    pub name: Option<String>,
}

/// What is written before the words of that heading, and after its name.
const LISTED: (&str, &str) = (
    "{\n    if i == 0 [\n      #show heading: none\n      = ",
    ">\n    ]\n    image(",
);

/// `pages` as Typst counts through them.
fn list(pages: &[usize]) -> String {
    let (first, last) = (pages[0], pages[pages.len() - 1]);
    let in_a_row = pages.windows(2).all(|p| p[1] == p[0] + 1);
    if in_a_row && pages.len() > 2 {
        return format!("range({first}, {})", last + 1);
    }
    let mut out = String::from("(");
    for page in pages {
        let _ = write!(out, "{page}, ");
    }
    // Typst takes `(1)` for a number, and `(1,)` for a list of one.
    let end = if pages.len() == 1 { 1 } else { 2 };
    out.truncate(out.len() - end);
    out + ")"
}

/// The Typst that puts them in, or nothing where there are none, or too many.
pub fn papers_markup(papers: &Papers) -> Option<String> {
    let Papers {
        path,
        pages,
        wide,
        said,
        own,
        name,
    } = papers;
    if !(1..=MOST_PAPERS).contains(&pages.len()) || pages.contains(&0) || path.is_empty() {
        return None;
    }
    if name.as_deref().is_some_and(|name| !is_label(name)) {
        return None;
    }
    let path = string_literal(&format!("/{}", path.trim_start_matches('/')));
    let words = said.split_whitespace().collect::<Vec<_>>().join(" ");
    // What they are is said before the word for a page.
    let title = words.rsplit_once(',').map_or(&*words, |(what, _)| what);
    let title = escape_text(title, Some(' '), Some(' '));
    let said = string_literal(&match said.ends_with(' ') && !words.is_empty() {
        true => words.clone() + " ",
        false => words.clone(),
    });
    let pages_in = list(pages);
    let mut wide: Vec<usize> = wide.iter().copied().filter(|p| pages.contains(p)).collect();
    wide.sort_unstable();
    wide.dedup();
    let flipped = match wide.len() {
        0 => "false".to_owned(),
        _ if pages.iter().all(|p| wide.contains(p)) => "true".to_owned(),
        _ => format!("n in {}", list(&wide)),
    };
    let alt = format!("alt: {said} + str(n)");
    let page =
        format!("page(margin: 0pt, columns: 1, flipped: {flipped}, header: none, footer: none, ");
    let filling = format!("{path}, page: n, width: 100%, height: 100%, fit: \"contain\", {alt})");
    let listed = name.as_ref().filter(|_| *own && !title.is_empty());
    Some(match (own, listed) {
        (true, Some(name)) => {
            let (before, after) = LISTED;
            format!(
                "#for (i, n) in {pages_in}.enumerate() {{\n  {page}{before}{title} <{name}{after}{filling}\n  }})\n}}"
            )
        }
        (true, None) => format!("#for n in {pages_in} {{\n  {page}image({filling})\n}}"),
        (false, _) => format!("#for n in {pages_in} {{\n  image({path}, page: n, {alt})\n}}"),
    })
}

/// Whether `source` is what [`papers_markup`] writes, for some pages.
fn is_papers(source: &str) -> bool {
    if let Some(rest) = source.strip_prefix("#for (i, n) in ") {
        let (before, after) = LISTED;
        return rest
            .split_once(".enumerate() {\n  page(margin: 0pt, columns: 1, ")
            .and_then(|(_, rest)| rest.split_once(before)?.1.split_once(after))
            .is_some_and(|(heading, image)| {
                heading.lines().count() == 1
                    && image.ends_with("\" + str(n))\n  })\n}")
                    && image.lines().count() == 3
            });
    }
    let Some((_, body)) = source
        .strip_prefix("#for n in ")
        .and_then(|rest| rest.split_once(" {\n  "))
    else {
        return false;
    };
    (body.starts_with("image(\"") || body.starts_with("page(margin: 0pt, columns: 1, "))
        && body.ends_with("\" + str(n))\n}") | body.ends_with("\" + str(n)))\n}")
        && body.lines().count() == 2
}

impl Document {
    /// Whether `block` is pages of a PDF.
    pub(crate) fn has_papers(&self, block: usize) -> bool {
        let block = self.blocks().get(block);
        let locked = block.filter(|b| b.kind == BlockKind::Locked);
        locked.is_some_and(|b| is_papers(self.source()[b.range.clone()].trim_end()))
    }

    /// Whether they have pages of their own.
    pub(crate) fn papers_on_pages(&self, block: usize) -> bool {
        self.has_papers(block)
            && self.source()[self.blocks()[block].range.clone()].contains(" {\n  page(")
    }

    /// Patch to put them in at `at`, and where the writing goes on.
    pub fn insert_papers(&self, at: usize, papers: &Papers) -> Result<(Patch, usize), EditError> {
        let markup = papers_markup(papers).ok_or(EditError::OutOfBounds)?;
        self.insert_piece(at, &markup)
    }

    /// Patch to have others in place of those that are block `block`.
    pub fn set_papers(&self, block: usize, papers: &Papers) -> Result<Patch, EditError> {
        let markup = papers_markup(papers).ok_or(EditError::OutOfBounds)?;
        if !self.has_papers(block) {
            return Err(EditError::WrongKind);
        }
        let range = self.blocks()[block].range.clone();
        let source = self.source()[range.clone()].trim_end();
        let holds = |s: &crate::Slot| s.declared && !s.main && s.content.contains(&range.start);
        if papers.own && self.slots().iter().any(holds) {
            return Err(EditError::PageBreakInSlot);
        }
        Ok(Patch {
            range: range.start..range.start + source.len(),
            text: markup,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn papers(pages: &[usize], own: bool) -> Papers {
        Papers {
            path: "assets/budget.pdf".into(),
            pages: pages.into(),
            wide: Vec::new(),
            said: "The \"budget\",  page ".into(),
            own,
            name: None,
        }
    }

    #[test]
    fn they_are_one_piece_that_can_be_changed() {
        let doc = Document::open("= Papers\n\nBefore after.\n", Config::default());
        let at = doc.source().find("after").unwrap();
        let (patch, _) = doc.insert_papers(at, &papers(&[1, 2, 3], true)).unwrap();
        let mut text = doc.source().to_string();
        text.replace_range(patch.range, &patch.text);
        assert_eq!(
            text,
            "= Papers\n\nBefore\n\n#for n in range(1, 4) {\n  page(margin: 0pt, columns: 1, flipped: false, header: none, footer: none, image(\"/assets/budget.pdf\", page: n, width: 100%, height: 100%, fit: \"contain\", alt: \"The \\\"budget\\\", page \" + str(n)))\n}\n\nafter.\n"
        );
        let doc = Document::open(text.as_str(), Config::default());
        let block = (doc.blocks().iter())
            .position(|b| b.kind == BlockKind::Locked)
            .unwrap();
        let patch = doc.set_papers(block, &papers(&[2], false)).unwrap();
        text.replace_range(patch.range, &patch.text);
        assert_eq!(
            text,
            "= Papers\n\nBefore\n\n#for n in (2,) {\n  image(\"/assets/budget.pdf\", page: n, alt: \"The \\\"budget\\\", page \" + str(n))\n}\n\nafter.\n"
        );
        let doc = Document::open(text.as_str(), Config::default());
        assert!(doc.set_papers(block, &papers(&[1, 3], false)).is_ok());
        assert!(doc.set_papers(0, &papers(&[1], false)).is_err());
    }

    #[test]
    fn pages_that_are_wider_than_high_lie_on_their_side() {
        let side = |pages: &[usize], wide: &[usize]| {
            let made = papers_markup(&Papers {
                wide: wide.into(),
                ..papers(pages, true)
            });
            let made = made.unwrap();
            let (_, rest) = made.split_once("flipped: ").unwrap();
            rest.split_once(", header").unwrap().0.to_string()
        };
        assert_eq!(side(&[1, 2], &[]), "false");
        assert_eq!(side(&[1, 2], &[2, 1]), "true");
        assert_eq!(side(&[1, 2, 3], &[3, 7]), "n in (3,)");
        assert_eq!(side(&[5, 1, 2], &[5, 1]), "n in (1, 5)");
    }

    #[test]
    fn they_can_be_in_the_table_of_contents() {
        let named = |name: &str, own| Papers {
            name: Some(name.into()),
            ..papers(&[1, 2, 3], own)
        };
        let markup = papers_markup(&named("budget", true)).unwrap();
        assert_eq!(
            markup,
            "#for (i, n) in range(1, 4).enumerate() {\n  page(margin: 0pt, columns: 1, flipped: false, header: none, footer: none, {\n    if i == 0 [\n      #show heading: none\n      = The \"budget\" <budget>\n    ]\n    image(\"/assets/budget.pdf\", page: n, width: 100%, height: 100%, fit: \"contain\", alt: \"The \\\"budget\\\", page \" + str(n))\n  })\n}"
        );
        assert!(is_papers(&markup));
        assert!(!is_papers(
            &markup.replace("none\n      =", "none\n\n      More.\n      =")
        ));
        let doc = Document::open(format!("= One\n\n{markup}\n"), Config::default());
        let locked = |b: &crate::Block| b.kind == BlockKind::Locked;
        let block = doc.blocks().iter().position(locked).unwrap();
        assert!(doc.has_papers(block) && doc.papers_on_pages(block));
        let names: Vec<_> = doc
            .targets()
            .into_iter()
            .map(|t| (t.kind, t.text))
            .collect();
        assert_eq!(names, [("heading", "The \"budget\"".to_string())]);
        // Those in the text go under a heading that shows.
        let there = papers_markup(&named("budget", false));
        assert_eq!(there, papers_markup(&papers(&[1, 2, 3], false)));
        assert!(papers_markup(&named("a b", true)).is_none());
    }

    #[test]
    fn none_and_too_many_do_not_go_in() {
        assert!(papers_markup(&papers(&[], true)).is_none());
        assert!(papers_markup(&papers(&[0], true)).is_none());
        assert!(papers_markup(&papers(&vec![1; MOST_PAPERS + 1], true)).is_none());
    }
}
