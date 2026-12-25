// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a template puts before the writing: a title, authors, an abstract
//! (issue #356). A template takes its slots apart itself, and Typst's HTML
//! does not say which words came from which, but each word knows where in the
//! source it was written.

use std::ops::Range;

use quoin_source::{Config, Document, Slot};
use typst::syntax::Span;
use typst::{World, WorldExt};
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, tag};
use crate::dress;

const SLOT: &str = "data-slot";
const LAST: &str = "data-ends";
const FRONT: &str = "data-front";

/// The slot that `el` came from, where it stands before the writing.
pub(crate) fn slot(el: &HtmlElement) -> Option<&str> {
    attr(el, SLOT)
}

/// Whether nothing more of its slot follows `el`.
pub(crate) fn is_last(el: &HtmlElement) -> bool {
    attr(el, LAST).is_some()
}

/// Whether what stands before the writing starts with `el`, or has ended
/// before it.
pub(crate) fn turn(el: &HtmlElement) -> Option<bool> {
    attr(el, FRONT).map(|f| f == "starts")
}

/// Marks what stands before the writing in a document made with a template.
pub(crate) fn settle(document: &mut HtmlDocument, world: &dyn World) {
    let Some(slots) = slots(world) else {
        return;
    };
    let Some(body) = body(document.root_mut()) else {
        return;
    };
    let mut before: Vec<(usize, Option<&Slot>)> = Vec::new();
    let mut writing = None;
    for (n, child) in body.children.iter().enumerate() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        let from = first_place(e, world).and_then(|at| {
            let holds = |s: &&Slot| s.marker.is_some() && s.content.contains(&at);
            slots.iter().find(holds)
        });
        if from.is_some_and(|s| s.main) {
            writing = Some(n);
            break;
        }
        before.push((n, from));
    }
    let (Some(writing), Some((first, _))) = (writing, before.first().copied()) else {
        return;
    };
    // A heading of the template's own goes with what is under it.
    for n in (1..before.len()).rev() {
        if before[n - 1].1.is_none() {
            let HtmlNode::Element(e) = &body.children[before[n - 1].0] else {
                continue;
            };
            if is_heading(e) {
                before[n - 1].1 = before[n].1;
            }
        }
    }
    let children = body.children.make_mut();
    let mut mark = |n: usize, name: &'static str, value: &str| {
        if let HtmlNode::Element(e) = &mut children[n] {
            e.attrs.push(HtmlAttr::constant(name), value);
        }
    };
    mark(first, FRONT, "starts");
    mark(writing, FRONT, "ended");
    for (i, (n, from)) in before.iter().enumerate() {
        let Some(slot) = from else {
            continue;
        };
        mark(*n, SLOT, &slot.name);
        let next = before.get(i + 1).and_then(|(_, s)| *s);
        if next.is_none_or(|s| s.name != slot.name) {
            mark(*n, LAST, "true");
        }
    }
}

/// Where the writing is in the main file of a document made with a template.
pub(crate) fn writing(world: &dyn World) -> Option<Range<usize>> {
    let slots = slots(world)?;
    slots.into_iter().find(|s| s.main).map(|s| s.content)
}

fn is_heading(el: &HtmlElement) -> bool {
    matches!(tag(el).as_bytes(), [b'h', b'2'..=b'6'])
}

/// The template's slots, with what the document has in them.
fn slots(world: &dyn World) -> Option<Vec<Slot>> {
    let declared = dress::file(world, "typst.toml")?;
    let mut config = Config::default();
    config.add_declarations(&declared).ok()?;
    let main = world.source(world.main()).ok()?;
    let slots = Document::open(main.text().to_owned(), config).slots();
    (!slots.is_empty()).then_some(slots)
}

fn body(root: &mut HtmlElement) -> Option<&mut HtmlElement> {
    root.children.make_mut().iter_mut().find_map(|c| match c {
        HtmlNode::Element(e) if tag(e) == "body" => Some(e),
        _ => None,
    })
}

/// Where in the main file the first of `el` that was written there is.
fn first_place(el: &HtmlElement, world: &dyn World) -> Option<usize> {
    let place = |span: Span| {
        (span.id() == Some(world.main()))
            .then(|| world.range(span))
            .flatten()
            .map(|r| r.start)
    };
    el.children.iter().find_map(|c| match c {
        HtmlNode::Element(e) => first_place(e, world).or_else(|| place(e.span)),
        HtmlNode::Text(_, span) => place(*span),
        _ => None,
    })
}
