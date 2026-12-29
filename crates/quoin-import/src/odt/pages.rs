// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of an OpenDocument file, and what stands at the top and the foot
//! of each, as the sections of a Word file.

use std::collections::HashMap;

use super::body::{Body, Shared};
use super::look::{StyleNode, Styles, digits, in_twips, lines, part, points};
use super::write::{emu, twips};
use crate::xml::{attr, child, elements};

/// What the next paragraph starts.
pub(super) enum Break {
    Page,
    /// A section, which has said so.
    Section,
}

/// How the pages of one kind are, for Word's `sectPr`.
pub(super) struct Master {
    said: String,
    columns: usize,
    /// How its pages are numbered, where that is not 1, 2, 3.
    numbers: Option<&'static str>,
}

pub(super) type Masters<'a> = HashMap<&'a str, Master>;

/// The pages that the words go on, until others begin.
#[derive(Clone, Default)]
pub(super) struct Section<'a> {
    /// The kind of page, by its name.
    master: Option<&'a str>,
    /// How many columns, where a part of the text says so.
    columns: Option<usize>,
    /// It goes on in the page of the one before.
    goes_on: bool,
    /// The number of its first page.
    number: Option<u32>,
}

impl<'a> Section<'a> {
    /// The pages of the kind `master`.
    pub(super) fn of(master: Option<&'a str>) -> Self {
        Self {
            master,
            ..Self::default()
        }
    }

    pub(super) fn written(&self, masters: &Masters) -> String {
        let master = self.master.and_then(|m| masters.get(m));
        let columns = self.columns.or(master.map(|m| m.columns)).unwrap_or(1);
        let starts = if self.goes_on {
            "continuous"
        } else {
            "nextPage"
        };
        let number = self.number.map(|n| format!(" w:start=\"{n}\""));
        let format = master.and_then(|m| m.numbers);
        let format = format.map(|f| format!(" w:fmt=\"{f}\""));
        let numbers = match (&number, &format) {
            (None, None) => String::new(),
            _ => format!(
                "<w:pgNumType{}{}/>",
                format.unwrap_or_default(),
                number.unwrap_or_default()
            ),
        };
        format!(
            "<w:sectPr><w:type w:val=\"{starts}\"/>{}{}<w:cols w:num=\"{columns}\" w:space=\"708\"/></w:sectPr>",
            master.map_or("", |m| m.said.as_str()),
            numbers
        )
    }
}

impl<'a> Body<'a, '_> {
    /// Ends the pages so far where the paragraph or table style `name` starts
    /// others.
    pub(super) fn pages(&mut self, name: Option<&'a str>, out: &mut String) {
        if self.depth > 1 || self.section.is_none() {
            return;
        }
        let chain = self.styles.chain("paragraph", name);
        let table = self.styles.chain("table", name);
        let said = chain
            .iter()
            .chain(&table)
            .find_map(|s| attr(*s, "master-page-name"));
        let Some(master) = said.filter(|m| !m.is_empty()) else {
            return;
        };
        let numbers = chain.iter().filter_map(|s| part(*s, "paragraph"));
        let number = numbers.filter_map(|p| attr(p, "page-number")).next();
        let next = Section {
            master: Some(master),
            number: number.and_then(|n| n.parse().ok()),
            ..Section::default()
        };
        if out.is_empty() {
            self.section = Some(next);
            return;
        }
        self.end_section(next, out);
        self.breaks = Some(Break::Section);
    }

    fn end_section(&mut self, next: Section<'a>, out: &mut String) {
        if let Some(before) = self.section.replace(next) {
            let ends = before.written(&self.masters);
            *out += &format!("<w:p><w:pPr>{ends}</w:pPr></w:p>");
        }
    }

    /// Goes on in so many `columns`, and gives how many there were.
    pub(super) fn enter_columns(&mut self, columns: usize, out: &mut String) -> Option<usize> {
        let now = self.section.clone().filter(|_| self.depth <= 1)?;
        let master = now.master.and_then(|m| self.masters.get(m));
        let before = now.columns.or(master.map(|m| m.columns)).unwrap_or(1);
        let next = Section {
            columns: Some(columns),
            goes_on: true,
            number: None,
            ..now.clone()
        };
        if out.is_empty() {
            self.section = Some(Section {
                goes_on: false,
                number: now.number,
                ..next
            });
        } else if before != columns {
            self.end_section(next, out);
        }
        Some(before)
    }
}

/// Every kind of page in the file, with its headers and footers as parts of
/// the Word file. `made` are the styles that only those use.
pub(super) fn masters<'a>(
    all: Option<StyleNode<'a>>,
    styles: &Styles<'a>,
    made: &HashMap<(&'a str, &'a str), StyleNode<'a>>,
    shared: &mut Shared,
) -> (Masters<'a>, bool) {
    let mut both_sides = false;
    let pages: Vec<_> = all.into_iter().flat_map(elements).collect();
    let named = |name: &str| {
        pages
            .iter()
            .find(|p| attr(**p, "name") == Some(name))
            .copied()
    };
    let mut out = Masters::new();
    for page in pages
        .iter()
        .filter(|p| p.tag_name().name() == "master-page")
    {
        let Some(name) = attr(*page, "name") else {
            continue;
        };
        let next = attr(*page, "next-style-name").filter(|n| *n != name);
        let rest = next.and_then(named).unwrap_or(*page);
        let layout = attr(rest, "page-layout-name").and_then(|l| made.get(&("page", l)));
        let mut said = String::new();
        // Word has a picture behind the page in its header.
        let behind = layout.and_then(|l| behind(*l, shared)).unwrap_or_default();
        let mut edge = |from: StyleNode<'a>, part: &str, element: &str, kind: &str| {
            let shown = |n: &StyleNode| attr(*n, "display") != Some("false");
            let n = child(from, part).filter(shown);
            if n.is_none() && (part != "header" || kind != "default" || behind.is_empty()) {
                return false;
            }
            let mut body = Body {
                styles: Styles {
                    named: styles.named.clone(),
                    made: made.clone(),
                    fonts: styles.fonts.clone(),
                    tabs_from_words: styles.tabs_from_words,
                },
                shared: &mut *shared,
                outline: None,
                section: None,
                masters: Masters::new(),
                breaks: None,
                depth: 1,
            };
            let mut inside = String::new();
            if let Some(n) = n {
                body.blocks(n, &mut inside);
            }
            if element == "header" {
                inside += &behind;
            }
            let count = shared.parts.count();
            let (file, root) = match element {
                "header" => (format!("header{count}.xml"), "hdr"),
                _ => (format!("footer{count}.xml"), "ftr"),
            };
            let of = if element == "header" {
                "header"
            } else {
                "footer"
            };
            let id = shared.parts.part(of, &file, root, &inside);
            said += &format!("<w:{element}Reference w:type=\"{kind}\" r:id=\"{id}\"/>");
            true
        };
        let mut first = false;
        for element in ["header", "footer"] {
            edge(rest, element, element, "default");
            both_sides |= edge(rest, &format!("{element}-left"), element, "even");
            let own = match next {
                Some(_) => edge(*page, element, element, "first"),
                None => edge(*page, &format!("{element}-first"), element, "first"),
            };
            first |= own;
        }
        if first || next.is_some() {
            said += "<w:titlePg/>";
        }
        let (page, columns) = layout.map_or((String::new(), 1), |l| size(*l));
        said += &page;
        let numbers = layout.and_then(|l| attr(part(*l, "page-layout")?, "num-format"));
        let numbers = match numbers {
            Some("i") => Some("lowerRoman"),
            Some("I") => Some("upperRoman"),
            Some("a") => Some("lowerLetter"),
            Some("A") => Some("upperLetter"),
            _ => None,
        };
        let master = Master {
            said,
            columns,
            numbers,
        };
        out.insert(name, master);
    }
    (out, both_sides)
}

/// The picture that covers the pages of `layout`, behind their words, where
/// there is one.
fn behind(layout: StyleNode, shared: &mut Shared) -> Option<String> {
    let said = part(layout, "page-layout")?;
    let picture = child(said, "background-image")?;
    // A small one that comes again and again is a pattern.
    if attr(picture, "repeat").is_none_or(|r| r == "repeat") {
        return None;
    }
    let path = attr(picture, "href")?.trim_start_matches("./");
    let bytes = shared.files.get(path)?.clone();
    let name = path.rsplit('/').next()?;
    let id = shared.parts.add("image", &format!("media/{name}"), bytes);
    let side = |name: &str| Some(emu(points(attr(said, name)?)?));
    let (wide, high) = (side("page-width")?, side("page-height")?);
    Some(format!(
        "<w:p><w:r><w:drawing><wp:anchor behindDoc=\"1\"><wp:extent cx=\"{wide}\" cy=\"{high}\"/><a:blip r:embed=\"{id}\"/></wp:anchor></w:drawing></w:r></w:p>"
    ))
}

/// The paper, the margins and the line round the pages of `layout`, and how
/// many columns they have.
fn size(layout: StyleNode) -> (String, usize) {
    let Some(said) = part(layout, "page-layout") else {
        return (String::new(), 1);
    };
    let length = |name: &str| in_twips(attr(said, name)).unwrap_or(0);
    let (wide, high) = (length("page-width"), length("page-height"));
    let mut out = String::new();
    if wide > 0 && high > 0 {
        let side = if wide > high {
            " w:orient=\"landscape\""
        } else {
            ""
        };
        out += &format!("<w:pgSz w:w=\"{wide}\" w:h=\"{high}\"{side}/>");
    }
    // Word counts what is at the top of the page as part of the margin. How
    // high it is has the space under it in it already.
    let edge = |name: &str| {
        let of = child(layout, name).and_then(|s| part(s, "header-footer"));
        let get = |name: &str| in_twips(of.and_then(|p| attr(p, name)));
        get("height").or_else(|| get("min-height")).unwrap_or(0)
    };
    let (top, bottom) = (length("margin-top"), length("margin-bottom"));
    // Word's margin has the line round the page in it, and the space there.
    let sides = lines(Some(said));
    let inside = |side: &str| {
        if !sides.contains("w:sz") {
            return 0;
        }
        let get = |name: &str| {
            let own = attr(said, &format!("{name}-{side}")).or_else(|| attr(said, name));
            own.and_then(|o| o.split_whitespace().find_map(points))
                .map_or(0, twips)
        };
        get("padding") + get("border")
    };
    let (over, under) = (edge("header-style"), edge("footer-style"));
    out += &format!(
        "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{top}\" w:footer=\"{bottom}\" w:gutter=\"0\"/>",
        top + over + inside("top"),
        length("margin-right") + inside("right"),
        bottom + under + inside("bottom"),
        length("margin-left") + inside("left"),
    );
    if sides.contains("w:sz") {
        out += &format!("<w:pgBorders>{sides}</w:pgBorders>");
    }
    let columns = child(said, "columns").and_then(|c| attr(c, "column-count")?.parse().ok());
    (out, columns.unwrap_or(1).clamp(1, 9))
}

/// The colour of the paper, where the pages of `layout` have one.
pub(super) fn paper<'a>(layout: StyleNode<'a>) -> Option<&'a str> {
    digits(attr(part(layout, "page-layout")?, "background-color"))
}
