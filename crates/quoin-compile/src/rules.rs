// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines across the page. Typst draws them on pages and leaves them out of
//! HTML, which the exports to Word, LaTeX, EPUB and the web start from. One
//! in a box among words is a blank to fill in, such as after "Name:". Who a
//! quotation is from is on the right on the pages, and on the left there.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Packed,
    Recipe, Scope, Selector, StyleChain, TargetElem, Transformation,
};
use typst::layout::{AlignElem, Alignment, Angle, HAlignment};
use typst::model::QuoteElem;
use typst::syntax::Span;
use typst::visualize::LineElem;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode};

use crate::dom::{attr, tag};

/// Holds how long a line is, in points, until [`settle`] has read it.
const LONG: &str = "data-long";
/// What holds words, and no line across the page.
const WORDS: &[&str] = &[
    "p", "span", "a", "strong", "b", "em", "i", "u", "s", "sub", "sup", "mark", "h1", "h2", "h3",
    "h4", "h5", "h6",
];
/// How wide an underscore is, in points, in most fonts at this size.
const UNDERSCORE: f64 = 5.5;

/// Adds the rules that write a level line as HTML's own, and who a quotation
/// is from on the right as on the pages, to `library`.
pub(crate) fn keep(library: &mut Library) {
    for (element, rule) in [(LineElem::ELEM, &KEEP), (QuoteElem::ELEM, &FROM)] {
        library.styles.push(Recipe::new(
            Some(Selector::Elem(element, None)),
            Transformation::Func(Func::from(rule)),
            Span::detached(),
        ));
    }
}

static FROM: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        let html = styles.get(TargetElem::target).is_html();
        let mut quote = match it.clone().into_packed::<QuoteElem>() {
            Ok(quote) if html && quote.block.get(styles) => quote,
            _ => return Ok(it.into_value()),
        };
        let Some(from) = quote.attribution.get_cloned(styles) else {
            return Ok(it.into_value());
        };
        let from =
            AlignElem::new(from.realize(it.span())).with_alignment(Alignment::H(HAlignment::End));
        quote.attribution.set(None);
        Ok((quote.pack() + from.pack()).into_value())
    }),
    name: "quote",
    title: "Quote",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

static KEEP: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        // One inside a drawing goes in with the drawing.
        let html = styles.get(TargetElem::target).is_html();
        let plain = StyleChain::default();
        let level = |l: &&Packed<LineElem>| {
            html && l.end.get(plain).is_none() && l.angle.get(plain) == Angle::zero()
        };
        let Some(line) = it.to_packed::<LineElem>().filter(level) else {
            return Ok(it.into_value());
        };
        let long = line.length.get(plain).abs.abs.to_pt();
        Ok(HtmlElem::new(typst_html::tag::hr)
            .with_attr(HtmlAttr::constant(LONG), long.to_string())
            .pack()
            .into_value())
    }),
    name: "line",
    title: "Line",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// Writes a line that stands among words as a blank, and takes the lengths
/// away from the others.
pub(crate) fn settle(document: &mut HtmlDocument) {
    inside(document.root_mut(), false);
}

fn inside(el: &mut HtmlElement, among_words: bool) {
    let is_element = |c: &HtmlNode| matches!(c, HtmlNode::Element(_));
    if !el.children.iter().any(is_element) {
        return;
    }
    let among_words = among_words || WORDS.contains(&tag(el).as_str());
    for child in el.children.make_mut() {
        let HtmlNode::Element(e) = child else {
            continue;
        };
        if tag(e) != "hr" {
            inside(e, among_words);
            continue;
        }
        let long = attr(e, LONG).and_then(|l| l.parse::<f64>().ok());
        if among_words {
            let letters = (long.unwrap_or_default() / UNDERSCORE).round();
            let blank = "_".repeat(letters.clamp(3.0, 60.0) as usize);
            *child = HtmlNode::text(blank, e.span);
        } else {
            e.attrs
                .0
                .retain(|(name, _)| *name != HtmlAttr::constant(LONG));
        }
    }
}
