// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words that look some way over several blocks at once, such as a list and
//! a paragraph in a style with letters of its own (#454). Typst's HTML has
//! them in one `<span>` with blocks in it, which no web page or e-book may
//! have, and which LaTeX stops at. Here the look goes on the words of each
//! block instead.

use typst_html::{HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, is_block, tag};

/// The elements that only say how the words in them look.
const LOOKS: &[&str] = &[
    "span", "u", "s", "mark", "strong", "b", "em", "i", "small", "sub", "sup",
];

/// Puts every look on words alone.
pub(crate) fn settle(document: &mut HtmlDocument) {
    within(document.root_mut());
}

fn within(el: &mut HtmlElement) {
    let turned = (el.children.iter())
        .any(|c| matches!(c, HtmlNode::Element(e) if is_look(e) && holds_blocks(e)));
    if turned {
        for child in std::mem::take(&mut el.children) {
            match child {
                HtmlNode::Element(e) if is_look(&e) && holds_blocks(&e) => {
                    el.children.extend(on_words(&e, e.children.iter()));
                }
                other => el.children.push(other),
            }
        }
    }
    for child in el.children.make_mut() {
        if let HtmlNode::Element(e) = child {
            within(e);
        }
    }
}

fn is_look(el: &HtmlElement) -> bool {
    LOOKS.contains(&tag(el).as_str()) && attr(el, "id").is_none()
}

fn takes_blocks(el: &HtmlElement) -> bool {
    is_block(el) || matches!(tag(el).as_str(), "td" | "th" | "caption")
}

fn holds_blocks(el: &HtmlElement) -> bool {
    (el.children.iter())
        .any(|c| matches!(c, HtmlNode::Element(e) if takes_blocks(e) || holds_blocks(e)))
}

/// `children` with `look` round the words in each block and between two.
fn on_words<'a>(look: &HtmlElement, children: impl Iterator<Item = &'a HtmlNode>) -> Vec<HtmlNode> {
    let mut out = Vec::new();
    let mut words = Vec::new();
    let end = |words: &mut Vec<HtmlNode>, out: &mut Vec<HtmlNode>| {
        if words.iter().all(is_blank) {
            out.append(words);
        } else {
            let mut looks = look.clone();
            looks.children = std::mem::take(words).into();
            out.push(HtmlNode::Element(looks));
        }
    };
    for child in children {
        match child {
            // The one in another goes on the words first.
            HtmlNode::Element(e) if is_look(e) && holds_blocks(e) => {
                end(&mut words, &mut out);
                let inner = on_words(e, e.children.iter());
                out.extend(on_words(look, inner.iter()));
            }
            HtmlNode::Element(e) if holds_blocks(e) || takes_blocks(e) => {
                end(&mut words, &mut out);
                let mut block = e.clone();
                block.children = on_words(look, e.children.iter()).into();
                out.push(HtmlNode::Element(block));
            }
            other => words.push(other.clone()),
        }
    }
    end(&mut words, &mut out);
    out
}

fn is_blank(node: &HtmlNode) -> bool {
    match node {
        HtmlNode::Text(text, _) => text.trim().is_empty(),
        HtmlNode::Tag(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use typst_html::tag as t;

    use super::*;

    fn el(tag: typst_html::HtmlTag, children: Vec<HtmlNode>) -> HtmlNode {
        HtmlNode::Element(HtmlElement::new(tag).with_children(children.into()))
    }

    fn words(text: &str) -> HtmlNode {
        HtmlNode::Text(text.into(), typst::syntax::Span::detached())
    }

    fn told(el: &HtmlElement) -> String {
        let inside = el.children.iter().map(|c| match c {
            HtmlNode::Element(e) => told(e),
            HtmlNode::Text(text, _) => text.to_string(),
            _ => String::new(),
        });
        format!("{}({})", tag(el), inside.collect::<String>())
    }

    #[test]
    fn a_look_over_blocks_goes_on_their_words() {
        let list = el(t::ul, vec![words(" "), el(t::li, vec![words("One")])]);
        let look = vec![words("Loose"), list, el(t::p, vec![words("Two")])];
        let plain = el(t::span, vec![words("Three")]);
        let look = el(t::em, vec![el(t::span, look)]);
        let HtmlNode::Element(mut div) = el(t::div, vec![look, plain]) else {
            unreachable!()
        };
        within(&mut div);
        assert_eq!(
            told(&div),
            "div(em(span(Loose))ul( li(em(span(One))))p(em(span(Two)))span(Three))"
        );
    }
}
