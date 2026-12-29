// SPDX-License-Identifier: AGPL-3.0-or-later
//! What LaTeX counts for itself: headings, figures, tables and equations,
//! with the places that point to them and the lists of them. A journal's own
//! style can then number them its way, and they keep up when the text
//! changes. Where LaTeX would come to other numbers than the pages have, they
//! are written out as words.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use typst::foundations::{NativeElement, Selector};
use typst::introspection::Introspector;
use typst::math::EquationElem;
use typst::model::{FigureElem, HeadingElem};
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::docx_contents::{entries, level};
use crate::docx_numbers::{Found, LEVELS, Numbers, in_word};
use crate::dom::{Counter, attr, contains, tag};
use crate::equation_numbers;
use crate::latex::{escape, label};
use crate::numbers::Form;

/// LaTeX's names for the levels of headings.
pub(crate) const HEADINGS: [&str; LEVELS] = [
    "section",
    "subsection",
    "subsubsection",
    "paragraph",
    "subparagraph",
];

/// A list that LaTeX makes by itself.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum List {
    Contents,
    /// Of what stands in one of LaTeX's floats, such as "figure".
    Of(String),
}

#[derive(Default)]
pub(crate) struct Counts<'a> {
    pub(crate) numbers: Numbers,
    /// The float that holds the captions with each name.
    floats: Vec<(String, String)>,
    /// The equations are numbered (1), (2) and so on.
    pub(crate) equations: bool,
    /// Something points to the numbers of items in lists.
    pub(crate) items: bool,
    /// The labels people gave, by the ids they have on a web page.
    labels: HashMap<String, String>,
    /// The ids that something in the text points to.
    pointed: HashSet<&'a str>,
    /// The first list of contents, and the headings in it.
    contents: Option<*const HtmlElement>,
    listed: HashSet<&'a str>,
    /// How many levels of heading the contents have, where LaTeX would have
    /// others.
    pub(crate) depth: Option<usize>,
    /// The way that headings are being numbered, from 1, and what LaTeX has
    /// for each level.
    way: usize,
    shown: Vec<String>,
}

impl<'a> Counts<'a> {
    /// Reads `document`, whose list of works LaTeX makes too when `works`.
    pub(crate) fn of(document: &'a HtmlDocument, works: bool) -> Self {
        let found = Found::in_all(document);
        let mut out = Self {
            numbers: Numbers::read(document, &found),
            shown: (0..LEVELS).map(usual).collect(),
            ..Self::default()
        };
        if !out.in_turn(&found) {
            out.numbers.without_headings(&found);
        }
        let mut seen = Seen::default();
        seen.look(document.root(), None);
        for (name, float) in seen.floats(&out.numbers) {
            if out.float(&name).is_some() {
                continue;
            }
            // LaTeX has two floats, which each count one kind of thing. The
            // file makes others for the rest.
            let taken = |float: &str| out.floats.iter().any(|(_, f)| f == float);
            let made = format!("{}float", plain_name(&name));
            if !taken(float) {
                out.floats.push((name, float.into()));
            } else if !taken(&made) && made != "float" {
                out.floats.push((name, made));
            }
        }
        out.equations = !seen.equations.is_empty()
            && (seen.equations.iter().enumerate())
                .all(|(n, (_, number))| *number == format!("({})", n + 1));
        if out.equations {
            for (n, (id, _)) in seen.equations.iter().enumerate() {
                if let Some(id) = id {
                    out.numbers.add(id, (n + 1).to_string());
                }
            }
        }
        out.items = out.numbers.items(document);
        if out.items {
            let mut past = Vec::new();
            uncounted(document.root(), false, 0, &mut past);
            out.numbers.without(&past);
        }
        out.contents(&found, &seen.lists);
        out.labels = labels(document);
        out.point(document.root(), works);
        out
    }

    /// Whether LaTeX can number the headings. It starts from one again at a
    /// new way of counting, but never goes back to one it had.
    fn in_turn(&self, found: &Found) -> bool {
        let mut last = 0;
        self.numbers.patterns().iter().all(|p| {
            p.pieces
                .first()
                .is_some_and(|(before, _)| before.is_empty())
        }) && (found.headings.iter())
            .filter_map(|el| self.numbers.heading(el))
            .all(|(way, _)| way >= std::mem::replace(&mut last, way))
    }

    /// Looks for a list of contents that LaTeX would come to as well.
    fn contents(&mut self, found: &Found<'a>, lists: &[&'a HtmlElement]) {
        let headings: Vec<_> = (found.headings.iter())
            .filter_map(|el| Some((level(el)?, attr(el, "id"), self.numbers.heading(el))))
            .collect();
        for list in lists {
            let listed = entries(list);
            let ids: HashSet<&str> = listed.iter().filter_map(|(_, id)| *id).collect();
            let there: Vec<_> = (headings.iter())
                .filter(|(_, id, _)| id.is_some_and(|id| ids.contains(id)))
                .map(|(level, id, _)| (*level, *id))
                .collect();
            let Some(deepest) = there.iter().map(|(level, _)| *level).max() else {
                continue;
            };
            // Those before the first main heading have none to stand under.
            let main = there.iter().take_while(|(level, _)| *level > 1).count();
            let same = there.len() == listed.len()
                && (there.iter().zip(&listed).enumerate())
                    .all(|(n, (a, b))| a.1 == b.1 && (a.0 == b.0 || n < main && b.0 < a.0));
            // LaTeX lists every heading with a number.
            let left_out = headings.iter().any(|(level, id, number)| {
                *level <= deepest && number.is_some() && !id.is_some_and(|id| ids.contains(id))
            });
            if !same || left_out {
                continue;
            }
            // Those with no number are listed because the file says so.
            let more = headings.iter().any(|(level, ..)| *level > deepest);
            self.depth = (deepest > 3 || deepest < 3 && more).then_some(deepest);
            self.contents = Some(std::ptr::from_ref(*list));
            self.listed = ids;
            return;
        }
    }

    /// Collects what links lead to. Those of lists that LaTeX makes are its
    /// own.
    fn point(&mut self, el: &'a HtmlElement, works: bool) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            let role = attr(e, "role");
            if works && role == Some("doc-bibliography")
                || role == Some("doc-toc") && self.list(e).is_some()
            {
                continue;
            }
            let id = attr(e, "href").and_then(|h| h.strip_prefix('#'));
            self.pointed.extend(id);
            self.point(e, works);
        }
    }

    /// Which list `el` is, when LaTeX can make it.
    pub(crate) fn list(&self, el: &HtmlElement) -> Option<List> {
        if self.contents == Some(std::ptr::from_ref(el)) {
            return Some(List::Contents);
        }
        let name = self.numbers.all_with_one_name(&entries(el))?;
        self.float(name).map(|float| List::Of(float.into()))
    }

    /// The float that holds captions with this name.
    pub(crate) fn float(&self, name: &str) -> Option<&str> {
        let found = self.floats.iter().find(|(n, _)| n == name);
        found.map(|(_, float)| float.as_str())
    }

    /// The names of captions that LaTeX's own floats would not give them in
    /// English.
    pub(crate) fn names(&self) -> impl Iterator<Item = (&str, &str)> {
        self.all().filter(|(float, name)| match *float {
            "figure" => *name != "Figure",
            "table" => *name != "Table",
            _ => false,
        })
    }

    /// The floats that LaTeX does not have, with the names of their captions.
    pub(crate) fn made(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.all()).filter(|(float, _)| !matches!(*float, "figure" | "table"))
    }

    fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.floats.iter()).map(|(name, float)| (float.as_str(), trimmed(name)))
    }

    /// Whether the heading with this id is in the contents.
    pub(crate) fn is_listed(&self, id: Option<&str>) -> bool {
        id.is_some_and(|id| self.listed.contains(id))
    }

    pub(crate) fn has_contents(&self) -> bool {
        self.contents.is_some()
    }

    /// The label for the thing with this id, if anything points to it.
    pub(crate) fn label(&self, id: &str) -> Option<String> {
        let label = self.name(id);
        (!label.is_empty() && self.pointed.contains(id)).then_some(label)
    }

    /// What the thing with this id is called.
    pub(crate) fn name(&self, id: &str) -> String {
        self.labels.get(id).cloned().unwrap_or_else(|| label(id))
    }

    /// `words` of a link to `id`, with the number in them as LaTeX counts it.
    pub(crate) fn reference(&self, id: &str, words: &str) -> Option<String> {
        let at = self.numbers.number_in(id, words)?;
        if let Some(name) = self.numbers.name_of(id) {
            self.float(name)?;
        }
        Some(format!(
            "{}\\ref{{{}}}",
            escape(&words[..at]),
            self.name(id)
        ))
    }

    /// What goes before a heading that is counted in the way `way`: how
    /// LaTeX is to number from here on.
    pub(crate) fn turn_to(&mut self, way: usize) -> String {
        let mut out = String::new();
        if way + 1 == self.way {
            return out;
        }
        let first = self.way == 0;
        self.way = way + 1;
        let Some(pattern) = self.numbers.patterns().get(way) else {
            return out;
        };
        let wanted = shown(pattern);
        if !first && wanted[0] == "\\Alph{section}" {
            out.push_str("\\appendix\n");
            self.shown[0] = wanted[0].clone();
        } else if !first {
            out.push_str("\\setcounter{section}{0}\n");
        }
        for (n, (now, wanted)) in self.shown.iter_mut().zip(wanted).enumerate() {
            if *now != wanted {
                let _ = writeln!(out, "\\renewcommand{{\\the{}}}{{{wanted}}}", HEADINGS[n]);
                *now = wanted;
            }
        }
        out
    }
}

/// The ids in items that LaTeX does not count: those past z, and those more
/// than four lists deep.
fn uncounted<'a>(el: &'a HtmlElement, past: bool, deep: usize, out: &mut Vec<&'a str>) {
    if past {
        out.extend(attr(el, "id"));
    }
    let list = tag(el) == "ol";
    let deep = deep + usize::from(list);
    let letters = list && matches!(Form::of(el).kind, 'a' | 'A');
    let mut counter = Counter::of(el);
    for child in &el.children {
        if let HtmlNode::Element(child) = child {
            if list && tag(child) == "li" {
                counter.count(child);
            }
            let past = past || deep > 4 || (letters && counter.last() > 26);
            uncounted(child, past, deep, out);
        }
    }
}

/// The name of a caption without the space after it.
fn trimmed(name: &str) -> &str {
    name.trim_end_matches([' ', '\u{a0}'])
}

/// The letters of `name` that a command can have.
fn plain_name(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphabetic);
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

/// How an article shows the number of a heading `n` levels down.
fn usual(n: usize) -> String {
    match n {
        0 => "\\arabic{section}".into(),
        _ => format!("\\the{}.\\arabic{{{}}}", HEADINGS[n - 1], HEADINGS[n]),
    }
}

/// How LaTeX shows the numbers of `pattern`, for each level of heading.
fn shown(pattern: &typst::model::NumberingPattern) -> Vec<String> {
    let mut before = String::new();
    let levels = in_word(pattern, LEVELS).unwrap_or_default();
    let mut out = Vec::new();
    for (n, (format, text)) in levels.iter().enumerate() {
        let count = match *format {
            "lowerLetter" => "alph",
            "upperLetter" => "Alph",
            "lowerRoman" => "roman",
            "upperRoman" => "Roman",
            _ => "arabic",
        };
        // Words for this level: those of the last one, what stands between
        // and its own number.
        let text = text.strip_suffix(pattern.suffix.as_str()).unwrap_or(text);
        let between = text.strip_prefix(before.as_str()).unwrap_or(text);
        let between = between.trim_end_matches(|c: char| c.is_ascii_digit());
        let between = between.strip_suffix('%').unwrap_or(between);
        let above = match n {
            0 => String::new(),
            _ => format!("\\the{}", HEADINGS[n - 1]),
        };
        out.push(format!(
            "{above}{}\\{count}{{{}}}",
            escape(between),
            HEADINGS[n]
        ));
        before = text.to_owned();
    }
    out
}

/// The labels in the document, by the ids that things with them have on a
/// web page. Typst's ids have no colons, which labels often do.
fn labels(document: &HtmlDocument) -> HashMap<String, String> {
    let introspector = document.introspector();
    let kinds = [HeadingElem::ELEM, FigureElem::ELEM, EquationElem::ELEM];
    let any = Selector::Or(kinds.iter().map(|k| k.select()).collect());
    let mut out = HashMap::new();
    let mut taken = HashSet::new();
    for el in introspector.query(&any) {
        let id = el.location().and_then(|at| introspector.anchor(at));
        if let (Some(id), Some(own)) = (id, el.label()) {
            // A label in letters that LaTeX's have not, or in another's.
            let mut own = label(own.resolve().as_str());
            if own.is_empty() {
                own.push_str("label");
            }
            let mut name = own.clone();
            for n in 2.. {
                if taken.insert(name.clone()) {
                    break;
                }
                name = format!("{own}-{n}");
            }
            out.insert(id.to_string(), name);
        }
    }
    out
}

/// What stands in the document, in order.
#[derive(Default)]
struct Seen<'a> {
    /// Each caption, with whether its figure is a table.
    captions: Vec<(&'a HtmlElement, bool)>,
    /// The id and number of each numbered equation.
    equations: Vec<(Option<&'a str>, &'a str)>,
    lists: Vec<&'a HtmlElement>,
}

impl<'a> Seen<'a> {
    fn look(&mut self, el: &'a HtmlElement, figure: Option<&'a HtmlElement>) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            let mut figure = figure;
            match tag(e).as_str() {
                "figure" => figure = Some(e),
                "figcaption" => self
                    .captions
                    .push((e, figure.is_some_and(|f| contains(f, "table")))),
                "math" => {
                    let number = equation_numbers::of(e);
                    self.equations.extend(number.map(|n| (attr(e, "id"), n)));
                }
                _ if attr(e, "role") == Some("doc-toc") => self.lists.push(e),
                _ => {}
            }
            self.look(e, figure);
        }
    }

    /// The names of the captions that are counted, each with the float that
    /// suits it.
    fn floats(&self, numbers: &Numbers) -> Vec<(String, &'static str)> {
        let mut out = Vec::new();
        for (caption, table) in &self.captions {
            let Some((name, ..)) = numbers.caption(caption) else {
                continue;
            };
            let float = match trimmed(&name) {
                "Figure" => "figure",
                "Table" => "table",
                _ if *table => "table",
                _ => "figure",
            };
            out.push((name, float));
        }
        // LaTeX's own names have the first choice.
        out.sort_by_key(|(name, _)| !(name.starts_with("Figure") || name.starts_with("Table")));
        out
    }
}
