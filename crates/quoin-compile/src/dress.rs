// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a template dresses a document (issue #356), for Word and LaTeX. What
//! the letters look like is read off the pages, so it is right however the
//! template came to it. The margins, columns and lines are in its `look.toml`.

use std::collections::HashMap;

use typst::World;
use typst::foundations::StyleChain;
use typst::introspection::{Location, Tag};
use typst::layout::{Frame, FrameItem, Paper};
use typst::model::{FigureCaption, HeadingElem, TitleElem};
use typst::syntax::{RootedPath, VirtualPath, VirtualRoot};
use typst::text::{FontStyle, TextItem};
use typst::visualize::Paint;
use typst_layout::PagedDocument;

/// What letters are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Words,
    Title,
    /// From 1.
    Heading(usize),
    Caption,
}

/// How the letters of one part look.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Letters {
    pub(crate) font: String,
    /// In points.
    pub(crate) size: f64,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) colour: Option<Colour>,
    /// Too light to read off the dark ground they stand on.
    pub(crate) light: bool,
}

impl Letters {
    /// How `text` looks.
    pub(crate) fn of(text: &TextItem) -> Self {
        let info = text.font.font().info();
        let (colour, light) = match &text.fill {
            Paint::Solid(colour) => {
                let [r, g, b, _] = colour.to_vec4_u8();
                (Colour::of([r, g, b]), !Colour::stands_out([r, g, b]))
            }
            _ => (None, false),
        };
        Self {
            font: info.family.clone(),
            size: (text.size.to_pt() * 100.0).round() / 100.0,
            bold: info.variant.weight.to_number() >= 600,
            italic: info.variant.style != FontStyle::Normal,
            colour,
            light,
        }
    }
}

/// A colour that can be read on white paper, and is not all but black.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Colour([u8; 3]);

impl Colour {
    /// Whether words in `rgb` can be read on white paper.
    fn stands_out(rgb: [u8; 3]) -> bool {
        let light = rgb.map(|c| {
            let c = f64::from(c) / 255.0;
            match c <= 0.04045 {
                true => c / 12.92,
                false => ((c + 0.055) / 1.055).powf(2.4),
            }
        });
        let light = 0.2126 * light[0] + 0.7152 * light[1] + 0.0722 * light[2];
        1.05 / (light + 0.05) >= 3.0
    }

    fn of(rgb: [u8; 3]) -> Option<Self> {
        // Words left to the colour of the page go light where the page is
        // dark, as Word can have it.
        let black = rgb.iter().all(|c| *c <= 0x33);
        (Self::stands_out(rgb) && !black).then_some(Self(rgb))
    }

    /// As in `#1d4e89`.
    fn read(text: &str) -> Option<[u8; 3]> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
        let n = u32::from_str_radix(digits, 16).ok()?;
        let [_, r, g, b] = n.to_be_bytes();
        Some([r, g, b])
    }

    /// Its six digits.
    pub(crate) fn digits(self) -> String {
        let [r, g, b] = self.0;
        format!("{r:02X}{g:02X}{b:02X}")
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Dress {
    letters: HashMap<Part, Letters>,
    pub(crate) sheet: Option<Sheet>,
}

/// What a template's `look.toml` says of the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sheet {
    /// As Typst calls it.
    pub(crate) paper: String,
    /// Top, right, bottom and left, in millimetres.
    pub(crate) margins: [f64; 4],
    pub(crate) columns: usize,
    /// Between two columns, in millimetres.
    pub(crate) gutter: f64,
    pub(crate) numbers: bool,
    /// Between two lines, in ems.
    pub(crate) leading: Option<f64>,
    /// Between two paragraphs, more than between two lines, in points.
    pub(crate) spacing: Option<f64>,
    pub(crate) justify: bool,
    pub(crate) accent: Option<Colour>,
    /// The six digits of the lines in a table: over it, and in it.
    pub(crate) lines: Option<[String; 2]>,
    /// Whether what comes before the writing stands above the columns.
    pub(crate) above: bool,
    /// How much smaller everything is where neither Word nor LaTeX has
    /// paper that large, such as a poster's.
    pub(crate) by: f64,
}

/// The template's folder, in a document made by Quoin.
const FOLDER: &str = "template";

/// The longest side of paper that Word has, and the shorter side of the
/// paper that takes the place of any longer, in millimetres.
const MOST: f64 = 558.8;
const A4: f64 = 210.0;

/// The file `name` of the template that `world`'s document was made with.
pub(crate) fn file(world: &dyn World, name: &str) -> Option<String> {
    let main = world.source(world.main()).ok()?;
    if !main.text().contains("#import \"template/lib.typ\"") {
        return None;
    }
    let path = VirtualPath::new(format!("{FOLDER}/{name}")).ok()?;
    let id = RootedPath::new(VirtualRoot::Project, path).intern();
    let bytes = world.file(id).ok()?;
    String::from_utf8(bytes.to_vec()).ok()
}

impl Sheet {
    fn of(world: &dyn World) -> Option<Self> {
        let library = file(world, "lib.typ")?;
        let above = library.contains("scope: \"parent\"");
        Self::read(&file(world, "look.toml")?, above)
    }

    fn read(look: &str, above: bool) -> Option<Self> {
        let look: toml::Table = look.parse().ok()?;
        let at = |table: &str, name: &str| look.get(table)?.get(name);
        let number = |table: &str, name: &str| {
            let value = at(table, name)?;
            let n = value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))?;
            (n.is_finite() && (0.0..=500.0).contains(&n)).then_some(n)
        };
        let margin = |name: &str| number("page", name);
        let colour = |name: &str| Colour::read(at("colours", name)?.as_str()?);
        let digits = |name: &str| Some(Colour(colour(name)?).digits());
        let truth = |table: &str, name: &str| at(table, name).and_then(toml::Value::as_bool);
        let paper = at("page", "paper")?.as_str()?;
        let size = paper.parse::<Paper>().ok();
        let size = size.map(|p| (p.width().to_mm(), p.height().to_mm()));
        let by = size.map_or(1.0, |(w, h)| match w.max(h) > MOST {
            true => A4 / w.min(h),
            false => 1.0,
        });
        Some(Self {
            paper: if by < 1.0 { "a4" } else { paper }.to_owned(),
            margins: [
                margin("top")? * by,
                margin("right")? * by,
                margin("bottom")? * by,
                margin("left")? * by,
            ],
            columns: number("page", "columns").map_or(1, |n| (n as usize).clamp(1, 6)),
            gutter: number("grid", "gutter").unwrap_or(6.0) * by,
            numbers: truth("page", "numbers").unwrap_or(true),
            leading: number("fonts", "leading"),
            spacing: number("fonts", "spacing"),
            justify: truth("fonts", "justify").unwrap_or(false),
            accent: colour("accent").and_then(Colour::of),
            lines: digits("headings").zip(digits("rule")).map(Into::into),
            above,
            by,
        })
    }

    /// The columns there are for words to stand above.
    pub(crate) fn has_above(&self) -> bool {
        self.above && self.columns > 1
    }
}

impl Dress {
    /// What `world`'s document wears, where a rule in its main file puts it
    /// all in a template's hands.
    pub(crate) fn of(world: &dyn World, drawn: Option<&PagedDocument>) -> Option<Self> {
        let main = world.source(world.main()).ok()?;
        let whole = |l: &str| l.starts_with("#show: ");
        if !main.text().lines().any(whole) {
            return None;
        }
        let sheet = Sheet::of(world);
        let mut letters = drawn.map(letters).unwrap_or_default();
        for look in letters.values_mut() {
            look.size *= sheet.as_ref().map_or(1.0, |s| s.by);
        }
        Some(Self { letters, sheet })
    }

    pub(crate) fn letters(&self, part: Part) -> Option<Letters> {
        let known = self.letters.get(&part).cloned();
        let Part::Heading(level) = part else {
            // A title in white on a dark ground is as a heading on paper.
            let heading = |mut l: Letters| {
                if l.light && part == Part::Title {
                    l.colour = self.letters(Part::Heading(1)).and_then(|h| h.colour);
                }
                l
            };
            return known.map(heading);
        };
        // One not in the document yet is a step from the nearest that is.
        known.or_else(|| {
            let near = |by: usize| {
                let above = level.checked_sub(by).filter(|l| *l > 0);
                let of = |l| self.letters.get(&Part::Heading(l));
                let step = 1.15_f64.powi(by as i32);
                let above = above.and_then(of).map(|l| (l, l.size / step));
                above.or_else(|| of(level + by).map(|l| (l, l.size * step)))
            };
            let (letters, size) = (1..6).find_map(near)?;
            let least = self.letters.get(&Part::Words).map_or(0.0, |w| w.size);
            Some(Letters {
                size: size.max(least),
                ..letters.clone()
            })
        })
    }
}

/// How each part looks on most of the pages it is on.
fn letters(document: &PagedDocument) -> HashMap<Part, Letters> {
    let mut seen = Seen::default();
    for page in document.pages() {
        seen.frame(&page.frame);
    }
    let mut most: HashMap<Part, (usize, Letters)> = HashMap::new();
    for (part, letters, count) in seen.looks {
        // Of two as common, the later is further into the writing.
        let known = most.get(&part).map_or(0, |(n, _)| *n);
        if count >= known {
            most.insert(part, (count, letters));
        }
    }
    most.into_iter().map(|(p, (_, l))| (p, l)).collect()
}

#[derive(Default)]
struct Seen {
    open: Vec<(Location, Part)>,
    /// How many letters, or headings, look so.
    looks: Vec<(Part, Letters, usize)>,
    /// The heading that was counted last.
    counted: Option<Location>,
}

impl Seen {
    fn frame(&mut self, frame: &Frame) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => self.frame(&group.frame),
                FrameItem::Tag(Tag::Start(content, _)) => {
                    let part = if content.is::<TitleElem>() {
                        Part::Title
                    } else if content.is::<FigureCaption>() {
                        Part::Caption
                    } else if let Some(heading) = content.to_packed::<HeadingElem>() {
                        Part::Heading(heading.resolve_level(StyleChain::default()).get())
                    } else {
                        continue;
                    };
                    self.open.extend(content.location().map(|at| (at, part)));
                }
                FrameItem::Tag(Tag::End(at, ..)) => self.open.retain(|(open, _)| open != at),
                FrameItem::Text(text) => self.text(text),
                _ => {}
            }
        }
    }

    fn text(&mut self, text: &TextItem) {
        let count = text.text.chars().filter(|c| c.is_alphabetic()).count();
        if count == 0 {
            return;
        }
        let (part, count) = match self.open.last() {
            None => (Part::Words, count),
            Some((at, _)) if self.counted == Some(*at) => return,
            // By its first words, and once.
            Some((at, part)) => {
                self.counted = Some(*at);
                (*part, 1)
            }
        };
        let look = Letters::of(text);
        let known = self
            .looks
            .iter_mut()
            .find(|(p, l, _)| *p == part && *l == look);
        match known {
            Some((_, _, n)) => *n += count,
            None => self.looks.push((part, look, count)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_one_that_reads_on_paper() {
        let colour = |text| Colour::read(text).and_then(Colour::of);
        assert_eq!(colour("#0b3c49").map(Colour::digits), Some("0B3C49".into()));
        // White on a dark panel, all but black, and not a colour.
        for text in ["#ffffff", "#ffd966", "#1f2328", "red", "#12"] {
            assert_eq!(colour(text), None, "{text}");
        }
    }

    #[test]
    fn a_heading_not_there_yet_is_a_step_from_the_next() {
        let look = |size| Letters {
            font: "Lato".into(),
            size,
            bold: true,
            italic: false,
            colour: None,
            light: false,
        };
        let letters = [(Part::Words, look(10.0)), (Part::Heading(2), look(11.5))];
        let dress = Dress {
            letters: letters.into_iter().collect(),
            sheet: None,
        };
        let size = |part| dress.letters(part).map(|l| (l.size * 10.0).round());
        assert_eq!(size(Part::Heading(1)), Some(132.0));
        assert_eq!(size(Part::Heading(2)), Some(115.0));
        assert_eq!(size(Part::Heading(3)), Some(100.0));
        // Never smaller than the words under it.
        assert_eq!(size(Part::Heading(5)), Some(100.0));
        assert_eq!(size(Part::Title), None);
    }

    #[test]
    fn a_look_that_is_not_whole_is_left_alone() {
        assert_eq!(Sheet::read("[page]\npaper = \"a4\"\ntop = 3\n", true), None);
        assert_eq!(Sheet::read("not toml", true), None);
        let page = "[page]\npaper = \"a4\"\ntop = 20\nright = 18.5\nbottom = 20\nleft = 18\n";
        let sheet = Sheet::read(&format!("{page}columns = 2\n"), true).unwrap();
        assert_eq!(sheet.margins, [20.0, 18.5, 20.0, 18.0]);
        assert!(sheet.has_above());
        assert_eq!(sheet.lines, None);
        // A poster comes out as A4, with everything on it as much smaller.
        let poster = Sheet::read(&page.replace("a4", "a1"), true).unwrap();
        assert_eq!(poster.paper, "a4");
        assert!((poster.margins[0] - 7.07).abs() < 0.01);
    }
}
