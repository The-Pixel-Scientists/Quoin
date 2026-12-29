// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a tab in a Word document is there for: space, a line to write on
//! (#423), or words at the right of the line (#424). Word says where tabs
//! stop, and not which stop one of them gets to, as that goes by how wide the
//! words are. So the words are measured roughly here.

use std::collections::HashMap;

use roxmltree::{Node, NodeId};

use super::Word;
use crate::xml::{attr, child, elements};

/// About how wide a letter is, in twentieths of a point. Low on purpose: a
/// line taken for too long goes past its stop.
const LETTER: i64 = 90;
/// How wide the text of a page is where the file does not say.
const TEXT: i64 = 9026;
/// The room between two columns, where Word leaves it as it comes.
const BETWEEN: i64 = 708;
/// The room at both sides of a cell.
const CELL: i64 = 216;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tab {
    Space,
    /// A line up to where it stops.
    Line,
    /// It puts what follows at the right, or in the middle where another
    /// puts words at the right after that.
    Gap,
    /// The same, with dots up to them (#485).
    Dots,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Left,
    Middle,
    Right,
}

/// Where tabs stop.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stop {
    at: i64,
    side: Side,
    line: bool,
    dots: bool,
    /// It takes away the one that the style has there.
    clear: bool,
}

impl Stop {
    /// Whether it only has words start there.
    pub(super) fn is_plain(&self) -> bool {
        self.side == Side::Left && !self.line && !self.dots
    }

    /// How far across it is, in twentieths of a point.
    pub(super) fn across(&self) -> i64 {
        self.at
    }
}

/// Whether dots go up to the tab stop `n`.
fn has_dots(n: Node) -> bool {
    matches!(attr(n, "leader"), Some("dot" | "middleDot"))
}

/// The stops in the settings of a paragraph or of a style.
pub(super) fn stops(settings: Option<Node>) -> Vec<Stop> {
    let tabs = settings.and_then(|p| child(p, "tabs"));
    let read = |s: Node| {
        let val = attr(s, "val");
        Some(Stop {
            at: attr(s, "pos")?.parse().ok()?,
            side: match val {
                Some("right" | "end" | "decimal") => Side::Right,
                Some("center") => Side::Middle,
                _ => Side::Left,
            },
            line: matches!(attr(s, "leader"), Some("underscore" | "heavy")),
            dots: has_dots(s),
            clear: val == Some("clear"),
        })
    };
    tabs.into_iter()
        .flat_map(elements)
        .filter_map(read)
        .collect()
}

/// The narrowest text of the pages in `body`.
pub(super) fn text_width(body: Node) -> i64 {
    let sections = body
        .descendants()
        .filter(|n| n.tag_name().name() == "sectPr");
    let wide = sections.filter_map(|s| {
        let get = |name: &str, a: &str| attr(child(s, name)?, a)?.parse::<i64>().ok();
        let sides = get("pgMar", "left").unwrap_or(0) + get("pgMar", "right").unwrap_or(0);
        Some(get("pgSz", "w")? - sides)
    });
    wide.filter(|w| *w > 0).min().unwrap_or(TEXT)
}

fn is(n: Node, name: &str) -> bool {
    n.tag_name().name() == name
}

impl Word<'_> {
    /// What the tab `n` is there for.
    pub(super) fn tab(&mut self, n: Node) -> Tab {
        if is(n, "ptab") {
            return match attr(n, "alignment") {
                Some("right" | "center") if has_dots(n) => Tab::Dots,
                Some("right" | "center") => Tab::Gap,
                _ => Tab::Space,
            };
        }
        let Some(paragraph) = n.ancestors().find(|a| is(*a, "p")) else {
            return Tab::Space;
        };
        // All of a paragraph are read at once, as there may be very many.
        if self.tabs.0 != Some(paragraph.id()) {
            self.tabs = (Some(paragraph.id()), self.tabs_in(paragraph));
        }
        self.tabs.1.get(&n.id()).copied().unwrap_or(Tab::Space)
    }

    /// The tabs in `paragraph` that are there for more than space.
    pub(super) fn tabs_in(&self, paragraph: Node) -> HashMap<NodeId, Tab> {
        let mut out = HashMap::new();
        let stops = self.stops_of(paragraph);
        if stops.iter().all(|s| s.side == Side::Left && !s.line) {
            return out;
        }
        let cell = paragraph.ancestors().find(|a| is(*a, "tc")).and_then(|c| {
            let wide = child(child(c, "tcPr")?, "tcW")?;
            let wide = attr(wide, "w").filter(|_| attr(wide, "type") == Some("dxa"))?;
            Some(wide.parse::<i64>().ok()? - CELL)
        });
        let columns = i64::try_from(self.columns).unwrap_or(1).max(1);
        let column = (self.text_width - (columns - 1) * BETWEEN) / columns;
        let width = cell.unwrap_or(column);
        let at_side = |s: &Stop| s.side == Side::Right && s.at * 20 >= width * 17;
        let halfway = |s: &Stop| (width * 4..width * 6).contains(&(s.at * 10));
        // Sums in a row under another end at the same place, which the side
        // is as well.
        let sums = |s: &Stop| s.side == Side::Right && s.at * 2 > width;
        let mut end_line = |line: &mut Vec<(NodeId, Stop)>| {
            let last = line.last().is_some_and(|(_, s)| at_side(s));
            let sum = line.last().filter(|(_, s)| sums(s)).map(|(id, _)| *id);
            for (id, stop) in line.drain(..) {
                if stop.line {
                    out.insert(id, Tab::Line);
                } else if at_side(&stop)
                    || sum == Some(id)
                    || last && halfway(&stop) && stop.side == Side::Middle
                {
                    out.insert(id, if stop.dots { Tab::Dots } else { Tab::Gap });
                }
            }
        };
        let (mut far, mut line) = (0, Vec::new());
        for d in paragraph.descendants() {
            match d.tag_name().name() {
                "br" | "cr" => {
                    far = 0;
                    end_line(&mut line);
                }
                "t" => {
                    let letters = d.text().unwrap_or_default().chars().count();
                    far += i64::try_from(letters).unwrap_or_default() * LETTER;
                }
                "tab" if d.parent().is_some_and(|p| is(p, "r")) => {
                    let stop = stops.iter().find(|s| s.at > far).or(stops.last());
                    if let Some(stop) = stop {
                        far = far.max(stop.at);
                        line.push((d.id(), *stop));
                    }
                }
                _ => {}
            }
        }
        end_line(&mut line);
        out
    }

    /// The stops of a paragraph and of its style, from the left.
    pub(super) fn stops_of(&self, paragraph: Node) -> Vec<Stop> {
        let settings = child(paragraph, "pPr");
        let style = settings.and_then(|p| child(p, "pStyle"));
        let style = style
            .and_then(|s| attr(s, "val"))
            .or(self.styles.normal.as_deref());
        let mut out: Vec<Stop> = Vec::new();
        let chain = style.map_or(Vec::new(), |s| self.styles.chain(s));
        let own = stops(settings);
        let all = chain.iter().rev().flat_map(|s| &s.stops).chain(&own);
        for stop in all {
            out.retain(|s| s.at != stop.at);
            out.extend((!stop.clear).then_some(*stop));
        }
        out.sort_by_key(|s| s.at);
        out
    }
}
