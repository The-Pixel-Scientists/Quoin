// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of equations, such as the (1) that "Equation 1" points to.
//! Typst's HTML writer leaves them out, so they are kept here for the
//! exports that start from HTML.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Recipe,
    Scope, Selector, TargetElem, Transformation,
};
use typst::introspection::Counter;
use typst::layout::BlockElem;
use typst::math::EquationElem;
use typst::syntax::Span;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, HtmlTag};

use crate::dom::{attr, tag};

/// Holds the number on a block round the equation, until [`settle`] has
/// read it, and then on the equation itself.
const NUMBER: &str = "data-number";

/// The number of an equation [`settle`] has seen to, as the pages show it.
pub(crate) fn of(equation: &HtmlElement) -> Option<&str> {
    attr(equation, NUMBER)
}

/// Adds the rule that keeps the numbers to `library`.
pub(crate) fn keep(library: &mut Library) {
    library.styles.push(Recipe::new(
        Some(Selector::Elem(EquationElem::ELEM, None)),
        Transformation::Func(Func::from(&KEEP)),
        Span::detached(),
    ));
}

static KEEP: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|engine, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        // A drawing that goes in as a picture is laid out as on the page.
        if !styles.get(TargetElem::target).is_html() {
            return Ok(it.into_value());
        }
        let equation = it.to_packed::<EquationElem>();
        let own = equation.filter(|e| e.block.get(styles));
        let numbering = own.and_then(|e| e.numbering.get_ref(styles).as_ref());
        let (Some(numbering), Some(at)) = (numbering, it.location()) else {
            return Ok(it.into_value());
        };
        let number = Counter::of(EquationElem::ELEM)
            .display_at(engine, at, styles, numbering, it.span())?
            .plain_text();
        if number.trim().is_empty() {
            return Ok(it.into_value());
        }
        let held = HtmlElem::new(typst_html::tag::div)
            .with_attr(HtmlAttr::constant(NUMBER), number)
            .with_body(Some(it));
        Ok(BlockElem::packed(held.pack()).into_value())
    }),
    name: "equation-numbers",
    title: "Equation numbers",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// Puts each number at the side of its equation where a reader sees it, or
/// where they are `written` by the export itself, on the equation.
pub(crate) fn settle(document: &mut HtmlDocument, written: bool) {
    inside(document.root_mut(), written);
}

fn inside(el: &mut HtmlElement, written: bool) {
    if !el
        .children
        .iter()
        .any(|c| matches!(c, HtmlNode::Element(_)))
    {
        return;
    }
    let mut out = Vec::with_capacity(el.children.len());
    for node in std::mem::take(&mut el.children) {
        let HtmlNode::Element(mut child) = node else {
            out.push(node);
            continue;
        };
        let Some(number) = attr(&child, NUMBER).map(str::to_owned) else {
            inside(&mut child, written);
            out.push(HtmlNode::Element(child));
            continue;
        };
        if written {
            // Links go to what stays.
            let id = attr(&child, "id").map(str::to_owned);
            for mut held in std::mem::take(&mut child.children) {
                if let HtmlNode::Element(equation) = &mut held
                    && tag(equation) == "math"
                {
                    let attrs = &mut equation.attrs;
                    attrs.push(HtmlAttr::constant(NUMBER), number.clone());
                    if let Some(id) = &id {
                        attrs.push(HtmlAttr::constant("id"), id.clone());
                    }
                }
                out.push(held);
            }
        } else {
            child
                .attrs
                .0
                .retain(|(name, _)| name.resolve().as_str() != NUMBER);
            child.attrs.push(
                HtmlAttr::constant("style"),
                "display: flex; align-items: center; margin: 1em 0",
            );
            for held in child.children.make_mut() {
                if let HtmlNode::Element(equation) = held {
                    equation.attrs.push(HtmlAttr::constant("style"), "flex: 1");
                }
            }
            let mut side = HtmlElement::new(HtmlTag::constant("span"));
            side.children.push(HtmlNode::text(number, side.span));
            child.children.push(HtmlNode::Element(side));
            out.push(HtmlNode::Element(child));
        }
    }
    el.children = out.into_iter().collect();
}
