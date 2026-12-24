// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wide each picture was asked to be (issue #276), for the exports that
//! start from Typst's HTML, and where one narrower than the text goes.

use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, tag};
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
