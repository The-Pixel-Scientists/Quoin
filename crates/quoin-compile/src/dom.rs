// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Reading Typst's HTML document, for the writers that start from it
//! (Word, LaTeX, EPUB).

use base64::Engine as _;
use typst::foundations::StyleChain;
use typst::introspection::Tag;
use typst::model::FigureElem;
use typst_html::{HtmlElement, HtmlNode};

pub(crate) fn attr<'a>(el: &'a HtmlElement, name: &str) -> Option<&'a str> {
    el.attrs
        .0
        .iter()
        .find(|(k, _)| k.resolve().as_str() == name)
        .map(|(_, v)| v.as_str())
}

pub(crate) fn tag(el: &HtmlElement) -> String {
    el.tag.resolve().as_str().to_ascii_lowercase()
}

pub(crate) const BLOCK_TAGS: &[&str] = &[
    "html",
    "head",
    "body",
    "main",
    "article",
    "section",
    "div",
    "header",
    "footer",
    "nav",
    "aside",
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "figure",
    "figcaption",
    "blockquote",
    "pre",
    "hr",
    "dl",
    "dt",
    "dd",
];

/// Runs of whitespace as one space, as a browser reads them; none at a
/// paragraph's start. A space that keeps two words on one line, and a thin
/// one, are somebody's choice and stay.
pub(crate) fn collapse(text: &str, at_start: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = at_start;
    for c in text.chars() {
        if c.is_ascii_whitespace() {
            if !space {
                out.push(' ');
                space = true;
            }
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

pub(crate) fn has_blocks(el: &HtmlElement) -> bool {
    el.children
        .iter()
        .any(|c| matches!(c, HtmlNode::Element(e) if is_block(e)))
}

/// Whether the last thing in `el` is a paragraph, or words that are in none.
pub(crate) fn ends_in_words(el: &HtmlElement) -> bool {
    let last = el.children.iter().rev().find_map(|c| match c {
        HtmlNode::Text(text, _) => (!text.trim().is_empty()).then_some(true),
        HtmlNode::Element(e) if tag(e) == "p" => Some(ends_in_words(e)),
        HtmlNode::Element(e) => Some(!is_block(e) && !["img", "svg"].contains(&&*tag(e))),
        _ => None,
    });
    last.unwrap_or(false)
}

/// Whether something in `el` has the tag `name`.
pub(crate) fn contains(el: &HtmlElement, name: &str) -> bool {
    el.children.iter().any(|c| match c {
        HtmlNode::Element(e) => tag(e) == name || contains(e, name),
        _ => false,
    })
}

pub(crate) fn is_block(el: &HtmlElement) -> bool {
    BLOCK_TAGS.contains(&tag(el).as_str())
}

/// Whether the picture `img` has a line of its own, apart from the words.
pub(crate) fn is_on_its_own(img: &HtmlElement) -> bool {
    attr(img, "style").is_some_and(|s| s.contains("display: block"))
}

pub(crate) fn find_title(el: &HtmlElement) -> Option<String> {
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "title" => Some(text_of(e)),
        _ => None,
    })
}

/// The heading level that divides the document: 2, which is how Typst
/// writes its top headings, or 3 when the only top heading is the first
/// one and so stands for the title, as in Quoin's own starters.
pub(crate) fn dividing_level(root: &HtmlElement) -> u8 {
    fn collect(el: &HtmlElement, levels: &mut Vec<u8>) {
        for child in &el.children {
            let HtmlNode::Element(e) = child else {
                continue;
            };
            match (tag(e).as_bytes(), attr(e, "role")) {
                (_, Some("doc-toc" | "doc-endnotes")) => {}
                ([b'h', n @ b'1'..=b'6'], _) => levels.push(n - b'0'),
                _ => collect(e, levels),
            }
        }
    }
    let mut levels = Vec::new();
    collect(root, &mut levels);
    let title = levels.first() == Some(&2) && levels[1..].iter().all(|l| *l > 2);
    if title && levels.contains(&3) { 3 } else { 2 }
}

pub(crate) fn text_of(el: &HtmlElement) -> String {
    let mut out = String::new();
    for c in &el.children {
        match c {
            HtmlNode::Text(t, _) => out.push_str(t),
            HtmlNode::Element(e) => out.push_str(&text_of(e)),
            _ => {}
        }
    }
    out
}

/// The text of `el` without footnote marks, in the text or before a note.
pub(crate) fn words_of(el: &HtmlElement) -> String {
    let mut out = String::new();
    for c in &el.children {
        match c {
            HtmlNode::Text(t, _) => out.push_str(t),
            HtmlNode::Element(e)
                if matches!(attr(e, "role"), Some("doc-noteref" | "doc-backlink")) => {}
            HtmlNode::Element(e) => out.push_str(&words_of(e)),
            _ => {}
        }
    }
    out
}

pub(crate) fn collect_rows<'a>(el: &'a HtmlElement, rows: &mut Vec<Vec<(bool, &'a HtmlElement)>>) {
    for child in &el.children {
        let HtmlNode::Element(c) = child else {
            continue;
        };
        match tag(c).as_str() {
            "tr" => rows.push(
                c.children
                    .iter()
                    .filter_map(|n| match n {
                        HtmlNode::Element(cell) if matches!(tag(cell).as_str(), "td" | "th") => {
                            Some((tag(cell) == "th", cell))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            "thead" | "tbody" | "tfoot" => collect_rows(c, rows),
            _ => {}
        }
    }
}

/// How many columns or rows a cell takes, as `name` says.
pub(crate) fn span(cell: &HtmlElement, name: &str) -> usize {
    attr(cell, name)
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 200)
}

/// A cell of a table, the column it starts in and how many it takes.
pub(crate) struct Placed<'a> {
    pub(crate) at: usize,
    pub(crate) across: usize,
    pub(crate) down: usize,
    pub(crate) head: bool,
    pub(crate) cell: &'a HtmlElement,
}

/// How many columns a table has, and where in them the cells of each row are,
/// with room left for the cells that reach down from above.
pub(crate) fn lay_cells<'a>(
    rows: &[Vec<(bool, &'a HtmlElement)>],
) -> (usize, Vec<Vec<Placed<'a>>>) {
    // For how many more rows each column is taken by a cell from above.
    let mut reach: Vec<usize> = Vec::new();
    let mut placed = Vec::new();
    for row in rows {
        let mut here = Vec::new();
        let mut at = 0;
        for &(head, cell) in row {
            while let Some(down @ 1..) = reach.get_mut(at) {
                *down -= 1;
                at += 1;
            }
            let across = span(cell, "colspan");
            reach.resize(reach.len().max(at + across), 0);
            reach[at..at + across].fill(span(cell, "rowspan") - 1);
            here.push(Placed {
                at,
                across,
                down: span(cell, "rowspan"),
                head,
                cell,
            });
            at += across;
        }
        for down in reach.iter_mut().skip(at) {
            *down = down.saturating_sub(1);
        }
        placed.push(here);
    }
    (reach.len(), placed)
}

/// The format and bytes of a `data:` URI with base64 content.
pub(crate) fn data_uri(src: &str) -> Option<(&'static str, Vec<u8>)> {
    let rest = src.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let ext = match meta.split(';').next()? {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpeg",
        "image/gif" => "gif",
        _ => return None,
    };
    if !meta.ends_with(";base64") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .ok()?;
    Some((ext, bytes))
}

/// The bytes of a `data:` URI with base64 content of the type `mime`.
pub(crate) fn embedded(src: &str, mime: &str) -> Option<Vec<u8>> {
    let data = src
        .strip_prefix("data:")?
        .strip_prefix(mime)?
        .strip_prefix(";base64,")?;
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .ok()
}

/// Text for XML, in an element or a quoted attribute.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Control characters other than tab and newline are not allowed
            // in XML, nor are the last two of the first plane.
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A picture's size in pixels, read from its header.
pub(crate) fn pixel_size(ext: &str, b: &[u8]) -> Option<(u32, u32)> {
    match ext {
        "png" if b.len() >= 24 && &b[..8] == b"\x89PNG\r\n\x1a\n" => Some((
            u32::from_be_bytes(b[16..20].try_into().ok()?),
            u32::from_be_bytes(b[20..24].try_into().ok()?),
        )),
        "gif" if b.len() >= 10 && &b[..3] == b"GIF" => Some((
            u32::from(u16::from_le_bytes([b[6], b[7]])),
            u32::from(u16::from_le_bytes([b[8], b[9]])),
        )),
        "jpeg" => {
            // Walk the markers to the first start-of-frame.
            let mut i = 2;
            while i + 9 < b.len() {
                if b[i] != 0xFF {
                    return None;
                }
                let marker = b[i + 1];
                let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
                if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                    let h = u32::from(u16::from_be_bytes([b[i + 5], b[i + 6]]));
                    let w = u32::from(u16::from_be_bytes([b[i + 7], b[i + 8]]));
                    return Some((w, h));
                }
                i += 2 + len;
            }
            None
        }
        _ => None,
    }
}

/// The alt text of the figure that starts at `node`. Typst's HTML has no
/// place for a figure's own alt text, so it is read from the element.
pub(crate) fn figure_alt(node: &HtmlNode) -> Option<String> {
    let HtmlNode::Tag(Tag::Start(content, _)) = node else {
        return None;
    };
    let figure = content.to_packed::<FigureElem>()?;
    let alt = figure.alt.get_cloned(StyleChain::default())?;
    Some(alt.to_string())
}

/// The most a number in Word or LaTeX can be.
const MOST: i64 = i32::MAX as i64;

/// Counts the items of a numbered list as a browser does.
pub(crate) struct Counter {
    /// The next item's number.
    next: i64,
    /// The one it would have where numbers only go up from 1.
    plain: i64,
    step: i64,
    goes_on: bool,
}

impl Counter {
    pub(crate) fn of(list: &HtmlElement) -> Self {
        let start = number(list, "start");
        let items = || {
            list.children
                .iter()
                .filter(|c| matches!(c, HtmlNode::Element(e) if tag(e) == "li"))
        };
        let reversed = attr(list, "reversed").is_some();
        Self {
            next: start.unwrap_or_else(|| if reversed { items().count() as i64 } else { 1 }),
            plain: 1,
            step: if reversed { -1 } else { 1 },
            goes_on: false,
        }
    }

    /// Counts `item`, and says its number where that is not the one after
    /// the last.
    pub(crate) fn count(&mut self, item: &HtmlElement) -> Option<i64> {
        let here = number(item, "value").unwrap_or(self.next).clamp(0, MOST);
        let jumps = here != self.plain && !std::mem::take(&mut self.goes_on);
        self.plain = here + 1;
        self.next = here + self.step;
        jumps.then_some(here)
    }

    /// The first item is the one after the last of the list before.
    pub(crate) fn goes_on(&mut self) {
        self.goes_on = true;
    }

    /// The number of the item counted last.
    pub(crate) fn last(&self) -> i64 {
        self.plain - 1
    }
}

/// A list's or an item's number, unless it is more than a file can hold.
fn number(el: &HtmlElement, name: &str) -> Option<i64> {
    let number = attr(el, name)?.parse().ok()?;
    (0..=MOST).contains(&number).then_some(number)
}
