// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a template lies on the pages of a Word document (issue #556). Word
//! lays the pages out itself, so what stands next to what, and where a line
//! goes across, is said by the `word` part of the template, with the helpers
//! of its `kit.typ`. This reads what those leave in the HTML.

use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, tag};
use crate::laid_out;
use crate::look::Look;

const ROW: &str = "quoin-row";
const UNDER: &str = "quoin-under";

/// A line, as thick as it says in points, in a colour of six digits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) thick: f64,
    pub(crate) colour: String,
}

impl Stroke {
    fn read(said: &str) -> Option<Self> {
        let (thick, colour) = said.split_once(' ')?;
        let thick: f64 = thick.parse().ok()?;
        Some(Self {
            thick: (thick.is_finite() && thick > 0.0).then_some(thick)?,
            colour: digits(colour)?,
        })
    }

    /// As the `side` of a border in Word, `away` points from the words.
    pub(crate) fn border(&self, side: &str, away: usize) -> String {
        let eighths = (self.thick * 8.0).round().clamp(2.0, 96.0);
        format!(
            "<w:{side} w:val=\"single\" w:sz=\"{eighths}\" w:space=\"{away}\" w:color=\"{}\"/>",
            self.colour
        )
    }
}

fn digits(said: &str) -> Option<String> {
    let six = said.strip_prefix('#')?.get(..6)?;
    let known = six.bytes().all(|b| b.is_ascii_hexdigit());
    known.then(|| six.to_ascii_uppercase())
}

/// One of the parts that stand next to each other.
pub(crate) struct Cell<'a> {
    pub(crate) inside: &'a HtmlElement,
    /// How much of the width they all have, of 1.
    pub(crate) share: f64,
    pub(crate) fill: Option<String>,
    /// A line over it, and one all round.
    pub(crate) top: Option<Stroke>,
    pub(crate) frame: Option<Stroke>,
    /// Where in the row it is, in Word's word for it.
    pub(crate) down: Option<&'static str>,
}

impl Cell<'_> {
    /// Whether it has edges of its own, which its words keep away from.
    pub(crate) fn is_panel(&self) -> bool {
        self.fill.is_some() || self.frame.is_some()
    }
}

/// Parts of a template that stand next to each other.
pub(crate) struct Row<'a> {
    pub(crate) cells: Vec<Cell<'a>>,
    /// The room between two of them, in points.
    pub(crate) gutter: f64,
    /// Whether it is as high as the text of the page.
    pub(crate) whole_page: bool,
}

/// Whether `el` is such a row, or a part of one.
pub(crate) fn is(el: &HtmlElement) -> bool {
    attr(el, "class") == Some(ROW)
}

pub(crate) fn of(el: &HtmlElement) -> Option<Row<'_>> {
    if !is(el) {
        return None;
    }
    let shares = attr(el, "data-shares")?.split(' ');
    let shares: Vec<f64> = shares.filter_map(|s| s.parse().ok()).collect();
    let all: f64 = shares.iter().sum();
    let parts = parts(el);
    if parts.is_empty()
        || shares.len() != parts.len()
        || !shares.iter().all(|s| s.is_finite() && *s > 0.0)
    {
        return None;
    }
    let cell = |(inside, share): (_, f64)| {
        let line = |name| Stroke::read(attr(inside, name)?);
        Cell {
            inside,
            share: share / all,
            fill: attr(inside, "data-fill").and_then(digits),
            top: line("data-top"),
            frame: line("data-frame"),
            down: match attr(inside, "data-down") {
                Some("horizon") => Some("center"),
                Some("bottom") => Some("bottom"),
                _ => None,
            },
        }
    };
    Some(Row {
        cells: parts.into_iter().zip(shares).map(cell).collect(),
        gutter: attr(el, "data-gutter")
            .and_then(|g| g.parse().ok())
            .map_or(0.0, |g: f64| g.clamp(0.0, 1000.0)),
        whole_page: attr(el, "data-high") == Some("page"),
    })
}

fn parts(el: &HtmlElement) -> Vec<&HtmlElement> {
    let elements = el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    });
    elements.collect()
}

/// How the line that `el` draws across the text looks, where the template
/// says.
pub(crate) fn line(el: &HtmlElement) -> Option<Stroke> {
    Stroke::read(attr(el, "data-line")?)
}

/// What the headings of `document` have that its template gave all of them: a
/// line under the main ones, and the side that those of each level are on.
/// Word's own styles have it then, so that a new heading does too.
pub(crate) fn settle_headings(document: &HtmlDocument, look: &mut Look) {
    let mut found = Headings::default();
    found.inside(document.root(), None, None);
    if let Some(Some(line)) = found.ruled.first()
        && found.ruled.iter().all(|r| r.as_ref() == Some(line))
    {
        look.ruled = true;
        look.ruled_as = Some(line.border("bottom", 4));
    }
    for (level, sides) in (1..).zip(found.sides) {
        if let Some(Some(side)) = sides.first()
            && sides.iter().all(|s| *s == Some(side))
        {
            let sides = &mut look.heading_sides;
            sides.entry(level).or_insert_with(|| (*side).to_owned());
        }
    }
}

#[derive(Default)]
struct Headings {
    /// The line under each main one.
    ruled: Vec<Option<Stroke>>,
    /// By level, for each heading.
    sides: [Vec<Option<&'static str>>; 5],
}

impl Headings {
    fn inside(&mut self, el: &HtmlElement, side: Option<&'static str>, ruled: Option<&Stroke>) {
        // One in a part of the front matter is not like the rest.
        if is(el) {
            return;
        }
        if let [b'h', level @ b'2'..=b'6'] = tag(el).as_bytes() {
            self.sides[usize::from(level - b'2')].push(side);
            if *level == b'2' {
                self.ruled.push(ruled.cloned());
            }
            return;
        }
        let side = laid_out::side(el).or(side);
        let own = line(el).filter(|_| attr(el, "class") == Some(UNDER));
        let ruled = own.as_ref().or(ruled);
        for child in parts(el) {
            self.inside(child, side, ruled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Stroke;

    #[test]
    fn a_line_is_said_in_points_and_a_colour() {
        let line = Stroke::read("1.2 #1f6f8bff").unwrap();
        assert_eq!(
            line.border("top", 4),
            "<w:top w:val=\"single\" w:sz=\"10\" w:space=\"4\" w:color=\"1F6F8B\"/>"
        );
        for wrong in ["", "1.2", "0 #1f6f8b", "1 red", "NaN #1f6f8b", "1 #1f6"] {
            assert_eq!(Stroke::read(wrong), None, "{wrong}");
        }
    }
}
