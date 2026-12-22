// SPDX-License-Identifier: AGPL-3.0-or-later
//
//! Reading Typst's HTML document, for the writers that start from it
//! (Word, LaTeX, EPUB).

use base64::Engine as _;
use typst::foundations::{Content, Smart, StyleChain};
use typst::introspection::Tag;
use typst::layout::Sides;
use typst::model::FigureElem;
use typst_html::{HtmlElement, HtmlFrame, HtmlNode};
use typst_layout::Page;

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
/// paragraph's start.
pub(crate) fn collapse(text: &str, at_start: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = at_start;
    for c in text.chars() {
        if c.is_whitespace() {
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

pub(crate) fn is_block(el: &HtmlElement) -> bool {
    BLOCK_TAGS.contains(&tag(el).as_str())
}

pub(crate) fn find_title(el: &HtmlElement) -> Option<String> {
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "title" => Some(text_of(e)),
        _ => None,
    })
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

/// Pixels to the point for drawn elements: 216 to the inch, sharp in print
/// and still a small file.
const DRAWN_SCALE: f64 = 3.0;

/// Something Typst draws rather than writes, such as a chart from a data
/// file, as a PNG on a clear background. `None` for one with no size.
pub(crate) fn drawn(frame: &HtmlFrame) -> Option<Vec<u8>> {
    let size = frame.inner.size();
    if size.x.to_pt() < 1.0 || size.y.to_pt() < 1.0 {
        return None;
    }
    let page = Page {
        frame: frame.inner.clone(),
        bleed: Sides::default(),
        fill: Smart::Custom(None),
        numbering: None,
        supplement: Content::empty(),
        number: 1,
    };
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(DRAWN_SCALE),
        render_bleed: false,
    };
    typst_render::render(&page, &options).encode_png().ok()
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
