// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wide each picture was asked to be (issue #276), for the exports that
//! start from Typst's HTML, and where one narrower than the text goes.

use std::collections::HashMap;

use typst::layout::{Frame, FrameItem};
use typst::syntax::Span;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode, attr as names};
use typst_layout::PagedDocument;

use crate::dom::{attr, data_uri, pixel_size, tag};
use crate::laid_out;

/// A width as it was written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Wide {
    /// Of the width of the text, where 1 is all of it.
    Share(f64),
    Points(f64),
}

impl Wide {
    /// In points, where the text is `text` wide.
    pub(crate) fn points(self, text: f64) -> f64 {
        match self {
            Wide::Share(share) => share * text,
            Wide::Points(points) => points,
        }
    }
}

/// How wide the picture `img` was asked to be. `None` for its own size, and
/// for a sum such as `50% + 1cm`.
pub(crate) fn wide(img: &HtmlElement) -> Option<Wide> {
    let style = attr(img, "style")?;
    let value = style
        .split(';')
        .filter_map(|rule| rule.split_once(':'))
        .find_map(|(name, value)| (name.trim() == "width").then(|| value.trim()))?;
    let read = |n: &str| n.parse::<f64>().ok().filter(|n| *n > 0.0 && n.is_finite());
    if let Some(share) = value.strip_suffix('%') {
        return read(share).map(|n| Wide::Share(n / 100.0));
    }
    read(value.strip_suffix("pt")?).map(Wide::Points)
}

/// How wide the widest picture in `el` wants to be, in points. One that does
/// not say, and whose file is no photo, wants all there is.
pub(crate) fn widest(el: &HtmlElement) -> Option<f64> {
    if tag(el) == "img" {
        return Some(match wide(el) {
            Some(Wide::Points(points)) => points,
            Some(Wide::Share(_)) => f64::INFINITY,
            None => (attr(el, "src").and_then(data_uri))
                .and_then(|(ext, bytes)| pixel_size(ext, &bytes))
                .map_or(f64::INFINITY, |(w, _)| f64::from(w) * 0.75),
        });
    }
    let inside = el.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => widest(e),
        _ => None,
    });
    inside.max_by(f64::total_cmp)
}

/// Gives each picture with no width of its own the one it has on the pages,
/// where a template may have every picture as wide as the text. Everything on
/// them comes out `by` times as large.
pub(crate) fn as_drawn(document: &mut HtmlDocument, drawn: &PagedDocument, by: f64) {
    let mut widths = HashMap::new();
    for page in drawn.pages() {
        find(&page.frame, f64::INFINITY, &mut widths);
    }
    if !widths.is_empty() {
        put(document.root_mut(), &widths, by);
    }
}

/// How wide each picture in `frame` is, which nothing over `most` shows.
fn find(frame: &Frame, most: f64, widths: &mut HashMap<Span, f64>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => {
                let own = group.frame.width().to_pt();
                let most = group.clip.as_ref().map_or(most, |_| own.min(most));
                find(&group.frame, most, widths);
            }
            FrameItem::Image(_, size, span) if !span.is_detached() => {
                widths.insert(*span, size.x.to_pt().min(most));
            }
            _ => {}
        }
    }
}

fn put(el: &mut HtmlElement, widths: &HashMap<Span, f64>, by: f64) {
    if !holds_picture(el) {
        return;
    }
    for node in el.children.make_mut() {
        let HtmlNode::Element(child) = node else {
            continue;
        };
        if tag(child) != "img" {
            put(child, widths, by);
        } else if wide(child).is_none()
            && let Some(width) = widths.get(&child.span)
        {
            let was = attr(child, "style").unwrap_or_default();
            let style = format!("{was}; width: {:.2}pt", width * by);
            set(child, names::style, style.trim_start_matches("; "));
        }
    }
}

/// Pictures in a web page or a book: never wider than the text, never out of
/// shape, and to the side they were put on. Typst's `height` attribute would
/// otherwise hold when its width is changed.
pub(crate) fn settle(document: &mut HtmlDocument) {
    inside(document.root_mut(), None);
}

fn inside(el: &mut HtmlElement, side: Option<&'static str>) {
    if !holds_picture(el) {
        return;
    }
    let side = laid_out::side(el).or(side);
    for node in el.children.make_mut() {
        let HtmlNode::Element(child) = node else {
            continue;
        };
        if tag(child) != "img" {
            inside(child, side);
            continue;
        }
        let was = attr(child, "style").unwrap_or_default().to_owned();
        let mut style = was.clone();
        let mut say = |rule: &str| {
            if !style.is_empty() {
                style.push_str("; ");
            }
            style.push_str(rule);
        };
        say("max-width: 100%");
        if !was.split(';').any(|r| r.trim().starts_with("height:")) {
            say("height: auto");
        }
        match side {
            Some("center") => say("margin-inline: auto"),
            Some("right") => say("margin-left: auto"),
            _ => {}
        }
        set(child, names::style, &style);
    }
}

fn set(el: &mut HtmlElement, name: HtmlAttr, value: &str) {
    match el.attrs.get_mut(name) {
        Some(held) => *held = value.into(),
        None => el.attrs.push(name, value),
    }
}

fn holds_picture(el: &HtmlElement) -> bool {
    tag(el) == "img"
        || el
            .children
            .iter()
            .any(|c| matches!(c, HtmlNode::Element(e) if holds_picture(e)))
}
