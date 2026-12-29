// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pages that lie on their side in a Word document (issue #277) or a LaTeX
//! file, and the paper that a Word document is on.
//!
//! Typst's HTML writer, which both start from, leaves out what
//! `#set page(flipped: true)` says, and a set rule is nothing that a show
//! rule could catch. So for those files each of those gives way to a mark of
//! the same length, which keeps every other place in the source where it was.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Mutex;

use quoin_source::{Config, Document, NextPage, Restart};
use typst::foundations::{
    IntoValue, NativeElement, Recipe, Selector, Smart, Transformation, Value,
};
use typst::introspection::MetadataElem;
use typst::layout::{Abs, ColbreakElem, PagebreakElem, Paper as Known, Parity};
use typst::syntax::{FileId, Source, Span};
use typst::{Library, World};
use typst_html::{HtmlDocument, HtmlElem, HtmlElement, HtmlNode};
use typst_layout::PagedDocument;

use crate::dom::{attr, tag};
use crate::look::Look;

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

/// The class of what a page break leaves after which the pages count again
/// (issue #447), and in a file of its own. The page it goes on to, the first
/// number and how the numbers look come after it.
const COUNTS: [&str; 2] = ["q-count", "q-count-in"];

fn count_mark(next: NextPage, restart: &Restart, main: bool) -> String {
    let to = match next {
        NextPage::Any => "any",
        NextPage::Odd => "odd",
        NextPage::Even => "even",
    };
    let look = restart.look.as_deref().unwrap_or_default();
    format!(
        "#html.elem(\"div\",attrs:(class:\"{} {to} {} {}\"))",
        COUNTS[usize::from(!main)],
        restart.from,
        look.trim_matches('"')
    )
}

/// A page break after which the pages count again.
pub(crate) struct Count {
    pub(crate) next: NextPage,
    pub(crate) from: usize,
    /// How the numbers look from there on, where that changes.
    pub(crate) look: Option<String>,
    /// Whether it is in a file of its own, which changes the look of only
    /// its own pages.
    pub(crate) within: bool,
}

pub(crate) fn count(el: &HtmlElement) -> Option<Count> {
    let mut said = attr(el, "class")?.splitn(4, ' ');
    let name = said.next()?;
    let within = COUNTS.iter().position(|c| *c == name)? == 1;
    let next = match said.next()? {
        "odd" => NextPage::Odd,
        "even" => NextPage::Even,
        _ => NextPage::Any,
    };
    let from = said.next()?.parse().ok()?;
    let look = said.next().filter(|l| !l.is_empty());
    Some(Count {
        next,
        from,
        look: look.map(|l| format!("\"{l}\"")),
        within,
    })
}

/// Whether the pages of a file as it is read for a Word or LaTeX file count
/// from the start again somewhere.
pub(crate) fn counts_again(text: &str) -> bool {
    text.contains(&format!("(class:\"{} ", COUNTS[0]))
}

/// `text` with a mark for each rule that turns the pages, and for each page
/// break after which they count again.
fn marked(text: &str, main: bool) -> Option<String> {
    if !text.contains("flipped") && !text.contains("#counter(page).update(") {
        return None;
    }
    let doc = Document::open(text, Config::default());
    let turns = doc.turns(main).into_iter();
    let counts = doc.restarts().into_iter();
    let mut marks: Vec<_> = turns
        .map(|(range, side)| (range, mark(to(side, !main))))
        .chain(counts.map(|(range, next, restart)| (range, count_mark(next, &restart, main))))
        .collect();
    marks.sort_by_key(|(range, _)| range.start);
    if marks.is_empty() {
        return None;
    }
    let mut out = text.to_owned();
    for (range, mut mark) in marks.into_iter().rev() {
        // Made as long inside its brackets, since a semicolon may follow
        // them. Lines stay lines, for what tells them by their number.
        let more = range.len().checked_sub(mark.len())?;
        let lines = text[range.clone()].matches('\n').count().min(more);
        mark.insert_str(mark.len() - 1, &"\n".repeat(lines));
        mark.insert_str(mark.len() - 1, &" ".repeat(more - lines));
        out.replace_range(range, &mark);
    }
    if !main {
        out.push('\n');
        out.push_str(&self::mark(Turn::Back));
    }
    Some(out)
}

/// The document's files as they are read for a Word or LaTeX file.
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

/// The class of what a page break leaves in the HTML that Word and LaTeX
/// files are written from. Typst itself leaves nothing.
const PAGE_BREAKS: [(&str, NextPage); 3] = [
    ("quoin-page-break", NextPage::Any),
    ("quoin-page-break odd", NextPage::Odd),
    ("quoin-page-break even", NextPage::Even),
];

/// The same of a break to the next column (#458).
const COLUMN_BREAK: &str = "quoin-column-break";

/// Whether a break to the next column left this element.
pub(crate) fn is_column_break(el: &HtmlElement) -> bool {
    attr(el, "class").is_some_and(|c| c == COLUMN_BREAK)
}

/// Where a page break goes on to, for the element that one left.
pub(crate) fn page_break(el: &HtmlElement) -> Option<NextPage> {
    let class = attr(el, "class")?;
    let known = PAGE_BREAKS.iter().find(|(name, _)| *name == class);
    known.map(|(_, next)| *next)
}

/// Has what points to a heading that starts a page point to the heading, and
/// not to the break: Typst names the first thing that the heading leaves.
pub(crate) fn settle(document: &mut HtmlDocument) {
    name_what_follows(document.root_mut());
}

fn name_what_follows(el: &mut HtmlElement) {
    let mut name = None;
    let mut before = Vec::new();
    for (n, node) in el.children.make_mut().iter_mut().enumerate() {
        let HtmlNode::Element(child) = node else {
            continue;
        };
        if page_break(child).is_some() || count(child).is_some() {
            let id = attr(child, "id").map(str::to_owned);
            child.attrs.0.retain(|(k, _)| *k != typst_html::attr::id);
            name = id.or(name);
            continue;
        }
        if let Some(name) = name.take()
            && attr(child, "id").is_none()
        {
            child.attrs.push(typst_html::attr::id, name);
        }
        name_what_follows(child);
        // A list of contents whose title starts a page starts there itself.
        let first = child.children.iter().position(|c| match c {
            HtmlNode::Element(e) => page_break(e).is_some(),
            _ => false,
        });
        if let Some(at) = first.filter(|_| tag(child) == "nav") {
            before.push((n, child.children.remove(at)));
        }
    }
    for (n, page_break) in before.into_iter().rev() {
        el.children.insert(n, page_break);
    }
}

/// Adds a rule to `library` for each mark, and for page and column breaks.
pub(crate) fn keep(library: &mut Library) {
    let class = |name: &'static str| {
        let mark = HtmlElem::new(typst_html::tag::div);
        let mark = mark.with_attr(typst_html::attr::class, name);
        Transformation::Content(mark.pack())
    };
    for (name, next) in PAGE_BREAKS {
        let side = match next {
            NextPage::Any => None,
            NextPage::Odd => Some(Parity::Odd),
            NextPage::Even => Some(Parity::Even),
        };
        let to = PagebreakElem::ELEM.field_id("to");
        let fields = side.and_then(|s| Some([(to?, s.into_value())].into_iter().collect()));
        library.styles.push(Recipe::new(
            Some(Selector::Elem(PagebreakElem::ELEM, fields)),
            class(name),
            Span::detached(),
        ));
    }
    library.styles.push(Recipe::new(
        Some(Selector::Elem(ColbreakElem::ELEM, None)),
        class(COLUMN_BREAK),
        Span::detached(),
    ));
    let Some(value) = MetadataElem::ELEM.field_id("value") else {
        return;
    };
    for (name, _) in TURNS {
        let fields = [(value, Value::Str(name.into()))].into_iter().collect();
        library.styles.push(Recipe::new(
            Some(Selector::Elem(MetadataElem::ELEM, Some(fields))),
            class(name),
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

/// Has main headings start on a right-hand page in LaTeX.
pub(crate) const RIGHT_HAND: &str = "% Main headings start on a right-hand page.\n\\AddToHook{cmd/section/before}{\\cleardoublepage}\n";

/// Word's twentieths of a point.
fn twips(length: Abs) -> u32 {
    (length.to_pt() * 20.0).round() as u32
}

const A4: (u32, u32) = (11906, 16838);

/// Whether a page of this size is a known paper, turned.
fn on_its_side((w, h): (u32, u32)) -> bool {
    const PAPERS: [&str; 13] = [
        "a1",
        "a2",
        "a3",
        "a4",
        "a5",
        "a6",
        "iso-b3",
        "iso-b4",
        "iso-b5",
        "us-letter",
        "us-legal",
        "us-tabloid",
        "us-executive",
    ];
    let near = |a: u32, b: u32| a.abs_diff(b) < 20;
    let known = PAPERS.iter().filter_map(|name| name.parse::<Known>().ok());
    w > h
        && known
            .into_iter()
            .any(|p| near(twips(p.width()), h) && near(twips(p.height()), w))
}

/// What the pages were last turned to before anything is on them. An error
/// where something is, which ends the search.
fn first_turn(el: &HtmlElement) -> Result<Option<bool>, Option<bool>> {
    let mut last = None;
    for child in &el.children {
        let found = match child {
            HtmlNode::Text(text, _) if !text.trim().is_empty() => Err(None),
            HtmlNode::Frame(_) => Err(None),
            HtmlNode::Element(e) => match turn(e) {
                Some(Turn::To { side, .. }) => Ok(Some(side)),
                Some(Turn::Back) => {
                    last = None;
                    Ok(None)
                }
                None if ["head", "style", "script"].contains(&&tag(e)[..]) => Ok(None),
                None if ["img", "hr", "table", "svg"].contains(&&tag(e)[..]) => Err(None),
                None => first_turn(e),
            },
            _ => Ok(None),
        };
        match found {
            Ok(turned) => last = turned.or(last),
            Err(turned) => return Err(turned.or(last)),
        }
    }
    Ok(last)
}

/// The paper of a Word document and the space round its words, in
/// twentieths of a point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Paper {
    /// Across and down, as the first page has them.
    size: (u32, u32),
    /// Whether that is on its side.
    pub(crate) side: bool,
    /// Whether the pages are, by the document's own settings.
    pub(crate) usual: bool,
    /// Top, right, bottom and left.
    margins: [u32; 4],
    /// Whether left and right change sides on every other page, as those of an
    /// open book do (issue #445). On the first page the left is the inside.
    pub(crate) facing: bool,
    /// Whether main headings start on a page on the right.
    right_hand: bool,
    /// How many columns the text is in, and whether its lines are numbered.
    columns: usize,
    lines: bool,
    /// Between two columns, where a template says.
    gutter: Option<usize>,
    /// How far the header and the footer are from the edges of the paper,
    /// where a template says.
    pub(crate) edges: Option<[u32; 2]>,
    /// Whether the first page has no number, and later ones do.
    pub(crate) starts_bare: bool,
}

impl Paper {
    /// The paper of `world`'s document. What a template sets is only known
    /// from the pages as they were last drawn.
    pub(crate) fn of(
        world: &dyn World,
        html: &HtmlElement,
        drawn: Option<&PagedDocument>,
        look: &Look,
    ) -> Self {
        let source = world.source(world.main());
        let text = source.map_or(String::new(), |s| s.text().to_string());
        let document = Document::open(text, Config::default());
        let own = document.argument("page", "flipped").map(|f| f == "true");
        let pages = drawn.map_or(&[][..], |d| d.pages());
        let mut numbered = pages.iter().map(|p| p.numbering.is_some());
        let starts_bare = numbered.next() == Some(false) && numbered.any(|n| n);
        let drawn = pages.first().map(|p| {
            let size = p.frame.size();
            (twips(size.x), twips(size.y))
        });
        // A template may turn them all, which only shows on the page.
        let template = || drawn.is_some_and(on_its_side);
        let first = first_turn(html).unwrap_or_else(|turned| turned);
        let usual = own.unwrap_or_else(|| first.is_none() && template());
        let side = first.unwrap_or(usual);
        let turned = |(w, h): (u32, u32)| if side { (h, w) } else { (w, h) };
        let named = || {
            let paper: Known = document.doc_settings().paper?.parse().ok()?;
            let (w, h) = (twips(paper.width()), twips(paper.height()));
            Some(turned((w, h)))
        };
        // Word has no paper smaller or larger.
        let fits = |(w, h): &(u32, u32)| (144..=31680).contains(w) && (144..=31680).contains(h);
        let size = drawn.or_else(named).filter(fits).unwrap_or(turned(A4));
        let margin = document.argument("page", "margin");
        let facing = margin.is_some_and(|m| m.contains("inside:") || m.contains("outside:"));
        let margins = margin.and_then(|value| margins(value, size));
        let sheet = look.sheet();
        let mm = |n: f64| twips(Abs::mm(n));
        let margins = margins.or(sheet.map(|s| s.margins.map(|m| Smart::Custom(mm(m)))));
        let settings = document.doc_settings();
        Self {
            usual,
            facing,
            right_hand: settings.chapters.as_deref() == Some("right"),
            // Word has no more.
            columns: look.columns.clamp(1, 45),
            gutter: sheet.map(|s| mm(s.gutter) as usize),
            lines: settings.lines.is_some(),
            starts_bare,
            ..Self::new(size, side, margins.unwrap_or_default())
        }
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
            usual: side,
            margins,
            facing: false,
            right_hand: false,
            columns: 1,
            lines: false,
            gutter: None,
            edges: None,
            starts_bare: false,
        }
    }

    fn turned(&self, side: bool) -> (u32, u32) {
        let (w, h) = self.size;
        if side == self.side { (w, h) } else { (h, w) }
    }

    /// How large a page is, in points.
    pub(crate) fn points(&self, side: bool) -> [f64; 2] {
        let (w, h) = self.turned(side);
        [w, h].map(|n| f64::from(n) / 20.0)
    }

    /// The space over the words, in points.
    pub(crate) fn top(&self) -> f64 {
        f64::from(self.margins[0]) / 20.0
    }

    /// The same paper and margins for LaTeX.
    pub(crate) fn in_latex(&self) -> String {
        let size = self.turned(self.usual);
        let mm = |twips: u32| f64::from(twips) / 1440.0 * 25.4;
        let (short, long) = (size.0.min(size.1), size.0.max(size.1));
        let named = [
            ("a3paper", (16838, 23811)),
            ("a4paper", A4),
            ("a5paper", (8391, 11906)),
            ("letterpaper", (12240, 15840)),
            ("legalpaper", (12240, 20160)),
        ];
        let near = |a: u32, b: u32| a.abs_diff(b) < 20;
        let name = named
            .iter()
            .find(|(_, (w, h))| near(*w, short) && near(*h, long));
        let mut out = match name {
            Some((name, _)) if size.0 > size.1 => format!("{name},landscape"),
            Some((name, _)) => (*name).to_string(),
            None => format!(
                "paperwidth={:.0}mm,paperheight={:.0}mm",
                mm(size.0),
                mm(size.1)
            ),
        };
        let [top, right, bottom, left] = self.margins.map(mm);
        let _ = write!(
            out,
            ",top={top:.0}mm,right={right:.0}mm,bottom={bottom:.0}mm,left={left:.0}mm"
        );
        if self.columns > 1 {
            let between = self.column(self.usual)[1] as u32;
            let _ = write!(out, ",columnsep={:.0}mm", mm(between));
        }
        if self.facing || self.right_hand {
            out.push_str(",twoside");
        }
        let chapters = match self.right_hand {
            true => RIGHT_HAND,
            false => "",
        };
        format!("\\usepackage[{out}]{{geometry}}\n{chapters}")
    }

    /// Between the margins.
    pub(crate) fn text_width(&self, side: bool) -> usize {
        let [_, right, _, left] = self.margins;
        (self.turned(side).0 - left - right) as usize
    }

    /// Where the words start and end across the first page, in points.
    pub(crate) fn sides(&self) -> [f64; 2] {
        let [_, right, _, left] = self.margins;
        [left, self.size.0 - right].map(|n| f64::from(n) / 20.0)
    }

    /// How high the words of a page are.
    pub(crate) fn text_height(&self, side: bool) -> usize {
        let [top, _, bottom, _] = self.margins;
        self.turned(side).1.saturating_sub(top + bottom) as usize
    }

    /// Across one column, and between two of them.
    pub(crate) fn column(&self, side: bool) -> [usize; 2] {
        let all = self.text_width(side);
        // As much as Typst leaves.
        let between = match self.columns {
            1 => 0,
            // Word has the numbers of the lines between the columns.
            _ if self.lines => (all / 25).max(600),
            _ => self.gutter.filter(|g| *g < all / 6).unwrap_or(all / 25),
        };
        [(all - between * (self.columns - 1)) / self.columns, between]
    }

    /// The shorter side of the paper.
    pub(crate) fn shorter(&self) -> usize {
        self.size.0.min(self.size.1) as usize
    }

    /// The end of a section's settings, which may have a `single` column, with
    /// the `borders` of its pages.
    pub(crate) fn section(&self, side: bool, single: bool, borders: &str, numbers: &str) -> String {
        let (w, h) = self.turned(side);
        let [top, right, bottom, left] = self.margins;
        let across = if w > h { " w:orient=\"landscape\"" } else { "" };
        let mut out = format!("<w:pgSz w:w=\"{w}\" w:h=\"{h}\"{across}/>");
        let _ = write!(
            out,
            "<w:pgMar w:top=\"{top}\" w:right=\"{right}\" w:bottom=\"{bottom}\" w:left=\"{left}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>",
            self.edges.map_or((top / 2).min(708), |[header, _]| header),
            self.edges
                .map_or((bottom / 2).min(708), |[_, footer]| footer)
        );
        out.push_str(borders);
        if self.lines {
            out.push_str(
                "<w:lnNumType w:countBy=\"1\" w:distance=\"140\" w:restart=\"continuous\"/>",
            );
        }
        out.push_str(numbers);
        if self.columns > 1 && !single {
            let [_, between] = self.column(side);
            let _ = write!(
                out,
                "<w:cols w:num=\"{}\" w:space=\"{between}\"/>",
                self.columns
            );
        }
        out
    }
}

/// The four margins that `value` gives on paper of this `size`, where they are
/// lengths or shares of it: one for all of them, or some by name.
fn margins(value: &str, size: (u32, u32)) -> Option<[Smart<u32>; 4]> {
    let length = |text: &str, whole: u32| {
        let text = text.trim();
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let number: f64 = text[..text.len() - unit.len()].parse().ok()?;
        let one = match unit {
            "cm" => Abs::cm(1.0),
            "mm" => Abs::mm(1.0),
            "in" => Abs::inches(1.0),
            "pt" => Abs::pt(1.0),
            "%" => Abs::pt(f64::from(whole) / 2000.0),
            _ => return None,
        };
        Some(twips(one * number))
    };
    // Across the page, or down it.
    let of = |side: usize| if side % 2 == 1 { size.0 } else { size.1 };
    let all = [0, 1, 2, 3].map(|side| length(value, of(side)));
    if let [Some(top), Some(right), Some(bottom), Some(left)] = all {
        return Some([top, right, bottom, left].map(Smart::Custom));
    }
    let sides = value.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut out = [Smart::Auto; 4];
    let sides = sides.split(',').filter(|s| !s.trim().is_empty());
    let mut named: Vec<(&str, &str)> = sides
        .filter_map(|s| s.split_once(':'))
        .map(|(name, value)| (name.trim(), value))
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
            "right" | "outside" => &[1],
            "bottom" => &[2],
            "left" | "inside" => &[3],
            _ => return None,
        };
        for side in sides {
            out[*side] = length(value, of(*side)).map_or(Smart::Auto, Smart::Custom);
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
        assert_eq!(main.matches('\n').count(), text.matches('\n').count());
        assert!(main.contains("\n#metadata(\"q-side\"    )"), "{main}");
        assert!(main.contains("#metadata(\"q-up\"\n\n "), "{main}");
        let chapter = marked(text, false).unwrap();
        assert!(chapter.starts_with("One.\n\n#metadata(\"q-side-in\" )"));
        assert!(chapter.ends_with("\nThree.\n\n#metadata(\"q-back\")"));

        // A semicolon has to follow the bracket.
        let ended = marked("One.\n\n#set page(flipped: true);\n\nTwo.\n", true).unwrap();
        assert!(ended.contains(" );\n\nTwo."), "{ended}");

        // The whole document's own, and words.
        let whole = "#set page(flipped: true)\n\nA #emph[flipped] one.\n";
        assert_eq!(marked(whole, true), None);
        assert!(marked(whole, false).is_some());
    }

    #[test]
    fn margins_are_read_where_they_are_lengths() {
        let read = |value: &str| {
            let paper = Paper::new(A4, false, margins(value, A4).unwrap_or_default());
            paper.margins
        };
        assert_eq!(read("2.5cm"), [1417; 4]);
        assert_eq!(read("(x: 1in, y: 20mm)"), [1134, 1440, 1134, 1440]);
        assert_eq!(read("(top: 72pt, rest: 1cm)"), [1440, 567, 567, 567]);
        assert_eq!(read("(left: 1cm)"), [1440, 1440, 1440, 567]);
        // Those of the first page, which is on the right.
        assert_eq!(
            read("(inside: 3cm, outside: 2cm, y: 1in)"),
            [1440, 1134, 1440, 1701]
        );
        assert_eq!(
            read("(inside: 14%, outside: 10%, y: 10%)"),
            [1684, 1191, 1684, 1667]
        );
        for other in ["auto", "wide%", "(start: 1cm)", "wide", "30cm"] {
            assert_eq!(read(other), [1440; 4], "{other}");
        }
    }
}
