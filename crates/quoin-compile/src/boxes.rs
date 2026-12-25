// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists to tick off (issue #404) in the exports. The rule in the document
//! prints a box in place of each bullet, and Typst writes it into HTML as a
//! box at the start of a bulleted item.

use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, tag, text_of};

/// On an item to tick off, whether it is ticked.
const TICKED: &str = "data-ticked";

/// Asks for a plain sign rather than an emoji.
const PLAIN: char = '\u{fe0e}';

/// What becomes of the boxes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum As {
    /// They hang in the margin of the item.
    Hanging,
    /// They are the first of its words.
    Words,
    /// They go: the format has its own, by [`ticked`].
    Own,
}

/// Takes the bullets off lists to tick off, and makes the boxes `boxes`.
pub(crate) fn settle(document: &mut HtmlDocument, boxes: As) {
    settle_in(document.root_mut(), boxes);
}

fn settle_in(el: &mut HtmlElement, boxes: As) {
    if tag(el) == "ul" && has_boxes(el) {
        set(
            el,
            "style",
            "list-style-type: none; padding-inline-start: 1.6em",
        );
        for child in el.children.make_mut() {
            if let HtmlNode::Element(item) = child {
                let ticked = take_box(item, boxes).unwrap_or_default();
                if boxes == As::Own {
                    set(item, TICKED, if ticked { "true" } else { "false" });
                }
            }
        }
    }
    for child in el.children.make_mut() {
        if let HtmlNode::Element(e) = child {
            settle_in(e, boxes);
        }
    }
}

fn set(el: &mut HtmlElement, name: &'static str, value: &str) {
    let name = HtmlAttr::constant(name);
    el.attrs.0.retain(|(n, _)| *n != name);
    el.attrs.push(name, value);
}

fn items(list: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    list.children.iter().filter_map(|c| match c {
        HtmlNode::Element(e) => Some(e),
        _ => None,
    })
}

fn has_boxes(list: &HtmlElement) -> bool {
    items(list).next().is_some() && items(list).all(|item| first_box(item).is_some())
}

/// Whether the box that `item` starts with, as the rule makes it, is ticked.
fn first_box(item: &HtmlElement) -> Option<bool> {
    let first = item.children.iter().find(|c| !is_gap(c))?;
    let HtmlNode::Element(e) = first else {
        return None;
    };
    match tag(e).as_str() {
        "span" => ticked_sign(e),
        "p" | "div" => first_box(e),
        _ => None,
    }
}

fn is_gap(node: &HtmlNode) -> bool {
    match node {
        HtmlNode::Element(_) | HtmlNode::Frame(_) => false,
        HtmlNode::Text(t, _) => t.trim().is_empty(),
        HtmlNode::Tag(_) => true,
    }
}

fn ticked_sign(span: &HtmlElement) -> Option<bool> {
    match text_of(span).strip_suffix(PLAIN)? {
        "☐" => Some(false),
        "☑" | "☒" => Some(true),
        _ => None,
    }
}

/// Answers whether the box is ticked. It goes, or hangs in the margin.
fn take_box(item: &mut HtmlElement, boxes: As) -> Option<bool> {
    let at = item.children.iter().position(|c| !is_gap(c))?;
    let HtmlNode::Element(e) = &mut item.children.make_mut()[at] else {
        return None;
    };
    let Some(ticked) = ticked_sign(e).filter(|_| tag(e) == "span") else {
        return take_box(e, boxes);
    };
    match boxes {
        As::Own => {
            item.children.remove(at);
        }
        As::Words => {
            let sign = if ticked { "☑ " } else { "☐ " };
            let words = HtmlNode::Text(sign.into(), e.span);
            item.children.make_mut()[at] = words;
        }
        As::Hanging => set(
            e,
            "style",
            "display: inline-block; width: 1.6em; margin-inline-start: -1.6em",
        ),
    }
    Some(ticked)
}

/// Whether `item` is one to tick off, and then whether it is ticked.
pub(crate) fn ticked(item: &HtmlElement) -> Option<bool> {
    attr(item, TICKED).map(|t| t == "true")
}
