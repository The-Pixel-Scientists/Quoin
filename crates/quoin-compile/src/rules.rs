// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines across the page. Typst draws them on pages and leaves them out of
//! HTML, which the exports to Word, LaTeX, EPUB and the web start from. One
//! in a box among words is a blank to fill in, such as after "Name:". So is
//! an empty box with a line under it, which may go on to the side of the page
//! (issue #423). Who a quotation is from is on the right on the pages, and on
//! the left there.

use std::sync::LazyLock;

use typst::Library;
use typst::foundations::{
    CastInfo, Content, Func, IntoValue, NativeElement, NativeFuncData, NativeFuncPtr, Packed,
    Recipe, Resolve, Scope, Selector, Smart, StyleChain, TargetElem, Transformation,
};
use typst::layout::{AlignElem, Alignment, Angle, BoxElem, HAlignment, Sizing};
use typst::model::QuoteElem;
use typst::syntax::Span;
use typst::visualize::LineElem;
use typst_html::{HtmlAttr, HtmlDocument, HtmlElem, HtmlElement, HtmlNode, attr as names};

use crate::dom::{attr, tag};

/// Holds how long a line is, in points, until [`settle`] has read it.
const LONG: &str = "data-long";
/// On a blank that goes on to the side of the page, how high it is in points.
const FILL: &str = "data-fill-in";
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
    for (element, rule) in [
        (LineElem::ELEM, &KEEP),
        (BoxElem::ELEM, &BLANK),
        (QuoteElem::ELEM, &FROM),
    ] {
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

static BLANK: NativeFuncData = NativeFuncData {
    function: NativeFuncPtr(&|_, context, args| {
        let it: Content = args.expect("element")?;
        let Ok(styles) = context.styles() else {
            return Ok(it.into_value());
        };
        let html = styles.get(TargetElem::target).is_html();
        let empty = |b: &&Packed<BoxElem>| {
            let sides = b.stroke.get_cloned(styles);
            let other = [sides.left, sides.top, sides.right];
            let line = |side: Option<Option<_>>| side.flatten().is_some();
            b.body.get_ref(styles).is_none() && line(sides.bottom) && !other.into_iter().any(line)
        };
        let Some(blank) = it.to_packed::<BoxElem>().filter(|_| html).filter(empty) else {
            return Ok(it.into_value());
        };
        let points = |n: f64| format!("{n:.2}");
        let (name, value) = match blank.width.get(styles) {
            Sizing::Fr(_) => {
                let high = match blank.height.get(styles) {
                    Smart::Custom(high) => high.abs.resolve(styles).to_pt(),
                    Smart::Auto => 0.0,
                };
                (FILL, points(high))
            }
            Sizing::Rel(wide) => (LONG, points(wide.abs.resolve(styles).to_pt())),
            Sizing::Auto => return Ok(it.into_value()),
        };
        Ok(HtmlElem::new(typst_html::tag::span)
            .with_attr(HtmlAttr::constant(name), value)
            .pack()
            .into_value())
    }),
    name: "box",
    title: "Box",
    docs: "",
    def_site: None,
    keywords: &[],
    contextual: true,
    scope: LazyLock::new(&Scope::new),
    params: LazyLock::new(&Vec::new),
    returns: LazyLock::new(&|| CastInfo::Any),
};

/// How high a blank is that goes on to the side of the page, in points, where
/// `el` is one.
pub(crate) fn fills(el: &HtmlElement) -> Option<f64> {
    attr(el, FILL)?.parse().ok()
}

/// Draws the blanks that go on to the side of the page with CSS: each is as
/// wide as the whole line and takes up no room in it, and what holds it cuts
/// off the end. Where the lines start from the right, so does the cut.
pub(crate) fn as_css(el: &mut HtmlElement) {
    let mut held = false;
    let from_right = attr(el, "dir") == Some("rtl");
    // Words after one on the same line need room of their own.
    let mut last = true;
    for child in el.children.make_mut().iter_mut().rev() {
        let ends = last;
        last = match child {
            HtmlNode::Element(e) => tag(e) == "br",
            HtmlNode::Text(t, _) => ends && t.trim().is_empty(),
            HtmlNode::Tag(_) => ends,
            HtmlNode::Frame(_) => false,
        };
        let HtmlNode::Element(e) = child else {
            continue;
        };
        let Some(high) = fills(e) else {
            as_css(e);
            continue;
        };
        held |= ends;
        e.children.clear();
        let wide = match ends {
            true => "width: 100%; margin-inline-end: -100%",
            false => "width: 12em",
        };
        let style =
            format!("display: inline-block; {wide}; height: {high}pt; border-bottom: 0.5pt solid");
        e.attrs
            .0
            .retain(|(name, _)| *name != HtmlAttr::constant(FILL));
        e.attrs.push(names::style, style);
    }
    if held {
        let cut = match from_right {
            true => "clip-path: inset(-1em -5em -1em 0)",
            false => "clip-path: inset(-1em 0 -1em -5em)",
        };
        let style = match attr(el, "style") {
            Some(style) => format!("{}; {cut}", style.trim_end_matches([';', ' '])),
            None => cut.to_owned(),
        };
        el.attrs.0.retain(|(name, _)| *name != names::style);
        el.attrs.push(names::style, style);
    }
}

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
        if fills(e).is_some() {
            // For the formats that have nothing else for it.
            e.children.push(HtmlNode::text("_".repeat(24), e.span));
            continue;
        }
        let long = attr(e, LONG).and_then(|l| l.parse::<f64>().ok());
        let blank = tag(e) == "span" && long.is_some();
        if tag(e) != "hr" && !blank {
            inside(e, among_words);
            continue;
        }
        if among_words || blank {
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
