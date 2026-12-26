// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbered lists of a Word document. The lists in a list are its lower
//! levels, so that Word knows an item's whole number, 2(a), and a place that
//! says it keeps up (issue #414). Clauses under the lowest numbered headings
//! are the levels below those in the headings' own list, and count under
//! whatever number the heading comes to have.

use std::collections::HashMap;
use std::fmt::Write as _;

use typst::model::NumberingPattern;
use typst_html::{HtmlElement, HtmlNode};

use crate::docx_numbers::{Counted, Numbers, in_word};
use crate::dom::{Counter, escape, tag};
use crate::numbers::Form;

/// How many levels Word has.
const DEEPEST: usize = 9;

/// How the numbers show at each level, where that is not 1, 2, 3 with a full
/// stop.
pub(crate) type Forms = Vec<Form>;

/// How the list `el`, `level` lists deep, and the lists in it count. A list
/// beside another one that counts otherwise is not in there.
pub(crate) fn forms(el: &HtmlElement, level: usize) -> Forms {
    let mut out = vec![Form::default(); level];
    let mut lists = vec![el];
    while let Some(first) = lists.first()
        && out.len() < DEEPEST
    {
        out.push(Form::of(first));
        let inside = lists.iter().flat_map(|list| items(list));
        lists = inside.filter_map(first_list).collect();
    }
    while out.last() == Some(&Form::default()) {
        out.pop();
    }
    out
}

fn items(list: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    elements(list).filter(|el| tag(el) == "li")
}

fn elements(el: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    })
}

/// The first numbered list in an item, whose content may be in a `div`.
fn first_list(item: &HtmlElement) -> Option<&HtmlElement> {
    elements(item).find_map(|el| match tag(el).as_str() {
        "ol" => Some(el),
        "div" => first_list(el),
        _ => None,
    })
}

/// Word's name for a way of counting.
fn format(form: &Form) -> &'static str {
    match form.kind {
        'a' => "lowerLetter",
        'A' => "upperLetter",
        'i' => "lowerRoman",
        'I' => "upperRoman",
        _ => "decimal",
    }
}

/// What a number at `level` shows, with `before` it.
fn text(form: &Form, level: usize, before: &str) -> String {
    let around = |text: &str| escape(&text.replace('%', ""));
    format!("{before}%{}{}", level + 1, around(&form.after))
}

/// The kind of number and the text of level `level` in a list with `forms`.
pub(crate) fn level(forms: &Forms, level: usize) -> (&'static str, String) {
    let plain = Form::default();
    let form = forms.get(level).unwrap_or(&plain);
    let before = escape(&form.before.replace('%', ""));
    (format(form), text(form, level, &before))
}

/// The clauses in the lists that number the headings.
#[derive(Default)]
pub(crate) struct Clauses {
    /// The last numbered heading: which way it is counted, and its level.
    heading: Option<(usize, usize)>,
    /// The number of the next clause under it.
    next: i64,
    /// The level of the lowest headings counted in each way. Clauses beside
    /// lower headings would be counted with them.
    lowest: HashMap<usize, usize>,
    /// For each way, the level that clauses are under and how they and the
    /// lists in them count.
    of: HashMap<usize, (usize, Forms)>,
}

impl Clauses {
    pub(crate) fn of(numbers: &Numbers) -> Self {
        Self {
            lowest: numbers.lowest(),
            ..Self::default()
        }
    }

    /// Starts to count under the heading `number`.
    pub(crate) fn under(&mut self, number: &Counted) {
        if let Counted::Heading { way, level, .. } = number {
            self.heading = Some((*way, *level));
            self.next = 1;
        }
    }

    /// The way of counting headings that the list `el` goes in, where Word
    /// comes to the numbers it has.
    pub(crate) fn join(&mut self, el: &HtmlElement) -> Option<usize> {
        let over = Form::of(el).over?;
        let (way, level) = self.heading.filter(|(_, level)| level + 1 == over)?;
        if self.lowest.get(&way) != Some(&level) {
            return None;
        }
        let mut counter = Counter::of(el);
        let mut next = self.next;
        for item in items(el) {
            counter.count(item);
            if counter.last() != next {
                return None;
            }
            next += 1;
        }
        let forms = forms(el, 0);
        let known = self.of.entry(way).or_insert_with(|| (level, forms.clone()));
        // One with fewer lists in it fits in there too.
        if known.0 != level || !forms.iter().zip(&known.1).skip(1).all(|(a, b)| a == b) {
            return None;
        }
        if forms.len() > known.1.len() {
            known.1 = forms;
        }
        self.next = next;
        Some(way)
    }

    /// The level that the clauses of `way` have in the list for its headings.
    pub(crate) fn first(&self, way: usize) -> usize {
        self.of.get(&way).map_or(0, |(under, _)| under + 1)
    }

    /// How the lists in the clauses of `way` count, by level.
    pub(crate) fn forms(&self, way: usize) -> &[Form] {
        self.of.get(&way).map_or(&[], |(_, forms)| forms)
    }

    /// The levels of the list for the headings that are counted in `way`, by
    /// `pattern`, from the first of clauses on.
    pub(crate) fn levels(&self, way: usize, pattern: &NumberingPattern) -> Option<String> {
        let (under, forms) = self.of.get(&way)?;
        let heading = &in_word(pattern, under + 1)?[*under].1;
        let before = format!("{}.", escape(heading.trim_end_matches('.')));
        let mut out = String::new();
        let plain = Form::default();
        for (n, level) in (under + 1..DEEPEST).enumerate() {
            let form = forms.get(n).unwrap_or(&plain);
            let own = escape(&form.before.replace('%', ""));
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"720\"/></w:pPr></w:lvl>",
                format(form),
                text(form, level, if n == 0 { &before } else { &own }),
                720 * (n + 1),
            );
        }
        Some(out)
    }
}
