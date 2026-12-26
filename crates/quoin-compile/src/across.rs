// SPDX-License-Identifier: AGPL-3.0-or-later
//! Figures that run across all the columns of the page (issue #354). Typst's
//! HTML writer, which the exports to Word and LaTeX start from, does not say
//! which they are.

use std::collections::HashSet;

use typst::foundations::{NativeElement, StyleChain};
use typst::introspection::Introspector;
use typst::layout::PlacementScope;
use typst::model::FigureElem;
use typst::syntax::Span;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElement, HtmlNode};

use crate::dom::{attr, tag};

const ACROSS: &str = "data-across";

/// Whether `el` runs across the columns, once [`settle`] has seen to it.
pub(crate) fn is(el: &HtmlElement) -> bool {
    attr(el, ACROSS).is_some()
}

/// Marks `el` as running across the columns.
pub(crate) fn mark(el: &mut HtmlElement) {
    el.attrs.push(HtmlAttr::constant(ACROSS), "true");
}

/// Marks each figure that runs across the columns.
pub(crate) fn settle(document: &mut HtmlDocument) {
    let styles = StyleChain::default();
    let across: HashSet<Span> = document
        .introspector()
        .query(&FigureElem::ELEM.select())
        .iter()
        .filter_map(|f| f.to_packed::<FigureElem>())
        .filter(|f| f.scope.get(styles) == PlacementScope::Parent)
        .map(|f| f.span())
        .collect();
    if !across.is_empty() {
        inside(document.root_mut(), &across);
    }
}

fn inside(el: &mut HtmlElement, across: &HashSet<Span>) {
    for child in el.children.make_mut() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        match tag(e).as_str() {
            "figure" if across.contains(&e.span) => {
                mark(e);
            }
            // One inside another thing is as wide as that leaves it.
            "figure" | "table" | "ul" | "ol" | "dl" | "blockquote" => {}
            _ => inside(e, across),
        }
    }
}
