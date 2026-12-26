// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space at the end or the start of marked words (issue #296), as in
//! `#strong[council ]met`. Typst's HTML leaves it out, though the pages
//! have it, and every export that starts from there would run the two
//! words together. A double click takes the space after a word, so this is
//! how much bold is written.

use typst::World;
use typst::syntax::{LinkedNode, Span, SyntaxKind};
use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{is_block, tag};

/// Puts back each space that the source has and the document lost.
pub(crate) fn settle(document: &mut HtmlDocument, world: &dyn World) {
    let mut found = Found {
        world,
        count: 0,
        last: None,
        spaces: Vec::new(),
    };
    found.inside(document.root());
    if found.spaces.is_empty() {
        return;
    }
    // Both walks count the texts in the same order.
    found.spaces.sort_unstable();
    let mut spaces = found.spaces.into_iter().peekable();
    put(document.root_mut(), &mut 0, &mut spaces);
}

/// Which side of a text a space goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Before,
    After,
}

/// The words, or something else in the line, that came last.
#[derive(Clone, Copy)]
struct Last {
    span: Span,
    /// Which text it is. `None` for an equation or a picture.
    text: Option<usize>,
}

struct Found<'a> {
    world: &'a dyn World,
    /// How many texts there have been.
    count: usize,
    /// `None` at the start of a line, and after a space.
    last: Option<Last>,
    spaces: Vec<(usize, Side)>,
}

/// Elements that stand in a line as one thing.
fn whole(name: &str) -> bool {
    matches!(name, "math" | "svg" | "img")
}

fn breaks(el: &HtmlElement, name: &str) -> bool {
    is_block(el) || matches!(name, "br" | "td" | "th" | "caption")
}

impl Found<'_> {
    fn inside(&mut self, el: &HtmlElement) {
        for node in el.children.iter() {
            match node {
                HtmlNode::Tag(_) => {}
                HtmlNode::Text(text, span) => {
                    let text_at = self.count;
                    self.count += 1;
                    if text.is_empty() {
                        continue;
                    }
                    if !text.starts_with(char::is_whitespace) {
                        self.between(*span, Some(text_at));
                    }
                    self.last = (!text.ends_with(char::is_whitespace)).then_some(Last {
                        span: *span,
                        text: Some(text_at),
                    });
                }
                HtmlNode::Frame(frame) => self.one(frame.span),
                HtmlNode::Element(child) => {
                    let name = tag(child);
                    if whole(&name) {
                        self.one(child.span);
                        self.count += texts(child);
                        continue;
                    }
                    let breaks = breaks(child, &name);
                    if breaks {
                        self.last = None;
                    }
                    self.inside(child);
                    if breaks {
                        self.last = None;
                    }
                }
            }
        }
    }

    /// Something in the line that is not words.
    fn one(&mut self, span: Span) {
        self.between(span, None);
        self.last = Some(Last { span, text: None });
    }

    /// Looks for a space in the source between what came last and `span`.
    fn between(&mut self, span: Span, text: Option<usize>) {
        let Some(last) = self.last else {
            return;
        };
        if last.span == span || last.span.id().is_none() || last.span.id() != span.id() {
            return;
        }
        let Some(source) = span.id().and_then(|id| self.world.source(id).ok()) else {
            return;
        };
        let (Some(one), Some(two)) = (source.find(last.span), source.find(span)) else {
            return;
        };
        if one.range().end > two.range().start {
            return;
        }
        let after = space(&one, Side::After, two.offset());
        if !after && !space(&two, Side::Before, one.offset()) {
            return;
        }
        // On the side it was written, where there are words to put it with.
        let place = match (last.text, text) {
            (Some(last), Some(_)) if after => (last, Side::After),
            (_, Some(text)) => (text, Side::Before),
            (Some(last), None) => (last, Side::After),
            (None, None) => return,
        };
        self.spaces.push(place);
    }
}

/// Whether a space and nothing else is written on `side` of `node`, inside
/// the marks round it that do not hold `other` too. With words there, `other`
/// is from elsewhere, such as a rule that prints it.
fn space(node: &LinkedNode, side: Side, other: usize) -> bool {
    let mut at = node.clone();
    while let Some(parent) = at.parent().cloned() {
        if parent.range().contains(&other) {
            return false;
        }
        let mut there = parent
            .children()
            .filter(|sibling| match side {
                Side::After => sibling.offset() >= at.range().end,
                Side::Before => sibling.offset() < at.offset(),
            })
            .map(|sibling| sibling.kind() == SyntaxKind::Space)
            .peekable();
        if parent.kind() == SyntaxKind::Markup && there.peek().is_some() {
            return there.all(|space| space);
        }
        at = parent;
    }
    false
}

fn texts(el: &HtmlElement) -> usize {
    el.children
        .iter()
        .map(|node| match node {
            HtmlNode::Text(..) => 1,
            HtmlNode::Element(child) => texts(child),
            _ => 0,
        })
        .sum()
}

fn put(
    el: &mut HtmlElement,
    count: &mut usize,
    spaces: &mut std::iter::Peekable<std::vec::IntoIter<(usize, Side)>>,
) {
    let mut out = Vec::with_capacity(el.children.len());
    for mut node in std::mem::take(&mut el.children) {
        let mut after = false;
        match &mut node {
            HtmlNode::Text(..) => {
                while let Some((_, side)) = spaces.next_if(|(at, _)| at == count) {
                    match side {
                        // A text of its own, so that the words still read
                        // as they do in the source.
                        Side::Before => out.push(HtmlNode::text(" ", Span::detached())),
                        Side::After => after = true,
                    }
                }
                *count += 1;
            }
            HtmlNode::Element(child) => put(child, count, spaces),
            _ => {}
        }
        out.push(node);
        if after {
            out.push(HtmlNode::text(" ", Span::detached()));
        }
    }
    el.children = out.into_iter().collect();
}
