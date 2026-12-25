// SPDX-License-Identifier: AGPL-3.0-or-later
//! The coloured panels that a template stands words on (issue #408), such as
//! a report's summary. Typst leaves them out of its HTML, so they are read
//! off the pages: a slot is on one when all its words have the same colour
//! behind them. So is how most of its words look.

use std::collections::HashMap;

use quoin_source::Slot;
use typst::layout::{Abs, Frame, FrameItem, Point, Rect};
use typst::syntax::Span;
use typst::text::TextItem;
use typst::visualize::{Geometry, Paint};
use typst::{World, WorldExt};
use typst_layout::PagedDocument;

use crate::dress::Letters;

/// How light a panel is at least, of 1, for words as dark as the rest, and at
/// most for words in a light colour.
const LIGHT: f64 = 0.6;
const DARK: f64 = 0.45;
/// How much of a page a panel covers at most. More is the page's own colour.
const MOST: f64 = 0.7;
/// How many times as high as its words. Less is a highlight.
const LEAST: f64 = 1.7;

/// What some words stand on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Panel {
    page: usize,
    /// Where it is on that.
    area: Rect,
    /// Whether it covers more than half the width of the page, and so more
    /// than one column.
    pub(crate) wide: bool,
    /// The six digits of its colour.
    pub(crate) colour: String,
    /// Those of its words, where they are light.
    pub(crate) words: Option<String>,
}

impl Panel {
    /// Whether two slots stand on one panel.
    pub(crate) fn is(&self, other: &Self) -> bool {
        self.page == other.page && self.area == other.area && self.colour == other.colour
    }
}

/// How the words of a slot are drawn.
#[derive(Debug, Default)]
pub(crate) struct Drawn {
    /// What all of them stand on.
    pub(crate) panel: Option<Panel>,
    /// What they cover of the page they start on.
    covers: Option<(usize, Rect)>,
    /// How they look, and how many look so.
    looks: Vec<(Letters, usize)>,
}

impl Drawn {
    /// How most of the words look.
    pub(crate) fn letters(&self) -> Option<&Letters> {
        let most = self.looks.iter().max_by_key(|(_, n)| *n);
        most.map(|(letters, _)| letters)
    }
}

/// How much of the width of their panel each of `slots` has, of 1, where they
/// stand next to each other on one.
pub(crate) fn shares(slots: &[&Drawn]) -> Option<Vec<f64>> {
    let panel = slots.first()?.panel.as_ref()?;
    let covers: Option<Vec<Rect>> = slots.iter().map(|d| Some(d.covers?.1)).collect();
    let covers = covers?;
    let beside = covers
        .windows(2)
        .all(|w| w[0].max.x < w[1].min.x && w[0].min.y < w[1].max.y && w[1].min.y < w[0].max.y);
    if covers.len() < 2 || !beside {
        return None;
    }
    // The room before the first is there before each.
    let edge = covers[0].min.x - panel.area.min.x;
    let starts = covers.iter().map(|c| c.min.x - edge);
    let starts: Vec<Abs> = starts.chain([panel.area.max.x]).collect();
    let whole = panel.area.size().x;
    Some(starts.windows(2).map(|w| (w[1] - w[0]) / whole).collect())
}

/// How the words in each of `slots` are drawn, by the slot's name.
pub(crate) fn drawn(
    world: &dyn World,
    drawn: &PagedDocument,
    slots: &[Slot],
) -> HashMap<String, Drawn> {
    let mut seen = Seen {
        world,
        slots,
        page: 0,
        width: Abs::zero(),
        most: 0.0,
        panels: Vec::new(),
        found: HashMap::new(),
    };
    for (n, page) in drawn.pages().iter().enumerate() {
        seen.page = n;
        seen.width = page.frame.width();
        let size = page.frame.size();
        seen.most = size.x.to_pt() * size.y.to_pt() * MOST;
        seen.panels.clear();
        seen.frame(&page.frame, Point::zero());
    }
    seen.found
}

struct Seen<'a> {
    world: &'a dyn World,
    slots: &'a [Slot],
    page: usize,
    width: Abs,
    /// The area of the largest panel there can be on the page.
    most: f64,
    /// The rectangles on the page so far, the last on top.
    panels: Vec<(Rect, [u8; 3])>,
    found: HashMap<String, Drawn>,
}

impl Seen<'_> {
    fn frame(&mut self, frame: &Frame, from: Point) {
        for (at, item) in frame.items() {
            let at = from + *at;
            match item {
                // One that is turned or stretched is a decoration.
                FrameItem::Group(group) if group.transform.is_only_translate() => {
                    let moved = Point::new(group.transform.tx, group.transform.ty);
                    self.frame(&group.frame, at + moved);
                }
                FrameItem::Shape(shape, _) => {
                    // A line round a box is a shape with a colour too.
                    if let (Geometry::Rect(_), Some(Paint::Solid(colour))) =
                        (&shape.geometry, &shape.fill)
                    {
                        let area = shape.bbox(false);
                        let [r, g, b, _] = colour.to_vec4_u8();
                        let area = Rect::new(at + area.min, at + area.max);
                        self.panels.push((area, [r, g, b]));
                    }
                }
                FrameItem::Text(text) => self.text(at, text),
                _ => {}
            }
        }
    }

    fn text(&mut self, at: Point, text: &TextItem) {
        let Some(slot) = text.glyphs.iter().find_map(|g| self.slot(g.span.0)) else {
            return;
        };
        let name = slot.name.clone();
        // Half way up a small letter.
        let middle = at + Point::new(text.width() / 2.0, text.size * -0.25);
        let holds = |area: &Rect| {
            let (size, high) = (area.size(), text.size.to_pt() * LEAST);
            size.y.to_pt() > high
                && size.x.to_pt() * size.y.to_pt() < self.most
                && (area.min.x..=area.max.x).contains(&middle.x)
                && (area.min.y..=area.max.y).contains(&middle.y)
        };
        let panel = self.panels.iter().rev().find(|(area, _)| holds(area));
        let panel = panel.and_then(|(area, rgb)| {
            let words = match &text.fill {
                Paint::Solid(colour) => {
                    let [r, g, b, _] = colour.to_vec4_u8();
                    [r, g, b]
                }
                _ => return None,
            };
            Some(Panel {
                page: self.page,
                area: *area,
                wide: area.size().x > self.width / 2.0,
                colour: digits(*rgb),
                words: goes_with(*rgb, words)?.then(|| digits(words)),
            })
        });
        let new = !self.found.contains_key(&name);
        let known = self.found.entry(name).or_default();
        let same =
            |a: &Panel, b: &Panel| a.colour == b.colour && a.words.is_some() == b.words.is_some();
        let keeps = (known.panel.as_ref().zip(panel.as_ref())).is_some_and(|(a, b)| same(a, b));
        if new {
            known.panel = panel;
        } else if !keeps {
            known.panel = None;
        }
        let area = Rect::new(
            at - Point::with_y(text.size),
            at + Point::with_x(text.width()),
        );
        let (page, covers) = known.covers.get_or_insert((self.page, area));
        if *page == self.page {
            *covers = Rect::new(covers.min.min(area.min), covers.max.max(area.max));
        }
        let (letters, count) = (Letters::of(text), text.text.chars().count());
        match known.looks.iter_mut().find(|(l, _)| *l == letters) {
            Some((_, n)) => *n += count,
            None => known.looks.push((letters, count)),
        }
    }

    /// The slot that the words at `span` were written in.
    fn slot(&self, span: Span) -> Option<&Slot> {
        let main = self.world.main();
        let at = (span.id() == Some(main)).then(|| self.world.range(span))??;
        self.slots
            .iter()
            .find(|s| s.marker.is_some() && !s.main && s.content.contains(&at.start))
    }
}

fn digits([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Whether the colour of `words` has to go with them to be read on a panel in
/// `rgb`. `None` where that is no panel, as it is white like the paper, or
/// the two are too close.
fn goes_with(rgb: [u8; 3], words: [u8; 3]) -> Option<bool> {
    let light = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
        0.299 * r + 0.587 * g + 0.114 * b
    };
    let (under, over) = (light(rgb), light(words));
    if (LIGHT..0.995).contains(&under) && over < under {
        return Some(false);
    }
    (under <= DARK && over >= LIGHT).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::goes_with;

    #[test]
    fn words_on_a_dark_panel_keep_their_colour() {
        let (white, tint, navy, ink) = ([255; 3], [238, 242, 245], [18, 38, 58], [31; 3]);
        assert_eq!(goes_with(tint, ink), Some(false));
        assert_eq!(goes_with(navy, white), Some(true));
        // Paper, and words that nobody can read.
        assert_eq!(goes_with(white, ink), None);
        assert_eq!(goes_with(navy, ink), None);
    }
}
