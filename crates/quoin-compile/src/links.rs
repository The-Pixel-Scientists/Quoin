// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links as a web page, a book and a Word document can have them. Typst lets
//! a link hold another and takes any address; HTML does neither.

use std::fmt::Write as _;

use typst_html::{HtmlDocument, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, tag};

/// Takes links out of links and puts addresses in order. The words of a link
/// inside another are part of the outer one, which is the one Typst's own
/// pages follow. A footnote's mark comes after the link it was in.
pub(crate) fn sound(document: &mut HtmlDocument) {
    inside(document.root_mut());
}

fn inside(el: &mut HtmlElement) {
    if !holds_link(el) {
        return;
    }
    let mut out = Vec::with_capacity(el.children.len());
    for node in std::mem::take(&mut el.children) {
        let HtmlNode::Element(mut child) = node else {
            out.push(node);
            continue;
        };
        if tag(&child) == "a" {
            let mut marks = Vec::new();
            child.children = apart(std::mem::take(&mut child.children), &mut marks)
                .into_iter()
                .collect();
            for (name, value) in child.attrs.0.make_mut() {
                if *name == names::href && !value.starts_with('#') {
                    *value = address(value).into();
                }
            }
            out.push(HtmlNode::Element(child));
            out.append(&mut marks);
        } else {
            inside(&mut child);
            out.push(HtmlNode::Element(child));
        }
    }
    el.children = out.into_iter().collect();
}

fn holds_link(el: &HtmlElement) -> bool {
    tag(el) == "a"
        || el
            .children
            .iter()
            .any(|c| matches!(c, HtmlNode::Element(e) if holds_link(e)))
}

/// What a link holds, without the links in it. Footnotes' marks go to `marks`.
fn apart(nodes: impl IntoIterator<Item = HtmlNode>, marks: &mut Vec<HtmlNode>) -> Vec<HtmlNode> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            HtmlNode::Element(el) if attr(&el, "role") == Some("doc-noteref") => {
                marks.push(HtmlNode::Element(el));
            }
            HtmlNode::Element(mut el) => {
                let children = apart(std::mem::take(&mut el.children), marks);
                if tag(&el) == "a" && attr(&el, "id").is_none() {
                    out.extend(children);
                } else if tag(&el) == "a" {
                    // Links elsewhere may lead to it.
                    let mut place = HtmlElement::new(typst_html::tag::span);
                    place.attrs.0 = el
                        .attrs
                        .0
                        .into_iter()
                        .filter(|(k, _)| *k == names::id)
                        .collect();
                    place.children = children.into_iter().collect();
                    out.push(HtmlNode::Element(place));
                } else {
                    el.children = children.into_iter().collect();
                    out.push(HtmlNode::Element(el));
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// A web address with the characters addresses may not hold written as
/// codes. Browsers forgive them; book checkers do not.
pub(crate) fn address(href: &str) -> String {
    let href = href.trim();
    // Square brackets are for a numbered host, such as `http://[::1]/`.
    let host = href.find("://").map_or(0, |at| {
        let rest = at + 3;
        rest + href[rest..]
            .find(['/', '?', '#'])
            .unwrap_or(href.len() - rest)
    });
    let mut fragment = false;
    let mut out = String::with_capacity(href.len());
    for (at, c) in href.char_indices() {
        let code = |n: usize| {
            href.as_bytes()
                .get(at + n)
                .is_some_and(u8::is_ascii_hexdigit)
        };
        let bad = match c {
            '[' | ']' => at >= host,
            '%' => !(code(1) && code(2)),
            '#' => std::mem::replace(&mut fragment, true),
            ' ' | '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}' => true,
            _ => c.is_control(),
        };
        if bad {
            let _ = write!(out, "%{:02X}", c as u32);
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn addresses_hold_only_what_they_may() {
        for (from, to) in [
            ("https://a.org/x?y=1&z=%20#b", "https://a.org/x?y=1&z=%20#b"),
            ("https://a.org/issues/232]", "https://a.org/issues/232%5D"),
            ("http://[::1]:80/a[1]", "http://[::1]:80/a%5B1%5D"),
            ("https://a.org/100% of it", "https://a.org/100%25%20of%20it"),
            ("https://a.org/#a#b", "https://a.org/#a%23b"),
            ("https://a.org/caf\u{e9}", "https://a.org/caf\u{e9}"),
            ("mailto:a@b.org", "mailto:a@b.org"),
            ("%", "%25"),
        ] {
            assert_eq!(address(from), to);
        }
    }
}
