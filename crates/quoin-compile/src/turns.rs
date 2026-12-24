// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pages that lie on their side in a Word document (issue #277), and the
//! paper it is on.
//!
//! Typst's HTML writer, which Word files start from, leaves out what
//! `#set page(flipped: true)` says, and a set rule is nothing that a show
//! rule could catch. So for a Word file each of those gives way to a mark of
//! the same length, which keeps every other place in the source where it was.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Mutex;

use quoin_source::{Config, Document};
use typst::foundations::{NativeElement, Recipe, Selector, Smart, Transformation, Value};
use typst::introspection::MetadataElem;
use typst::layout::{Abs, Paper as Known};
use typst::syntax::{FileId, Source, Span};
use typst::{Library, World};
use typst_html::{HtmlElem, HtmlElement};
use typst_layout::PagedDocument;

use crate::dom::attr;

/// What the pages do from a place on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    To {
        side: bool,
        /// Whether it is in a file of its own, a chapter, which turns only
        /// its own pages.
        within: bool,
    },
    /// The end of such a file.
    Back,
}

const TURNS: [(&str, Turn); 5] = [
    ("q-side", to(true, false)),
    ("q-up", to(false, false)),
    ("q-side-in", to(true, true)),
    ("q-up-in", to(false, true)),
    ("q-back", Turn::Back),
];

const fn to(side: bool, within: bool) -> Turn {
    Turn::To { side, within }
}

fn mark(turn: Turn) -> String {
    let [(name, _)] = TURNS.iter().filter(|(_, t)| *t == turn).collect::<Vec<_>>()[..] else {
        unreachable!("every turn has one name");
    };
    format!("#metadata(\"{name}\")")
}

/// `text` with a mark for each rule that turns the pages.
fn marked(text: &str, main: bool) -> Option<String> {
    if !text.contains("flipped") {
        return None;
    }
    let turns = Document::open(text, Config::default()).turns(main);
    if turns.is_empty() {
        return None;
    }
    let mut out = text.to_owned();
    for (range, side) in turns.into_iter().rev() {
        let mut mark = mark(to(side, !main));
        // Lines stay lines, for what tells them by their number.
        let rest = text[range.clone()].get(mark.len()..)?;
        mark.extend(rest.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
        out.replace_range(range, &mark);
    }
    if !main {
        out.push('\n');
        out.push_str(&self::mark(Turn::Back));
    }
    Some(out)
}

/// The document's files as they are read for a Word file.
#[derive(Default)]
pub(crate) struct Marked(Mutex<HashMap<FileId, Source>>);

impl Marked {
    pub(crate) fn read(&self, source: Source, main: FileId) -> Source {
        let id = source.id();
        let Ok(mut known) = self.0.lock() else {
            return source;
        };
        let read = known
            .entry(id)
            .or_insert_with(|| match marked(source.text(), id == main) {
                Some(text) => Source::new(id, text),
                None => source,
            });
        read.clone()
    }
}

/// Adds a rule to `library` for each mark.
pub(crate) fn keep(library: &mut Library) {
    let Some(value) = MetadataElem::ELEM.field_id("value") else {
        return;
    };
    for (name, _) in TURNS {
        let fields = [(value, Value::Str(name.into()))].into_iter().collect();
        let mark = HtmlElem::new(typst_html::tag::div).with_attr(typst_html::attr::class, name);
        library.styles.push(Recipe::new(
            Some(Selector::Elem(MetadataElem::ELEM, Some(fields))),
            Transformation::Content(mark.pack()),
            Span::detached(),
        ));
    }
}

/// What a block that [`keep`] made says.
pub(crate) fn turn(el: &HtmlElement) -> Option<Turn> {
    let class = attr(el, "class")?;
    let known = TURNS.iter().find(|(name, _)| *name == class);
    known.map(|(_, turn)| *turn)
}

/// Word's twentieths of a point.
fn twips(length: Abs) -> u32 {
    (length.to_pt() * 20.0).round() as u32
}

const A4: (u32, u32) = (11906, 16838);

/// The paper of a Word document and the space round its words, in
/// twentieths of a point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Paper {
    /// Across and down, as most of the document has them.
    size: (u32, u32),
    /// Whether that is on its side by the document's own settings.
    pub(crate) side: bool,
    /// Top, right, bottom and left.
    margins: [u32; 4],
}

impl Paper {
    /// The paper of `world`'s document. What a template sets is only known
    /// from the pages as they were last drawn.
    pub(crate) fn of(world: &dyn World, drawn: Option<&PagedDocument>) -> Self {
        let source = world.source(world.main());
        let text = source.map_or(String::new(), |s| s.text().to_string());
        let document = Document::open(text, Config::default());
        let side = document.argument("page", "flipped") == Some("true");
        let drawn = drawn.and_then(|d| d.pages().first()).map(|p| {
            let size = p.frame.size();
            (twips(size.x), twips(size.y))
        });
        let named = || {
            let paper: Known = document.doc_settings().paper?.parse().ok()?;
            let (w, h) = (twips(paper.width()), twips(paper.height()));
            Some(if side { (h, w) } else { (w, h) })
        };
        // Word has no paper smaller or larger.
        let fits = |(w, h): &(u32, u32)| (144..=31680).contains(w) && (144..=31680).contains(h);
        let size = drawn.or_else(named).filter(fits).unwrap_or(A4);
        let margins = document.argument("page", "margin").and_then(margins);
        Self::new(size, side, margins.unwrap_or_default())
    }

    fn new(size: (u32, u32), side: bool, margins: [Smart<u32>; 4]) -> Self {
        // As much for the paper as an inch is for A4, which is what Typst
        // leaves too.
        let usual = size.0.min(size.1) * 1440 / A4.0;
        let mut margins = margins.map(|m| m.unwrap_or(usual));
        let [top, right, bottom, left] = margins;
        let least = size.0.min(size.1);
        if left + right + 720 > least || top + bottom + 720 > least {
            margins = [usual; 4];
        }
        Self {
            size,
            side,
            margins,
        }
    }

    fn turned(&self, side: bool) -> (u32, u32) {
        let (w, h) = self.size;
        if side == self.side { (w, h) } else { (h, w) }
    }

    /// Between the margins.
    pub(crate) fn text_width(&self, side: bool) -> usize {
        let [_, right, _, left] = self.margins;
        (self.turned(side).0 - left - right) as usize
    }

    /// The end of a section's settings.
    pub(crate) fn section(&self, side: bool) -> String {
        let (w, h) = self.turned(side);
        let [top, right, bottom, left] = self.margins;
        let across = if w > h { " w:orient=\"landscape\"" } else { "" };
        let mut out = format!("<w:pgSz w:w=\"{w}\" w:h=\"{h}\"{across}/>");
        let _ = write!(
            out,
            "<w:pgMar w:top=\"{top}\" w:right=\"{right}\" w:bottom=\"{bottom}\" w:left=\"{left}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>",
            (top / 2).min(708),
            (bottom / 2).min(708)
        );
        out
    }
}

/// The four margins that `value` gives, where they are lengths: one for all
/// of them, or some by name.
fn margins(value: &str) -> Option<[Smart<u32>; 4]> {
    let length = |text: &str| {
        let text = text.trim();
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let number: f64 = text[..text.len() - unit.len()].parse().ok()?;
        let one = match unit {
            "cm" => Abs::cm(1.0),
            "mm" => Abs::mm(1.0),
            "in" => Abs::inches(1.0),
            "pt" => Abs::pt(1.0),
            _ => return None,
        };
        Some(twips(one * number))
    };
    if let Some(all) = length(value) {
        return Some([Smart::Custom(all); 4]);
    }
    let sides = value.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut out = [Smart::Auto; 4];
    let sides = sides.split(',').filter(|s| !s.trim().is_empty());
    let mut named: Vec<(&str, Option<u32>)> = sides
        .filter_map(|s| s.split_once(':'))
        .map(|(name, value)| (name.trim(), length(value)))
        .collect();
    // The more particular a name is, the more it counts.
    let order = |name: &str| {
        ["rest", "x", "y"]
            .iter()
            .position(|n| *n == name)
            .unwrap_or(3)
    };
    named.sort_by_key(|(name, _)| order(name));
    for (name, value) in named {
        let sides: &[usize] = match name {
            "rest" => &[0, 1, 2, 3],
            "x" => &[1, 3],
            "y" => &[0, 2],
            "top" => &[0],
            "right" => &[1],
            "bottom" => &[2],
            "left" => &[3],
            _ => return None,
        };
        for side in sides {
            out[*side] = value.map_or(Smart::Auto, Smart::Custom);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_as_long_as_the_rule() {
        let text =
            "One.\n\n#set page(flipped:true)\n\nTwo.\n\n#set page(\n  flipped: false,\n)\nThree.\n";
        let main = marked(text, true).unwrap();
        assert_eq!(main.len(), text.len());
        assert_eq!(main.matches('\n').count(), text.matches('\n').count() - 1);
        assert!(main.contains("\n#metadata(\"q-side\") "), "{main}");
        assert!(main.contains("#metadata(\"q-up\")"), "{main}");
        let chapter = marked(text, false).unwrap();
        assert!(chapter.starts_with(&"One.\n\n#metadata(\"q-side-in\")"));
        assert!(chapter.ends_with("\nThree.\n\n#metadata(\"q-back\")"));

        // The whole document's own, and words.
        let whole = "#set page(flipped: true)\n\nA #emph[flipped] one.\n";
        assert_eq!(marked(whole, true), None);
        assert!(marked(whole, false).is_some());
    }

    #[test]
    fn margins_are_read_where_they_are_lengths() {
        let read = |value: &str| {
            let paper = Paper::new(A4, false, margins(value).unwrap_or_default());
            paper.margins
        };
        assert_eq!(read("2.5cm"), [1417; 4]);
        assert_eq!(read("(x: 1in, y: 20mm)"), [1134, 1440, 1134, 1440]);
        assert_eq!(read("(top: 72pt, rest: 1cm)"), [1440, 567, 567, 567]);
        assert_eq!(read("(left: 1cm)"), [1440, 1440, 1440, 567]);
        for other in ["auto", "10%", "(inside: 1cm)", "wide", "30cm"] {
            assert_eq!(read(other), [1440; 4], "{other}");
        }
    }
}
